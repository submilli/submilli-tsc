//! What the proof of a written type predicate follows (PRF-110, D-1268 to
//! D-1272): each program of issues I-900 and I-911 to I-914, and of the
//! rules' edges, with the error it has in `submilli` mode, if any; `pin` mode
//! has none. (What the rules report is `predicate_rules.rs`'s.)
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::check_verdicts as check;

/// What a call of a guard or of `every` shows of a value is undone by a write
/// past it of a member the type names, at another type (I-914), and kept past
/// any other write.
#[test]
fn what_a_guard_shows_is_undone_by_a_write_past_it() {
    check(
        r#"
//// STC0082: an inferred guard, and an element of another type
function isText(v: unknown): v is string { return typeof v === "string"; }
const all = (v: unknown[]) => v.every(isText);
export function g(v: unknown[]): v is string[] { const w = v; if (!all(v)) return false; w.push(1); return true; }

//// STC0082: a written guard
function isText(v: unknown): v is string { return typeof v === "string"; }
function all(v: unknown[]): v is string[] { return v.every(isText); }
export function g(v: unknown[]): v is string[] { const w = v; if (!all(v)) return false; w.push(1); return true; }

//// STC0082: a guard of an object, by another name of it
function hasName(v: unknown): v is { name: string } { return typeof v === "object" && v !== null && "name" in v && typeof v.name === "string"; }
export function g(v: unknown): v is { name: string } { const o = v as Record<string, unknown>; if (!hasName(v)) return false; o.name = 1; return true; }

//// STC0082: an assertion
function isText(v: unknown): v is string { return typeof v === "string"; }
function must(v: unknown[]): asserts v is string[] { if (!v.every(isText)) throw new Error("no"); }
export function g(v: unknown[]): v is string[] { const w = v; must(v); w.push(1); return true; }

//// ok: a write before the guard
function isText(v: unknown): v is string { return typeof v === "string"; }
function all(v: unknown[]): v is string[] { return v.every(isText); }
export function g(v: unknown[]): v is string[] { const w = v; w.push("a"); if (!all(v)) return false; return true; }

//// ok: a write of a value of the element's type
function isText(v: unknown): v is string { return typeof v === "string"; }
function all(v: unknown[]): v is string[] { return v.every(isText); }
export function g(v: unknown[]): v is string[] { const w = v; if (!all(v)) return false; w.push("b"); return true; }

//// ok: a write of a member the type does not name
function hasName(v: unknown): v is { name: string } { return typeof v === "object" && v !== null && "name" in v && typeof v.name === "string"; }
const stats = { hits: 0 };
export function g(v: unknown): v is { name: string } { if (!hasName(v)) return false; stats.hits++; return true; }

//// ok: a write of an array that the guard makes
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { const errors: unknown[] = []; if (!isT(v)) return false; errors.push(1); return true; }

//// STC0082: a constructor writes the value and throws
interface V { v: string | number; }
class Evil extends Error { constructor(o: V) { super("x"); o.v = 5; } }
export function f(b: V): b is V & { v: string } { if (typeof b.v !== "string") return false; try { throw new Evil(b); } catch { return true; } }

//// STC0082: a constructor writes the value
interface V { v: string | number; }
class Evil extends Error { constructor(o: V) { super("x"); o.v = 5; } }
export function f(b: V): b is V & { v: string } { if (typeof b.v !== "string") return false; new Evil(b); return true; }

//// STC0082: the returned call writes the value
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
function add(v: unknown[]): boolean { v.push(1); return true; }
export function f(v: unknown[]): v is string[] { const w = v; if (!isT(v)) return false; return add(w); }

//// STC0082: the returned guard writes the member it was given
export const box: { a: unknown } = { a: 1 };
function chk(x: unknown): x is string { box.a = 1; return typeof x === "string"; }
export function f(v: { a: unknown }): v is { a: string } { return chk(v.a); }

//// STC0082: the same through a name of the result
export const box: { a: unknown } = { a: 1 };
function chk(x: unknown): x is string { box.a = 1; return typeof x === "string"; }
export function f(v: { a: unknown }): v is { a: string } { const ok = chk(v.a); return ok; }

//// ok: the returned guard writes before it tests
function isT(v: unknown[]): v is string[] { v.push(1); v.pop(); return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { return isT(v); }

//// ok: the same in an `if`
function isT(v: unknown[]): v is string[] { v.push(1); v.pop(); return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { if (isT(v)) return true; return false; }

//// STC0082: a write through a cast
function isN(v: unknown): v is { name: string } { return typeof v === "object" && v !== null && "name" in v && typeof v.name === "string"; }
export function f(v: unknown): v is { name: string } { if (!isN(v)) return false; (v as { name: unknown }).name = 1; return true; }

//// STC0082: a write of the member that tells the types apart
type S = { kind: "a"; n: number } | { kind: "b" };
export function f(v: S): v is { kind: "a"; n: number } { const w = v as { kind: string }; if (v.kind !== "a") return false; w.kind = "b"; return true; }

//// STC0082: the same past the read of its name
type S = { kind: "a"; n: number } | { kind: "b" };
export function f(v: S): v is { kind: "a"; n: number } { const w = v as { kind: string }; const k = v.kind; w.kind = "b"; if (k === "a") return true; return false; }

//// STC0082: a write in a loop before a later turn's `return`
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { const w = v; if (!isT(v)) return false; for (let i = 0; i < 3; i++) { if (i > 1) return true; w.push(i); } return false; }

//// STC0082: a write past a condition's name
export function g(v: { a: unknown }): v is { a: string } { const ok = typeof v.a === "string"; v.a = 1; if (!ok) return false; return true; }

//// STC0082: a write of a tuple's length
export function g(v: unknown): v is [string, number] { if (!Array.isArray(v) || v.length !== 2 || typeof v[0] !== "string" || typeof v[1] !== "number") return false; v.pop(); return true; }

//// ok: a write of another object's other member past a name of the test
export function g(v: { a: unknown }[], w: { b: unknown }[]): v is { a: string }[] { const ok = v.every((e) => typeof e.a === "string"); w[0].b = 2; return ok; }

//// STC0082: a write of a member of its name past a name of the test
export function g(v: { a: unknown }[], w: { a: unknown }[]): v is { a: string }[] { const ok = v.every((e) => typeof e.a === "string"); w[0].a = 2; return ok; }

"#,
    );
}

/// What a write writes is no part of the value where nothing but a `const` of
/// the program holds it.
#[test]
fn a_write_of_an_object_that_only_its_own_name_holds_undoes_nothing() {
    check(
        r#"
//// ok: an array of the module
const errors: unknown[] = [];
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { if (!isT(v)) return false; errors.push(1); return true; }
export function n(): number { return errors.length; }

//// ok: an object of the module
const last = { name: "" };
function hasName(v: unknown): v is { name: "a" } { return typeof v === "object" && v !== null && "name" in v && v.name === "a"; }
export function f(v: unknown): v is { name: "a" } { if (!hasName(v)) return false; last.name = "b"; return true; }

//// STC0082: one that is given to a call
const errors: unknown[] = [];
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { if (!isT(v)) return false; errors.push(1); return true; }
export function n(): boolean { return f(errors); }

//// STC0082: by a method that returns it
const errors: unknown[] = [];
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { if (!isT(v)) return false; errors.push(1); return true; }
export function n(): boolean { return f(errors.reverse()); }

//// STC0082: by the third parameter of a callback
const errors: unknown[] = [];
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { if (!isT(v)) return false; errors.push(1); return true; }
export function n(): void { errors.forEach((e, i, all) => { f(all); }); }

//// STC0082: one that is exported
export const errors: unknown[] = [];
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { if (!isT(v)) return false; errors.push(1); return true; }

//// STC0082: one of the caller
function isT(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: unknown[], errors: unknown[]): v is string[] { if (!isT(v)) return false; errors.push(1); return true; }

"#,
    );
}

/// The writes of a `finally` past a `return`, a `break` or a `continue`, which
/// the flow of those does not pass.
#[test]
fn a_write_of_a_finally_undoes_what_is_returned_before_it() {
    check(
        r#"
//// STC0082: of a test
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { try { return typeof v.a === "string"; } finally { w.a = 1; } }

//// STC0082: of a guard
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { try { return isA(v); } finally { w.a = 1; } }

//// STC0082: by a call
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
function bump(v: W): void { v.a = 1; }
export function g(v: W, w: W): v is { a: string } { try { if (!isA(v)) return false; return true; } finally { bump(w); } }

//// STC0082: past a `break`
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { for (;;) { try { if (typeof v.a === "string") break; return false; } finally { w.a = 1; } } return true; }

//// STC0084: of an assertion
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): asserts v is { a: string } { try { if (typeof v.a !== "string") throw new Error("x"); return; } finally { w.a = 1; } }

//// ok: before the test
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { try { w.a = 1; } finally { w.a = 2; } return typeof v.a === "string"; }

//// ok: past a `return` of a function in the `try`
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { try { [1].map((x) => { return x; }); } finally { w.a = 2; } return typeof v.a === "string"; }

//// ok: of a member of another type
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, log: { n: number }): v is { a: string } { try { return typeof v.a === "string"; } finally { log.n = 1; } }

//// ok: of a member that the declared type gives
type T = { a: string | number; b: number };
function isA(v: T): v is T & { a: string } { return typeof v.a === "string"; }
export function g(v: T, w: T): v is T & { a: string } { try { return isA(v); } finally { w.b = 1; } }

"#,
    );
}

/// What the declared type of the value gives already, no write takes: a member
/// of its name at another type is another object's (D-1269).
#[test]
fn a_write_that_is_of_another_object_by_its_type_undoes_nothing() {
    check(
        r#"
//// ok: a member of the class of its name
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
class Reg { name: string | null = "r"; take(v: User | Bot): v is User { if (v.kind !== "user") return false; this.name = null; return true; } }

//// ok: a counter of its name
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
class Reg { count = 0; take(v: User | Bot): v is User { if (v.kind !== "user") return false; this.count++; return true; } }

//// ok: a key of a record
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
class Reg { seen: Record<string, boolean> = {}; take(v: User | Bot): v is User { if (v.kind !== "user") return false; this.seen[v.name] = true; return true; } }

//// ok: the value put in a list
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
export function g(v: User | Bot, out: User[]): v is User { if (v.kind !== "user") return false; out.push(v); return true; }

//// ok: the value that a guard tells of
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
function isUser(v: User | Bot): v is User { return v.kind === "user"; }
export function g(v: User | Bot, out: User[]): v is User { if (!isUser(v)) return false; out.push(v); return true; }

//// ok: an element in a `case`
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
export function g(v: User | Bot, n: number[]): v is User { switch (v.kind) { case "user": n[0] = 1; return true; default: return false; } }

//// ok: an array of another type than a tuple
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
export function g(v: User | Bot, log: string[]): v is User { if (v.kind !== "user") return false; log.push("u"); return true; }

//// ok: a member past the read of its name
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
export function g(v: User | Bot, c: { name: string | null }): v is User { const is = v.kind === "user"; c.name = null; return is; }

//// ok: a member past an `in`
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
export function g(v: User | Bot, c: { name: number }): v is User { if (!("name" in v)) return false; c.name = 1; return true; }

//// ok: a copy
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
export function g(v: User | Bot): v is User { if (v.kind !== "user") return false; const c = Object.assign({}, v); return c.name !== "" || true; }

//// ok: a method that writes its own member
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
class Log { name: string | null = "l"; clear(): void { this.name = null; } }
export function g(v: User | Bot, l: Log): v is User { if (v.kind !== "user") return false; l.clear(); return true; }

//// ok: the members of a literal
type T = { a: string | number; n: number };
function isA(v: T): v is T & { a: string } { return typeof v.a === "string"; }
export function g(v: T, w: T): v is T & { a: string } { if (!isA(v)) return false; Object.assign(w, { n: 1 }); return true; }

//// STC0082: the member told, of a literal
type T = { a: string | number; n: number };
function isA(v: T): v is T & { a: string } { return typeof v.a === "string"; }
export function g(v: T, w: T): v is T & { a: string } { if (!isA(v)) return false; Object.assign(w, { a: 1 }); return true; }

//// STC0084: of an assertion, the member told
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): asserts v is { a: string } { if (!isA(v)) throw new Error("x"); w.a = 1; }

//// ok: of an assertion
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
export function g(v: User | Bot, log: number[]): asserts v is User { if (v.kind !== "user") throw new Error("x"); log.push(1); }

//// STC0082: a value of a type parameter
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g<U extends string | number>(v: W, w: { a: U }, u: U): v is { a: string } { if (!isA(v)) return false; w.a = u; return true; }

//// STC0082: an element of what the declared type leaves open
type User = { kind: "user"; name: string; count: string; tags: string[]; pos: [number, number] };
type Bot = { kind: "bot"; id: number };
type S = { kind: "s"; tags: unknown[] };
function isS(v: S | Bot): v is S & { tags: string[] } { return v.kind === "s" && v.tags.every((t) => typeof t === "string"); }
export function g(v: S | Bot, u: unknown[]): v is S & { tags: string[] } { if (!isS(v)) return false; u.push(1); return true; }

//// STC0082: the member that tells the types apart, of one object type
type S = { kind: "a" | "b"; n: number };
function isA(v: S): v is S & { kind: "a" } { return v.kind === "a"; }
export function g(v: S, w: S): v is S & { kind: "a" } { if (!isA(v)) return false; w.kind = "b"; return true; }

//// STC0082: through a cast
type S = { kind: "a" | "b"; n: number };
function isA(v: S): v is S & { kind: "a" } { return v.kind === "a"; }
export function g(v: S, w: unknown): v is S & { kind: "a" } { if (!isA(v)) return false; (w as Record<string, unknown>).kind = "b"; return true; }

"#,
    );
}

/// Each guard counts past a write that goes against another alone (D-1269
/// (7)), by what it tells and by what its `false` leaves.
#[test]
fn a_write_undoes_only_the_guards_whose_type_names_its_member() {
    check(
        r#"
//// ok: a write of the member the next guard tests
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; o.a = null; if (!hasA(v)) return false; return true; }

//// ok: a write of the value itself
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; v.a = s; if (!hasA(v)) return false; return true; }

//// ok: a returned guard
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; o.a = null; return hasA(v); }

//// ok: assertions
type T = { x: string | null; a: string | null };
function mustX(v: T): asserts v is T & { x: string } { if (v.x === null) throw new Error("x"); }
function mustA(v: T): asserts v is T & { a: string } { if (v.a === null) throw new Error("a"); }
type XA = T & { x: string; a: string };
export function g(v: T, s: string | null): asserts v is XA { mustX(v); v.a = s; mustA(v); }

//// STC0082: a write past both
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v) || !hasA(v)) return false; o.a = null; return true; }

//// STC0082: a write of what the first told
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; o.x = null; if (!hasA(v)) return false; return true; }

//// STC0082: a write past the second, of the first
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; o.a = null; if (!hasA(v)) return false; o.x = null; return true; }

//// ok: a function that writes
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
function clear(o: T): void { o.a = null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; clear(o); if (!hasA(v)) return false; return true; }
"#,
    );
}

/// The same of guards read by a name, in loops and on several ways.
#[test]
fn a_write_undoes_a_guard_by_its_name_and_its_way() {
    check(
        r#"
//// STC0082: a name given before a write of its member
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { const c = hasX(v); o.x = null; if (!c) return false; return hasA(v); }

//// ok: a name given before a write of another
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { const c = hasX(v); o.a = null; if (!c) return false; return hasA(v); }

//// STC0082: a name whose value writes
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { const c = hasX(v) && clearX(o); if (!c) return false; o.a = s; return hasA(v); }
function clearX(o: T): boolean { o.x = null; return true; }

//// ok: a loop that writes the other
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; for (const k of [1, 2]) { o.a = k > 1 ? "z" : null; } return hasA(v); }

//// STC0082: a guard in a loop before its write
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; for (const k of [1, 2]) { if (!hasA(v)) return false; o.a = k > 1 ? "z" : null; } return true; }

