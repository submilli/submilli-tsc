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

use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};

/// Asserts the verdict of each of `cases`: `ok`, a program that compiles to
/// the `TypedAst`, or the one code of its errors.
fn check(cases: &str) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let mut wrong = Vec::new();
    for case in cases.split("//// ").skip(1) {
        let (head, source) = case.split_once('\n').expect("a program");
        let (wanted, _) = head.split_once(": ").expect("a verdict");
        let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
        assert!(pin.is_empty(), "{head}\n{source}\n{pin:#?}");
        let found = submilli_tsc::oracle::check_submilli(source, &request)
            .unwrap()
            .expect("no syntax error");
        let mut codes: Vec<String> = found.iter().map(|one| one.code.to_string()).collect();
        codes.dedup();
        if wanted == "ok" && codes.is_empty() {
            let (_, lowered) = common::typecheck_to_typed_ast(source, FileId(4));
            assert!(lowered.is_empty(), "{head}\n{source}\n{lowered:#?}");
        } else if codes != [wanted] {
            wrong.push(format!("{head}\n{source}{found:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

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

//// STC0082: the same past them
export function g(v: unknown, m: Map<string, number>): v is { a: string } { if (typeof v === "object" && v !== null && "a" in v && typeof v.a === "string") { m.has("x"); return true; } return false; }

//// ok: a method of any object before the tests
export function g(v: { a: unknown }): v is { a: string } { v.toString(); return typeof v.a === "string"; }

//// ok: a write of the member before its test
export function g(v: { a?: unknown }): v is { a: string } { if (v.a === undefined) v.a = "x"; return typeof v.a === "string"; }

//// STC0082: a guard held by a parameter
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

//// STC0082: an index signature by `Object.values`, which no proof follows
export function g(v: unknown): v is Record<string, string> { return typeof v === "object" && v !== null && Object.values(v).every((e) => typeof e === "string"); }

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

//// STC0083: of a member's test, which a getter of an object may throw from
export function g(v: { a: unknown }): v is { a: string } { try { return typeof v.a === "string"; } catch { return false; } }

//// STC0083: a name that is read before its declaration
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

//// STC0082: an element by its index, which no proof follows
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

//// STC0082: a flag, which no proof follows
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

/// What rows O-21 and O-20 reject of a guard, as they are written (I-911,
/// I-912): theirs to relax.
#[test]
fn a_narrower_writable_shape_and_an_array_at_its_own_type_are_the_operators() {
    check(
        r"
//// TS2345: a guard to a narrower writable shape in `filter`
interface Item { v: number | null }
const its: Item[] = [{ v: 1 }, { v: null }];
export const n = its.filter((i): i is { v: number } => i.v !== null).length;

//// ok: the same guard in an `if`
interface Item { v: number | null }
export function f(i: Item): number { const ok = (x: Item): x is { v: number } => x.v !== null; if (ok(i)) return i.v; return 0; }

//// TS2345: an array narrowed by `every` at its own type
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
    for program in [names, everies, union] {
        let started = Instant::now();
        check(&program);
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
