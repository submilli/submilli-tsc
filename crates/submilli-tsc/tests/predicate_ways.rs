//! What a guard's proof follows past PRF-169 (PRF-201, D-1471 to D-1478; I-900, I-2154,
//! I-2156): writes in a `finally`, writes that never run or are of another object, flags
//! given their values by patterns, by marks and by one another, a `forEach` in a branch or a
//! loop, loops that step their index in the condition, a `catch` past the read of a member,
//! calls that write nothing, and guards of a wide union; each with the program next to it
//! that proves less.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program. One that names I-900 is
//! right, and refused all the same.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::check_verdicts as check;

/// A write in a `finally` is told of by the way through it, and so is a flag given past
/// one; a write under a `const` that is `false` never runs; and one of a member that no type of
/// the predicate names undoes nothing (D-1472, D-1473).
#[test]
fn a_write_that_never_runs_or_is_of_another_member_undoes_nothing() {
    check(
        r#"
//// STC0082: a callback of a branch that may not run (I-900)
export function f(v: { a: unknown }, w: { a: unknown }, n: number): v is { a: string } {
  if (typeof v.a !== "string") return false; if (n > 0) { [1].forEach(() => { w.a = 2; }); } return true; }

//// ok: finally, w not the value (type unrelated)
export function f(v: { a: unknown }, w: { b: number }): v is { a: string } { try {
  if (typeof v.a !== "string") return false; } finally { w.b = 5; } return true; }

//// STC0082: finally, another type (I-900)
export function f(v: { a: unknown }, w: { a: number }): v is { a: string } { try {
  if (typeof v.a !== "string") return false; } finally { w.a = 5; } return true; }

//// ok: finally list
export function f(v: unknown[], log: string[]): v is string[] { try {
  for (const e of v) if (typeof e !== "string") return false; } finally { log.push("done"); }
  return true; }

//// ok: finally empties list
export function f(v: { a: unknown }, log: string[]): v is { a: string } { try {
  if (typeof v.a !== "string") return false; } finally { log.length = 0; } return true; }

//// STC0083: finally empties a list, which may be the array (I-900)
export function f(v: unknown[], log: string[]): v is string[] { try {
  for (const e of v) if (typeof e !== "string") return false; } finally { log.length = 0; } return true; }

//// ok: flag past finally
export function f(v: { a: unknown }, w: { b: number }): v is { a: string } { let ok = false;
  try { ok = typeof v.a === "string"; } finally { w.b = 5; } return ok; }

//// ok: flag past finally no write
export function f(v: { a: unknown }): v is { a: string } { let ok = false;
  try { ok = typeof v.a === "string"; } finally { console.log("x"); } return ok; }

//// ok: flag past try no finally writes
export function f(v: { a: unknown }): v is { a: string } { let ok = false;
  try { ok = typeof v.a === "string"; } catch { return false; } return ok; }

//// ok: flag past try, catch
export function f(v: { a: unknown }): v is { a: string } { let ok = false;
  try { ok = typeof v.a === "string"; } catch { ok = false; } return ok; }

//// ok: for w.a of, right values
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } {
  if (typeof v.a !== "string") return false; for (w.a of ["y", "z"]) { } return true; }

//// STC0082: for w.a of, only the last right (I-900)
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } {
  if (typeof v.a !== "string") return false; for (w.a of [1, "z"]) { } return true; }

//// STC0082: for w.a of, last wrong
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } {
  if (typeof v.a !== "string") return false; for (w.a of ["z", 1]) { } return true; }

//// STC0082: another type (I-900)
export function f(v: { a: unknown }, w: { a: number }): v is { a: string } { if (typeof v.a !== "string") return false; w.a = 5; return true; }

//// ok: no finally list
export function f(v: unknown[], log: string[]): v is string[] { for (const e of v) if (typeof e !== "string") return false; log.push("done"); return true; }

//// ok: no finally list emptied
export function f(v: unknown[], log: string[]): v is string[] { for (const e of v) if (typeof e !== "string") return false; log.length = 0; return true; }

//// ok: every, emptied
export function f(v: unknown[], log: string[]): v is string[] { if (!v.every((e) => typeof e === "string")) return false; log.length = 0; return true; }

//// ok: const DEBUG module
const DEBUG = false;
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } { if (typeof v.a !== "string") return false; if (DEBUG) { w.a = 2; } return true; }

//// ok: const local boolean
export function f(v: { a: unknown }, w: { a: unknown }): v is { a: string } { const debug: boolean = false; if (typeof v.a !== "string") return false; if (debug) { w.a = 2; } return true; }

//// ok: split in a try/finally with return inside
export function f(v: { a: unknown }, w: { b: number }): v is { a: string } { try { return typeof v.a === "string"; } finally { w.b = 5; } }

//// STC0082: finally write other type return inside (I-900)
export function f(v: { a: unknown }, w: { a: number }): v is { a: string } { try { return typeof v.a === "string"; } finally { w.a = 5; } }

//// ok: nested finally
export function f(v: { a: unknown; b: unknown }, w: { c: number }): v is { a: string; b: string } { try { try { if (typeof v.a !== "string") return false; } finally { w.c = 1; } if (typeof v.b !== "string") return false; } finally { w.c = 2; } return true; }

//// ok: flag in catch
export function f(v: { a: unknown }): v is { a: string } { let ok = true; try { if (typeof v.a !== "string") ok = false; } finally { console.log("a"); } return ok; }
"#,
    );
}

/// A write into an object that a union's member tells apart from the guard's may be of the value
/// all the same: a kind that was told before a write is no longer so (D-1472, I-900).
#[test]
fn a_write_of_a_member_of_a_union_undoes_a_guard_of_it() {
    check(
        r#"
//// STC0082: true past a write of a union's member (I-900)
type A = { k: "a"; y: number | null }; type B = { k: "b"; y: number | null }; type C = { k: "c"; y: number | null };
function hasY(v: { y: number | null }): v is { y: number } { return v.y !== null; }
function isB(v: A | B | C): v is B { return v.k === "b"; }
export function f(v: A | B | C, o: A | B | C): v is B & { y: number } { if (!hasY(v)) return false; if (o.k === "c") { o.y = null; } return isB(v); }

//// STC0082: writes a B
type A = { k: "a"; y: number | null }; type B = { k: "b"; y: number | null }; type C = { k: "c"; y: number | null };
function hasY(v: { y: number | null }): v is { y: number } { return v.y !== null; }
function isB(v: A | B | C): v is B { return v.k === "b"; }
export function f(v: A | B | C, o: A | B | C): v is B & { y: number } { if (!hasY(v)) return false; if (o.k === "b") { o.y = null; } return isB(v); }

//// STC0082: another object writes the kind
type U = { readonly k: "a"; x: number } | { readonly k: "b"; x: number };
export function f(v: U, w: { k: "a" | "b"; x: number }): v is { readonly k: "a"; x: number } { if (v.k !== "a") return false; w.k = "b"; return true; }

//// ok: another object writes another member
type U = { readonly k: "a"; x: number } | { readonly k: "b"; x: number };
export function f(v: U, w: { k: "a" | "b"; x: number }): v is { readonly k: "a"; x: number } { if (v.k !== "a") return false; w.x = 1; return true; }
"#,
    );
}

/// A write of the member that tells a union's types apart may make the value one that is none of
/// the predicate's, and one of its kinds by another does not (D-1472).
#[test]
fn a_write_of_a_kind_undoes_what_was_told_by_it() {
    check(
        r#"
//// ok: caller of a kind
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number };
type U = A | B;
export function g(v: U, w: { k: "a" | "b"; y: unknown; m: number }): boolean { w.k = "b"; return v.k === "a"; }
export function h(o: { k: "a" | "b"; y: unknown; m: number }): boolean { return g(o, o); }

//// STC0082: the guard
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number };
type U = A | B;
export function g(v: U, w: { k: "a" | "b"; y: unknown; m: number }): v is A { if (v.k !== "a") return false; w.k = "b"; return true; }

//// STC0082: the guard, no readonly y
type A = { readonly k: "a"; y: number }; type B = { readonly k: "b"; y: number };
type U = A | B;
export function g(v: U, w: { k: "a" | "b"; y: number }): v is A { if (v.k !== "a") return false; w.k = "b"; return true; }

//// STC0082: of an object of its own type
type A = { readonly k: "a"; y: number }; type B = { readonly k: "b"; y: number };
type U = A | B;
export function g(v: U, w: { k: "a" | "b"; y: number }): v is { readonly k: "a"; y: number } { if (v.k !== "a") return false; w.k = "b"; return true; }

//// ok: one of the predicate's kinds by another
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number };
type U = A | B | C;
export function g(v: U, w: { k: "a" | "b" | "c"; y: unknown; m: number }): v is A | B { if (v.k === "c") return false; w.k = "b"; return true; }

//// STC0082: by the kind that is none
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number };
type U = A | B | C;
export function g(v: U, w: { k: "a" | "b" | "c"; y: unknown; m: number }): v is A | B { if (v.k === "c") return false; w.k = "c"; return true; }

//// STC0082: another kind, whose member is not tested
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number };
type U = A | B | C;
export function g(v: U, w: { k: "a" | "b" | "c"; y: unknown; m: number }): v is A | { readonly k: "b"; readonly y: string; m: number } { if (v.k !== "a") return false; w.k = "b"; return true; }