//// ok: two ways, each its own
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
function mustX(v: T): asserts v is T & { x: string } { if (v.x === null) throw new Error("x"); }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (s === null) { if (!hasX(v)) return false; o.a = null; } else { mustX(v); o.a = s; } return hasA(v); }

//// STC0082: two ways, one of no guard
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (s === null) { if (!hasX(v)) return false; o.a = null; } else { o.a = s; } return hasA(v); }

//// ok: a write of the type between and past
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; o.a = null; if (!hasA(v)) return false; o.a = "s"; return true; }

//// STC0082: a returned condition that writes
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, s: string | null): v is XA { if (!hasX(v)) return false; o.a = null; return hasA(v) && clearX(o); }
function clearX(o: T): boolean { o.x = null; return true; }

//// ok: a last value cleared
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
class Last { last: T | null = null; ok(v: T): v is XA { if (!hasX(v)) return false; if (this.last) this.last.a = null; this.last = v; return hasA(v); } }
export const last = new Last();

//// ok: a write on another way out
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T, b: boolean): v is XA { const c = hasX(v) && hasA(v); if (b && !c) { o.x = null; return false; } return c; }

//// ok: a write on the way out of `false`
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
export function g(v: T, o: T): v is T & { x: string } { const c = hasX(v); if (!c) { o.x = null; return false; } return true; }

//// STC0082: a write on one way there
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
export function g(v: T, o: T, b: boolean): v is T & { x: string } { const c = hasX(v); if (b) { o.x = null; } if (!c) { return false; } return true; }

//// STC0082: a write of the turn before
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
export function g(v: T, o: T): v is T & { x: string } { const c = hasX(v); for (const k of [1, 2]) { if (k === 2 && c) return true; o.x = null; } return false; }

//// STC0082: a write in the value of a name
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function clr(o: T): boolean { o.x = null; return true; }
export function g(v: T, o: T): v is T & { x: string } { const c = hasX(v) && clr(o); if (!c) { return false; } return true; }
"#,
    );
}

#[test]
fn the_false_of_a_guard_is_kept_past_a_write_of_another_member() {
    check(
        r#"
//// ok: `false` past a write of another member
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T): v is XA { if (!hasX(v)) { o.a = "s"; return false; } return hasA(v); }

//// ok: the reason of each `false` is kept
type Err = { code: number; message: string };
function hasCode(v: unknown): v is { code: number } { return typeof v === "object" && v !== null && "code" in v && typeof v.code === "number"; }
function hasMessage(v: unknown): v is { message: string } { return typeof v === "object" && v !== null && "message" in v && typeof v.message === "string"; }
export const errors: { message: string | null; code: number | null } = { message: null, code: null };
export function g(v: unknown): v is Err { if (!hasCode(v)) { errors.message = "no code"; return false; } if (!hasMessage(v)) { errors.code = 1; return false; } return true; }

//// STC0083: `false` past a write of its member
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T): v is XA { if (!hasX(v)) { o.x = "s"; return false; } return hasA(v); }

//// STC0083: a name past a write of its member
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T): v is XA { const c = hasX(v); o.x = "s"; if (!c) return false; return hasA(v); }

//// ok: a name past a write of another
type T = { x: string | null; a: string | null };
function hasX(v: T): v is T & { x: string } { return v.x !== null; }
function hasA(v: T): v is T & { a: string } { return v.a !== null; }
type XA = T & { x: string; a: string };
export function g(v: T, o: T): v is XA { const c = hasX(v); o.a = "s"; if (!c) return false; return hasA(v); }

//// ok: a function keeps the reason
type Err = { code: number; message: string };
function hasCode(v: unknown): v is { code: number } { return typeof v === "object" && v !== null && "code" in v && typeof v.code === "number"; }
function hasMessage(v: unknown): v is { message: string } { return typeof v === "object" && v !== null && "message" in v && typeof v.message === "string"; }
export const errors: { message: string | null; code: number | null } = { message: null, code: null };
function setErr(): boolean { errors.message = "no"; return true; }
export function g(v: unknown): v is Err { if (!hasCode(v)) { setErr(); return false; } return hasMessage(v); }

//// ok: a returned guard past a kept reason
type Err = { code: number; message: string };
function hasCode(v: unknown): v is { code: number } { return typeof v === "object" && v !== null && "code" in v && typeof v.code === "number"; }
function hasMessage(v: unknown): v is { message: string } { return typeof v === "object" && v !== null && "message" in v && typeof v.message === "string"; }
export const errors: { message: string | null; code: number | null } = { message: null, code: null };
export function g(v: unknown): v is Err { if (!hasCode(v)) { errors.message = "no code"; return false; } return hasMessage(v); }

//// STC0083: `false` of two guards past a write of one
type Err = { code: number; message: string };
function hasCode(v: unknown): v is { code: number } { return typeof v === "object" && v !== null && "code" in v && typeof v.code === "number"; }
function hasMessage(v: unknown): v is { message: string } { return typeof v === "object" && v !== null && "message" in v && typeof v.message === "string"; }
export const errors: { message: string | null; code: number | null } = { message: null, code: null };
export function g(v: unknown): v is Err { if (!hasCode(v) || !hasMessage(v)) { errors.message = "no code"; return false; } return true; }

//// ok: names, and a reason on each way
type Err = { code: number; message: string };
function hasCode(v: unknown): v is { code: number } { return typeof v === "object" && v !== null && "code" in v && typeof v.code === "number"; }
function hasMessage(v: unknown): v is { message: string } { return typeof v === "object" && v !== null && "message" in v && typeof v.message === "string"; }
export const errors: { message: string | null; code: number | null } = { message: null, code: null };
export function g(v: unknown): v is Err { const c = hasCode(v), m = hasMessage(v); if (!c) { errors.message = "no code"; return false; } if (!m) { errors.code = 4; return false; } return true; }
"#,
    );
}

/// What tells the types of a declared union apart holds past a write that
/// takes no value from one to another (D-1269 (7)).
#[test]
fn a_discriminant_is_kept_past_a_write_of_another_member() {
    check(
        r#"
//// ok: an assertion past a write of another member
type U = { kind: "user"; name: string | null };
type Bot = { kind: "bot"; name: string | null };
function needName(v: { name: string | null }): asserts v is { name: string } { if (v.name === null) throw new Error("x"); }
export function g(v: U | Bot, s: string | null): asserts v is U & { name: string } { if (v.kind !== "user") throw new Error("x"); v.name = s; needName(v); }

//// ok: a write of the class's own value
type U = { kind: "user"; name: string | null };
type Bot = { kind: "bot"; name: string | null };
type W = { kind: "user" | "bot"; name: string | null };
function needName(v: { name: string | null }): asserts v is { name: string } { if (v.name === null) throw new Error("x"); }
class R { cur: W = { kind: "bot", name: null }; take(v: U | Bot): asserts v is U & { name: string } { if (v.kind !== "user") throw new Error("x"); this.cur.name = null; needName(v); } }
export const r = new R();

//// ok: an `in`
type X = { x: number; a: string | null }; type Y = { y: number; a: string | null };
function needA(v: { a: string | null }): asserts v is { a: string } { if (v.a === null) throw new Error("x"); }
export function g(v: X | Y, s: string | null): asserts v is X & { a: string } { if (!("x" in v)) throw new Error("x"); v.a = s; needA(v); }

//// STC0082: a member that a write may turn
type W = { kind: "user" | "bot"; name: string | null };
function hasName(v: { name: string | null }): v is { name: string } { return v.name !== null; }
export function g(v: W, o: W): v is W & { kind: "user"; name: string } { if (v.kind !== "user") return false; o.kind = "bot"; o.name = "s"; return hasName(v); }

//// ok: `false` past a write of another member
type U = { kind: "user"; name: string | null };
type Bot = { kind: "bot"; name: string | null };
export function g(v: U | Bot, o: U): v is U & { name: string } { if (v.kind !== "user") { o.name = "s"; return false; } if (v.name === null) return false; return true; }

//// STC0083: `false` where the value may be made one
type U = { kind: "user"; name: string | null };
type Bot = { kind: "bot"; name: string | null };
export function g(v: U | Bot, o: U): v is U & { name: string } { if (v.name === null) { o.name = "s"; return false; } return v.kind === "user"; }

//// STC0084: both types, one written
type U = { kind: "user"; name: string | null };
type Bot = { kind: "bot"; name: string | null };
function needName(v: { name: string | null }): asserts v is { name: string } { if (v.name === null) throw new Error("x"); }
export function g(v: U | Bot, s: string | null): asserts v is U & { name: string } { if (v.kind !== "user") { v.name = "s"; } else { v.name = s; } needName(v); }
"#,
    );
}

/// A cast gives the array another name of a wider type: the write of a value
/// that the declared type does not take may be of it.
#[test]
fn an_every_is_undone_by_a_write_through_a_cast() {
    check(
        r#"
//// STC0082: an `every` past a cast to `unknown[]`
function isT(v: unknown): v is string { return typeof v === "string"; }
export function g(v: (string | number)[]): v is string[] { const w = v as unknown[]; if (!v.every(isT)) return false; w.push(null); return true; }

//// STC0082: an `every` past a cast of a wider element
function isT(v: unknown): v is string { return typeof v === "string"; }
export function g(v: (string | number)[]): v is string[] { const w = v as (string | number | null)[]; if (!v.every(isT)) return false; w.push(null); return true; }

//// STC0082: an element by its place
function isT(v: unknown): v is string { return typeof v === "string"; }
export function g(v: (string | number)[]): v is string[] { const w = v as (string | number | boolean)[]; if (!v.every(isT)) return false; w[0] = true; return true; }

//// STC0082: a callback
export function g(v: (string | number)[]): v is string[] { const w = v as (string | number | null)[]; if (!v.every((e) => typeof e === "string")) return false; w.push(null); return true; }

//// STC0082: a cast that is given
function isT(v: unknown): v is string { return typeof v === "string"; }
function add(o: (string | number | null)[]): void { o.push(null); }
export function g(v: (string | number)[]): v is string[] { if (!v.every(isT)) return false; add(v as (string | number | null)[]); return true; }

//// STC0082: a cast that a field holds
function isT(v: unknown): v is string { return typeof v === "string"; }
class H { held: (string | number | null)[] = []; ok(v: (string | number)[]): v is string[] { this.held = v as (string | number | null)[]; if (!v.every(isT)) return false; this.held.push(null); return true; } }
export const h = new H();

//// STC0082: a parameter of a wider element
function isT(v: unknown): v is string { return typeof v === "string"; }
export function g(v: (string | number)[], w: (string | number | null)[]): v is string[] { if (!v.every(isT)) return false; w.push(null); return true; }
"#,
    );
}

/// Each form of a write: of the length, by a `delete`, a pattern, a loop, a
/// function called where it is written; and what it does to a `false`.
#[test]
fn each_form_of_a_write_is_one() {
    check(
        r#"
//// STC0082: a push past a test of the length
export function g(v: string[]): v is string[] & { length: 2 } { const w: string[] = v; if (v.length !== 2) return false; w.push("x"); return true; }

//// STC0082: a move past a test of an element
export function g(v: string[]): v is string[] & { 0: "a" } { const w = v; if (v[0] !== "a") return false; w.reverse(); return true; }

//// STC0082: the length past a test of an element
export function g(v: (string | number)[]): v is (string | number)[] & { 0: string } { const w = v; if (typeof v[0] !== "string") return false; w.length = 0; return true; }

//// ok: no write
export function g(v: string[]): v is string[] & { length: 2 } { return v.length === 2; }

//// STC0082: a `delete` of a member that must be there
export function g(v: { a?: string | undefined }): v is { a: string | undefined } { if (!("a" in v)) return false; delete v.a; return true; }

//// STC0082: a `delete` of an `unknown`
export function g(v: { a?: unknown }): v is { a: unknown } { if (!("a" in v)) return false; delete v.a; return true; }

//// ok: a `delete` of one that need not
type T = { a: string | number; d?: string };
function isA(v: T): v is T & { a: string } { return typeof v.a === "string"; }
export function g(v: T, w: T): v is T & { a: string } { if (!isA(v)) return false; delete w.d; return true; }

//// STC0082: a pattern
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { if (!isA(v)) return false; [w.a] = [1]; return true; }

//// STC0082: a pattern of an object
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { if (!isA(v)) return false; ({ x: w.a } = { x: 1 }); return true; }

//// STC0082: a pattern past the name of a test
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { const ok = isA(v); [w.a] = [1]; if (!ok) return false; return true; }

//// ok: a pattern of the type
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { if (!isA(v)) return false; [w.a] = ["x"]; return true; }

//// ok: a swap before the test
const isT = (e: unknown): e is string => typeof e === "string";
export function g(v: unknown[]): v is string[] { [v[0], v[1]] = [v[1], v[0]]; if (!v.every(isT)) return false; return true; }

//// STC0082: the variable of a loop
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { if (!isA(v)) return false; for (w.a of [1]) { } return true; }

//// STC0082: a function called where it is written
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { if (!isA(v)) return false; (() => { w.a = 1; })(); return true; }

//// ok: one before the test
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { (() => { w.a = 1; })(); return typeof v.a === "string"; }

//// STC0082: an inferred guard that writes
const all = (v: unknown[]) => v.every((e): e is string => { if (typeof e !== "string") return false; v[0] = 1; return true; });
export function g(v: unknown[]): v is string[] { return all(v); }

//// STC0083: a value of the type past a guard that is `false`
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { if (!isA(v)) { w.a = "x"; return false; } return true; }

//// STC0083: the same past its name
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { const ok = isA(v); [w.a] = ["x"]; if (!ok) return false; return true; }

//// ok: one once the guard is `true`
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { const ok = isA(v); if (!ok) return false; w.a = "x"; return true; }

//// ok: one of another type
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { if (!isA(v)) { w.a = 1; return false; } return true; }

"#,
    );
}

/// The nodes of the flow that hold other words than the ones before them (a
/// `switch` of many clauses, a `finally`), and those that a proof makes.
#[test]
fn a_switch_a_finally_and_nested_loops_are_walked() {
    check(
        r#"
//// ok: beside a write
const isText = (e: unknown): e is string => typeof e === "string";
export function f(v: unknown[], k: string): v is string[] { switch (k) { case "a": case "b": case "c": case "d": case "e": case "f": v.push("x"); } return v.every(isText); }

//// ok: beside a loop
export function f(v: unknown[], k: string): v is string[] { switch (k) { case "a": case "b": case "c": case "d": case "e": case "f": break; } for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// STC0082: a write in one of its cases
const isText = (e: unknown): e is string => typeof e === "string";
export function f(v: unknown[], k: string): v is string[] { const w = v; if (!v.every(isText)) return false; switch (k) { case "a": case "b": case "c": case "d": case "e": case "f": w.push(1); } return true; }

//// ok: a loop past a `finally`
export function f(v: unknown[], log: { n: number }): v is string[] { try { log.n = 1; } finally { log.n = 2; } for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// ok: a test within two loops past a write
function isM(v: unknown): v is string[][] { return Array.isArray(v) && v.every((r) => Array.isArray(r) && r.every((e) => typeof e === "string")); }
export function f(v: string[][] | number[][]): v is string[][] { v.reverse(); for (const e of v) { for (const g of e) { return typeof g === "string" && isM(v); } } return isM(v); }

"#,
    );
}

/// An object that a name of the body holds, given away by a call (D-1269).
#[test]
fn an_object_of_the_body_that_is_given_away_is_written() {
    check(
        r#"
//// STC0082: a method of an array that returns it
export function g(v: { xs: unknown[] }): v is { xs: string[] } { const w: unknown[] = ["a"]; v.xs = w.reverse(); if (!v.xs.every((e) => typeof e === "string")) return false; w.push(1); return true; }

//// STC0082: a function in the body that returns it
type T = { a: string | number };
export function g(v: { o: T }): v is { o: { a: string } } { const w: T = { a: "x" }; const get = function () { return w; }; v.o = get(); if (typeof v.o.a !== "string") return false; w.a = 1; return true; }

//// STC0082: a method of its class that keeps it
type T = { a: string | number };
const held: { o: T | null } = { o: null };
class R { a: string | number = "x"; keep(): void { held.o = this; } }
export function g(v: { o: T }): v is { o: { a: string } } { const w = new R(); w.keep(); const h = held.o; if (h !== null) v.o = h; if (typeof v.o.a !== "string") return false; w.a = 1; return true; }

//// ok: one of a class that does not
type T = { a: string | number };
class R { a: string | number = "x"; }
export function g(v: T): v is { a: string } { const w = new R(); if (typeof v.a !== "string") return false; w.a = 1; return true; }

"#,
    );
}

/// A value narrowed to an array, or an instance, that the guard's type is
/// written wider than is of the guard's type still (I-913): read, not written.
#[test]
fn a_guard_past_another_guard_of_its_array_is_accepted() {
    check(
        r#"
//// ok: a guard of an array's elements
interface A { a: number }
function isS(v: unknown[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function g(v: A | unknown[]): v is unknown[] { if (!Array.isArray(v)) return false; if (isS(v)) return true; return true; }

//// ok: an `instanceof` of a generic class
class Box<T> { constructor(public item: T) {} }
class TextBox extends Box<string> { more = 1; }
export function g(v: Box<string | number> | string): v is Box<string | number> { if (typeof v === "string") return false; if (v instanceof TextBox) return true; return true; }

//// ok: a discriminant
type P = { k: "a"; xs: string[] } | { k: "b"; xs: string[] };
export function g(v: P | null): v is P { if (v === null) return false; if (v.k === "a") return true; return true; }

"#,
    );
}

/// The calls the search for writes follows (I-900), and those it does not.
#[test]
fn a_call_past_the_tests_is_followed_to_what_it_runs() {
    check(
        r#"
//// ok: a static method
class Check { static isStr(v: unknown): v is string { return typeof v === "string"; } }
export function g(v: unknown): v is { a: string } { return typeof v === "object" && v !== null && "a" in v && Check.isStr(v.a); }

//// ok: a private method
class Check { private note(v: unknown): boolean { return true; }
 ok(v: unknown): v is { a: string } { if (typeof v === "object" && v !== null && "a" in v && typeof v.a === "string") { this.note(v.a); return true; } return false; } }

//// ok: a private guard method
class Check { private isStr(v: unknown): v is string { return typeof v === "string"; }
 ok(v: unknown): v is { a: string } { return typeof v === "object" && v !== null && "a" in v && this.isStr(v.a); } }

//// STC0082: a method that a class overrides with a write
class Check { note(v: { a: unknown }): void {}
 ok(v: { a: unknown }): v is { a: string } { if (typeof v.a !== "string") return false; this.note(v); return true; } }
class Sub extends Check { note(v: { a: unknown }): void { v.a = 1; } }

//// ok: a method that a class overrides with none
class Check { note(v: unknown): void {}
 ok(v: { a: unknown }): v is { a: string } { const w = v; if (typeof v.a !== "string") return false; this.note(w); return true; } }
class Sub extends Check { note(v: unknown): void { const n = 1; } }

//// ok: a call that may write before the tests
export function g(v: unknown, m: Map<string, number>): v is { a: string } { const n = m.has("x"); if (n) m.set("y", 1); return typeof v === "object" && v !== null && "a" in v && typeof v.a === "string"; }

//// ok: the same past them, of a script
export function g(v: unknown, m: Map<string, number>): v is { a: string } { if (typeof v === "object" && v !== null && "a" in v && typeof v.a === "string") { m.has("x"); return true; } return false; }

//// ok: a method of any object before the tests
export function g(v: { a: unknown }): v is { a: string } { v.toString(); return typeof v.a === "string"; }

//// ok: a write of the member before its test
export function g(v: { a?: unknown }): v is { a: string } { if (v.a === undefined) v.a = "x"; return typeof v.a === "string"; }

//// ok: a guard held by a parameter
export function g<T>(v: unknown, is: (x: unknown) => x is T): v is T[] { return Array.isArray(v) && v.every(is); }

"#,
    );
}

/// A cast in place says nothing, and the test of what it holds counts (I-900).
#[test]
fn a_member_read_through_a_cast_in_place_is_tested() {
    check(
        r#"
//// ok: a member
export function g(v: unknown): v is { id: string } { return typeof v === "object" && v !== null && typeof (v as { id?: unknown }).id === "string"; }

//// ok: two members by two casts
export function g(v: unknown): v is { id: string; n: number } { return typeof v === "object" && v !== null && typeof (v as { id?: unknown }).id === "string" && typeof (v as { n?: unknown }).n === "number"; }

//// ok: a test of an `if`
export function g(v: unknown): v is { id: string } { if (typeof v !== "object" || v === null) return false; if (typeof (v as { id?: unknown }).id !== "string") return false; return true; }

//// ok: an `in` of a cast
export function g(v: unknown): v is { id: string } { if (typeof v !== "object" || v === null) return false; if (!("id" in (v as object))) return false; return typeof (v as { id: unknown }).id === "string"; }

//// STC0082: a comparison that shows no type
export function g(v: unknown): v is { id: string } { return typeof v === "object" && v !== null && (v as { id: string }).id !== ""; }

//// STC0082: a test of another member
export function g(v: unknown): v is { id: string } { return typeof v === "object" && v !== null && typeof (v as { n?: unknown }).n === "string"; }

//// STC0082: an array that only the cast says is one
export function g(v: unknown): v is { ids: string[] } { return typeof v === "object" && v !== null && (v as { ids: unknown[] }).ids.every((e) => typeof e === "string"); }

"#,
    );
}

/// Named conditions and `Boolean(v)` (I-900).
#[test]
fn a_test_by_its_name_or_by_boolean_is_read_as_written() {
    check(
        r#"
//// ok: two names in an `if`
export function g(v: { a: unknown; b: unknown }): v is { a: string; b: string } { const hasA = typeof v.a === "string"; const hasB = typeof v.b === "string"; if (!hasA || !hasB) return false; return true; }

//// ok: one name
export function g(v: { a: unknown }): v is { a: string } { const ok = typeof v.a === "string"; if (!ok) return false; return true; }

//// ok: a name of two tests
export function g(v: { a: unknown; b: unknown }): v is { a: string; b: string } { const ok = typeof v.a === "string" && typeof v.b === "string"; if (!ok) return false; return true; }

//// STC0082: a name of another type's test
export function g(v: { a: unknown; b: unknown }): v is { a: string; b: string } { const hasA = typeof v.a === "string"; const hasB = typeof v.b === "number"; if (!hasA || !hasB) return false; return true; }

//// ok: `Boolean` of the value
export function g(v: unknown): v is { a: string } { return typeof v === "object" && Boolean(v) && typeof (v as { a?: unknown }).a === "string"; }

//// ok: the same under `!`
export function g(v: unknown): v is { a: string } { if (typeof v !== "object" || !Boolean(v)) return false; return typeof (v as { a?: unknown }).a === "string"; }

//// STC0082: a function of the program's own
function Bool(x: unknown): boolean { return true; }
export function g(v: unknown): v is { a: string } { return typeof v === "object" && Bool(v) && typeof (v as { a?: unknown }).a === "string"; }

"#,
    );
}

/// A tuple by its length and elements; a `readonly` array, which
/// `Array.isArray` is `true` of though TypeScript does not take it out (I-900).
#[test]
fn an_exact_guard_of_a_tuple_or_a_readonly_array_is_accepted() {
    check(
        r#"
//// ok: a pair
export function g(v: unknown): v is [string, number] { return Array.isArray(v) && v.length === 2 && typeof v[0] === "string" && typeof v[1] === "number"; }

//// STC0082: no length
export function g(v: unknown): v is [string, number] { return Array.isArray(v) && typeof v[0] === "string" && typeof v[1] === "number"; }

//// ok: an element that may be anything
export function g(v: unknown): v is readonly [string, unknown, boolean] { return Array.isArray(v) && v.length === 3 && typeof v[0] === "string" && typeof v[2] === "boolean"; }

//// ok: in `if`s
export function g(v: unknown): v is [string, number] { if (!Array.isArray(v) || v.length !== 2) return false; if (typeof v[0] !== "string" || typeof v[1] !== "number") return false; return true; }

//// ok: a member
export function g(v: { readonly at: unknown }): v is { readonly at: [number, number] } { return Array.isArray(v.at) && v.at.length === 2 && typeof v.at[0] === "number" && typeof v.at[1] === "number"; }

//// STC0082: another length
export function g(v: unknown): v is [string, number] { return Array.isArray(v) && v.length === 3 && typeof v[0] === "string" && typeof v[1] === "number"; }

//// STC0082: an element that is not tested
export function g(v: unknown): v is [string, number] { return Array.isArray(v) && v.length === 2 && typeof v[0] === "string"; }

//// ok: a `readonly` array
export function g(v: unknown): v is readonly string[] { return Array.isArray(v) && v.every((e) => typeof e === "string"); }

//// ok: a `readonly` array of a member
export function g(v: unknown): v is { ids: readonly number[] } { return typeof v === "object" && v !== null && "ids" in v && Array.isArray(v.ids) && v.ids.every((e) => typeof e === "number"); }

//// STC0082: an index signature by some of its values
export function g(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(v).some((e) => typeof e === "string"); }

"#,
    );
}

/// A `this` guard is asked of its own class alone; the `catch` of what cannot
/// throw is no way out (I-900).
#[test]
fn a_guard_that_a_class_overrides_or_that_cannot_throw_is_exact() {
    check(
        r#"
//// ok: an overridden guard
abstract class Nd { isLeaf(): this is Lf { return false; } }
class Lf extends Nd { x = 1; isLeaf(): this is Lf { return true; } }

//// STC0083: one that is not overridden
abstract class Nd { isLeaf(): this is Lf { return false; } }
class Lf extends Nd { x = 1; }

//// ok: overridden two classes down
abstract class Nd { isLeaf(): this is Lf { return false; } }
class Md extends Nd { m = 1; }
class Lf extends Md { x = 1; isLeaf(): this is Lf { return true; } }

//// STC0083: overridden by one of two
abstract class Nd { isLeaf(): this is Lf | Kf { return false; } }
class Lf extends Nd { x = 1; isLeaf(): this is Lf | Kf { return true; } }
class Kf extends Nd { y = 1; }

//// ok: a `catch` of a test
export function g(v: unknown): v is string { try { return typeof v === "string"; } catch { return false; } }

//// ok: of a member's test, which no getter of the program's may throw from
export function g(v: { a: unknown }): v is { a: string } { try { return typeof v.a === "string"; } catch { return false; } }

//// ok: a name that is read before its declaration, which nothing runs before it
export function g(v: "a" | "b"): v is "a" { try { return v === late; } catch { return false; } }
const late = "a";

//// STC0083: one whose class extends the type
class Nd { n = 1; isLf(): this is Lf { return false; } }
class Lf extends Nd { l = 1; override isLf(): this is Lf { return true; } }
class Sub extends Lf { s = 1; override isLf(): this is Lf { return this.s > 1; } }
export const e: Nd = new Sub();

//// ok: overridden by a class between
class Nd { n = 1; isLf(): this is Lf { return false; } }
class Mid extends Nd { m = 1; override isLf(): this is Lf { return this instanceof Lf; } }
class Lf extends Mid { l = 1; }
export const e: Nd = new Lf();

//// STC0083: a getter that throws
class A { get a(): unknown { throw new Error("x"); } }
export function g(v: A): v is A & { a: string } { try { return typeof v.a === "string"; } catch { return false; } }

//// STC0083: a call that may throw
export function g(v: unknown): v is string { try { JSON.parse(String(v)); return typeof v === "string"; } catch { return false; } }

"#,
    );
}

/// Two optional members of one type of a union (I-900).
#[test]
fn a_member_that_some_ways_test_is_shown_on_each() {
    check(
        r#"
//// ok: of a typed value
type U = { k: "a"; p?: string; q?: string } | { k: "b" };
export function g(v: { k: unknown; p?: unknown; q?: unknown }): v is U {
  if (v.k !== "a" && v.k !== "b") return false;
  if (v.k === "a") { if (v.p !== undefined && typeof v.p !== "string") return false; if (v.q !== undefined && typeof v.q !== "string") return false; }
  return true; }

//// ok: of untyped data
type U = { k: "a"; p?: string; q?: string } | { k: "b" };
export function g(v: unknown): v is U {
  if (typeof v !== "object" || v === null || !("k" in v)) return false;
  if (v.k === "a") { if ("p" in v && v.p !== undefined && typeof v.p !== "string") return false; if ("q" in v && v.q !== undefined && typeof v.q !== "string") return false; } else if (v.k !== "b") return false;
  return true; }

//// STC0082: one of them untested
type U = { k: "a"; p?: string; q?: string } | { k: "b" };
export function g(v: unknown): v is U {
  if (typeof v !== "object" || v === null || !("k" in v)) return false;
  if (v.k === "a") { if ("p" in v && v.p !== undefined && typeof v.p !== "string") return false; } else if (v.k !== "b") return false;
  return true; }

//// STC0083: a member that a type parameter names
export function has<K extends string>(o: unknown, k: K): o is Record<K, unknown> { return typeof o === "object" && o !== null && k in o; }

//// STC0082: the prelude's `assert`, which is no assertion
export function g(v: unknown): v is string { assert(typeof v === "string"); return true; }

"#,
    );
}

/// An object's own enumerable members count as all of an index signature's
/// (row `index-signature-by-values`, O-506).
#[test]
fn an_index_signature_is_shown_by_the_own_members() {
    check(
        r#"
//// ok: by `Object.values` and `every`
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((e) => typeof e === "string"); }

//// ok: an array passes too, whose own members are its elements
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(v).every((e) => typeof e === "string"); }

//// ok: by `some` that is `false`
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && !Object.values(v).some((e) => typeof e !== "string"); }

//// ok: by a guard given by its name
function isS(e: unknown): e is string { return typeof e === "string"; }
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every(isS); }

//// ok: by a call of a guard
function isS(e: unknown): e is string { return typeof e === "string"; }
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((e) => isS(e)); }

//// ok: past an early return
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) { return false; } return Object.values(v).every((e) => typeof e === "string"); }

//// ok: of a cast in place
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; return Object.values(v as Record<string, unknown>).every((e) => typeof e === "string"); }

//// ok: of a name of a cast
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return Object.values(o).every((e) => typeof e === "string"); }

//// ok: by a loop over the values
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; for (const e of Object.values(v)) { if (typeof e !== "string") return false; } return true; }

//// ok: by `Object.entries` and the value of each
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.entries(v).every(([k, e]) => typeof e === "string"); }

//// ok: by the value alone
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.entries(v).every(([, e]) => typeof e === "string"); }

//// ok: by a test of the key too, which is a string
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.entries(v).every(([k, e]) => typeof k === "string" && typeof e === "string"); }

//// ok: by an entry read by its index
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.entries(v).every((e) => typeof e[1] === "string"); }