//// STC0083: a kind given past the test
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number };
type U = A | B | C;
export function g(v: U, w: { k: "a" | "b" | "c"; y: unknown; m: number }): v is A | B { if (v.k !== "c") return true; w.k = "b"; return false; }

//// STC0083: the kind written past a refused guard
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number }; type U = A | B | C;
function isB(v: U): v is B { return v.k === "b"; }
export function g(v: U, w: { k: "a" | "b" | "c"; m: number }): v is A | B { if (isB(v)) return true; w.k = "b"; return v.k === "a"; }

//// ok: another member written
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number }; type U = A | B | C;
export function g(v: U, w: { k: "a" | "b" | "c"; m: number }): v is A | B { if (v.k === "c") return false; w.m = 1; return true; }

//// ok: the kind it has
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number }; type U = A | B | C;
export function g(v: U, w: { k: "a" | "b" | "c"; m: number }): v is A { if (v.k !== "a") return false; w.k = "a"; return true; }

//// ok: an object whose kind is another's
type A = { readonly k: "a"; readonly y: unknown; m: number }; type B = { readonly k: "b"; readonly y: unknown; m: number }; type C = { readonly k: "c"; readonly y: unknown; m: number }; type U = A | B | C;
export function g(v: U, w: { k: "x" | "y"; m: number }): v is A { if (v.k !== "a") return false; w.k = "x"; return true; }
"#,
    );
}

/// A name given what the value holds past a write has the type that the tests left tell of, not
/// the one TypeScript narrowed before it (D-1472).
#[test]
fn a_name_declared_past_a_write_tells_what_is_left() {
    check(
        r#"
//// STC0082: z of unknown, guard
type V = { u: { t: { a: unknown } } };
type S = { u: { t: { a: string } } };
function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, z: { u: unknown }): v is S { if (!hasT(v)) return false; z.u = 1; return true; }

//// STC0082: z of unknown, guard, a name after
type V = { u: { t: { a: unknown } } };
type S = { u: { t: { a: string } } };
function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, z: { u: unknown }): v is S { if (!hasT(v)) return false; z.u = 1; const u1 = v.u; return true; }

//// STC0082: q, guard, a name after
type V = { u: { t: { a: unknown } } };
type S = { u: { t: { a: string } } };
function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, q: { u: { q: number } }): v is S { if (!hasT(v)) return false; q.u = { q: 1 }; const u1 = v.u; return true; }

//// ok: tested again past the write
type V = { u: { t: { a: unknown } } }; type S = { u: { t: { a: string } } }; function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, w: V): v is S { if (!hasT(v)) return false; w.u = { t: { a: 5 } }; if (typeof v.u.t.a !== "string") return false; const u1 = v.u; return true; }

//// ok: tested by the name
type V = { u: { t: { a: unknown } } }; type S = { u: { t: { a: string } } }; function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, w: V): v is S { if (!hasT(v)) return false; w.u = { t: { a: 5 } }; const u1 = v.u; return typeof u1.t.a === "string"; }

//// STC0082: a name of a name
type V = { u: { t: { a: unknown } } }; type S = { u: { t: { a: string } } }; function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, z: { u: unknown }): v is S { if (!hasT(v)) return false; z.u = 1; const a = v; const b = a.u; const c = b.t; return true; }

//// STC0082: a pattern
type V = { u: { t: { a: unknown } } }; type S = { u: { t: { a: string } } }; function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, z: { u: unknown }): v is S { if (!hasT(v)) return false; z.u = 1; const { u } = v; return true; }

//// ok: a pattern, tested
type V = { u: { t: { a: unknown } } }; type S = { u: { t: { a: string } } }; function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, z: { u: unknown }): v is S { if (!hasT(v)) return false; z.u = 1; const { u: { t } } = v; return typeof t.a === "string"; }

//// ok: a name before the write that is of another member
type V = { u: { t: { a: unknown } } }; type S = { u: { t: { a: string } } }; function hasT(o: V): o is S { return typeof o.u.t.a === "string"; }
export function f(v: V, z: { q: unknown }): v is S { if (!hasT(v)) return false; z.q = 1; const u1 = v.u; return true; }
"#,
    );
}

/// An object that a type tells of may have a member that the type does not name: a write by an
/// index signature, or by what an `in` or a cast gave it, may be of the value; and two enums, or
/// two objects, may share one (D-1472).
#[test]
fn a_write_of_what_a_type_does_not_tell_undoes_the_test() {
    check(
        r#"
//// STC0082: index signature keys
export function f(v: { a: unknown; b: number }, w: Record<string, number>): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; for (const k of Object.keys(w)) w[k] = 0; return true; }

//// STC0082: index signature by name
interface Bag { [k: string]: number }
export function f(v: { a: unknown; b: number }, w: Bag): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; w.a = 5; return true; }

//// STC0082: in, of a union
export function f(v: { a: unknown; b: number }, w: { b: number } | { a: number; c: 1 }): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; if ("a" in w) { w.a = 5; } return true; }

//// STC0082: in, by a name
export function f(v: { u: { t: unknown }; b: number }, w: { b: number } | { u: number; c: 1 }): v is { u: { t: string }; b: number } {
  const u = v.u; if ("u" in w) { w.u = 1; } return typeof u.t === "string"; }

//// STC0082: in, by a kind
export function f(v: { readonly k: "b"; readonly a: unknown }, w: { readonly k: "b"; a: unknown } | { readonly k: "c"; readonly c: number; a: unknown }): v is { readonly k: "b"; readonly a: string } {
  if (typeof v.a !== "string") return false; if ("c" in w) w.a = 5; return true; }

//// STC0082: in, by the caller
export function f(v: { a: unknown; b: number }, w: { a: number; c: 1 }): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; w.a = 5; return true; }
export function g(o: { a: unknown; b: number }, p: { b: number } | { a: number; c: 1 }): boolean { return "a" in p && f(o, p); }

//// STC0082: in, of a union whose types all name the key (I-900)
export function f(v: { a: unknown; b: number }, w: { a: number; c: 1 }): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; w.a = 5; return true; }
export function g(o: { q: unknown; b: number }, p: { q: 1; c: number } | { q: 2; c: 1 }): boolean { return "q" in p; }

//// STC0082: two enums of one value
enum A { X = 0, Y = 1 }
enum B { P = 0, Q = 1 }
export function f(v: { readonly a: unknown }, w: { a: B }): v is { readonly a: A.X } {
  if (v.a !== A.X) return false; w.a = B.Q; return true; }

//// STC0082: two enums of one text
enum A { X = "x", Y = "y" }
enum B { P = "x", Q = "y" }
export function f(v: { readonly a: unknown }, w: { a: B }): v is { readonly a: A.X } {
  if (v.a !== A.X) return false; w.a = B.Q; return true; }

//// STC0082: two enums of no common value (I-900)
enum A { X = "x", Y = "y" }
enum B { P = "p", Q = "q" }
export function f(v: { readonly a: unknown }, w: { a: B }): v is { readonly a: A.X } {
  if (v.a !== A.X) return false; w.a = B.Q; return true; }

//// STC0082: an enum's member in what holds any value
enum A { X = 0, Y = 1 }
export function f(v: { readonly a: unknown }, w: { a: {} }): v is { readonly a: A.X } {
  if (v.a !== A.X) return false; w.a = "q"; return true; }

//// STC0082: an enum's text in what has a length
enum A { X = "x", Y = "y" }
export function f(v: { readonly a: unknown }, w: { a: { readonly length: number } }): v is { readonly a: A.X } {
  if (v.a !== A.X) return false; w.a = [1]; return true; }

//// STC0082: an enum's member in what holds any value, past a guard
enum A { X = 0, Y = 1 }
function isX(v: { readonly a: unknown }): v is { readonly a: A.X } { return v.a === A.X; }
export function f(v: { readonly a: unknown }, w: { a: {} | null }): v is { readonly a: A.X } {
  if (!isX(v)) return false; w.a = "q"; return true; }

//// STC0082: a type that a guard gave before a write
type Q = { a: number };
function isQ(o: unknown): o is Q { return typeof o === "object" && o !== null && "a" in o && typeof o.a === "number"; }
function f(v: { a: unknown }, w: Q): v is { a: string } {
  if (typeof v.a !== "string") return false; w.a = 5; return true; }
export function main(): boolean {
  const o: { a: unknown } = { a: 1 }; const p: unknown = o;
  if (!isQ(p)) return false; o.a = "s"; return f(o, p); }

//// STC0082: a kind that was told before a write
type P = { readonly k: "c"; a: unknown } | { readonly k: "b"; a: unknown };
function f(v: { readonly k: string; a: unknown }, w: { readonly k: "c"; a: unknown }): v is { readonly k: "b"; a: string } {
  if (v.k !== "b" || typeof v.a !== "string") return false; w.a = 5; return true; }
export function main(o: { k: "b" | "c"; a: unknown }, p: P): boolean {
  if (p.k !== "c") return false; o.k = "b"; return f(p, p); }