//// ok: by a loop over the entries
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; for (const [k, e] of Object.entries(v)) { if (typeof e !== "string") return false; } return true; }

//// ok: by a loop over the values of the entries
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; for (const [, e] of Object.entries(v)) { if (typeof e !== "string") { return false; } } return true; }

//// ok: by a loop over whole entries
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; for (const e of Object.entries(v)) { if (typeof e[1] !== "string") { return false; } } return true; }

//// ok: by a loop that tests the key too
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; for (const [k, e] of Object.entries(v)) { if (typeof k !== "string" || typeof e !== "string") return false; } return true; }

//// ok: by `Object.keys` and a read of each
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; const o = v as Record<string, unknown>; return Object.keys(o).every((k) => typeof o[k] === "string"); }

//// ok: by a read through a cast in place
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.keys(v).every((k) => typeof (v as Record<string, unknown>)[k] === "string"); }

//// ok: by a loop over the keys
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; const o = v as Record<string, unknown>; for (const k of Object.keys(o)) { if (typeof o[k] !== "string") return false; } return true; }

//// ok: by a loop over the keys and a cast in place
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; for (const k of Object.keys(v)) { if (typeof (v as Record<string, unknown>)[k] !== "string") return false; } return true; }

//// ok: beside a member that no primitive has, which a test shows
interface R { id: number; [k: string]: unknown }
export function isR(v: unknown): v is R { return v !== null && v !== undefined && typeof (v as { id?: unknown }).id === "number"; }

//// STC0082: of what may be a number, which has no own members
export function isT(v: unknown): v is Record<string, string> { return v !== null && v !== undefined && Object.values(v).every((e) => typeof e === "string"); }

//// STC0082: of `{}`
export function isT(v: {}): v is Record<string, string> { return Object.values(v).every((e) => typeof e === "string"); }

//// STC0082: of a type that a string is of
export function isT(v: { toString(): string }): v is Readonly<Record<string, string>> { return Object.values(v).every((e) => typeof e === "string"); }

//// STC0082: of a type parameter that a number may be
export function isT<T extends {}>(v: T): v is T & Record<string, string> { return Object.values(v).every((e) => typeof e === "string"); }

//// STC0082: of `{}`, by a loop
export function isT(v: {}): v is Record<string, string> { for (const [, e] of Object.entries(v)) { if (typeof e !== "string") return false; } return true; }

//// STC0082: of a member that may be a number
interface C { env: Record<string, string> }
export function isC(v: { env: unknown }): v is C { return v.env !== null && v.env !== undefined && Object.values(v.env).every((e) => typeof e === "string"); }

//// STC0082: a record of `unknown`, of a value that may be a number
export function isU(v: unknown): v is Record<string, unknown> { return v !== null && v !== undefined; }

//// STC0082: a record of `unknown`, by a test of truth
export function isU(v: unknown): v is Record<string, unknown> { return !!v; }

//// STC0082: another type
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(v).every((e) => typeof e === "number"); }

//// STC0082: some of the values
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(v).some((e) => typeof e === "string"); }

//// STC0082: a wider type
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(v).every((e) => typeof e === "string" || e === undefined); }

//// STC0083: a narrower one
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(v).every((e) => typeof e === "string" && e.length > 0); }

//// STC0082: another object's values
const w: Record<string, unknown> = { a: "b" };
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(w).every((e) => typeof e === "string"); }

//// STC0082: a loop that ends before the last
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; for (const e of Object.values(v)) { if (typeof e !== "string") break; } return true; }

//// STC0082: a loop that passes one by
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; for (const [k, e] of Object.entries(v)) { if (k === "z") continue; if (typeof e !== "string") return false; } return true; }

//// STC0082: a test of the keys alone
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; for (const [k, e] of Object.entries(v)) { if (typeof k !== "string") return false; } return true; }

//// STC0082: a write past the test
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; const ok = Object.values(o).every((e) => typeof e === "string"); o["q"] = 3; return ok; }

//// STC0082: another object read by the keys
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; const p: Record<string, unknown> = {}; return Object.keys(o).every((k) => typeof p[k] === "string"); }

//// STC0082: a guard that some pass
function isS(e: unknown): e is string { return typeof e === "string"; }
export function isT(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Object.values(v).some(isS); }

//// STC0083: a key that is left out
export function isT(v: unknown): v is Record<string, string> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; return Object.entries(v).every(([k, e]) => k !== "b" && typeof e === "string"); }

//// STC0082: an `Object` of the program's
export function isT(v: unknown): v is Record<string, string> { const Object = { values: (o: unknown): unknown[] => [] }; return typeof v === "object" && v !== null && Object.values(v).every((e) => typeof e === "string"); }

//// ok: a member of an object, and an object of arrays
interface Row { id: string; tags: Record<string, number>; [k: string]: string | Record<string, number> }
export function isNums(v: unknown): v is Record<string, number> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((e) => typeof e === "number"); }
interface Cfg { name: string; env: Record<string, string> }
export function isCfg(v: unknown): v is Cfg { return typeof v === "object" && v !== null && "name" in v && typeof v.name === "string" && "env" in v && typeof v.env === "object" && v.env !== null && !Array.isArray(v.env) && Object.values(v.env).every((e) => typeof e === "string"); }
interface Item { id: number }
export function isItem(v: unknown): v is Item { return typeof v === "object" && v !== null && "id" in v && typeof v.id === "number"; }
export function isMap(v: unknown): v is Record<string, Item[]> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((l) => Array.isArray(l) && l.every(isItem)); }

//// ok: an element of a type parameter
export function recordOf<T>(v: unknown, is: (x: unknown) => x is T): v is Record<string, T> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every(is); }
export function recordOf2<T>(v: unknown, is: (x: unknown) => x is T): v is Record<string, T> { if (typeof v !== "object" || v === null || Array.isArray(v)) return false; for (const e of Object.values(v)) { if (!is(e)) return false; } return true; }
export const isN = (x: unknown): x is number => typeof x === "number";

//// ok: of a value of an index signature
export function allS(v: Record<string, string | number>): v is Record<string, string> { return Object.values(v).every((e) => typeof e !== "number"); }
export function allS2(v: Record<string, string | null>): v is Record<string, string> { return Object.keys(v).every((k) => v[k] !== null); }
export function part(v: unknown): v is Partial<Record<string, string>> { return typeof v === "object" && v !== null && Object.values(v).every((e) => e === undefined || typeof e === "string"); }

//// ok: one within another, a pair by its second
export function isP(v: [string, unknown]): v is [string, number] { return typeof v[1] === "number"; }
export function isNest(v: unknown): v is { r: Record<string, number>; k: string } { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; return typeof o.k === "string" && typeof o.r === "object" && o.r !== null && !Array.isArray(o.r) && Object.values(o.r).every((n) => typeof n === "number"); }
export function isRR(v: unknown): v is Record<string, Record<string, number>> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((r) => typeof r === "object" && r !== null && !Array.isArray(r) && Object.values(r).every((n) => typeof n === "number")); }

//// ok: a union, a `readonly` one, a class's
export class Cfg { constructor(readonly env: Record<string, string>) {} static from(v: unknown): Cfg | null { return Cfg.ok(v) ? new Cfg(v) : null; } private static ok(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((e): e is string => typeof e === "string"); } }
type Union = { [k: string]: string | number };
export function isU(v: unknown): v is Union { return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((e) => typeof e === "string" || typeof e === "number"); }
export const isR = (v: unknown): v is Readonly<Record<string, boolean>> => typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((e) => typeof e === "boolean");
"#,
    );
}

/// A call of a function whose type is a guard's writes nothing where the search
/// cannot follow it (row `guard-by-unknown-function`, O-436).
#[test]
fn a_guard_that_a_parameter_holds_writes_nothing() {
    check(
        r#"
//// ok: a guard given to an `every`, called in one, in a loop, by a member
export function arrayOf<T>(v: unknown, is: (x: unknown) => x is T): v is T[] { return Array.isArray(v) && v.every(is); }
export function arrayOf2<T>(v: unknown, is: (x: unknown) => x is T): v is T[] { return Array.isArray(v) && v.every((e) => is(e)); }
export function arrayOf3<T>(v: unknown, is: (x: unknown) => x is T): v is T[] { if (!Array.isArray(v)) return false; for (const e of v) { if (!is(e)) return false; } return true; }
export const isN = (x: unknown): x is number => typeof x === "number";
export class P<T> { constructor(private is: (x: unknown) => x is T) {} list(v: unknown): v is T[] { return Array.isArray(v) && v.every(this.is); } opt(v: unknown): v is T | undefined { return v === undefined || this.is(v); } }
interface Box<T> { value: T; label: string }
export function isBox<T>(v: unknown, is: (x: unknown) => x is T): v is Box<T> { return typeof v === "object" && v !== null && "value" in v && "label" in v && typeof v.label === "string" && is(v.value); }

//// ok: one past a test of a member
export function f<T extends { a?: string }>(v: T, is: (x: unknown) => x is RegExp): v is T & { a: string } { if (v.a === undefined) return false; is(v); return true; }

//// STC0082: no guard, though it gives a `boolean`
export function f(v: { a?: string }, is: (x: unknown) => boolean): v is { a: string } { if (v.a === undefined) return false; is(v); return true; }

//// STC0082: an assertion
export function f(v: { a?: string }, must: (x: unknown) => asserts x is RegExp): v is { a: string } { if (v.a === undefined) return false; must(v); return true; }

//// STC0082: a guard, or a function that is none
export function f(v: { a?: string }, is: ((x: unknown) => x is RegExp) | ((x: unknown) => boolean)): v is { a: string } { if (v.a === undefined) return false; is(v); return true; }

//// STC0082: a guard of the program that writes, which the search follows
export const box: { a?: string } = {};
function is(x: unknown): x is RegExp { delete box.a; return x instanceof RegExp; }
export function f(v: { a?: string }): v is { a: string } { if (v.a === undefined) return false; is(v); return true; }

//// STC0082: a guard of another type
export function f<T, U>(v: unknown, is: (x: unknown) => x is T): v is U[] { return Array.isArray(v) && v.every(is); }

//// STC0082: one that is given a function that writes
export function f(v: { a?: string }, is: (x: () => void) => x is () => void): v is { a: string } { if (v.a === undefined) return false; is(() => { delete v.a; }); return true; }
"#,
    );
}

/// `every` and `some` with a function that TypeScript infers no guard of (I-900).
#[test]
fn the_elements_that_a_callback_tests_are_shown() {
    check(
        r#"
//// ok: `!v.some`
export function g(v: unknown): v is string[] { return Array.isArray(v) && !v.some((e) => typeof e !== "string"); }

//// ok: in an `if`
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; if (v.some((e) => typeof e !== "string")) return false; return true; }

//// STC0082: the opposite test
export function g(v: unknown): v is string[] { return Array.isArray(v) && !v.some((e) => typeof e === "string"); }

//// STC0082: `some` that is `true`
export function g(v: unknown): v is string[] { return Array.isArray(v) && v.some((e) => typeof e === "string"); }

//// STC0083: a test of more than the type
export function g(v: unknown): v is string[] { return Array.isArray(v) && !v.some((e) => typeof e !== "string" || e === ""); }

//// ok: an object's member
export function g(v: unknown): v is { a: string }[] { return Array.isArray(v) && v.every((e) => typeof e === "object" && e !== null && "a" in e && typeof e.a === "string"); }

//// ok: the same through a cast
export function g(v: unknown): v is { a: string }[] { return Array.isArray(v) && v.every((e) => typeof e === "object" && e !== null && typeof (e as { a?: unknown }).a === "string"); }

//// ok: a function of several statements
export function g(v: unknown): v is { a: string }[] { return Array.isArray(v) && v.every((e) => { if (typeof e !== "object" || e === null) return false; const o = e as Record<string, unknown>; return typeof o.a === "string"; }); }

//// STC0082: a member that is there, of any type
export function g(v: unknown): v is { a: string }[] { return Array.isArray(v) && v.every((e) => typeof e === "object" && e !== null && "a" in e); }

//// STC0083: an `every` of more than the type
export function g(v: unknown): v is string[] { return Array.isArray(v) && v.every((e) => typeof e === "string" && e.length > 0); }

//// ok: an array of arrays
export function g(v: unknown): v is string[][] { return Array.isArray(v) && v.every((e) => Array.isArray(e) && e.every((x) => typeof x === "string")); }

//// ok: an array in each element
export function g(v: unknown): v is { t: string[] }[] { return Array.isArray(v) && v.every((e) => typeof e === "object" && e !== null && "t" in e && Array.isArray(e.t) && e.t.every((x) => typeof x === "string")); }

//// ok: an array in a member
export function g(v: unknown): v is { ids: readonly { a: string }[] } { return typeof v === "object" && v !== null && "ids" in v && Array.isArray(v.ids) && v.ids.every((e) => typeof e === "object" && e !== null && "a" in e && typeof e.a === "string"); }

//// STC0082: the function writes the elements
export function g(v: { a: unknown }[]): v is { a: string }[] { return v.every((e) => { const r = typeof e.a === "string"; for (const x of v) x.a = 1; return r; }); }

//// ok: an element by its index
export function g(v: unknown): v is string[] { return Array.isArray(v) && v.every((e, i) => typeof v[i] === "string"); }

//// ok: a name of the outcome
export function g(v: unknown): v is number[] { const bad = Array.isArray(v) && v.some((e) => typeof e !== "number"); return Array.isArray(v) && !bad; }

//// STC0082: another array
export function g(v: unknown): v is string[] { return Array.isArray(v) && v.slice(1).every((e) => typeof e === "string"); }

//// STC0082: the function writes another element
function isA(x: { a: unknown }): x is { a: string } { return typeof x.a === "string"; }
export function g(v: { a: unknown }[]): v is { a: string }[] { return v.every((e) => { if (!isA(e)) return false; v[0].a = 1; return true; }); }

//// STC0082: the same of `some`
export function g(v: { a: unknown }[]): v is { a: string }[] { return !v.some((e) => { const bad = typeof e.a !== "string"; v[0].a = 1; return bad; }); }

//// STC0082: a write past the call
export function g(v: { a: unknown }[]): v is { a: string }[] { return !v.some((e) => typeof e.a !== "string") && (v[0].a = 1) === 1; }

//// STC0082: a method that writes past the call
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; const ok = !v.some((e) => typeof e !== "string"); v.fill(1); return ok; }

//// ok: elements that may be `undefined`
export function g(v: unknown): v is (string | undefined)[] { if (!Array.isArray(v)) return false; return v.every((e) => typeof e === "string" || e === undefined); }

//// ok: elements of a union
type S = { k: "a"; x: string } | { k: "b"; y: number };
export function g(v: unknown): v is S[] { return Array.isArray(v) && v.every((e) => { if (typeof e !== "object" || e === null || !("k" in e)) return false; if (e.k === "a") return "x" in e && typeof e.x === "string"; if (e.k === "b") return "y" in e && typeof e.y === "number"; return false; }); }

//// STC0082: one of its types untested
type S = { k: "a"; x: string } | { k: "b"; y: number };
export function g(v: unknown): v is S[] { return Array.isArray(v) && v.every((e) => { if (typeof e !== "object" || e === null || !("k" in e)) return false; if (e.k === "a") return "x" in e && typeof e.x === "string"; return true; }); }

//// ok: an array or a string
export function g(v: unknown): v is string | { a: string }[] { return typeof v === "string" || Array.isArray(v) && v.every((e) => typeof e === "object" && e !== null && "a" in e && typeof e.a === "string"); }

//// STC0082: a value that may be `undefined`
export function g(v: { a: unknown }[] | undefined): v is { a: string }[] { return !v?.some((e) => typeof e.a !== "string"); }