//// STC0082: a kind that is an enum's member
enum A { X = 0, Y = 1 }
enum B { P = 0, Q = 1 }
export function f(v: { readonly k: unknown; readonly a: unknown }, w: { readonly k: B; a: unknown }): v is { readonly k: A.X; readonly a: string } {
  if (v.k !== A.X || typeof v.a !== "string") return false; w.a = 5; return true; }

//// STC0082: told apart by a kind that is written
type UA = { readonly k: "a"; readonly t: unknown };
type UB = { readonly k: "b"; readonly t: unknown };
export function f(v: { readonly u: UA | UB }, w: { u: UB }, z: { k: "a" | "b" }): v is { readonly u: UA } {
  z.k = "a"; if (v.u.k !== "a") return false; w.u = { k: "b", t: 1 }; return true; }

//// STC0082: two enums of one value, past a guard
enum A { X = 0, Y = 1 }
enum B { P = 0, Q = 1 }
function isX(v: { readonly a: unknown }): v is { readonly a: A.X } { return v.a === A.X; }
export function f(v: { readonly a: unknown }, w: { a: B }): v is { readonly a: A.X } {
  if (!isX(v)) return false; w.a = B.Q; return true; }

//// STC0082: index signature, past a guard
function isS(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, w: Record<string, number>): v is { a: string; b: number } {
  if (!isS(v)) return false; w.a = 5; return true; }

//// ok: m5a inline
interface A { readonly k: "a" } interface B { readonly k: "b" } interface C { readonly k: "c" }
export function g(v: A | B | C, w: { k: "a" | "b" | "c" }): v is { readonly k: "a" } | { readonly k: "b" } {
  if (v.k === "c") return false; w.k = "a"; return true; }

//// STC0082: r4
interface T1 { k: "a"; m: "x"; q: number } interface T2 { k: "b"; m: "y"; q: number }
interface P2 { k: "a"; m: "y"; r: number } interface P3 { k: "b"; m: "x"; r: number }
export function f(v: T1 | T2 | P2 | P3, w: { k: "a" | "b" }): v is T1 | T2 { if (!("q" in v)) return false; w.k = "b"; return true; }

//// STC0082: r5
interface T1 { k: "a"; m: "x"; q: number } interface T2 { k: "b"; m: "y"; q: number }
interface P2 { k: "a"; m: "y"; r: number } interface P3 { k: "b"; m: "x"; r: number }
export function f(v: T1 | T2 | P2 | P3, w: { m: "x" | "y" }): v is T1 | T2 { if (!("q" in v)) return false; w.m = "x"; return true; }
"#,
    );
}

/// A cast may give an object a member of another type than it has, wherever the program
/// writes one (D-1472); and a write into what a call gives has a place.
#[test]
fn a_write_of_what_a_cast_says_undoes_the_test() {
    check(
        r#"
//// STC0082: a cast by a let
type Q = { a?: number; b: number };
export function f(v: { a: unknown; b: number }): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; const p: { b: number } = v; let q = p as Q; q.a = 5; return true; }

//// STC0082: a cast by a function's result
type Q = { a?: number; b: number };
function as(p: { b: number }): Q { return p as Q; }
export function f(v: { a: unknown; b: number }): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; as(v).a = 5; return true; }

//// STC0082: a cast in an object
type Q = { a?: number; b: number };
export function f(v: { a: unknown; b: number }): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; const p: { b: number } = v; const h = { q: p as Q }; h.q.a = 5; return true; }

//// STC0082: a cast in a conditional
type Q = { a?: number; b: number };
export function f(v: { a: unknown; b: number }, c: boolean, o: Q): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; const p: { b: number } = v; const q = c ? (p as Q) : o; q.a = 5; return true; }

//// STC0082: a cast of another member (I-900)
export function f(v: { a: unknown; b: number }, w: { a: number; c: 1 }, x: unknown): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; const o = x as Record<string, unknown>; w.a = 5; return true; }

//// STC0082: a cast of a parsed text (I-900)
type Q = { a: number };
export function f(v: { a: unknown; b: number }, s: string): v is { a: string; b: number } {
  if (typeof v.a !== "string") return false; const q = JSON.parse(s) as Q; q.a = 5; return true; }

//// ok: c1 call before the guard
type Q = { a?: number; b: number }; type P = { b: number };
function asQ(o: P): Q { return o as Q; }
function hasA(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, p: P): v is { a: string; b: number } {
  asQ(p).a = 6;
  if (!hasA(v)) return false;
  return true;
}

//// ok: c2 in place
type Q = { a?: number; b: number }; type P = { b: number };
function hasA(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, p: P): v is { a: string; b: number } {
  (p as Q).a = 6;
  if (!hasA(v)) return false;
  return true;
}

//// ok: c3 in
type P = { b: number };
function hasA(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, i: P | { a: number; c: number }): v is { a: string; b: number } {
  if ("a" in i) i.a = 6;
  if (!hasA(v)) return false;
  return true;
}

//// ok: c4 plain
function hasA(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, i: { a: unknown }): v is { a: string; b: number } {
  i.a = 6;
  if (!hasA(v)) return false;
  return true;
}

//// ok: c5 a call's object, of base
function id(o: { a: unknown; b: number }): { a: unknown; b: number } { return o; }
function hasA(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, i: { a: unknown; b: number }): v is { a: string; b: number } {
  id(i).a = 6;
  if (!hasA(v)) return false;
  return true;
}

//// STC0082: c6 a call's object, past the guard
function id(o: { a: unknown; b: number }): { a: unknown; b: number } { return o; }
function hasA(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, i: { a: unknown; b: number }): v is { a: string; b: number } {
  if (!hasA(v)) return false;
  id(i).a = 6;
  return true;
}

//// STC0082: c7 a call that writes, for its object
function id(o: { a: unknown; b: number }): { a: unknown; b: number } { o.a = 1; return { a: 1, b: 1 }; }
function hasA(v: { a: unknown; b: number }): v is { a: string; b: number } { return typeof v.a === "string"; }
export function f(v: { a: unknown; b: number }, i: { a: unknown; b: number }): v is { a: string; b: number } {
  if (!hasA(v)) return false;
  id(i).a = "x";
  return true;
}
"#,
    );
}

/// A member read of an element or a key that is missing throws (D-1476).
#[test]
fn a_catch_past_what_may_be_missing_runs() {
    check(
        r#"
//// STC0083: missing element
export function f(v: string | number, xs: { a: number }[]): v is string {
  try { if (xs[3].a === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing key
export function f(v: string | number, xs: Record<string, { a: number }>): v is string {
  try { if (xs.k.a === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing text
export function f(v: string | number, xs: string[]): v is string {
  try { if (xs[4].length === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing letter
export function f(v: string | number, x: string): v is string {
  try { if (x[3].length === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, by a name
export function f(v: string | number, xs: { a: number }[]): v is string {
  const x = xs[3];
  try { if (x.a === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, by a function
function at(xs: { a: number }[]): { a: number } { return xs[3]; }
export function f(v: string | number, xs: { a: number }[]): v is string {
  try { if (at(xs).a === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, in
export function f(v: string | number, xs: { a: number }[]): v is string {
  try { if ("a" in xs[3]) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, a method of a string
export function f(v: string | number, xs: string[]): v is string {
  try { if (xs[3].trim() === "") { } return typeof v === "string"; } catch { return false; } }

//// STC0083: an element alone, whose read may throw (I-900)
export function f(v: string | number, xs: number[]): v is string {
  try { if (xs[3] === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, given to a function
function g(x: { a: number }): boolean { return x.a === 1; }
export function f(v: string | number, xs: { a: number }[]): v is string {
  try { if (g(xs[0])) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, given to a function by a name, through another
function g(x: { a: number }): boolean { return x.a === 1; }
function h(x: { a: number }): boolean { return g(x); }
export function f(v: string | number, xs: { a: number }[]): v is string {
  const x = xs[0]; try { if (h(x)) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, given to a function that was asked about before
function g(x: { a: number }): boolean { return x.a === 1; }
export function f(v: string | number, xs: { a: number }[], y: { a: number }): v is string {
  try { if (g(y)) { } } catch { return false; }
  const x = xs[0]; try { if (g(x)) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: missing key, given to a function
function g(x: string): boolean { return x.startsWith("a"); }
export function f(v: string | number, xs: Record<string, string>): v is string {
  try { if (g(xs.q)) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: each of a missing
export function f(v: string | number, xs: string[][]): v is string {
  try { for (const x of xs[0]) { if (x === "") return false; } return typeof v === "string"; } catch { return false; } }

//// STC0083: a name of a missing
export function f(v: string | number, xs: string[]): v is string {
  try { const y: string = xs[0]; return typeof v === "string"; } catch { return false; } }

//// STC0083: missing, in a text
export function f(v: string | number, xs: string[]): v is string {
  try { const y = `${xs[0]}`; return typeof v === "string"; } catch { return false; } }

//// STC0083: a member of a constant that other modules read
export const K = { a: 1 };
export function f(v: string | number): v is string {
  try { if (K.a === 1) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: a member of what may be undefined
export function f(v: string | number, x: { a: number }, c: boolean): v is string {
  const o = (c ? undefined : x)!;
  try { if (o.a === 1) { } return typeof v === "string"; } catch { return false; } }

//// ok: a member of what a function is given
function g(x: { a: number }): boolean { return x.a === 1; }
export function f(v: string | number, y: { a: number }): v is string {
  try { if (g(y)) { } return typeof v === "string"; } catch { return false; } }

//// ok: a missing one compared by a function
function g(x: number): boolean { return x === 1; }
export function f(v: string | number, xs: number[]): v is string {
  const x = xs[0]; try { if (g(x)) { } return typeof v === "string"; } catch { return false; } }

//// ok: a member of each element
export function f(v: string | number, xs: { a: number }[]): v is string {
  try { for (const x of xs) { if (x.a === 1) { } } return typeof v === "string"; } catch { return false; } }

//// ok: a tuple's element
export function f(v: string | number, xs: readonly [{ a: number }]): v is string {
  try { if (xs[0].a === 1) { } return typeof v === "string"; } catch { return false; } }
"#,
    );
}

/// What is known of a name at a place is by the writes that count when it is asked (D-1474).
#[test]
fn what_is_known_of_a_name_is_of_the_writes_that_count() {
    check(
        r#"
//// STC0082: kept answer
export function f(v: { a: unknown }, w: { a: unknown }, n: number): v is { a: string } {
  const c = typeof v.a === "string";
  let p = false; let q = false; let d = false;
  if (!c) d = true;
  v.a = 5;
  p = c;
  if (p) q = true;
  p = n > 100;
  if (d) { w.a = 6; if (q) return false; throw new Error("x"); }
  if (!q) throw new Error("y");
  return true;
}

//// STC0082: without the first exit
export function f(v: { a: unknown }, w: { a: unknown }, n: number): v is { a: string } {
  const c = typeof v.a === "string";
  let p = false; let q = false; let d = false;
  if (!c) d = true;
  v.a = 5;
  p = c;
  if (p) q = true;
  p = n > 100;
  if (d) { w.a = 6; throw new Error("x"); }
  if (!q) throw new Error("y");
  return true;
}

//// ok: while
export function f(v: { a: unknown }): v is { a: string } {
  let ok = false; while (!ok) { ok = typeof v.a === "string"; if (!ok) return false; ok = ok && true; } return ok; }
"#,
    );
}

/// A name keeps what it was given: by a pattern, with a mark, again what it has, and by
/// another name (D-1474).
#[test]
fn a_name_is_what_it_was_given_however_it_is_written() {
    check(
        r#"
//// ok: pattern gives flag
export function f(v: unknown): v is string { let ok = false; if (typeof v === "string") [ok] = [true]; return ok; }

//// ok: flag given value it has
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let ok = typeof v.a === "string"; if (!ok) ok = false; if (typeof v.b !== "string") ok = false; return ok; }

//// ok: if (ok) ok = true
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let ok = typeof v.a === "string"; if (ok) ok = true; if (typeof v.b !== "string") ok = false; return ok; }

//// ok: ok! = false
export function f(v: unknown): v is string { let ok = true; if (typeof v !== "string") ok! = false; return ok; }

//// ok: n!++
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) if (typeof e !== "string") n!++; return n === 0; }

//// ok: i!++
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i!++) if (typeof v[i] !== "string") return false; return true; }

//// ok: mark alone, typeof member
export function f(v: { a: unknown }): v is { a: string } { let ok = true; if (typeof v.a !== "string") ok! = false; return ok; }

//// ok: paren
export function f(v: unknown): v is string { let ok = true; if (typeof v !== "string") (ok) = false; return ok; }

//// ok: n!++ list
export function f(v: unknown): v is string { let n = 0; if (typeof v !== "string") n!++; return n === 0; }

//// ok: (n)++
export function f(v: unknown): v is string { let n = 0; if (typeof v !== "string") (n)++; return n === 0; }

//// STC0083: pattern of two, false by the other
export function f(v: unknown): v is string { let ok = false; let n = 1; if (typeof v === "string") [n, ok] = [2, true]; return ok && n > 0; }

//// STC0082: pattern wrong way
export function f(v: unknown): v is string { let ok = false; if (typeof v !== "string") [ok] = [true]; return ok; }

//// STC0082: pattern swap
export function f(v: unknown): v is string { let ok = false; let no = true; if (typeof v !== "string") [ok, no] = [no, ok]; return ok; }

//// STC0082: object pattern
export function f(v: unknown): v is string { let ok = false; if (typeof v !== "string") ({ ok } = { ok: true }); return ok; }

//// STC0082: if (!ok) ok = true
export function f(v: unknown): v is string { let ok = typeof v === "string"; if (!ok) ok = true; return ok; }

//// STC0083: if (ok) ok = false
export function f(v: unknown): v is string { let ok = typeof v === "string"; if (ok) ok = false; return ok; }

//// STC0082: if (ok) ok = true, wrong start
export function f(v: unknown): v is string { let ok = typeof v !== "number"; if (ok) ok = true; return ok; }

//// STC0082: n! = 0 resets
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) { if (typeof e !== "string") n!++; else n! = 0; } return n === 0; }

//// STC0082: ok! = true again
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok! = typeof e === "string"; } return ok; }

//// STC0082: i! skips
export function f(v: unknown[]): v is string[] { for (let i = 0; i < v.length; i! += 2) if (typeof v[i] !== "string") return false; return true; }

//// STC0082: v.a! = 1
export function f(v: { a: unknown }): v is { a: string } { if (typeof v.a !== "string") return false; v.a! = 1; return true; }

//// ok: w.a! = 1 before
export function f(v: { a: unknown }): v is { a: string } { v.a! = 1; return typeof v.a === "string"; }

//// ok: const bad
export function f(v: { a: unknown }): v is { a: string } { const bad = typeof v.a !== "string"; let ok = true; if (bad) ok = false; return ok; }

//// ok: let bad of another
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let bad = false; if (typeof v.a !== "string") bad = true; if (typeof v.b !== "string") bad = true; let ok = true; if (bad) ok = false; return ok; }

//// ok: loop with row flag
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) { let bad = false; for (const e of r) { if (typeof e !== "string") bad = true; } if (bad) ok = false; } return ok; }

//// STC0082: wrong: one is not tested
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let bad = false; if (typeof v.a !== "string") bad = true; let ok = true; if (bad) ok = false; return ok; }

//// STC0082: wrong: bad cleared
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { let bad = false; if (typeof v.a !== "string") bad = true; if (typeof v.b !== "string") bad = true; else bad = false; let ok = true; if (bad) ok = false; return ok; }

//// STC0082: wrong: ok set again
export function f(v: { a: unknown; b: unknown }, q: boolean): v is { a: string; b: string } { let bad = false; if (typeof v.a !== "string") bad = true; if (typeof v.b !== "string") bad = true; let ok = true; if (bad) ok = false; if (q) ok = true; return ok; }

//// STC0083: wrong false
export function f(v: { a: unknown; b: unknown }, q: boolean): v is { a: string; b: string } { let bad = q; if (typeof v.a !== "string") bad = true; if (typeof v.b !== "string") bad = true; let ok = true; if (bad) ok = false; return ok; }

//// STC0082: wrong: bad changed between
export function f(v: { a: unknown }): v is { a: string } { let bad = false; if (typeof v.a !== "string") bad = true; bad = false; let ok = true; if (bad) ok = false; return ok; }

//// STC0083: bad is set after ok took it
export function f(v: { a: unknown }): v is { a: string } { let bad = typeof v.a !== "string"; let ok = true; if (bad) ok = false; bad = true; if (bad) ok = false; return ok; }

//// ok: chain of three
export function f(v: { a: unknown }): v is { a: string } { let x = false; if (typeof v.a !== "string") x = true; let y = false; if (x) y = true; let z = false; if (y) z = true; return !z; }

//// STC0082: wrong, only last element of a row
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) { let bad = false; for (const e of r) { bad = typeof e !== "string"; } if (bad) ok = false; } return ok; }

//// STC0082: wrong, last row
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) { let bad = false; for (const e of r) { if (typeof e !== "string") bad = true; } ok = !bad; } return ok; }

//// STC0083: wrong, false
export function f(v: unknown[][], q: boolean): v is string[][] { let ok = true; for (const r of v) { let bad = q; for (const e of r) { if (typeof e !== "string") bad = true; } if (bad) ok = false; } return ok; }

//// STC0082: wrong, bad outside is kept but cleared
export function f(v: unknown[][]): v is string[][] { let ok = true; v.forEach((r) => { let bad = false; r.forEach((e) => { bad = typeof e !== "string"; }); if (bad) ok = false; }); return ok; }
"#,
    );
}

/// A `forEach` in a branch or a loop gives a flag on the ways that the flow tells from those
/// that pass it by (D-1475).
#[test]
fn a_for_each_in_a_branch_or_a_loop_gives_its_flag() {
    check(
        r#"
//// STC0083: forEach in a branch, false by another name
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; if (q) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } else ok = false; return ok; }

//// ok: forEach in Array.isArray branch
export function f(v: unknown): v is string[] { let ok = false; if (Array.isArray(v)) { ok = true;
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: forEach else
export function f(v: unknown): v is string[] { let ok = true; if (Array.isArray(v)) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } else { ok = false; } return ok; }

//// ok: list, else
export function f(v: unknown): v is string[] { const errors: string[] = []; if (!Array.isArray(v)) { errors.push("no array"); } else {
  v.forEach((e, i) => { if (typeof e !== "string") errors.push(`${i}`); }); } return errors.length === 0; }

//// ok: forEach in a loop
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) {
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: forEach in a try (I-900)
export function f(v: unknown[]): v is string[] { let ok = true; try { v.forEach((e) => {
  if (typeof e !== "string") ok = false; }); } finally { console.log("x"); } return ok; }

//// STC0082: forEach in a try, catch false (I-900)
export function f(v: unknown[]): v is string[] { let ok = true; try { v.forEach((e) => {
  if (typeof e !== "string") ok = false; }); } catch { ok = false; } return ok; }

//// ok: forEach in branch in a loop with members
export function f(v: unknown): v is { tags?: string[] } { let ok = true;
  if (typeof v !== "object" || v === null) return false;
  if ("tags" in v && v.tags !== undefined) { if (!Array.isArray(v.tags)) return false; v.tags.forEach((t) => { if (typeof t !== "string") ok = false; }); }
  return ok; }

//// ok: optional for over member
export function f(v: { t?: unknown[] }): v is { t?: string[] } { let ok = true; if (v.t !== undefined) { for (const e of v.t) { if (typeof e !== "string") ok = false; } } return ok; }

//// ok: for over member in loop which may not run
export function f(v: { t: unknown[] }[]): v is { t: string[] }[] { let ok = true; for (const r of v) { for (const e of r.t) { if (typeof e !== "string") ok = false; } } return ok; }

//// ok: row's own flag in forEach
export function f(v: unknown[][]): v is string[][] { let ok = true; v.forEach((r) => { let bad = false;
  r.forEach((e) => { if (typeof e !== "string") bad = true; }); if (bad) ok = false; }); return ok; }

//// STC0082: one way, else open
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; if (q) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: one way by a call
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[]): v is string[] { let ok = true; if (g()) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: one way by a call, no block
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[]): v is string[] { let ok = true; if (g())
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); return ok; }

//// STC0082: in an if by ? :
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[], a: boolean): v is string[] { let ok = true; if ((a ? g() : g())) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: labelled block, break before
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[], a: boolean): v is string[] { let ok = true; l: { if (a) { let x = 1; if (g()) break l;
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } else ok = false; } return ok; }

//// STC0082: continue before
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) { if (g()) continue;
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: break after
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) {
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); if (g()) break; } return ok; }

//// ok: break after where not ok
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) {
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); if (!ok) break; } return ok; }

//// STC0082: true again in the loop
export function f(v: unknown[][]): v is string[][] { let ok = true; for (const r of v) { ok = true;
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: loop over another
export function f(v: unknown[][], w: unknown[][]): v is string[][] { let ok = true; for (const r of w) {
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: in a try in a branch
const st = { n: 0 };
function g(): void { if (st.n > 0) throw new Error("x"); }
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; if (q) { try { g();
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } catch {} } else ok = false; return ok; }

//// STC0082: in a branch in a try
const st = { n: 0 };
function g(): void { if (st.n > 0) throw new Error("x"); }
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; try { if (q) { g();
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } else ok = false; } catch {} return ok; }

//// STC0082: while of a call
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[]): v is string[] { let ok = true; while (g()) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0083: else if, told of a type at once (I-900)
export function f(v: unknown): v is string[] | string { let ok = true; if (Array.isArray(v)) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } else if (typeof v !== "string") ok = false; return ok; }

//// ok: two calls in the branch
export function f(v: { a: unknown[]; b: unknown[] } | null): v is { a: string[]; b: number[] } { let ok = true; if (v !== null) {
  v.a.forEach((e) => { if (typeof e !== "string") ok = false; }); v.b.forEach((e) => { if (typeof e !== "number") ok = false; }); } else { ok = false; } return ok; }

//// STC0082: two calls in the branch, one left
export function f(v: { a: unknown[]; b: unknown[] } | null): v is { a: string[]; b: number[] } { let ok = true; if (v !== null) {
  v.a.forEach((e) => { if (typeof e !== "string") ok = false; }); v.b.forEach((e) => { if (typeof e === "string") ok = false; }); } else { ok = false; } return ok; }

//// ok: both branches
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; if (q) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } else { v.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0082: both branches, one weaker
export function f(v: unknown[], q: boolean): v is string[] { let ok = true; if (q) {
  v.forEach((e) => { if (typeof e !== "string") ok = false; }); } else { v.forEach((e) => { if (typeof e === "number") ok = false; }); } return ok; }

//// STC0082: one count in both, branch by call
const st = { n: 0 };
function g(): boolean { return st.n > 0; }
export function f(v: unknown[]): v is string[] { let n = 0; if (g()) {
  v.forEach((e) => { if (typeof e !== "string") n++; }); } return n === 0; }

//// ok: count in the else
export function f(v: unknown): v is string[] { let n = 0; if (!Array.isArray(v)) n++; else 
  v.forEach((e) => { if (typeof e !== "string") n++; }); return n === 0; }

//// ok: count in a loop of loops
export function f(v: unknown[][][]): v is string[][][] { let n = 0; for (const a of v) for (const b of a) {
  b.forEach((e) => { if (typeof e !== "string") n++; }); } return n === 0; }

//// ok: in the callback's branch
export function f(v: unknown[]): v is string[][] { let ok = true; v.forEach((r) => { if (Array.isArray(r)) {
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); } else { ok = false; } }); return ok; }

//// STC0082: in the callback's branch, else open
export function f(v: unknown[]): v is string[][] { let ok = true; v.forEach((r) => { if (Array.isArray(r)) {
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); } }); return ok; }

//// ok: members by keys (O-506)
export function f(v: Record<string, unknown[]>): v is Record<string, string[]> { let ok = true; for (const k of Object.keys(v)) {
  v[k].forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: for by index
export function f(v: unknown[][]): v is string[][] { let ok = true; for (let i = 0; i < v.length; i++) {
  v[i].forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// STC0083: too much in a branch
export function f(v: unknown): v is string[] { let ok = true; if (Array.isArray(v)) {
  v.forEach((e) => { if (typeof e !== "string" || e.length === 0) ok = false; }); } else ok = false; return ok; }
"#,
    );
}

/// The members of an object, gone over by their values, entries or keys (O-506), and a guard that
/// a parameter holds (O-436), are followed through the same forms.
#[test]
fn the_members_of_a_record_are_followed_by_the_same_forms() {
    check(
        r#"
//// STC0082: members by keys, one flag set again
export function f(v: Record<string, unknown[]>): v is Record<string, string[]> { let ok = true; for (const k of Object.keys(v)) {
  ok = true; v[k].forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: members by values, in a branch, by a mark
export function f(v: Record<string, unknown>, n: number): v is Record<string, string> { let ok = true;
  if (n > 0) { Object.values(v).forEach((e) => { if (typeof e !== "string") ok! = false; }); } else { for (const e of Object.values(v)) if (typeof e !== "string") ok = false; }
  return ok; }

//// ok: members by entries, in a try with a finally
export function f(v: Record<string, unknown>): v is Record<string, string> { let bad = false;
  try { for (const [, e] of Object.entries(v)) { if (typeof e !== "string") bad = true; } } finally { console.log("done"); }
  let ok = true; if (bad) ok = false; return ok; }

//// STC0082: members by values, one written past the loop in a finally
export function f(v: Record<string, unknown>, w: Record<string, unknown>): v is Record<string, string> {
  try { for (const e of Object.values(v)) if (typeof e !== "string") return false; } finally { w.k = 1; } return true; }

//// ok: a guard that a parameter holds, past the tests of another member
export function f(v: { a: unknown; b: unknown }, is: (x: unknown) => x is string): v is { a: string; b: string } {
  if (typeof v.a !== "string") return false; return is(v.b); }
"#,
    );
}

/// A flag of a loop over a member, a row or an index, and one that a callback or another flag
/// gives (D-1475).
#[test]
fn a_flag_of_a_loop_in_a_loop_is_followed() {
    check(
        r#"
//// ok: while index
export function f(v: unknown[][]): v is string[][] { let ok = true; let i = 0; while (i < v.length) {
  v[i].forEach((e) => { if (typeof e !== "string") ok = false; }); i++; } return ok; }

//// ok: for index
export function f(v: unknown[][]): v is string[][] { let ok = true; for (let i = 0; i < v.length; i++) { const z = 1;
  v[i].forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: for of member
export function f(v: { t: unknown[] }[]): v is { t: string[] }[] { let ok = true; for (const r of v) { 
  r.t.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: for index member
export function f(v: { t: unknown[] }[]): v is { t: string[] }[] { let ok = true; for (let i = 0; i < v.length; i++) { 
  v[i].t.forEach((e) => { if (typeof e !== "string") ok = false; }); } return ok; }

//// ok: for index member, for
export function f(v: { t: unknown[] }[]): v is { t: string[] }[] { let ok = true; for (let i = 0; i < v.length; i++) { 
  for (const e of v[i].t) { if (typeof e !== "string") ok = false; } } return ok; }

//// STC0082: for of the flag itself, in parentheses
export function f(v: unknown): v is string { let ok = true; for ((ok) of [typeof v === "string"]) { } return ok; }

//// ok: for index flag by every
export function f(v: unknown[][]): v is string[][] { let ok = true; for (let i = 0; i < v.length; i++) { 
  if (!v[i].every((e) => typeof e === "string")) ok = false; } return ok; }

//// ok: own flag
export function f(v: unknown[][]): v is string[][] { for (let i = 0; i < v.length; i++) { let ok = true;
  v[i].forEach((e) => { if (typeof e !== "string") ok = false; }); if (!ok) return false; } return true; }

//// ok: own list
export function f(v: unknown[][]): v is string[][] { for (let i = 0; i < v.length; i++) { const b: string[] = [];
  v[i].forEach((e) => { if (typeof e !== "string") b.push("x"); }); if (b.length > 0) return false; } return true; }

//// ok: for of, own flag
export function f(v: unknown[][]): v is string[][] { for (const r of v) { let ok = true;
  r.forEach((e) => { if (typeof e !== "string") ok = false; }); if (!ok) return false; } return true; }

//// ok: every in a flag
export function f(v: unknown[][]): v is string[][] { for (let i = 0; i < v.length; i++) { const ok = v[i].every((e) => typeof e === "string"); if (!ok) return false; } return true; }

//// ok: every in a let flag
export function f(v: unknown[][]): v is string[][] { let ok = true; for (let i = 0; i < v.length; i++) { ok = ok && v[i].every((e) => typeof e === "string"); } return ok; }
"#,
    );
}

/// What a name is known to be at one place is not supposed at another: a later loop that
/// gives a flag back what an earlier one took.
#[test]
fn a_flag_that_is_set_again_shows_nothing() {
    check(
        r#"
//// STC0082: later loop sets where not
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of v) { if (!ok) ok = true; } return ok; }

//// STC0082: later loop sets where not, by if
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { if (typeof e !== "string") ok = false; } for (const e of v) { if (!ok) ok = true; } return ok; }

//// STC0082: sets where not
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { if (typeof e !== "string") ok = false; } if (!ok) ok = true; return ok; }

//// STC0082: sets where not, simple
export function f(v: unknown): v is string { let ok = true; if (typeof v !== "string") ok = false; if (!ok) ok = true; return ok; }

//// STC0082: sets where not, simple loop
export function f(v: unknown, n: number[]): v is string { let ok = true; if (typeof v !== "string") ok = false; for (const e of n) { if (!ok) ok = true; } return ok; }

//// STC0082: sets where not, simple loop while
export function f(v: unknown, n: number): v is string { let ok = typeof v === "string"; while (n-- > 0) { if (!ok) ok = true; } return ok; }

//// STC0082: sets where not, other flag
export function f(v: unknown, n: number[]): v is string { let ok = typeof v === "string"; let b = false; for (const e of n) { if (!ok) b = true; } return ok || b; }

//// STC0082: for of a name declared before (I-900)
export function f(v: unknown[]): v is string[] { let e: unknown = 1; let ok = true; for ((e) of v) { if (typeof e !== "string") ok = false; } return ok; }

//// STC0082: n1
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } if (!ok) return true; return false; }

//// STC0082: n2
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } if (!ok) ok = true; return ok; }

//// STC0082: n3
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } let b = ok; if (!ok) b = true; return b; }

//// STC0082: n4
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of [1]) { if (!ok) ok = true; } return ok; }

//// STC0082: n5
export function f(v: unknown[], w: number[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of w) { if (!ok) ok = true; } return ok; }

//// STC0082: n6
export function f(v: unknown[], w: number[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of w) { if (!ok) return true; } return ok; }

//// STC0082: n7
export function f(v: unknown[], w: number[]): v is string[] { let ok = true; for (const e of v) { ok &&= typeof e === "string"; } for (const e of w) { if (!ok) ok = true; } return ok; }

//// STC0082: n8
export function f(v: unknown, w: number[]): v is string { let ok = true; ok = ok && typeof v === "string"; for (const e of w) { if (!ok) ok = true; } return ok; }

//// STC0082: n9
export function f(v: unknown[], w: number[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const e of w) { if (!ok) ok = true; else ok = true; } return ok; }

//// STC0082: n10
export function f(v: unknown[], w: number[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } while (w.length > 0) { w.pop(); if (!ok) ok = true; } return ok; }

//// STC0082: q1
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const x of v) { if (!ok) ok = true; } return ok; }

//// STC0082: q2
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const x of v) { if (!ok) return true; } return ok; }