//// STC0082: the first element alone
export function g(v: unknown): v is { a: string }[] { return Array.isArray(v) && v.length > 0 && typeof v[0] === "object" && v[0] !== null && typeof (v[0] as { a?: unknown }).a === "string"; }

"#,
    );
}

/// A callback or a turn that moves the elements may never be given one.
#[test]
fn an_array_whose_elements_are_moved_while_they_are_tested_is_not_shown() {
    check(
        r#"
//// STC0082: `every` of a test
export function f(v: unknown[]): v is string[] { return v.every((e) => { const r = typeof e === "string"; v.reverse(); return r; }); }

//// STC0082: `every` of a guard
export function f(v: unknown[]): v is string[] { return v.every((e): e is string => { v.reverse(); return typeof e === "string"; }); }

//// STC0082: in a function it calls
function rev(v: unknown[]): boolean { v.reverse(); return true; }
export function f(v: unknown[]): v is string[] { return v.every((e) => rev(v) && typeof e === "string"); }

//// STC0082: `some`
export function f(v: unknown[]): v is string[] { return !v.some((e) => { v.reverse(); return typeof e !== "string"; }); }

//// STC0082: by `unshift`
export function f(v: unknown[]): v is string[] { return v.every((e) => { v.unshift("a"); return typeof e === "string"; }); }

//// STC0082: a loop
export function f(v: unknown[]): v is string[] { for (const e of v) { if (typeof e !== "string") return false; v.reverse(); } return true; }

"#,
    );
}

/// `const ok = v.every(…); if (!ok) return false;`.
#[test]
fn the_outcome_of_every_or_some_by_its_name_is_tested() {
    check(
        r#"
//// ok: a function of several statements
export function f(v: unknown[]): v is string[] { const c1 = v.every((e) => { if (typeof e !== "string") return false; return true; }); if (!c1) return false; return true; }

//// ok: `some`
export function f(v: unknown[]): v is string[] { const c1 = !v.some((e) => typeof e !== "string"); if (!c1) return false; return true; }

//// ok: of a member
export function f(v: unknown): v is { ids: string[] } { if (typeof v !== "object" || v === null) return false; const o = v as Record<string, unknown>; const l = o.ids; if (!Array.isArray(l)) return false; const ok = l.every((e) => { if (typeof e !== "string") return false; return true; }); if (!ok) return false; return true; }

//// ok: beside another test
export function f(v: unknown): v is string[] { const c1 = Array.isArray(v) && !v.some((e) => typeof e !== "string"); if (!c1) return false; return true; }

//// STC0082: one of two
export function f(v: unknown[]): v is string[] { const c1 = !v.some((e) => typeof e !== "string") || v.length > 3; if (!c1) return false; return true; }

//// STC0082: a write before the name is tested
export function f(v: unknown[]): v is string[] { const w = v; const c1 = !v.some((e) => typeof e !== "string"); w.push(1); if (!c1) return false; return true; }

//// STC0082: the opposite
export function f(v: unknown[]): v is string[] { const c1 = v.some((e) => typeof e !== "string"); if (!c1) return false; return true; }

//// STC0082: a loop over a member that is written after its name
export function f(v: { a: unknown[] }): v is { a: string[] } { const w = v; const l = v.a; w.a = [1]; for (const e of l) { if (typeof e !== "string") return false; } return true; }

//// ok: a loop past a write
export function f(v: unknown[]): v is string[] { const w = v; w.push(1); for (const e of v) { if (typeof e !== "string") return false; } return true; }

"#,
    );
}

/// A `for`-`of` over the whole array whose every turn that goes on shows its
/// element (I-900).
#[test]
fn the_elements_that_a_loop_tests_are_shown() {
    check(
        r#"
//// ok: untyped data
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// ok: a typed array
export function g(v: (string | number)[]): v is string[] { for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// ok: a `continue`
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e === "string") continue; return false; } return true; }

//// STC0082: a `break`
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") break; } return true; }

//// STC0082: a turn that goes on untested
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (e === null) continue; if (typeof e !== "string") return false; } return true; }

//// STC0082: a `return` in the loop
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; return true; } return true; }

//// STC0082: a `return` of some turns
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (e === 1) return true; if (typeof e !== "string") return false; } return true; }

//// ok: an object's member
export function g(v: unknown): v is { a: string }[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "object" || e === null) return false; if (!("a" in e) || typeof e.a !== "string") return false; } return true; }

//// ok: through a `const` of a cast
export function g(v: unknown): v is { a: string }[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "object" || e === null) return false; const o = e as Record<string, unknown>; if (typeof o.a !== "string") return false; } return true; }

//// STC0082: a member that is not tested
export function g(v: unknown): v is { a: string; b: number }[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "object" || e === null) return false; if (!("a" in e) || typeof e.a !== "string") return false; } return true; }

//// ok: an array in a member
export function g(v: unknown): v is { ids: string[] } { if (typeof v !== "object" || v === null || !("ids" in v)) return false; const ids = v.ids; if (!Array.isArray(ids)) return false; for (const e of ids) { if (typeof e !== "string") return false; } return true; }

//// ok: two loops
export function g(v: unknown): v is { a: string[]; b: number[] } { if (typeof v !== "object" || v === null || !("a" in v) || !("b" in v)) return false; if (!Array.isArray(v.a) || !Array.isArray(v.b)) return false; for (const e of v.a) { if (typeof e !== "string") return false; } for (const e of v.b) { if (typeof e !== "number") return false; } return true; }

//// STC0083: a test of more than the type
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; if (e === "") return false; } return true; }

//// STC0082: another array
export function g(v: unknown, w: unknown[]): v is string[] { if (!Array.isArray(v)) return false; for (const e of w) { if (typeof e !== "string") return false; } return true; }

//// STC0082: a part of the array
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v.slice(1)) { if (typeof e !== "string") return false; } return true; }

//// STC0082: a write in the loop
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; v.push(1); } return true; }

//// STC0082: a write past it
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; } v.push(1); return true; }

//// STC0082: a write of the element past its test
export function g(v: unknown): v is { a: string }[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "object" || e === null || !("a" in e) || typeof e.a !== "string") return false; (e as { a: unknown }).a = 1; } return true; }

//// ok: an array of arrays
export function g(v: unknown): v is string[][] { if (!Array.isArray(v)) return false; for (const r of v) { if (!Array.isArray(r)) return false; for (const e of r) { if (typeof e !== "string") return false; } } return true; }

//// STC0082: an inner loop that is left
export function g(v: unknown): v is string[][] { if (!Array.isArray(v)) return false; for (const r of v) { if (!Array.isArray(r)) return false; for (const e of r) { if (typeof e !== "string") break; } } return true; }

//// STC0082: an outer loop that is left
export function g(v: unknown): v is string[][] { if (!Array.isArray(v)) return false; outer: for (const r of v) { if (!Array.isArray(r)) return false; for (const e of r) { if (typeof e !== "string") break outer; } } return true; }

//// STC0082: an outer turn that goes on
export function g(v: unknown): v is string[][] { if (!Array.isArray(v)) return false; outer: for (const r of v) { if (!Array.isArray(r)) return false; for (const e of r) { if (typeof e !== "string") continue outer; } } return true; }

//// STC0082: an array that only a cast says is one
export function g(v: unknown): v is string[] { for (const e of v as unknown[]) { if (typeof e !== "string") return false; } return true; }

//// STC0082: a tuple, whose length no loop shows
export function g(v: unknown): v is [string, string] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// STC0082: a loop that some ways pass
export function g(v: unknown, q: boolean): v is string[] { if (!Array.isArray(v)) return false; if (q) { for (const e of v) { if (typeof e !== "string") return false; } } return true; }

//// ok: a flag
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; let ok = true; for (const e of v) { if (typeof e !== "string") ok = false; } return ok; }

//// ok: a guard of the element
function isS(x: unknown): x is string { return typeof x === "string"; }
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (!isS(e)) return false; } return true; }

//// STC0082: a name that is assigned
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (let e of v) { e = "x"; if (typeof e !== "string") return false; } return true; }

//// STC0082: an error that is caught
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; try { for (const e of v) { if (typeof e !== "string") throw new Error("x"); } } catch { return true; } return true; }

//// STC0082: a loop that writes each element
export function g(v: { a: unknown }[]): v is { a: string }[] { for (const e of v) { if (typeof e.a !== "string") return false; for (const x of v) x.a = 1; } return true; }

//// STC0082: a write of an element in each turn
export function g(v: { a: unknown }[]): v is { a: string }[] { for (const e of v) { v[0].a = 1; if (typeof e.a !== "string") return false; } return true; }

//// ok: a write before the loop
export function g(v: { a: unknown }[]): v is { a: string }[] { v[0].a = "x"; for (const e of v) { if (typeof e.a !== "string") return false; } return true; }

//// STC0082: an element that is assigned
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; v[0] = 1; } return true; }

//// ok: a type parameter
export function g<T extends { a: string }>(v: (T | null)[]): v is T[] { for (const e of v) { if (e === null) return false; } return true; }

//// ok: a `readonly` array
export function g(v: unknown): v is readonly string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// ok: a turn that throws
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") throw new Error("no"); } return true; }

//// STC0082: a loop that tests nothing
export function g(v: unknown): v is string[] { if (!Array.isArray(v)) return false; for (const e of v) { } return true; }

//// STC0082: a `Set`, whose values no type says
export function g(v: Set<unknown>): v is Set<string> { for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// STC0082: a value that may be a string
export function g(v: unknown): v is string[] { if (typeof v !== "string" && !Array.isArray(v)) return false; for (const e of v) { if (typeof e !== "string") return false; } return true; }

//// ok: an assertion
export function g(v: unknown): asserts v is string[] { if (!Array.isArray(v)) throw new Error("no"); for (const e of v) { if (typeof e !== "string") throw new Error("no"); } }

//// STC0084: an assertion of the opposite test
export function g(v: unknown): asserts v is string[] { if (!Array.isArray(v)) throw new Error("no"); for (const e of v) { if (typeof e === "string") throw new Error("no"); } }

"#,
    );
}

/// What rows O-21 and O-20 rejected of a guard, as they are written (I-911,
/// I-912), and the operator relaxed (O-434, O-435).
#[test]
fn a_narrower_writable_shape_and_an_array_at_its_own_type_are_the_operators() {
    check(
        r"
//// ok: a guard to a narrower writable shape in `filter`
interface Item { v: number | null }
const its: Item[] = [{ v: 1 }, { v: null }];
export const n = its.filter((i): i is { v: number } => i.v !== null).length;

//// ok: the same guard in an `if`
interface Item { v: number | null }
export function f(i: Item): number { const ok = (x: Item): x is { v: number } => x.v !== null; if (ok(i)) return i.v; return 0; }

//// ok: an array narrowed by `every` at its own type
type Cell = string | null;
function render(row: Cell[]): number { return row.length; }
export function f(row: Cell[]): number { if (row.every((c) => c !== null)) { return render(row); } return 0; }

",
    );
}

/// `count` lines, each `line` of its index.
fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, index| {
        let _ = writeln!(all, "{}", line(index));
        all
    })
}

/// Each walk of the proof, over many of what it goes by.
/// What each guard tells of a union of many types is joined without the
/// product of them, whose type past the checker's limit is an error's.
#[test]
fn guards_of_a_wide_union_are_joined() {
    const HAS: &str = "function hasA(v: unknown): v is { a: string } { return typeof v === \"object\" && v !== null && \"a\" in v && typeof v.a === \"string\"; }\nfunction hasC(v: unknown): v is { c: string } { return typeof v === \"object\" && v !== null && \"c\" in v && typeof v.c === \"string\"; }\n";
    let arrays = lines(320, &|at| {
        format!("  | (unknown[] & {{ a: unknown; p{at}: number }})")
    });
    check(&format!(
        "//// STC0082: an `every` past a write, of 320 arrays\n{HAS}const isText = (e: unknown): e is string => typeof e === \"string\";\ntype U =\n{};\nexport function f(v: U): v is U & string[] & {{ a: string }} {{\n  const w: unknown[] = v;\n  if (!hasA(v)) return false;\n  if (!v.every(isText)) return false;\n  w.push(1);\n  return true;\n}}",
        arrays.trim_end()
    ));
    let guard = |count: usize, exits: usize, write: &str| {
        format!(
            "{HAS}type U =\n{};\nexport function f(v: U, w: {{ a: unknown; c: unknown }}): v is U & {{ a: string; c: string }} {{\n  if (!hasA(v)) return false;\n  {write}\n{}  return hasC(v);\n}}",
            lines(count, &|at| format!(
                "  | {{ a: unknown; c: unknown; p{at}: number }}"
            ))
            .trim_end(),
            lines(exits, &|at| format!(
                "  if (\"p{at}\" in v) return hasC(v);"
            ))
        )
    };
    let started = Instant::now();
    for (count, exits) in [(5, 4), (100, 60), (200, 0)] {
        check(&format!(
            "//// ok: {count} types\n{}",
            guard(count, exits, "w.c = 1;")
        ));
        check(&format!(
            "//// STC0082: {count} types\n{}",
            guard(count, exits, "w.a = 1;")
        ));
    }
    assert!(started.elapsed() < Duration::from_secs(20));
}

/// What a name of a condition tells is followed back to where it was given,
/// and what the body tests twice (I-900, D-1358): a flag, and a union whose
/// types are tested one after another.
#[test]
fn a_name_of_a_condition_is_followed_where_the_body_tests_it() {
    check(
        r#"
//// ok: two `if`s one after another
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function is(v: unknown): v is U {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  const k = o.k;
  if (k !== "a" && k !== "b") return false;
  if (k === "a") { if (typeof o.x !== "number") return false; }
  if (k === "b") { if (typeof o.y !== "string") return false; }
  return true;
}

//// ok: two `if`s of joined conditions
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function is(v: unknown): v is U {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  if (o.k !== "a" && o.k !== "b") return false;
  if (o.k === "a" && typeof o.x !== "number") return false;
  if (o.k === "b" && typeof o.y !== "string") return false;
  return true;
}

//// ok: each type by a `||`
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function is(v: unknown): v is U {
  if (typeof v !== "object" || v === null || !("k" in v)) return false;
  if (v.k !== "a" && v.k !== "b") return false;
  return (v.k !== "a" || ("x" in v && typeof v.x === "number")) && (v.k !== "b" || ("y" in v && typeof v.y === "string"));
}

//// STC0082: two `if`s, one of another type's member
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function is(v: unknown): v is U {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  const k = o.k;
  if (k !== "a" && k !== "b") return false;
  if (k === "a") { if (typeof o.x !== "number") return false; }
  if (k === "a") { if (typeof o.y !== "string") return false; }
  return true;
}

//// ok: a flag of a loop
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) { if (typeof e !== "string") ok = false; }
  return ok;
}

//// ok: a flag and a `break`
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) { if (typeof e !== "string") { ok = false; break; } }
  return ok;
}

//// ok: a flag of what is wrong
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let bad = false;
  for (const e of v) { if (typeof e !== "string") { bad = true; break; } }
  return !bad;
}

//// ok: a flag of members
export function is(v: unknown): v is { a: string; b: number } {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  let ok = true;
  if (typeof o.a !== "string") ok = false;
  if (typeof o.b !== "number") ok = false;
  return ok;
}

//// ok: a flag set to `true`
export function is(v: unknown): v is string {
  let ok = false;
  if (typeof v === "string") ok = true;
  return ok;
}

//// ok: a flag given a test
export function is(v: unknown): v is { a: string } {
  let ok = false;
  if (typeof v === "object" && v !== null && "a" in v) { ok = typeof v.a === "string"; }
  return ok;
}

//// STC0082: a flag that each turn gives anew
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) { ok = typeof e === "string"; }
  return ok;
}