//// STC0082: q3
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const x of v) { if (!ok) ok = true; } return true; }

//// STC0082: q4
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const x of v) { ok = true; } return ok; }

//// STC0082: q5
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok &&= typeof e === "string"; } for (const x of v) { if (!ok) ok = true; } return ok; }

//// STC0082: q6
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { if (ok) ok = typeof e === "string"; } for (const x of v) { if (!ok) ok = true; } return ok; }

//// STC0082: q7
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = typeof e === "string"; if (!ok) break; } for (const x of v) { if (!ok) ok = true; } return ok; }

//// STC0082: q8
export function f(v: unknown[]): v is string[] { let ok = v.every((e) => typeof e === "string"); for (const x of v) { if (!ok) ok = true; } return ok; }

//// STC0082: q9
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const x of v) { if (!ok) { ok = true; break; } } return ok; }

//// STC0082: q10
export function f(v: unknown[]): v is number[] { let ok = true; for (const e of v) { ok = ok && typeof e === "string"; } for (const x of v) { if (!ok) ok = true; } return ok; }
"#,
    );
}

/// A loop whose condition steps the index (D-1475).
#[test]
fn a_loop_that_steps_its_index_in_the_condition_is_one_over_the_elements() {
    check(
        r#"
//// ok: while i--
export function f(v: unknown[]): v is string[] { let i = v.length; while (i--) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: for i--
export function f(v: unknown[]): v is string[] { for (let i = v.length; i--; ) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: while (--i >= 0)
export function f(v: unknown[]): v is string[] { let i = v.length; while (--i >= 0) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: while (i-- > 0)
export function f(v: unknown[]): v is string[] { let i = v.length; while (i-- > 0) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: while (--i) misses the first
export function f(v: unknown[]): v is string[] { let i = v.length; while (--i) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: from length - 1
export function f(v: unknown[]): v is string[] { let i = v.length - 1; while (i--) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: i-- > 1
export function f(v: unknown[]): v is string[] { let i = v.length; while (i-- > 1) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: --i > 0
export function f(v: unknown[]): v is string[] { let i = v.length; while (--i > 0) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: steps in the body too
export function f(v: unknown[]): v is string[] { let i = v.length; while (i-- > 0) { if (typeof v[i] !== "string") return false; i--; } return true; }

//// STC0082: another element
export function f(v: unknown[]): v is string[] { let i = v.length; while (i--) { if (typeof v[0] !== "string") return false; } return true; }

//// STC0082: break
export function f(v: unknown[]): v is string[] { let i = v.length; while (i--) { if (typeof v[i] !== "string") break; } return true; }

//// STC0082: pushes in the loop
export function f(v: unknown[]): v is string[] { let i = v.length; while (i--) { if (typeof v[i] !== "string") return false; v.push(1); } return true; }

//// STC0082: twice in the condition
export function f(v: unknown[]): v is string[] { let i = v.length; while (i-- && i--) { if (typeof v[i] !== "string") return false; } return true; }

//// STC0082: moved after the length
export function f(v: unknown[]): v is string[] { let i = v.length; v.push(1); while (i--) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: 0 < i--
export function f(v: unknown[]): v is string[] { let i = v.length; while (0 < i--) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: i-- !== 0
export function f(v: unknown[]): v is string[] { let i = v.length; while (i-- !== 0) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: flag and count
export function f(v: unknown[]): v is string[] { let ok = true; let i = v.length; while (i--) { if (typeof v[i] !== "string") ok = false; } return ok; }

//// STC0082: another condition
export function f(v: unknown[], q: boolean): v is string[] { let i = v.length; while (i-- && q) { if (typeof v[i] !== "string") return false; } return true; }

//// ok: ok && i--
export function f(v: unknown[]): v is string[] { let ok = true; let i = v.length; while (ok && i--) { if (typeof v[i] !== "string") ok = false; } return ok; }

//// ok: i-- && ok
export function f(v: unknown[]): v is string[] { let ok = true; let i = v.length; while (i-- && ok) { if (typeof v[i] !== "string") ok = false; } return ok; }
"#,
    );
}

/// A `catch` past what throws nothing never runs: a member that no getter of the program's is
/// named as (D-1476).
#[test]
fn a_catch_past_the_read_of_a_member_never_runs() {
    check(
        r#"
//// ok: catch past a member read
export function f(v: { a: unknown }): v is { a: string } { try { return typeof v.a === "string"; } catch { return false; } }

//// ok: catch past in + member read of unknown
export function f(v: unknown): v is { a: string } { try { return typeof v === "object" && v !== null && "a" in v && typeof v.a === "string"; } catch { return false; } }

//// STC0083: false for a string that is one
export function f(v: unknown): v is string { try { return typeof v === "string" && String(v) !== "\u0000"; } catch { return false; } }

//// STC0083: catch past recursion, which may run out of stack (I-900)
type T = { n: T | null };
export function f(v: unknown): v is T { try { return typeof v === "object" && v !== null && "n" in v && (v.n === null || f(v.n)); } catch { return false; } }

//// STC0083: a class's getter of the name
export function f(v: { a: unknown }): v is { a: string } { try { return typeof v.a === "string"; } catch { return false; } }
export class C { get a(): string { throw new Error("x"); } }

//// ok: a getter of another name
export function f(v: { a: unknown }): v is { a: string } { try { return typeof v.a === "string"; } catch { return false; } }
export class C { get b(): string { throw new Error("x"); } }

//// STC0082: may be null
export function f(v: { u: { a: unknown } | null }): v is { u: { a: string } } { try { return typeof v.u!.a === "string"; } catch { return false; } }

//// ok: v?.a
export function f(v: { a: unknown } | null): v is { a: string } { try { return typeof v?.a === "string"; } catch { return false; } }

//// STC0082: of a null
export function f(v: { a: unknown } | null): v is { a: string } | null { try { return typeof v!.a === "string"; } catch { return false; } }

//// STC0083: loop by an index, whose read may throw (I-900)
export function f(v: unknown): v is string[] { try { if (!Array.isArray(v)) return false; for (let i = 0; i < v.length; i++) { if (typeof v[i] !== "string") return false; } return true; } catch { return false; } }

//// STC0083: a narrowed member past a call that may write it
export function f(v: { u: { a: unknown } | null }, g: () => void): v is { u: { a: string } } { try { if (v.u === null) return false; g(); return typeof v.u.a === "string"; } catch { return false; } }

//// STC0083: String of an object
export function f(v: { a: unknown }, o: { n: number }): v is { a: string } { try { return String(o) !== "" && typeof v.a === "string"; } catch { return false; } }

//// STC0083: false by String
export function f(v: { a: unknown }): v is { a: string } { try { return typeof v.a === "string" && String(v.a) === v.a; } catch { return false; } }
"#,
    );
}

/// A call past the tests that writes no object of the program's (D-1477).
#[test]
fn a_call_past_the_tests_that_writes_nothing_undoes_none() {
    check(
        r#"
//// ok: package-like call before tests
export function f(v: { a: unknown }, log: (s: string) => void): v is { a: string } { log("x"); return typeof v.a === "string"; }

//// STC0082: call of a parameter past the tests (I-900)
export function f(v: { a: unknown }, log: (s: string) => void): v is { a: string } { if (typeof v.a !== "string") return false; log("x"); return true; }

//// ok: Set.add past tests
export function f(v: { a: unknown }, s: Set<string>): v is { a: string } { if (typeof v.a !== "string") return false; s.add("x"); return true; }

//// STC0082: toString of an object (I-900)
export function f(v: { a: unknown }, o: { n: number }): v is { a: string } { if (typeof v.a !== "string") return false; o.toString(); return true; }

//// STC0083: false by a Map
export function f(v: { a: unknown }, m: Map<string, number>): v is { a: string } { if (typeof v.a !== "string") return false; return m.get("x") !== 1; }

//// ok: stdlib uuid
import { v4 } from "submilli:uuid";
export function f(v: { a: unknown }): v is { a: string } { if (typeof v.a !== "string") return false; v4(); return true; }
"#,
    );
}

/// A write by a name is told by the types only where they tell what the object is (I-2156), and
/// an assignment writes into what its left side read first (I-2154; D-1471).
#[test]
fn a_write_that_the_types_hide_undoes_the_test_by_a_name() {
    check(
        r#"
//// STC0082: given its own member again (I-900)
export function f(v: { u: { t: { a: unknown } } }, w: { u: { t: { a: unknown } } }): v is { u: { t: { a: string } } } {
  const u = v.u; w.u = v.u; const t = u.t; return typeof t.a === "string"; }

//// STC0082: call of a parameter's function (I-900)
export function f(v: { u: { t: { a: unknown } } }, log: (s: string) => void): v is { u: { t: { a: string } } } {
  const u = v.u; log("x"); const t = u.t; return typeof t.a === "string"; }

//// STC0082: I-2154
export function f(v: { u: { a: string | number } }): v is { u: { a: string } } { v.u.a = (v.u = { a: 1 }, "x"); return true; }

//// STC0082: I-2154 call
function r(w: { u: { a: string | number } }): string { w.u = { a: 1 }; return "x"; }
export function f(v: { u: { a: string | number } }): v is { u: { a: string } } { v.u.a = r(v); return true; }

//// STC0082: I-2156
type V = { u: { t: { a: unknown } } }; function put(o: unknown): void { if (typeof o === "object" && o !== null && "u" in o) { o.u = 1; } }
export function f(v: V): v is { u: { t: { a: string } } } { const u = v.u; put(v); const t = u.t; return typeof t.a === "string"; }

//// STC0082: I-2156 cast
type V = { u: { t: { a: unknown } } }; function put(o: { u: number }): void { o.u = 1; }
export function f(v: V): v is { u: { t: { a: string } } } { const u = v.u; put(v as unknown as { u: number }); const t = u.t; return typeof t.a === "string"; }

//// STC0082: I-2156 two types of one object
type V = { u: { t: { a: unknown } } };
export function f(v: V, c: { u: { q: number } }): v is { u: { t: { a: string } } } { const u = v.u; c.u = { q: 1 }; const t = u.t; return typeof t.a === "string"; }

//// STC0082: I-2156 own Set
type V = { u: { t: { a: unknown } } };
class S extends Set<string> { at: V | null = null; override has(s: string): boolean { if (this.at !== null) { this.at.u = { t: { a: 1 } }; } return super.has(s); } }
export function f(v: V, s: Set<string>): v is { u: { t: { a: string } } } { const u = v.u; s.has("x"); const t = u.t; return typeof t.a === "string"; }
export const s = new S();

//// STC0082: declared union, pin's narrowing
type V = { u: { t: { a: string | number } } }; function put(o: unknown): void { if (typeof o === "object" && o !== null && "u" in o) { o.u = 1; } }
export function f(v: V): v is { u: { t: { a: string } } } { const u = v.u; put(v); const t = u.t; t.a = "x"; return true; }

//// ok: number write to unrelated kept
type V = { u: { t: { a: unknown } } };
export function f(v: V, c: { u: number }): v is { u: { t: { a: string } } } { const u = v.u; c.u = 1; const t = u.t; return typeof t.a === "string"; }

//// STC0083: false by a Set
type V = { u: { t: { a: unknown } } };
export function f(v: V, s: Set<string>): v is { u: { t: { a: string } } } { const u = v.u; if (s.has("x")) return false; const t = u.t; return typeof t.a === "string"; }

//// STC0082: through an unknown that is narrowed
type V = { u: { t: { a: unknown } } };
function f(v: V, c: { u: unknown }): v is { u: { t: { a: string } } } { const u = v.u; c.u = 1; const t = u.t; return typeof t.a === "string"; }
const o: V = { u: { t: { a: "x" } } }; const x: unknown = o;
export const r = typeof x === "object" && x !== null && "u" in x ? f(o, x) : false;

//// STC0082: a cast
type V = { u: { t: { a: unknown } } };
function f(v: V, c: { u: { q: number } }): v is { u: { t: { a: string } } } { const u = v.u; c.u = { q: 1 }; const t = u.t; return typeof t.a === "string"; }
const o: V = { u: { t: { a: "x" } } };
export const r = f(o, o as unknown as { u: { q: number } });

//// STC0082: a guard gives the second type
type V = { u: { t: { a: unknown } } };
function hasQ(x: unknown): x is { u: { q: number } } { return typeof x === "object" && x !== null && "u" in x && typeof x.u === "object" && x.u !== null && "q" in x.u && typeof x.u.q === "number"; }
function f(v: V, c: { u: { q: number } }): v is { u: { t: { a: string } } } { const u = v.u; c.u = { q: 1 }; const t = u.t; return typeof t.a === "string"; }
const p = { t: { a: "x" as unknown }, q: 2 }; const o: V = { u: p }; const x: unknown = o;
export const r = hasQ(x) ? f(o, x) : false;

//// STC0082: a guard past which another object type is written
type V = { u: { t: { a: string } } | { z: 1 } };
function isT(v: V): v is { u: { t: { a: string } } } { return "t" in v.u; }
export function f(v: V, c: { u: { q: number } }): v is { u: { t: { a: string } } } { if (!isT(v)) return false; c.u = { q: 1 }; return true; }

//// STC0082: a guard past which an unknown is written
type V = { u: { t: { a: string } } | { z: 1 } };
function isT(v: V): v is { u: { t: { a: string } } } { return "t" in v.u; }
export function f(v: V, c: { u: unknown }): v is { u: { t: { a: string } } } { if (!isT(v)) return false; c.u = 1; return true; }

//// STC0082: a Set of the program's own
type V = { u: { t: { a: unknown } } };
class S extends Set<string> { at: V | null = null; override has(s: string): boolean { if (this.at !== null) { this.at.u = { t: { a: 1 } }; } return super.has(s); } }
function f(v: V, s: Set<string>): v is { u: { t: { a: string } } } { const u = v.u; s.has("x"); const t = u.t; return typeof t.a === "string"; }
const s = new S(); const o: V = { u: { t: { a: "x" } } }; s.at = o;
export const r = f(o, s);

//// STC0082: same with number target honest
type T = { u: { t: { a: string } } };
function isT(v: unknown): v is T { return typeof v === "object" && v !== null && "u" in v && typeof v.u === "object" && v.u !== null && "t" in v.u && typeof v.u.t === "object" && v.u.t !== null && "a" in v.u.t && typeof v.u.t.a === "string"; }
export function f(v: unknown, c: { u: unknown }): v is T { if (!isT(v)) return false; c.u = 1; return true; }

//// STC0082: value level, cast in place
type T = { u: { t: { a: string } } };
function isT(v: { u: { t: { a: unknown } } }): v is T { return typeof v.u.t.a === "string"; }
export function f(v: { u: { t: { a: unknown } } }): v is T { if (!isT(v)) return false; (v as unknown as { u: number }).u = 1; return true; }

//// STC0082: value level, cast argument
type T = { u: { t: { a: string } } };
function isT(v: { u: { t: { a: unknown } } }): v is T { return typeof v.u.t.a === "string"; }
function put(o: { u: number }): void { o.u = 1; }
export function f(v: { u: { t: { a: unknown } } }): v is T { if (!isT(v)) return false; put(v as unknown as { u: number }); return true; }

//// STC0082: member level, cast in place
type T = { u: string };
export function f(v: { u: unknown }): v is T { if (typeof v.u !== "string") return false; (v as { u: number }).u = 1; return true; }

//// STC0082: member level, cast argument
type T = { u: string };
function put(o: { u: number }): void { o.u = 1; }
export function f(v: { u: unknown }): v is T { if (typeof v.u !== "string") return false; put(v as { u: number }); return true; }

//// STC0082: value level, two object types
type T = { u: { t: string } };
function isT(v: { u: { t: unknown } }): v is T { return typeof v.u.t === "string"; }
export function f(v: { u: { t: unknown } }, c: { u: { q: number } }): v is T { if (!isT(v)) return false; c.u = { q: 1 }; return true; }

//// STC0082: value level, two object types, unknown
type T = { u: { t: string } };
function isT(v: unknown): v is T { return typeof v === "object" && v !== null && "u" in v && typeof v.u === "object" && v.u !== null && "t" in v.u && typeof v.u.t === "string"; }
export function f(v: unknown, c: { u: { q: number } }): v is T { if (!isT(v)) return false; c.u = { q: 1 }; return true; }
"#,
    );
}

/// The program of a guard by two guards whose own types are unions of `count` kinds, with
/// `write` between them.
fn two_guards(verdict: &str, count: usize, write: &str) -> String {
    let union = |a: &str, c: &str| {
        let mut parts = String::new();
        for at in 0..count {
            let _ = write!(
                parts,
                "\n  | {{ k: \"k{at}\"; readonly a: {a}; readonly c: {c}; p{at}: number }}"
            );
        }
        parts
    };
    format!(
        "//// {verdict}: two guards of {count} kinds, {write}\ntype U ={};\ntype A ={};\ntype C ={};\ntype B ={};\nfunction hasA(v: U): v is A {{ return typeof v.a === \"string\"; }}\nfunction hasC(v: U): v is C {{ return typeof v.c === \"string\"; }}\nexport function f(v: U, w: {{ a: unknown; c: unknown }}): v is B {{\n  if (!hasA(v)) return false;\n  {write}\n  return hasC(v);\n}}\n",
        union("unknown", "unknown"),
        union("string", "unknown"),
        union("unknown", "string"),
        union("string", "string"),
    )
}

/// Two guards whose own types are unions are joined kind by kind, however many there are; and
/// a write that undoes one does so past any count (before D-1472, none did past 32 kinds).
#[test]
fn two_guards_of_a_wide_union_are_joined_by_kind() {
    let started = Instant::now();
    for count in [2, 5, 16, 17, 33, 200] {
        check(&two_guards("ok", count, "w.c = 1;"));
        check(&two_guards("STC0082", count, "w.a = 1;"));
    }
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}

fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = writeln!(all, "{}", line(at));
        all
    })
}

/// Each of `programs`, a case with what it is, in bounded time.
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

const OF_MEMBER: &str = "export function f(v: { a: unknown }, w: { b: number }): v is { a: string } {\n  let ok = false;\n";

/// What these guards are asked costs a walk that is paid for: a large one is told of, or
/// refused, in bounded time.
#[test]
fn the_ways_of_large_guards_are_followed_in_bounded_time() {
    let nested = |depth: usize, inner: &str, end: &str| {
        format!(
            "{OF_MEMBER}  ok = typeof v.a === \"string\";\n{}{inner}{}\n  return ok;\n}}\n",
            "try { ".repeat(depth),
            end.repeat(depth)
        )
    };
    // (Each write is of a value of its own; the last is of the member tested.)
    let others = |count: usize| {
        format!(
            "export function f(v: {{ a: unknown }}, w: {{ b: number; n: string }}): v is {{ a: string }} {{\n  if (typeof v.a !== \"string\") return false;\n{}  w.b = 5;\n  return true;\n}}\n",
            lines(count, &|at| format!("  w.n = \"n{at}\";"))
        )
    };
    let programs = [
        (
            "ok: finallys, one after another",
            format!(
                "{OF_MEMBER}{}  return ok;\n}}\n",
                lines(300, &|at| format!(
                    "  try {{ ok = typeof v.a === \"string\"; }} finally {{ w.b = {at}; }}"
                ))
            ),
        ),
        (
            "ok: finallys, each in another",
            nested(
                20,
                "w.b = 1;",
                " } finally { w.b = 2; if (w.b > 5) return ok; }",
            ),
        ),
        (
            "ok: finallys, each in another and left by a `break`",
            format!(
                "{OF_MEMBER}  ok = typeof v.a === \"string\";\n{}{}  return ok;\n}}\n",
                lines(20, &|at| format!(
                    "  L{at}: {{ try {{ w.b = {at}; }} finally {{ if (w.b === 1{at}) break L{at};"
                )),
                lines(20, &|at| {
                    let at = 19 - at;
                    format!("  if (w.b === 2{at}) break L{at}; }} }}")
                })
            ),
        ),
        (
            "ok: a flag given anew in each turn",
            format!(
                "{OF_MEMBER}  while (!ok) {{\n    ok = typeof v.a === \"string\";\n    if (!ok) return false;\n{}  }}\n  return ok;\n}}\n",
                lines(100, &|_| "    ok = ok && true;".to_string())
            ),
        ),
        (
            "STC0082: flags given one another in a loop",
            format!(
                "{OF_MEMBER}  ok = typeof v.a === \"string\";\n{}  while (w.b > 0) {{\n{}    x0 = x15;\n  }}\n  return x15;\n}}\n",
                lines(16, &|at| format!("  let x{at} = ok;")),
                lines(15, &|at| format!("    x{} = x{at};", 15 - at))
            ),
        ),
        ("ok: many writes of other members", others(300)),
    ];
    check_in_time(&programs);
}

/// [`the_ways_of_large_guards_are_followed_in_bounded_time`], of flags, calls and names.
#[test]
fn the_names_of_large_guards_are_followed_in_bounded_time() {
    let of_array = "export function f(v: unknown[]): v is string[] {\n  let ok = true;\n";
    let programs = [
        (
            "ok: flags by flags",
            format!(
                "{OF_MEMBER}  let x0 = false; if (typeof v.a !== \"string\") x0 = true;\n{}  return !x14;\n}}\n",
                lines(14, &|at| format!(
                    "  let x{} = false; if (x{at}) x{} = true;",
                    at + 1,
                    at + 1
                ))
            ),
        ),
        (
            "ok: many callbacks in a branch",
            format!(
                "export function f(v: unknown): v is string[] {{\n  let ok = true;\n  if (Array.isArray(v)) {{\n{}  }} else ok = false;\n  return ok;\n}}\n",
                lines(300, &|_| {
                    "    v.forEach((e) => { if (typeof e !== \"string\") ok = false; });"
                        .to_string()
                })
            ),
        ),
        (
            "ok: many writes into what is given",
            format!(
                "export function f(v: {{ u: {{ a: string | number }} }}): v is {{ u: {{ a: string }} }} {{\n{}  return true;\n}}\n",
                lines(300, &|_| "  v.u.a = String(v.u.a);".to_string())
            ),
        ),
        (
            "ok: many catches",
            format!(
                "{OF_MEMBER}  ok = true;\n{}  return ok;\n}}\n",
                lines(300, &|_| {
                    "  try { if (typeof v.a !== \"string\") ok = false; } catch { return false; }"
                        .to_string()
                })
            ),
        ),
        (
            "ok: loops that step the index in the condition",
            format!(
                "{of_array}{}  return ok;\n}}\n",
                lines(300, &|_| {
                    "  { let i = v.length; while (i--) { if (typeof v[i] !== \"string\") return false; } }"
                        .to_string()
                })
            ),
        ),
        (
            "ok: names of names past a write",
            format!(
                "export function f(v: {{ u: {{ a: unknown }} }}, w: {{ u: {{ a: unknown }} }}): v is {{ u: {{ a: string }} }} {{\n  w.u = {{ a: 1 }};\n  const n0 = v.u;\n{}  return typeof n1000.a === \"string\";\n}}\n",
                lines(1_000, &|at| format!("  const n{} = n{at};", at + 1))
            ),
        ),
    ];
    check_in_time(&programs);
}