//// STC0082: a flag set back
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) { if (typeof e !== "string") ok = false; }
  if (v.length > 3) ok = true;
  return ok;
}

//// STC0083: a `return` before the flag
export function f(v: unknown[]): v is string[] { if (v.every((e) => typeof e === "string")) return false; let ok = true; for (const e of v) { if (typeof e !== "string") ok = false; } return ok; }

//// STC0083: a `return` of `false` by nothing of the value
export function f(v: unknown[], n: number): v is string[] { if (n > 0) return false; let ok = true; for (const e of v) { if (typeof e !== "string") ok = false; } return ok; }

//// STC0082: a flag that a later loop sets
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of v) { ok = true; } return ok; }

//// STC0082: a flag that a later loop sets where it is not
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of v) { if (!ok) ok = true; } return ok; }

//// STC0082: a flag set on both ways of another name
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of v) { const c = typeof e === "string"; if (!c || c) ok = true; } return ok; }

//// STC0082: a flag set on both ways of a name of nothing
export function f(v: unknown[], n: number): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of v) { const c = n > 0; if (c || !c) ok = true; } return ok; }

//// STC0082: a flag set on one way of a name
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of v) { const c = typeof e === "string"; if (!c) ok = true; } return ok; }

//// STC0082: a flag set on both ways of a name, in the loop
export function f(v: unknown[]): v is string[] { let ok = false; for (const e of v) { const c = typeof e === "string"; if (c || !c) ok = true; } return ok; }

"#,
    );
}

/// A flag of several tests, that another name or a function may give, and of
/// the members of an element (D-1358).
#[test]
fn a_flag_of_several_tests_is_followed() {
    check(
        r#"
//// ok: `&&=`, and a name of the name
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let ok = typeof v.a === "string"; ok &&= typeof v.b === "string"; const no = !ok; return !no; }

//// ok: `||=` of what is wrong
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let no = typeof v.a !== "string"; no ||= typeof v.b !== "string"; return !no; }

//// STC0082: a flag that a function within assigns
export function f(v: unknown): v is string { let ok = true; const set = () => { ok = true; }; if (typeof v !== "string") ok = false; set(); return ok; }

//// STC0082: a flag of one of two members
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let ok = false; if (typeof v.a === "string") ok = true; if (typeof v.b === "string") ok = true; return ok; }

//// ok: a flag of each member of an element
export function f(v: { a: unknown; b: unknown }[]): v is { a: string; b: number }[] { let ok = true; for (const e of v) { if (typeof e.a !== "string") ok = false; ok = ok && typeof e.b === "number"; } return ok; }

//// STC0082: a flag of an element whose other member is open
export function f(v: { a: unknown; b: unknown }[]): v is { a: string; b: number }[] { let ok = true; for (const e of v) { if (typeof e.a !== "string") ok = false; } return ok; }

"#,
    );
}

/// A loop by an index from the first element to the last, and `every` by its
/// index (I-900, D-1359).
#[test]
fn a_loop_by_an_index_is_one_over_the_elements() {
    check(
        r#"
//// ok: a loop by an index
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (let i = 0; i < v.length; i++) { if (typeof v[i] !== "string") return false; }
  return true;
}

//// ok: the element named
export function is(v: unknown): v is { a: string }[] {
  if (!Array.isArray(v)) return false;
  for (let i = 0; i < v.length; i += 1) {
    const e: unknown = v[i];
    if (typeof e !== "object" || e === null || !("a" in e) || typeof e.a !== "string") return false;
  }
  return true;
}

//// STC0082: one that starts late
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (let i = 1; i < v.length; i++) { if (typeof v[i] !== "string") return false; }
  return true;
}

//// STC0082: one that ends early
export function is(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (let i = 0; i < v.length - 1; i++) { if (typeof v[i] !== "string") return false; }
  return true;
}

//// ok: `every` by its index
export function is(v: unknown): v is string[] {
  return Array.isArray(v) && v.every((_, i) => typeof v[i] === "string");
}

//// STC0082: one of each second element
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i += 2) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: one that steps in its body too
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i++) { if (typeof v[i] !== "string") return false; i++; } return true; }

//// STC0082: one that leaves by a `break`
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i++) { if (i === 3) break; if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: one that passes over an element
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i++) { if (v[i] === null) continue; if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: one over another array
export function f(v: unknown[], w: unknown[]): v is string[] { for (let i = 0; i < w.length; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: one that tests another element
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i++) { if (typeof v[0] !== "string") return false; } return true; }

//// ok: by a name of the length, from the other side, of a member
export function f(v: { xs: unknown[] }): v is { xs: string[] } { const n = v.xs.length; for (let i = 0; n > i; ++i) { if (typeof v.xs[i] !== "string") return false; } return true; }

//// STC0082: a name of the length before a push
export function f(v: unknown[]): v is string[] { const n = v.length; v.push(1); for (let i = 0; i < n; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: `every` by the next index
export function f(v: unknown[]): v is string[] { return v.every((_, i) => typeof v[i + 1] === "string"); }

//// STC0082: `every` by the index of another array
export function f(v: unknown[], w: unknown[]): v is string[] { return v.every((_, i) => typeof w[i] === "string"); }

//// ok: one in another
export function f(v: unknown[]): v is string[][] { for (let i = 0; i < v.length; i++) { const r = v[i]; if (!Array.isArray(r)) return false; for (let j = 0; j < r.length; j++) { if (typeof r[j] !== "string") return false; } } return true; }

"#,
    );
}

/// The calls that throw nothing (I-900, D-1360): the `catch` past them never
/// runs.
#[test]
fn a_catch_is_run_by_what_may_throw() {
    check(
        r#"
//// ok: a call
function isText(v: unknown): v is string { return typeof v === "string"; }
export function is(v: unknown): v is string {
  try { return isText(v); } catch { return false; }
}

//// ok: a call of `every`
export function is(v: unknown): v is string[] {
  try { return Array.isArray(v) && v.every((e) => typeof e === "string"); } catch { return false; }
}

//// ok: a member read
export function is(v: unknown): v is { a: string } {
  if (typeof v !== "object" || v === null || !("a" in v)) return false;
  try { return typeof v.a === "string"; } catch { return false; }
}

//// STC0083: a function that throws
function isText(v: unknown): v is string { if (typeof v === "string" && v.length > 3) throw new Error("x"); return typeof v === "string"; }
export function is(v: unknown): v is string {
  try { return isText(v); } catch { return false; }
}

//// STC0083: a function that calls itself
function t(x: unknown): boolean { return x === 1 ? t(x) : false; }
export function f(v: unknown): v is string { try { t(v); return typeof v === "string"; } catch { return false; } }

//// ok: a `const` before its declaration, which nothing runs before it
export function f(v: unknown): v is string { try { return t(v); } catch { return false; } }
const t = (x: unknown): x is string => typeof x === "string";

//// ok: a `const` past it
const t = (x: unknown): x is string => typeof x === "string";
export const f = (v: unknown): v is string => { try { return t(v); } catch { return false; } };

//// ok: a loop over an array
function all(v: unknown[]): boolean { let ok = true; for (const e of v) { if (typeof e !== "string") { ok = false; } } return ok; }
export function f(v: unknown[]): v is string[] { try { return v.every((e) => typeof e === "string"); } catch { all(v); return false; } }

//// STC0083: a loop over what is no array
function all(v: Set<unknown>): boolean { for (const e of v) { if (typeof e !== "string") return false; } return true; }
export function f(v: unknown, s: Set<unknown>): v is string { try { all(s); return typeof v === "string"; } catch { return false; } }

//// STC0083: a cast within
export function f(v: unknown): v is string { try { const n = v as number; return typeof v === "string"; } catch { return false; } }

//// STC0083: a method of an object
export function f(v: unknown, o: { m(): boolean }): v is string { try { o.m(); return typeof v === "string"; } catch { return false; } }

//// STC0083: a function a parameter holds
export function f(v: unknown, m: () => boolean): v is string { try { m(); return typeof v === "string"; } catch { return false; } }

//// STC0083: an order of what is no number
function less(a: unknown): boolean { return (a as number) < 1; }
export function f(v: unknown): v is string { try { less(v); return typeof v === "string"; } catch { return false; } }

//// STC0083: a pattern of a parameter
function h({ a }: { a: unknown }): boolean { return a === 1; }
export function f(v: unknown, o: { a: unknown }): v is string { try { h(o); return typeof v === "string"; } catch { return false; } }

"#,
    );
}

/// A write between tests of members, and one that did not run where the
/// name returned is `true` (I-900, D-1361).
#[test]
fn a_write_counts_on_the_ways_that_a_value_takes() {
    check(
        r#"
//// ok: a member given a value of its type
export function g(v: { a: unknown; b: unknown }): v is { a: string; b: unknown } { const ok = typeof v.a === "string"; if (!ok) return false; v.a = "x"; return true; }

//// ok: a write where the name is `false`
export function g(v: { x: number | null }, o: { x: number | null }): v is { x: number } { const c = v.x !== null; if (!c) { o.x = null; } return c; }

//// STC0082: a write where the name is `true`
function hasX(v: { x: number | null }): v is { x: number } { return v.x !== null; }
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { const c = hasX(v); if (c) { o.x = null; } return c; }

//// ok: two `return`s
function hasX(v: { x: number | null }): v is { x: number } { return v.x !== null; }
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { const c = hasX(v); if (!c) { o.x = null; } if (c) return true; return false; }

//// STC0082: a name that is changed past the write
function hasX(v: { x: number | null }): v is { x: number } { return v.x !== null; }
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { let c = hasX(v); if (!c) { o.x = null; c = true; } return c; }

//// ok: `false` past a write, of a guard and an `in`
type U = { x: number | null; y: number | null } | { z: number };
function hasX(v: { x: number | null }): v is { x: number } { return v.x !== null; }
export function f(v: U, o: { y: number | null }): v is { x: number; y: number | null } { if (!("x" in v && hasX(v))) { o.y = 1; return false; } o.y = null; return true; }

//// STC0083: the same, of the member the guard tests
type U = { x: number | null; y: number | null } | { z: number };
function hasX(v: { x: number | null }): v is { x: number } { return v.x !== null; }
export function f(v: U, o: { x: number | null }): v is { x: number; y: number | null } { if (!("x" in v && hasX(v))) { o.x = 1; return false; } return true; }

//// ok: the name of a `typeof`
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { const c = typeof v.x === "number"; if (!c) { o.x = null; } return c; }

//// STC0082: a write whatever the name is
function hasX(v: { x: number | null }): v is { x: number } { return v.x !== null; }
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { const c = hasX(v); o.x = null; return c; }

//// STC0083: a write that makes it one
function hasX(v: { x: number | null }): v is { x: number } { return v.x !== null; }
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { const c = hasX(v); if (!c) { o.x = 1; } return c; }

//// ok: a write of another type before `false`
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { if (typeof v.x !== "number") { o.x = null; return false; } return true; }

//// STC0083: a write of its type before `false`
export function f(v: { x: number | null }, o: { x: number | null }): v is { x: number } { if (typeof v.x !== "number") { o.x = 1; return false; } return true; }

//// STC0082: a pattern right past the name of a test
type W = { a: string | number };
function isA(v: W): v is { a: string } { return typeof v.a === "string"; }
export function g(v: W, w: W): v is { a: string } { const ok = isA(v); [w.a] = [1]; if (!ok) return false; return true; }

//// STC0082: a member given a value of another type
export function g(v: { a: unknown }): v is { a: string } { if (typeof v.a !== "string") return false; v.a = 1; return true; }

"#,
    );
}

/// A write of the value through a cast, a `length` that is written, and a loop
/// whose target is a member (I-1644, I-1645, D-1362).
#[test]
fn what_a_cast_and_a_cut_write_is_told() {
    check(
        r#"
//// STC0083: a cast in place writes the kind
type A = { kind: "a" }; type B = { kind: "b" };
export function g(v: A | B): v is A { if (v.kind === "b") { (v as { kind: "a" | "b" }).kind = "a"; return false; } return true; }

//// STC0082: a name of a cast pushes
function all(v: (string | number)[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function g(v: (string | number)[]): v is string[] { const w = v as unknown[]; if (!all(v)) return false; w.push(null); return true; }

//// ok: a push into another list
function isTexts(v: unknown): v is string[] { return Array.isArray(v) && v.every((e) => typeof e === "string"); }
export function g(v: unknown, n: number[]): v is string[] { if (!isTexts(v)) return false; n.push(1); return true; }

//// STC0083: two guards and a write
interface O { code: number | null }
function isErr(v: unknown): v is { message: string } { return typeof v === "object" && v !== null && "message" in v && typeof v.message === "string"; }
function hasCode(v: unknown): v is { code: number } { return typeof v === "object" && v !== null && "code" in v && typeof v.code === "number"; }
function mustCode(v: unknown): asserts v is { code: number } { if (!hasCode(v)) throw new Error("no"); }
export function f(v: unknown, o: O): v is { message: string } | { code: number } { if (isErr(v)) { o.code = null; if (!hasCode(v)) return false; } mustCode(v); return true; }

//// ok: a loop's target before the test
export function f(v: { a: unknown }, w: { a: unknown }, o: unknown[]): v is { a: string } { for (w.a of o) {} return typeof v.a === "string"; }

//// STC0083: a name of a cast writes the kind
type A = { kind: "a" }; type B = { kind: "b" };
export function g(v: A | B): v is A { const w = v as { kind: "a" | "b" }; if (v.kind === "b") { w.kind = "a"; return false; } return true; }

//// ok: a cast writes what the declared type takes
type A = { kind: "a"; n: number }; type B = { kind: "b"; n: number };
export function g(v: A | B): v is A { if (v.kind === "b") { (v as { n: number }).n = 2; return false; } return true; }

//// ok: a name of a cast pushes one of the type
function all(v: (string | number)[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function g(v: (string | number)[]): v is string[] { const w = v as unknown[]; if (!all(v)) return false; w.push("a"); return true; }

//// ok: another list emptied
function all(v: (string | number)[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: (string | number)[], w: number[]): v is string[] { if (!all(v)) { w.length = 0; return false; } return true; }

//// STC0083: emptied before `false`
function all(v: (string | number)[]): v is string[] { return v.every((e) => typeof e === "string"); }
export function f(v: (string | number)[]): v is string[] { if (!all(v)) { v.length = 0; return false; } return true; }

//// STC0083: the same past `every`
export function f(v: (string | number)[]): v is string[] { if (!v.every((e) => typeof e === "string")) { v.length = 0; return false; } return true; }

//// STC0082: a loop's target past the test
export function f(v: { a: unknown }, w: { a: unknown }, o: unknown[]): v is { a: string } { if (typeof v.a !== "string") return false; for (w.a of o) {} return true; }

"#,
    );
}

/// `this is` of a class that is no base and no subclass of the method's
/// (I-1645, D-1363).
#[test]
fn a_method_of_an_unrelated_class_is_run_by_no_value_of_the_type() {
    check(
        r"
//// ok: a sibling
abstract class Nd { abstract isLf(): this is Lf; }
class Br extends Nd { isLf(): this is Lf { return false; } }
class Lf extends Nd { v = 1; isLf(): this is Lf { return true; } }
export const xs: Nd[] = [new Br(), new Lf()];

//// ok: a sibling, and a subclass of the type
abstract class Nd { abstract isLf(): this is Lf; }
class Br extends Nd { isLf(): this is Lf { return false; } }
class Lf extends Nd { v = 1; isLf(): this is Lf { return true; } }
class Lg extends Lf { isLf(): this is Lf { return true; } }
export const xs: Nd[] = [new Br(), new Lf(), new Lg()];

//// STC0083: a base
class Nd { isLf(): this is Lf { return false; } }
class Lf extends Nd { v = 1; }
export const xs: Nd[] = [new Nd(), new Lf()];

//// STC0083: a subclass
class Nd { isLf(): this is Nd { return true; } }
class Lf extends Nd { v = 1; isLf(): this is Nd { return false; } }
export const xs: Nd[] = [new Nd(), new Lf()];

",
    );
}

/// A member that each type of a declared union has (D-1358).
#[test]
fn each_type_of_a_declared_union_is_asked_apart() {
    check(
        r#"
//// ok: by a kind
type D = { k: "x"; a: string | null } | { k: "y"; a: string | null };
export function f(v: D): v is D & { a: string } { return typeof v.a === "string"; }

//// ok: of no kind
type D = { x: number; a: string | null } | { y: number; a: string | null };
export function f(v: D): v is D & { a: string } { return typeof v.a === "string"; }

//// ok: by `null`
type D = { k: "x"; a: string | null } | { k: "y"; a: string | null };
export function f(v: D): v is D & { a: string } { return v.a !== null; }

//// STC0082: of one type alone
type D = { k: "x"; a: string | null } | { k: "y"; a: string | null };
export function f(v: D): v is D & { a: string } { return v.k === "x" || typeof v.a === "string"; }

//// STC0083: a guard before, of a union of which one type alone is left
type D = { k: "x"; a: string | null; p: unknown } | { k: "y"; a: string | null; q: number | null };
function isA(v: { a: string | null }): v is { a: string } { return typeof v.a === "string"; }
export function f(v: D): v is D & { k: "x"; p: string } { if (isA(v)) return false; return v.k === "x" && typeof v.p === "string"; }

//// ok: of a member
type A = { k: "x"; a: string | null }; type B = { k: "y"; a: string | null };
export function f(v: { u: A | B }): v is { u: (A | B) & { a: string } } { return typeof v.u.a === "string"; }

//// ok: interfaces
interface X { k: "x"; a: string | null } interface Y { k: "y"; a: string | null; z: number }
export function f(v: X | Y): v is (X & { a: string }) | (Y & { a: string }) { return typeof v.a === "string"; }

"#,
    );
}

#[test]
fn a_kind_is_ruled_out_by_no_flag_that_is_given_later() {
    check(
        r#"
//// STC0082: kind by switch
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function isU(v: unknown): v is U {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  let ok = false;
  switch (o.k) { case "a": ok = typeof o.x === "number"; break; case "b": ok = o.y !== undefined; break; }
  return ok;
}

//// ok: kind by switch, right
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function isU(v: unknown): v is U {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  let ok = false;
  switch (o.k) { case "a": ok = typeof o.x === "number"; break; case "b": ok = typeof o.y === "string"; break; }
  return ok;
}

//// STC0082: or
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function isU(v: { k: "a" | "b"; x?: unknown; y?: unknown }, q: boolean): v is U { let ok = false; if (v.k === "a" && typeof v.x === "number") ok = true; if (v.k === "b" && (q || typeof v.y === "string")) ok = true; return ok; }

//// ok: or, right
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function isU(v: { k: "a" | "b"; x?: unknown; y?: unknown }, q: boolean): v is U { let ok = false; if (v.k === "a" && typeof v.x === "number") ok = true; if (v.k === "b" && typeof v.y === "string") ok = true; return ok; }

//// STC0082: not boolean
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function isU(o: { k: "a" | "b"; x?: unknown; y?: unknown }): o is U { let ok = false; if (o.k === "a" && typeof o.x === "number") ok = true; if (o.k === "b") { if (typeof o.y !== "boolean") ok = true; } return ok; }

//// STC0082: elements
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function f(v: { k: "a" | "b"; x?: unknown; y?: unknown }[]): v is U[] { for (const e of v) { let ok = false; const y = e.y; if (e.k !== "a" || typeof e.x === "number") ok = true; if (!ok) return false; } return true; }
"#,
    );
}

#[test]
fn a_flag_is_what_it_was_where_it_is_read() {
    check(
        r#"
//// STC0082: const of a flag
export function f(v: unknown): v is string { let ok = true; const c = ok; ok = typeof v === "string"; return c; }

//// ok: const of a flag, right
export function f(v: unknown): v is string { let ok = true; ok = typeof v === "string"; const c = ok; return c; }

//// ok: const of a flag, assigned after
export function f(v: unknown): v is string { let ok = true; ok = typeof v === "string"; const c = ok; ok = true; return c; }

//// ok: const that reads one assigned later
export function f(v: unknown): v is string { let a = true; const c = a && typeof v === "string"; a = false; return c; }

//// STC0082: loop
export function f(v: unknown[]): v is string[] { let ok = true; const c = ok; for (const e of v) { if (typeof e !== "string") ok = false; } return c; }

//// STC0082: negated
export function f(v: unknown): v is string { let bad = false; const good = !bad; bad = typeof v !== "string"; return good; }

//// STC0082: operand
export function f(v: unknown): v is string { let a = true; const c = a && typeof v !== "number"; a = typeof v === "string"; return c; }

//// STC0082: every
export function f(v: unknown[]): v is string[] { return v.every((e) => { let ok = true; const c = ok; ok = typeof e === "string"; return c; }); }

//// STC0082: assigned in condition
export function f(v: unknown): v is string { if (typeof v === "string") return true; let ok = false; return (ok = v === null) && ok; }

//// STC0082: conditional
export function f(v: unknown): v is string { if (typeof v === "string") return true; let ok = false; return (ok = true) ? ok : false; }

//// STC0082: shorthand pattern
export function f(v: unknown): v is string { if (typeof v === "string") return true; let ok = false; const o = { ok: true }; ({ ok } = o); return ok; }

//// STC0082: array pattern in the condition
export function f(v: unknown): v is string { if (typeof v === "string") return true; let ok = false; return ([ok] = [true]).length > 0 && ok; }
"#,
    );
}

#[test]
fn a_write_is_ruled_out_only_where_no_value_comes() {
    check(
        r#"
//// STC0082: a write on a way that a later value takes
export function f(v: { x: number | null }, o: { x: number | null }, q: boolean, r: boolean): v is { x: number } {
  if (v.x === null) return false; let c = r; if (!c) { o.x = null; } if (q) { c = true; } if (!c) throw new Error("c"); return true; }

//// STC0084: assertion
export function f(v: { x: number | null }, o: { x: number | null }, q: boolean, r: boolean): asserts v is { x: number } {
  if (v.x === null) throw new Error("x"); let c = r; if (!c) { o.x = null; } if (q) { c = true; } if (!c) throw new Error("c"); }

//// STC0083: false side
export function f(v: { x: number | null }, o: { x: number | null }, q: boolean, r: boolean): v is { x: number } {
  if (v.x !== null) return true; let c = r; if (!c) { o.x = 1; } if (q) { c = true; } if (c) return false; throw new Error("c"); }

//// ok: right
export function f(v: { x: number | null }, o: { x: number | null }, r: boolean): v is { x: number } {
  if (v.x === null) return false; let c = r; if (!c) { o.x = null; } if (!c) throw new Error("c"); return true; }
"#,
    );
}

#[test]
fn a_write_through_a_cast_may_make_the_value_one() {
    check(
        r#"
//// STC0083: destructured cast
type A = { u: { kind: "a" } }; type B = { u: { kind: "b" } };
export function g(v: A | B): v is A { const { u } = v as { u: { kind: string } }; if (v.u.kind === "b") { u.kind = "a"; return false; } return true; }

//// STC0083: let of a cast
type A = { u: { kind: "a" } }; type B = { u: { kind: "b" } };
export function g(v: A | B): v is A { let w = v as { u: { kind: string } }; if (v.u.kind === "b") { w.u.kind = "a"; return false; } return true; }

//// STC0083: cast in an object
type A = { u: { kind: "a" } }; type B = { u: { kind: "b" } };
export function g(v: A | B): v is A { const o = { w: v as { u: { kind: string } } }; if (v.u.kind === "b") { o.w.u.kind = "a"; return false; } return true; }

//// STC0083: cast as an argument
type A = { u: { kind: "a" } }; type B = { u: { kind: "b" } };
function set(o: { u: { kind: string } }): void { o.u.kind = "a"; }
export function g(v: A | B): v is A { if (v.u.kind === "b") { set(v as { u: { kind: string } }); return false; } return true; }

//// STC0083: cast in the callee
function set(w: unknown): void { (w as { a: unknown }).a = "s"; }
export function g(v: { a: string } | { a: number }): v is { a: string } { if (typeof v.a === "number") { set(v); return false; } return true; }

//// STC0082: stale copy
export function f(v: { u: { a: unknown } }, w: { u: { a: unknown } }): v is { u: { a: string } } {
  const u = v.u; v.u = w.u; u.a = "x"; if (v.u.a === null) return false; return true; }

//// ok: a member written by a name of what holds it
export function f(v: { u: { a: unknown; b: unknown } }): v is { u: { a: string; b: number } } {
  const u = v.u; u.a = "x"; u.b = 1; return true; }

//// ok: errors of a class
class P { errors: string[] = []; check(v: (string | number)[]): v is string[] {
  if (!v.every((e) => typeof e === "string")) { this.errors.length = 0; return false; } return true; } }
export const p = new P();

//// ok: a parameter
export function f(v: (string | number)[], log: string[]): v is string[] { if (!v.every((e) => typeof e === "string")) { log.length = 0; return false; } return true; }

//// ok: a member of a parameter
export function f(v: (string | number)[], o: { log: string[] }): v is string[] { if (!v.every((e) => typeof e === "string")) { o.log.length = 0; return false; } return true; }

//// ok: a method that resets
class P { errors: string[] = []; reset(): void { this.errors.length = 0; } check(v: (string | number)[]): v is string[] {
  if (!v.every((e) => typeof e === "string")) { this.reset(); return false; } return true; } }
export const p = new P();

//// STC0083: the array itself
export function f(v: (string | number)[]): v is string[] { if (!v.every((e) => typeof e === "string")) { v.length = 0; return false; } return true; }

//// STC0083: the array itself by a cast
export function f(v: (string | number)[]): v is string[] { if (!v.every((e) => typeof e === "string")) { (v as string[]).length = 0; return false; } return true; }
"#,
    );
}

#[test]
fn a_name_of_a_replaced_object_and_a_cut_list_tell_nothing() {
    check(
        r#"
//// STC0082: a name of a name of an object that is replaced
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }): v is { u: { t: { a: string } } } {
  const u = v.u; v.u = w; const t = u.t; t.a = "x"; if (v.u.t.a === null) return false; return true; }

//// STC0082: destructured
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }): v is { u: { t: { a: string } } } {
  const u = v.u; v.u = w; const { t } = u; t.a = "x"; if (v.u.t.a === null) return false; return true; }

//// STC0082: replaced on one way
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }, q: boolean): v is { u: { t: { a: string } } } {
  const u = v.u; if (q) v.u = w; const t = u.t; t.a = "x"; if (v.u.t.a === null) return false; return true; }

//// STC0082: three names
export function f(v: { u: { t: { s: { a: unknown } } } }, w: { t: { s: { a: unknown } } }): v is { u: { t: { s: { a: string } } } } {
  const u = v.u; v.u = w; const t = u.t; const s = t.s; s.a = "x"; if (v.u.t.s.a === null) return false; return true; }

//// ok: a name of a name, never replaced
export function f(v: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } { const u = v.u; const t = u.t; t.a = "x"; return true; }

//// ok: destructured, never replaced
export function f(v: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } { const { u } = v; const { t } = u; t.a = "x"; return true; }

//// ok: replaced before the names
export function f(v: { u: { t: { a: unknown } } }, w: { t: { a: unknown } }): v is { u: { t: { a: string } } } { v.u = w; const u = v.u; const t = u.t; t.a = "x"; return true; }

//// ok: a tuple's guard that empties a list
function isT(v: unknown): v is [string, string] { return Array.isArray(v) && v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
class P { errors: string[] = []; check(v: unknown): v is [string, string] { if (!isT(v)) { this.errors.length = 0; return false; } return true; } }
export const p = new P();

//// ok: by a parameter
function isT(v: unknown): v is [string, string] { return Array.isArray(v) && v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: unknown, log: string[]): v is [string, string] { if (!isT(v)) { log.length = 0; return false; } return true; }

//// ok: a type that holds the pair
function isT(v: unknown): v is { at: [string, string] } { if (typeof v !== "object" || v === null) return false; const at = (v as Record<string, unknown>).at; return Array.isArray(at) && at.length === 2 && typeof at[0] === "string" && typeof at[1] === "string"; }
export function f(v: unknown, log: string[]): v is { at: [string, string] } { if (!isT(v)) { log.length = 0; return false; } return true; }

//// STC0083: cut to as many as the tuple has
function isT(v: unknown): v is [string] { return Array.isArray(v) && v.length === 1 && typeof v[0] === "string"; }
export function f(v: unknown, log: string[]): v is [string] { if (!isT(v)) { log.length = 1; return false; } return true; }

//// STC0083: cut to a number that is not told
function isT(v: unknown): v is [string] { return Array.isArray(v) && v.length === 1 && typeof v[0] === "string"; }
export function f(v: unknown, log: string[], n: number): v is [string] { if (!isT(v)) { log.length = n; return false; } return true; }
"#,
    );
}

#[test]
fn an_object_replaced_by_any_write_and_a_cut_of_a_pair_are_told() {
    check(
        r#"
//// STC0082: an object replaced by a pattern
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { const u = v.u; [v.u] = [w.u]; const t = u; t.a = "x"; return true; }

//// STC0082: an object replaced by an object pattern
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { const u = v.u; ({ u: v.u } = w); const t = u; t.a = "x"; return true; }

//// STC0082: an object replaced by a cast
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { const u = v.u; (v as W).u = w.u; const t = u; t.a = "x"; return true; }

//// STC0082: an object replaced by `satisfies`
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { const u = v.u; (v satisfies W).u = w.u; const t = u; t.a = "x"; return true; }

//// STC0082: an object replaced by a `??=`
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { const u = v.u; (v as { u?: unknown }).u ??= w.u; const t = u; t.a = "x"; return true; }

//// STC0082: an object replaced by an `undefined`
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { const u = v.u; (v as { u: unknown }).u = undefined; const t = u; t.a = "x"; return true; }

//// STC0082: an object replaced by a `delete`
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { const u = v.u; delete (v as { u?: unknown }).u; const t = u; t.a = "x"; return true; }

//// STC0082: a member written, then its object replaced by a pattern
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { v.u.a = "x"; [v.u] = [w.u]; return true; }

//// STC0082: a member written, then its object replaced by an object pattern
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { v.u.a = "x"; ({ u: v.u } = w); return true; }

//// STC0082: a member written, then its object replaced by a cast
type W = { u: { a: unknown; b: unknown } };
export function f(v: W, w: W): v is W & { u: { a: string } } { v.u.a = "x"; (v as W).u = w.u; return true; }

//// ok: a member written by the value's own path
type W = { u: { a: unknown; b: unknown } };
export function f(v: W): v is W & { u: { a: string } } { v.u.a = "x"; return true; }

//// ok: the array cut to 0
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { v.length = 0; return false; } return true; }

//// ok: another cut to 0
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { w.length = 0; return false; } return true; }

//// ok: the array cut to 1
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { v.length = 1; return false; } return true; }

//// ok: another cut to 1
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { w.length = 1; return false; } return true; }

//// ok: the array cut to 3
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { v.length = 3; return false; } return true; }

//// ok: another cut to 3
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { w.length = 3; return false; } return true; }

//// STC0083: the array cut to 2
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { v.length = 2; return false; } return true; }

//// STC0083: another cut to 2
function isP(v: (string | number)[]): v is [string, string] { return v.length === 2 && typeof v[0] === "string" && typeof v[1] === "string"; }
export function f(v: (string | number)[], w: (string | number)[]): v is [string, string] { if (!isP(v)) { w.length = 2; return false; } return true; }

//// STC0083: an array beside a pair, cut
function isT(v: { xs: (string | number)[]; at: (string | number)[] }): v is { xs: string[]; at: (string | number)[] } { return v.xs.every((e) => typeof e === "string"); }
export function f(v: { xs: (string | number)[]; at: (string | number)[] }): v is { xs: string[]; at: (string | number)[] } { if (!isT(v)) { v.xs.length = 0; return false; } return true; }
"#,
    );
}

#[test]
fn a_loop_by_an_index_whose_header_writes_is_none() {
    check(
        r#"
//// STC0082: push in the header
export function f(v: unknown[]): v is string[] { for (let i = 0, n = v.length, z = v.push(1); i < n; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: push by a function in the header
function p(v: unknown[]): number { return v.push(1); }
export function f(v: unknown[]): v is string[] { for (let i = 0, n = v.length, z = p(v); i < n; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: another array in the header
export function f(v: { xs: unknown[] }, w: unknown[]): v is { xs: string[] } { for (let i = 0, n = v.xs.length, z = (v.xs = w); i < n; i++) { if (typeof v.xs[i] !== "string") return false; } return true; }

//// ok: right
export function f(v: unknown[]): v is string[] { for (let i = 0, n = v.length; i < n; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: index moved in the header
export function f(v: unknown[]): v is string[] { for (let i = 0, j = (i = 3); i < v.length; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: index moved in a pattern of the header
export function f(v: unknown[]): v is string[] { for (let i = 0, [j] = [(i = 3)]; i < v.length; i++) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: a function moves it
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i++) { const g = () => { i++; }; if (typeof v[i] !== "string") return false; g(); } return true; }

//// STC0082: a pattern moves it
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i++) { if (typeof v[i] !== "string") return false; [i] = [i + 1]; } return true; }

//// STC0082: a loop moves it
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i++) { if (typeof v[i] !== "string") return false; for (i of [7]) {} } return true; }

//// STC0082: the callback's index
export function f(v: unknown[]): v is string[] { return v.every((_, i) => { i = 0; return typeof v[i] === "string"; }); }

//// STC0082: push under a named length
export function f(v: unknown[]): v is string[] { const n = v.length; for (let i = 0; i < n; i++) { if (typeof v[i] !== "string") return false; v.push(1); } return true; }
"#,
    );
}

#[test]
fn an_assertion_is_proved_by_a_flag() {
    check(
        r#"
//// ok: assertion by a flag
export function f(v: { a: unknown }): asserts v is { a: string } { let ok = true; if (typeof v.a !== "string") ok = false; if (!ok) throw new Error("a"); }

//// STC0084: assertion by a flag, wrong
export function f(v: { a: unknown }): asserts v is { a: string } { let ok = true; if (typeof v.a === "string") ok = false; if (!ok) throw new Error("a"); }

//// ok: assertion by names
export function f(v: { a: string | null }): asserts v is { a: string } { const ok = v.a !== null; if (!ok) { v.a = null; } if (!ok) throw new Error("a"); }
"#,
    );
}

/// A callback that calls a guard, in the value a loop's flag is given: the
/// tree has the call's predicate (D-1364).
#[test]
fn a_call_of_a_guard_in_a_flag_lowers() {
    check(
        r#"
//// ok: an expression
function isS(e: unknown): e is string { return typeof e === "string"; }
export function f(v: unknown[]): boolean { let ok = true; for (const x of v) { ok = ok && v.some((e) => isS(e)); } return ok; }

//// ok: a block
function isS(e: unknown): e is string { return typeof e === "string"; }
export function f(v: unknown[]): boolean { let ok = true; for (const x of v) { ok = ok && v.some((e) => { return isS(e); }); } return ok; }

//// ok: a flag of a written type
function isS(e: unknown): e is string { return typeof e === "string"; }
export function f(v: unknown[]): boolean { let ok: boolean = true; for (const x of v) { ok = ok && v.some((e) => isS(e)); } return ok; }

"#,
    );
}

#[test]
#[expect(clippy::too_many_lines, reason = "a table of generated programs")]
fn the_proofs_of_large_programs_are_checked_in_bounded_time() {
    const GUARD: &str = "function isTexts(v: unknown[]): v is string[] { return v.every((e) => typeof e === \"string\"); }\n";
    let members = |count: usize, ty: &str| lines(count, &|at| format!("  a{at}: {ty};"));
    let object = "  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as Record<string, unknown>;\n";
    let text = "typeof e !== \"string\"";
    let programs = [
        (
            "writes, each before an exit",
            format!(
                "{GUARD}export function f(v: unknown[]): v is string[] {{\n  const w = v;\n{}  return isTexts(v);\n}}\n",
                lines(300, &|at| format!(
                    "  if (v.length === {at}) w.push({at});\n  if (v.length === {}) return isTexts(v);",
                    at + 1_000
                ))
            ),
        ),
        (
            "names before writes",
            format!(
                "export function f(v: {{ a: unknown }}): v is {{ a: string }} {{\n  const w = v;\n{}  return typeof v.a === \"string\";\n}}\n",
                lines(1_000, &|at| format!(
                    "  const k{at} = v.a;{}",
                    if at % 20 == 0 { " w.a = 1;" } else { "" }
                ))
            ),
        ),
        (
            "loops",
            format!(
                "export function f(v: unknown): v is {{\n{}}} {{\n{object}{}  return true;\n}}\n",
                members(60, "string[]"),
                lines(60, &|at| format!(
                    "  const x{at} = o.a{at};\n  if (!Array.isArray(x{at})) return false;\n  for (const e of x{at}) {{ if ({text}) return false; }}"
                ))
            ),
        ),
        (
            "callbacks",
            format!(
                "export function f(v: unknown): v is {{\n{}}} {{\n{object}{}  return true;\n}}\n",
                members(60, "string[]"),
                lines(60, &|at| format!(
                    "  const x{at} = o.a{at};\n  if (!Array.isArray(x{at}) || x{at}.some((e) => {text})) return false;"
                ))
            ),
        ),
        (
            "members of an element",
            format!(
                "export function f(v: unknown): v is {{\n{}}}[] {{\n  if (!Array.isArray(v)) return false;\n  for (const e of v) {{\n    if (typeof e !== \"object\" || e === null) return false;\n    const o = e as Record<string, unknown>;\n{}  }}\n  return true;\n}}\n",
                members(400, "string"),
                lines(400, &|at| format!(
                    "    if (typeof o.a{at} !== \"string\") return false;"
                ))
            ),
        ),
        (
            "nested loops",
            format!(
                "export function f(e8: unknown): e8 is string{} {{\n  if (!Array.isArray(e8)) return false;\n{}{}\n  return true;\n}}\n",
                "[]".repeat(8),
                lines(8, &|at| {
                    let inner = 7 - at;
                    let tested = if inner == 0 {
                        "typeof e0 !== \"string\"".to_string()
                    } else {
                        format!("!Array.isArray(e{inner})")
                    };
                    format!(
                        "  for (const e{inner} of e{}) {{ if ({tested}) return false;",
                        inner + 1
                    )
                }),
                "}".repeat(8)
            ),
        ),
        (
            "conditions by name",
            format!(
                "export function f(v: {{\n{}}}): v is {{\n{}}} {{\n{}  if ({}) return false;\n  return true;\n}}\n",
                members(150, "unknown"),
                members(150, "string"),
                lines(150, &|at| format!(
                    "  const c{at} = typeof v.a{at} === \"string\";"
                )),
                (0..150)
                    .map(|at| format!("!c{at}"))
                    .collect::<Vec<_>>()
                    .join(" || ")
            ),
        ),
        (
            "methods of one name",
            lines(1_000, &|at| {
                format!(
                    "class C{at} {{\n  m(v: unknown): void {{}}\n  g(v: {{ a: unknown }}): v is {{ a: string }} {{ if (typeof v.a !== \"string\") return false; this.m(v); return true; }}\n}}"
                )
            }),
        ),
        (
            "guards of many types among writes",
            format!(
                "type T = {{\n{}}};\n{}export function g(v: T, o: T): v is T & {{\n{}}} {{\n{}{}  return true;\n}}\n",
                members(15, "string | null"),
                lines(15, &|at| format!(
                    "function h{at}(v: T): v is T & {{ a{at}: string }} {{ return v.a{at} !== null; }}"
                )),
                members(15, "string"),
                lines(600, &|at| format!(
                    "  if (!h{}(v)) {{ o.a{} = \"s\"; return false; }}",
                    at % 15,
                    (at + 1) % 15
                )),
                lines(15, &|at| format!("  if (!h{at}(v)) return false;"))
            ),
        ),
        (
            "functions that write",
            format!(
                "const box = {{ q: 0 }};\n{}",
                lines(1_500, &|at| {
                    format!(
                        "function h{at}(v: unknown): void {{ box.q = {at}; }}\nexport function g{at}(v: {{ a: unknown }}): v is {{ a: string }} {{ if (typeof v.a !== \"string\") return false; h{at}(v); return true; }}"
                    )
                })
            ),
        ),
    ];
    let programs = programs.into_iter().chain([
        (
            "cases that write",
            format!(
                "type T = {{ a: unknown; n: number }};\nexport function g(v: T, w: T): v is T & {{ a: string }} {{\n  switch (w.n) {{\n{}  }}\n  return typeof v.a === \"string\";\n}}",
                lines(800, &|at| format!("    case {at}: w.a = {at}; break;"))
            ),
        ),
        (
            "writes by which a guard's `false` is asked again",
            format!(
                "type T = {{ a: string | number; n: number }};\nfunction isA(v: T): v is T & {{ a: string }} {{ return typeof v.a === \"string\"; }}\nexport function g(v: T, w: T): v is T & {{ a: string }} {{\n{}  return isA(v);\n}}",
                lines(400, &|at| format!(
                    "  if (v.n === {at}) {{ w.a = \"x\"; if (!isA(v)) return false; }}"
                ))
            ),
        ),
    ]);
    let programs = programs.chain(
        [
            (
                "a flag joined by many tests",
                format!(
                    "export function f(v: {{\n{}}}): v is {{\n{}}} {{\n  let ok = true;\n{}  return ok;\n}}\n",
                    members(60, "unknown"),
                    members(60, "string"),
                    lines(60, &|at| format!("  ok = ok && typeof v.a{at} === \"string\";"))
                ),
            ),
            (
                "a flag set in many loops",
                format!(
                    "export function f(v: {{\n{}}}): v is {{\n{}}} {{\n  let ok = true;\n{}  return ok;\n}}\n",
                    members(40, "unknown[]"),
                    members(40, "string[]"),
                    lines(40, &|at| format!(
                        "  for (const e of v.a{at}) {{ if (typeof e !== \"string\") ok = false; }}"
                    ))
                ),
            ),
            (
                "loops by an index",
                format!(
                    "export function f(v: {{\n{}}}): v is {{\n{}}} {{\n{}  return true;\n}}\n",
                    members(40, "unknown[]"),
                    members(40, "string[]"),
                    lines(40, &|at| format!(
                        "  for (let i = 0; i < v.a{at}.length; i++) {{ if (typeof v.a{at}[i] !== \"string\") return false; }}"
                    ))
                ),
            ),
            (
                "writes where a name is `false`",
                format!(
                    "export function f(v: {{ a: unknown }}, w: {{ a: unknown }}, n: number): v is {{ a: string }} {{\n  const c = typeof v.a === \"string\";\n{}  return c;\n}}\n",
                    lines(600, &|at| format!("  if (!c && n > {at}) {{ w.a = {at}; }}"))
                ),
            ),
            (
                "a `try` around calls of calls",
                format!(
                    "{}{}",
                    lines(1_500, &|at| {
                        let calls = if at % 8 == 0 {
                            "typeof v === \"string\"".to_string()
                        } else {
                            let before = at - 1;
                            format!("h{before}(v) && h{before}(v)")
                        };
                        format!("function h{at}(v: unknown): boolean {{ return {calls}; }}")
                    }),
                    lines(1_500, &|at| format!(
                        "export function f{at}(v: unknown): v is string {{ try {{ h{at}(v); return typeof v === \"string\"; }} catch {{ return false; }} }}"
                    ))
                ),
            ),
            (
                "a `try` around calls, each of many",
                format!(
                    "function h0(v: unknown): boolean {{ return typeof v === \"string\"; }}\n{}export function f(v: unknown): v is string {{ try {{ h7(v); return typeof v === \"string\"; }} catch {{ return false; }} }}",
                    lines(7, &|at| format!(
                        "function h{}(v: unknown): boolean {{ {}return true; }}",
                        at + 1,
                        format!("h{at}(v); ").repeat(60)
                    ))
                ),
            ),
        ],
    );
    for (what, source) in programs {
        let started = Instant::now();
        check(&format!("//// ok: {what}\n{source}"));
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{what}: {:?}",
            started.elapsed()
        );
    }
    // Names of names, whose ways double with each: past the steps of one
    // function, an error and no wait.
    let names = format!(
        "//// STC0082: names of names\nexport function f(v: {{ a: unknown; b: unknown }}): v is {{ a: string; b: string }} {{\n  const c0 = typeof v.a === \"string\";\n  const c1 = typeof v.b === \"string\";\n{}  if (!c39) return false;\n  return true;\n}}\n",
        lines(38, &|at| format!(
            "  const c{} = c{} && c{at};",
            at + 2,
            at + 1
        ))
    );
    // Names of calls of `every` before a write, at many `return`s.
    let everies = format!(
        "//// STC0083: names of calls of `every`\nconst isText = (e: unknown): e is string => typeof e === \"string\";\ntype T = {{ xs: unknown[]; n: number }};\nexport function g(v: T, w: T): v is T & {{ xs: string[] }} {{\n{}  w.xs = [1];\n{}  return false;\n}}\n",
        lines(600, &|at| format!("  const c{at} = v.xs.every(isText);")),
        lines(600, &|at| format!(
            "  if (v.n === {at}) return v.xs.every(isText);"
        ))
    );
    // A union each of whose types is asked for each member that the predicate
    // names.
    let union = format!(
        "//// STC0082: members of a wide union\ntype U =\n{};\n{}",
        lines(140, &|at| format!("  | {{ k: \"t{at}\"; p{at}: unknown }}")).trim_end(),
        lines(6, &|at| format!(
            "export function f{at}(v: U, w: {{ p0: unknown }}): v is U & {{\n{}}} {{\n  w.p0 = 0;\n  return v.k === \"t0\" && typeof v.p0 === \"string\";\n}}",
            lines(140, &|at| format!("  p{at}?: string;"))
        ))
    );
    // Flags of many tests, each asked about at the last `return`.
    let flags = [(12, 30, ""), (16, 8, "false; if (v.b > 0) c = "), (2, 600, "")].map(
        |(count, tests, first)| {
            let of = |at: usize| {
                let from = at * tests;
                let tests: Vec<String> = (from..from + tests)
                    .map(|value| format!("v.b === {value}"))
                    .collect();
                format!("{}{}", first.replace("c =", &format!("c{at} =")), tests.join(" || "))
            };
            format!(
                "//// STC0082: flags of many tests\nexport function f(v: {{ a: unknown; b: number }}): v is {{ a: string; b: number }} {{\n{}{}  return true;\n}}\n",
                lines(count, &|at| format!("  let c{at} = {};", of(at))),
                lines(count, &|at| format!("  if (!c{at}) return false;"))
            )
        },
    );
    for program in [names, everies, union].into_iter().chain(flags) {
        let started = Instant::now();
        check(&program);
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
