//! The prelude's `assert`, and a function of the program that `asserts c`,
//! assert their condition (CD-147; PRF-134, D-1802): what is read past the
//! call has the type that the condition tells, and the rules of the predicates
//! and of the copies take the condition as a test that was true. Each program
//! with the error it has in `submilli` mode, if any; `pin` mode has none.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::check_verdicts as check;
use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

/// The messages of the errors of `source` in `submilli` mode, each with its text.
fn errors(source: &str) -> Vec<(String, String)> {
    let (_, found) = typecheck_to_typed_ast(source, FileId(0));
    found
        .into_iter()
        .map(|one| {
            let start = usize::try_from(one.span.start).unwrap();
            let end = usize::try_from(one.span.end).unwrap();
            (source.get(start..end).unwrap().to_string(), one.message)
        })
        .collect()
}

/// A read past an assertion.
#[test]
fn a_read_past_an_assertion_is_narrowed() {
    check(
        r#"
//// ok: the row's program
export function f(v: unknown): number { assert(typeof v === "string"); return v.length; }

//// ok: a path, a nested one, and a member of `this`
class C { v: string | null = null; n(): number { assert(this.v !== null); return this.v.length; } }
export function f(o: { p: { v: string | null } }): number { assert(o.p.v !== null, "no"); return o.p.v.length + new C().n(); }

//// ok: the member of a union, by its kind
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function f(u: U): string { assert(u.k === "b"); return u.y; }

//// ok: a class, an array, a list of tests and a name for a test
class P { n = 1; }
export function f(v: unknown, w: P | string): number {
  assert(Array.isArray(v) && w instanceof P);
  const isShort = v.length < 3;
  assert(isShort);
  return v.length + w.n;
}

//// ok: a test that is `false`
export function f(v: string | number): number { assert(!(typeof v === "string")); return v.toFixed(1).length; }

//// ok: a guard of the program
function isS(v: unknown): v is string { return typeof v === "string"; }
export function f(v: unknown): number { assert(isS(v), "no string"); return v.length; }

//// ok: nothing runs past `assert(false)`
export function f(c: boolean): number { if (c) return 1; assert(false, "never"); }

//// ok: a function that never returns
export function f(why: string): never { assert(false, why); }

//// ok: a name given a value on every way that goes on
export function f(c: boolean): number { let n: number; if (c) { n = 1; } else { assert(false); } return n; }

//// ok: a closure past the assertion of a `const`
export function f(v: string | undefined): () => number { assert(v !== undefined); return () => v.length; }

//// ok: an assertion of the program, and one through a written type
function must(c: boolean, why: string): asserts c { assert(c, why); }
export function f(v: unknown): number {
  must(typeof v === "string" || typeof v === "number", "neither");
  const own: (c: boolean) => asserts c = assert;
  own(typeof v === "string");
  return v.length;
}

//// ok: a parameter of the name asserts nothing, and its test is only that
export function f(v: string | null, assert: (c: boolean) => void): number { assert(v !== null); return v === null ? 0 : v.length; }

//// ok: a property of an element of an array, by a guard of the program
function isS(v: unknown): v is string { return typeof v === "string"; }
export function f(xs: { v: string | number }[]): number { assert(isS(xs[0]!.v)); return xs[0]!.v.length; }

//// STC0079: an element of an array, by a guard of the program (O-37)
function isS(v: unknown): v is string { return typeof v === "string"; }
export function f(xs: (string | number)[]): number { assert(isS(xs[0])); return xs[0].length; }

//// STC0079: an element that an assertion compares, read into a name (O-37)
export function f(): number { const xs = [3, 1, 2].sort(); assert(xs[0] === 1); const first = xs[0]; return first; }

//// ok: the element read into a name first
export function f(): number { const xs = [3, 1, 2].sort(); const first = xs[0]!; assert(first === 1); return first; }

//// STC0079: a getter that an assertion compares (O-38)
class C { private k = 0; get n(): number { return this.k; } inc(): void { this.k++; } }
export function f(): number { const c = new C(); assert(c.n === 0); c.inc(); const n = c.n; return n; }

"#,
    );
}

/// What TypeScript rejects past an assertion, or in one.
#[test]
fn what_is_read_past_an_assertion_has_its_type() {
    for (source, wanted) in [
        // (Neither way of a `||` alone, nor a call that is an operand.)
        (
            "export function f(v: unknown, c: boolean): number { assert(typeof v === \"string\" || c); return v.length; }",
            vec![("v", "'v' is of type 'unknown'.")],
        ),
        (
            "export function f(v: string | null, c: boolean): number { c && assert(v !== null); return v.length; }",
            vec![("v", "'v' is possibly 'null'.")],
        ),
        // (A write past the assertion.)
        (
            "export function f(v: string | null, w: string | null): number { assert(v !== null); v = w; return v.length; }",
            vec![("v", "'v' is possibly 'null'.")],
        ),
        // (A test told already.)
        (
            "export function f(n: number): void { assert(n === 1); if (n === 2) { console.log(n); } }",
            vec![(
                "n === 2",
                "This comparison appears to be unintentional because the types '1' and '2' have no overlap.",
            )],
        ),
        (
            "export function f(): number { assert(false); return 1; }",
            vec![("return 1;", "Unreachable code detected.")],
        ),
        // (What asserts is called by a name of a written type.)
        (
            "const own = assert;\nown(1 < 2);",
            vec![(
                "own",
                "Assertions require every name in the call target to be declared with an explicit type annotation.",
            )],
        ),
        (
            "const o = { assert };\no.assert(1 < 2);",
            vec![(
                "o.assert",
                "Assertions require every name in the call target to be declared with an explicit type annotation.",
            )],
        ),
        (
            "export function f(v: string | undefined): void { assert(v); }",
            vec![(
                "v",
                "Argument of type 'string | undefined' is not assignable to parameter of type 'boolean'.",
            )],
        ),
    ] {
        let found = errors(source);
        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|(at, message)| (at.as_str(), message.as_str()))
            .collect();
        assert_eq!(found, wanted, "{source}");
    }
}

/// A guard or an assertion whose body asserts what it says.
#[test]
fn a_body_that_asserts_shows_what_it_says() {
    check(
        r#"
//// ok: the prelude's `assert` alone, and what is `false` before it
export function g(v: unknown): v is string { assert(typeof v === "string"); return true; }
export function f(v: unknown): v is string { if (typeof v === "number") return false; assert(typeof v === "string" || v === null, "neither"); return typeof v === "string"; }

//// ok: a function of the program that asserts
function chk(c: boolean, why?: string): asserts c { if (!c) { throw new Error(why ?? "no"); } }
export function f(v: unknown): v is { a: string } { chk(typeof v === "object" && v !== null); chk("a" in v && typeof v.a === "string", "a"); return true; }

//// ok: a flag and a count that the elements give
export function f(v: unknown[]): v is string[] { let ok = true; for (const e of v) { if (typeof e !== "string") ok = false; } assert(ok); return true; }
export function g(v: unknown[]): v is string[] { let n = 0; for (const e of v) { if (typeof e !== "string") n += 1; } assert(n === 0, `${n} are no strings`); return true; }

//// ok: a member that its test tells of the value
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function isA(v: U): v is Extract<U, { k: "a" }> { if (v.k === "b") return false; assert(v.k === "a"); return true; }

//// ok: a list as long as the assertion says, whose element a `try` reads
export function f(v: string | number, xs: string[][]): v is string { assert(xs.length > 3); const row = xs[3]; try { if (row.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// ok: loop
export function f(v: unknown): v is string[] { assert(Array.isArray(v)); for (const e of v) { assert(typeof e === "string", `bad ${String(e)}`); } return true; }

//// ok: object
export function f(v: unknown): v is { a: string; b?: number } { assert(typeof v === "object" && v !== null, "object"); assert("a" in v && typeof v.a === "string", "a"); assert(!("b" in v) || v.b === undefined || typeof v.b === "number", "b"); return true; }

//// ok: asserts
type U = { id: string; tags: string[] };
export function f(v: unknown): asserts v is U { assert(typeof v === "object" && v !== null); assert("id" in v && typeof v.id === "string", `id of ${JSON.stringify(v)}`); assert("tags" in v && Array.isArray(v.tags) && v.tags.every((t) => typeof t === "string")); }

//// ok: this
class C { v: string | null = null; ready(): asserts this is this & { v: string } { assert(this.v !== null); } }

//// ok: union by kind
type U = { k: "a"; x: number } | { k: "b"; y: string };
export function f(v: unknown): v is U { assert(typeof v === "object" && v !== null && "k" in v); if (v.k === "a") { assert("x" in v && typeof v.x === "number"); return true; } assert(v.k === "b" && "y" in v && typeof v.y === "string"); return true; }

//// ok: one of two flags
type O = { x?: unknown };
export function f(v: O): v is { x: string | number } { let isS = false; let isN = false; if (typeof v.x === "string") isS = true; if (typeof v.x === "number") isN = true; assert(isS || isN); return true; }

//// ok: an empty list, or a flag
export function f(v: unknown[]): v is string[] { let bad = false; for (const e of v) { if (typeof e !== "string") bad = true; } assert(v.length === 0 || !bad); return true; }

//// ok: a name or a flag
export function f(v: { x: unknown }): v is { x: string | null } { const isNull = v.x === null; let isS = false; if (typeof v.x === "string") isS = true; assert(isNull || isS); return true; }

//// ok: a name of a `||`
export function f(v: unknown): v is string { const c = false || typeof v === "string"; assert(c); return true; }

"#,
    );
}

/// A guard or an assertion whose body asserts less than it says.
#[test]
fn a_body_that_asserts_less_is_refused() {
    check(
        r#"
//// STC0082: the test of another member
export function f(v: { a: unknown; b: unknown }): v is { a: string; b: string } { assert(typeof v.a === "string" && typeof v.a === "string"); return true; }

//// STC0082: a wider test
export function g(v: unknown): v is string { assert(typeof v === "string" || typeof v === "number"); return true; }

//// STC0084: an assertion that asserts less
export function g(v: unknown): asserts v is string { assert(v !== null && v !== undefined); }

//// STC0084: an assertion that asserts nothing
export function g(c: boolean): asserts c { assert(c || !c); }

//// STC0083: `false` of a value of the type
export function g(v: unknown): v is string { assert(typeof v === "string"); return false; }

//// STC0082: a disjunction
export function f(v: { a: unknown }, c: boolean): v is { a: string } { assert(typeof v.a === "string" || c); return true; }

//// STC0082: only on one way
export function f(v: { a: unknown }, c: boolean): v is { a: string } { if (c) assert(typeof v.a === "string"); return true; }

//// STC0082: as an operand
export function f(v: { a: unknown }, c: boolean): v is { a: string } { c && assert(typeof v.a === "string"); return true; }

//// STC0082: a local of the name, which asserts nothing
export function f(v: { a: unknown }): v is { a: string } { const assert = (c: boolean): void => {}; assert(typeof v.a === "string"); return true; }

//// STC0082: in a try whose catch goes on
export function f(v: { a: unknown }): v is { a: string } { try { assert(typeof v.a === "string"); } catch { } return true; }

//// STC0082: in a finally way
export function f(v: { a: unknown }, c: boolean): v is { a: string } { try { if (c) return true; assert(typeof v.a === "string"); } finally { } return true; }

//// STC0083: false past a narrower assertion
export function f(v: unknown): v is string { if (typeof v !== "string") return false; try { assert(v.length > 3); } catch { return false; } return true; }

//// STC0082: count, wrong way
export function f(v: unknown[]): v is string[] { let n = 0; for (const e of v) { if (typeof e !== "string") n += 1; } assert(n > 0); return true; }

//// STC0082: a loop that asserts of the first alone
export function f(v: unknown[]): v is string[] { for (const e of v) { assert(typeof e === "string"); break; } return true; }

//// STC0082: a loop that asserts past a continue
export function f(v: unknown[]): v is string[] { for (const e of v) { if (e === null) continue; assert(typeof e === "string"); } return true; }

//// STC0082: forEach that swallows
export function f(v: unknown[]): v is string[] { v.forEach((e) => { try { assert(typeof e === "string"); } catch { } }); return true; }

"#,
    );
}

/// A call whose arguments, or whose own body, write what its condition tests
/// tells nothing: the condition was true before the write.
#[test]
fn a_call_that_writes_what_it_tests_tells_nothing() {
    check(
        r#"
//// STC0082: flag undone in the message
export function f(v: { a: unknown }): v is { a: string } { let ok = typeof v.a === "string"; assert(ok, (ok = false, "no")); return true; }

//// STC0082: flag given in the condition
export function f(v: { a: unknown }): v is { a: string } { let ok = false; assert((ok = true, ok)); return ok; }

//// STC0082: member written in the message
export function f(v: { a: unknown }): v is { a: string } { assert(typeof v.a === "string", ((v.a = 1), "no")); return true; }

//// STC0082: member written by a function that the message calls
function why(v: { a: unknown }): string { v.a = 1; return "no"; }
export function f(v: { a: unknown }): v is { a: string } { assert(typeof v.a === "string", why(v)); return true; }

//// STC0082: member written by a function the condition calls past its test
function clear(v: { a: unknown }): boolean { v.a = 1; return true; }
export function f(v: { a: unknown }): v is { a: string } { assert(typeof v.a === "string" && clear(v)); return true; }

//// STC0083: list shortened in the message
export function f(v: string | number, xs: string[][]): v is string { assert(xs.length > 3, String(xs.pop())); const row = xs[3]; try { if (row.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: list shortened by a function that the message calls
function why(xs: string[][]): string { xs.pop(); return "no"; }
export function f(v: string | number, xs: string[][]): v is string { assert(xs.length > 3, why(xs)); const row = xs[3]; try { if (row.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: list shortened by the assertion itself
const xs: string[][] = [["a"], ["b"], ["c"], ["d"]];
function chk(c: boolean): asserts c { if (!c) throw new Error("no"); xs.pop(); }
export function f(v: string | number): v is string { chk(xs.length > 3); const row = xs[3]; try { if (row.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: index stepped in the message
export function f(v: string | number, xs: string[][]): v is string { let i = 0; assert(i < xs.length, String(i++)); const row = xs[i]; try { if (row.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: index stepped by a closure in the message
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const next = (): string => { i = 9; return "no"; }; assert(i < xs.length, next()); const row = xs[i]; try { if (row.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0082: past a push in the message
export function f(v: unknown[]): v is string[] { assert(v.every((e) => typeof e === "string"), String(v.push(1))); return true; }

//// STC0082: a write in a callback of the message
export function f(v: { a: unknown }): v is { a: string } { assert(typeof v.a === "string", [1].map(() => { v.a = 2; return "x"; }).join()); return true; }

//// STC0082: spread
export function f(v: { a: unknown }, m: [string]): v is { a: string } { assert(typeof v.a === "number", ...m); return true; }

//// STC0082: list of errors made in the message
export function f(v: unknown[]): v is string[] { const errors: string[] = []; for (const e of v) { if (typeof e !== "string") errors.push("a"); } assert(errors.length === 1); return true; }

//// STC0082: one of two flags, of which one tests nothing
type O = { x?: unknown };
export function f(v: O, isN: boolean): v is { x: string | number } { let isS = false; if (typeof v.x === "string") isS = true; assert(isS || isN); return true; }

//// STC0082: one of two flags, and a write in the message
type O = { x?: unknown };
export function f(v: O): v is { x: string | number } { let isS = false; let isN = false; if (typeof v.x === "string") isS = true; if (typeof v.x === "number") isN = true; assert(isS || isN, String(v.x = null)); return true; }

//// STC0082: a flag that the message writes
export function f(v: unknown): v is string { let p = v === null; assert(!p, String(p = true)); return p; }

//// STC0082: the same, of a member
export function f(v: { a: unknown }): v is { a: string } { let p = v.a === null; assert(!p, String(p = true)); return p || typeof v.a === "string"; }

//// STC0082: the same, of a list
export function f(v: unknown[]): v is string[] { let p = v.length > 3; assert(!p, String(p = true)); return p || v.every((e) => typeof e === "string"); }

//// STC0082: a flag that the message of the program's own assertion writes
type V = { a: unknown };
function chk(c: boolean, m: string): asserts c { if (!c) throw new Error(m); }
export function f(v: V): v is V & { a: string | null } { let p = v.a === null; chk(!p, String(p = true)); return (p || typeof v.a === "string"); }

//// STC0082: the same, of a flag that was `true`
export function f(v: unknown): v is string { let p = true; assert(!p, String(p = true)); return p; }

//// STC0083: a name tested before a write, and asserted past it
type V = { a: unknown };
export function f(v: V): v is V & { a: string | null } { const r = v.a === null; v.a = null; assert(!r); return typeof v.a === "number"; }

//// STC0083: a name tested before a write, and asserted past it, with two flags
type V = { a: unknown };
export function f(v: V): v is V & { a: string | null } { let p = false; let q = false; const r = v.a === null; v.a = null; if (v.a === null) p = true; if (typeof v.a === "number") q = true; assert(p && !r); return p && q; }

"#,
    );
}

/// What `assert(c)` leaves refused where `if (!(c)) throw …` is accepted, or
/// where that is refused too.
#[test]
fn what_an_assertion_does_not_tell_yet() {
    check(
        r#"
//// STC0082: an object's own members by a `for`-`in` (I-900)
export function f(v: Record<string, unknown>): v is Record<string, string> { for (const k in v) { assert(!(Object.hasOwn(v, k) && typeof v[k] !== "string")); } return true; }

//// ok: the same by an `if`
export function f(v: Record<string, unknown>): v is Record<string, string> { for (const k in v) { if (Object.hasOwn(v, k) && typeof v[k] !== "string") throw new Error("no"); } return true; }

//// STC0083: a guard that writes the value, and is `false` (I-900)
function isT(v: unknown[]): v is string[] { v.push(1); v.pop(); return v.every((e) => typeof e === "string"); }
export function f(v: unknown[]): v is string[] { assert(!isT(v)); return false; }

//// STC0082: a `forEach` whose function asserts (I-900)
export function f(v: unknown[]): v is string[] { v.forEach((e) => { assert(typeof e === "string"); }); return true; }

//// STC0082: a `forEach` whose function throws (I-900)
export function f(v: unknown[]): v is string[] { v.forEach((e) => { if (typeof e !== "string") throw new Error("no"); }); return true; }

//// ok: a path past a function of the program
function chk(c: boolean): asserts c { if (!c) throw new Error("no"); }
export function f(o: { v: string | null }): number { chk(o.v !== null); return o.v.length; }

//// STC0079: a path past a function of the program that may store a function in it (O-37)
function chk(c: boolean): asserts c { if (!c) throw new Error("no"); }
export function f(o: { v: string | (() => void) }): number { chk(typeof o.v === "string"); return o.v.trim().length; }

//// STC0082: a call that writes the member before it is tested, which an `if` tells (I-900)
function clear(v: { a: unknown }): boolean { v.a = 1; return true; }
export function f(v: { a: unknown }): v is { a: string } { assert(clear(v) && typeof v.a === "string"); return true; }

"#,
    );
}

/// A copy past an assertion that the value is of no class of methods.
#[test]
fn a_copy_past_an_assertion_is_of_what_is_left() {
    check(
        r#"
//// ok: a path past an assertion that it is of no class
class P { n = 1; m(): number { return 1; } }
export function f<T extends object>(o: { v: T }): T { assert(!(o.v instanceof P), "no P"); assert(typeof o.v !== "function"); return Object.assign({}, o.v); }
export const g = (): P => f({ v: new P() });

//// ok: a name
class P { n = 1; m(): number { return 1; } }
function chk(c: boolean): asserts c { if (!c) throw new Error("no"); }
export function f<T extends object>(v: T): T { chk(!(v instanceof P)); return Object.assign({}, v); }
export const g = (): P => f(new P());

//// STC0037: another class
class P { n = 1; m(): number { return 1; } }
class R { n = 1; }
export function f<T extends object>(o: { v: T }): T { assert(!(o.v instanceof R)); return Object.assign({}, o.v); }
export const g = (): P => f({ v: new P() });

//// STC0037: a path that the message writes
class P { n = 1; m(): number { return 1; } }
export function f<T extends object>(o: { v: T }, q: T): T { assert(!(o.v instanceof P), String((o.v = q))); return Object.assign({}, o.v); }
export const g = (): P => f({ v: new P() }, new P());

//// STC0037: a path that what the message calls may write
class P { n = 1; m(): number { return 1; } }
export function f<T extends object>(o: { v: T }, why: () => string): T { assert(!(o.v instanceof P), why()); return Object.assign({}, o.v); }
export const g = (): P => f({ v: new P() }, () => "no");

//// STC0037: a path that a function of the program may write as it asserts
class P { n = 1; m(): number { return 1; } }
function chk(c: boolean): asserts c { if (!c) throw new Error("no"); }
export function f<T extends object>(o: { v: T }): T { chk(!(o.v instanceof P)); return Object.assign({}, o.v); }
export const g = (): P => f({ v: new P() });

//// STC0037: the same by a comma
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P), ((v = q), "x")); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// STC0037: by a pattern
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P), String([v] = [q])); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// STC0037: by a pattern of a member
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P), String({ v } = { v: q })); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// STC0037: of a `let`
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { let w = v; assert(!(w instanceof P), String(w = q)); return Object.assign({}, w); }
export const h = (): P => f(new P(), new P());

//// STC0037: by a function of the program
class P { n = 1; m(): number { return 7; } }
function chk(c: boolean, m: string): asserts c { if (!c) throw new Error(m); }
export function f<T extends object>(v: T, q: T): T { chk(!(v instanceof P), String(v = q)); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// STC0037: by a guard
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown, m: string): v is P { return v instanceof P; }
export function f<T extends object>(v: T, q: T): T { if (isP(v, String(v = q))) throw new Error("x"); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// ok: a name written before
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { v = q; assert(!(v instanceof P), "x"); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// ok: another name written
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { let n = 0; assert(!(v instanceof P), String(n = 1)); assert(!(v instanceof P)); console.log(n); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// ok: a name that one assertion writes and the next tests
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { assert(q !== null, String(v = q)); assert(!(v instanceof P)); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

//// STC0037: a name that the message writes
class P { n = 1; m(): number { return 7; } }
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P), String(v = q)); return Object.assign({}, v); }
export const h = (): P => f(new P(), new P());

"#,
    );
}

/// A returned value that TypeScript types `never` is none only where the expression
/// cannot have one: past an assertion the `never` may be of a test of the value before
/// a write.
#[test]
fn what_is_returned_past_an_assertion_as_never() {
    check(
        r#"
//// STC0082: member changed by a call between two
class D { open = false; go(): void { this.open = true; } }
export function f(v: unknown): v is string { const d = new D(); assert(!d.open); d.go(); assert(d.open); return d.open; }

//// STC0082: name changed by a call between two
export function f(v: unknown): v is string { let done = false; const go = (): void => { done = true; }; assert(!done); go(); assert(done); return done; }

//// STC0082: another name
export function f(v: unknown): v is string { let p = v === null; assert(!p, String(p = true)); const z = p; return z; }

//// STC0082: a typed name
export function f(v: unknown): v is string { let p = v === null; assert(!p, String(p = true)); const z: boolean = p; return z; }

//// STC0082: a name typed never
export function f(v: unknown): v is string { let p = v === null; assert(!p, String(p = true)); const z: never = p; return z; }

//// STC0082: another let
export function f(v: unknown): v is string { let r = false; let p = v === null; assert(!p, String(p = true)); r = p; return r; }

//// STC0082: member in the message
export function f(v: unknown): v is string { const o = { p: v === null }; assert(!o.p, String(o.p = true)); return o.p; }

//// STC0082: element in the message
export function f(v: unknown): v is string { const o = { p: v === null }; assert(!o["p"], String(o["p"] = true)); return o["p"]; }

//// STC0082: member read by a name
export function f(v: unknown): v is string { const o = { p: v === null }; assert(!o.p, String(o.p = true)); const z = o.p; return z; }

//// STC0082: member read by a pattern
export function f(v: unknown): v is string { const o = { p: v === null }; assert(!o.p, String(o.p = true)); const { p } = o; return p; }

//// STC0082: a member that is false since
export function f(v: string | number): v is string { const o = { p: true }; assert(o.p, String(o.p = false)); return o.p; }

//// STC0082: of this
export class C { p = false; f(v: unknown): v is string { assert(!this.p, String(this.p = true)); return this.p; } }

//// STC0082: through a function that returns its argument
function id<T>(x: T): T { return x; }
export function f(v: unknown): v is string { let p = v === null; assert(!p, String(p = true)); return id(p); }

//// STC0082: through a function without a written type
export function f(v: unknown): v is string { let p = v === null; assert(!p, String(p = true)); const g = () => p; return g(); }

//// STC0082: a choice, one side of it stale
function die(): never { throw new Error("x"); }
export function f(v: unknown, c: boolean): v is string { let p = v === null; assert(!p, String(p = true)); return c ? die() : p; }

//// STC0082: in a function within
export function f(v: unknown): boolean { let p = v === null; assert(!p, String(p = true)); const g = (w: unknown): w is string => p; return g(v); }

//// ok: die with a counter in a message
function die(why: string): never { throw new Error(why); }
export function f(v: string | number | null): v is string { let calls = 0; assert(v !== null, `call ${++calls}`); if (calls > 4) return die(`bad after ${calls}`); return typeof v === "string"; }

//// ok: die of a name the message writes
function die(why: string): never { throw new Error(why); }
export function f(v: unknown, n: number): v is string { let step = "a"; assert(n > 0, (step = "b")); if (n > 4) return die(step); return typeof v === "string"; }

//// ok: die by an arrow of no written type
export function f(v: unknown, n: number): v is string { const die = (w: string) => { throw new Error(w); }; assert(n > 0); if (n > 4) return die("x"); return typeof v === "string"; }

//// ok: die by an arrow's expression
function die(why: string): never { throw new Error(why); }
export function f(v: unknown, n: number): v is string { const d = (w: string) => die(w); assert(n > 0); if (n > 4) return d("x"); return typeof v === "string"; }

//// ok: a method that never returns
class E { fail(): never { throw new Error("x"); } }
export function f(v: unknown, n: number, e: E): v is string { assert(n > 0); if (n > 4) return e.fail(); return typeof v === "string"; }

//// ok: a generic one
function die<T>(why: T): never { throw new Error(String(why)); }
export function f(v: unknown, n: number): v is string { assert(n > 0); if (n > 4) return die<number>(n); return typeof v === "string"; }

//// ok: a choice of two
function die(why: string): never { throw new Error(why); }
export function f(v: unknown, n: number): v is string { assert(n > 0); if (n > 4) return n > 5 ? die("a") : die("b"); return typeof v === "string"; }

//// ok: a union of names told out
export function f(v: "a" | "b" | null): v is "a" { assert(v !== null); switch (v) { case "a": return true; case "b": return false; default: { const x: never = v; return x; } } }

//// ok: a union of objects told out
export function f(v: { k: "a"; n: number } | { k: "b" } | null): v is { k: "a"; n: number } { assert(v !== null); switch (v.k) { case "a": return true; case "b": return false; default: { const x: never = v; return x; } } }

//// ok: a union of objects told out by an assertion that never returns
function no(x: never): never { throw new Error(String(x)); }
export function f(v: { k: "a"; n: number } | { k: "b" } | null): v is { k: "a"; n: number } { assert(v !== null); switch (v.k) { case "a": return true; case "b": return false; default: return no(v); } }

//// ok: v itself told out, cast
export function f(v: string | number | null): v is string { assert(v !== null); if (typeof v === "string") return true; if (typeof v === "number") return false; return v; }

//// ok: a union of objects told out, returned
export function f(v: { k: "a"; n: number } | { k: "b" } | null): v is { k: "a"; n: number } { assert(v !== null); if (v.k === "a") return true; if (v.k === "b") return false; return v; }

//// ok: a member told out
export function f(v: { k: "a"; n: number } | { k: "b" } | null): v is { k: "a"; n: number } { assert(v !== null); const { k } = v; switch (k) { case "a": return true; case "b": return false; default: { const x: never = k; return x; } } }

//// ok: a class's own
class P { a = 1; } class Q { b = 1; }
export function f(v: P | Q | null): v is P { assert(v !== null); if (v instanceof P) return true; if (v instanceof Q) return false; const x: never = v; return x; }
"#,
    );
}

/// A name's copy, where the call that tests a name writes one: only a name that it
/// both tests and writes has another value past it.
#[test]
fn a_copy_past_a_call_that_writes_a_name() {
    check(
        r#"
//// ok: a write whose condition is of another
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(q !== null, String(v = q)); switch (true) { case v instanceof P: throw new Error("x"); default: return Object.assign({}, v); } }

//// ok: another variable of the name in the message
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { chk(!(v instanceof P), [1].map((x) => { let v = 0; v = x; return String(v); }).join()); return Object.assign({}, v); }

//// ok: a guard of an assignment
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { if (isP(v = q)) throw new Error("x"); return Object.assign({}, v); }

//// ok: a guard of an assignment of itself
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { if (isP(v = [v, q][0]!)) throw new Error("x"); return Object.assign({}, v); }

//// ok: assertion of an assignment
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { chk(!((v = q) instanceof P)); return Object.assign({}, v); }

//// ok: a read of it in the message
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(q !== null, String((v = q, v))); if (v instanceof P) throw new Error("x"); return Object.assign({}, v); }

//// STC0037: written in the message
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P), String(v = q)); return Object.assign({}, v); }

//// STC0037: written in the condition past the test
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P) && ((v = q), true)); return Object.assign({}, v); }

//// STC0037: the assignment tested, written over in the message
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(!((v = q) instanceof P), String(v = new P() as object as T)); return Object.assign({}, v); }

//// STC0037: by a guard in the condition
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(!isP(v), String(v = q)); return Object.assign({}, v); }

//// STC0037: written by a pattern
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P), String([v] = [q])); return Object.assign({}, v); }

//// STC0037: written by an object pattern
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { assert(!(v instanceof P), String({ v } = { v: q })); return Object.assign({}, v); }

//// STC0037: a guard with a second argument
class P { n = 1; m(): number { return 7; } }
function isP(v: unknown): v is P { return v instanceof P; }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P());
export function f<T extends object>(v: T, q: T): T { if (isP2(v, v = q)) throw new Error("x"); return Object.assign({}, v); } function isP2(v: unknown, w: unknown): v is P { return v instanceof P; }
"#,
    );
}

/// The `never` of a stale test goes on to what is given the value, and a helper's to its
/// caller. The `never` of what its own tests leave none of is trusted, beside an assertion
/// of something else too (`const x: never = o;`).
#[test]
fn what_is_given_a_stale_value_and_what_is_told_out() {
    check(
        r#"
//// STC0082: a method that asserts and returns what it holds
class D { open = false; go(): void { this.open = true; } run() { assert(!this.open); this.go(); assert(this.open); return this.open; } }
export function f(v: unknown): v is string { return new D().run(); }

//// STC0082: a helper that asserts
function h() { let p = false; assert(!p, String(p = true)); return p; }
export function f(v: unknown): v is string { return h(); }

//// STC0082: a helper that asserts, by a name
function h() { let p = false; assert(!p, String(p = true)); return p; }
export function f(v: unknown): v is string { const r = h(); return r; }

//// STC0084: a helper that asserts, in an assertion
function h() { let p = false; assert(!p, String(p = true)); return p; }
export function f(v: unknown): asserts v is string { return h(); }

//// STC0082: a helper that says it never returns
function h(): never { let p = false; assert(!p, String(p = true)); return p; }
export function f(v: unknown): v is string { return h(); }

//// STC0082: an arrow at a written type
const h: () => never = () => { let p = false; assert(!p, String(p = true)); return p; };
export function f(v: unknown): v is string { return h(); }

//// STC0082: a getter that asserts
class D { open = false; go(): void { this.open = true; } get run() { assert(!this.open); this.go(); assert(this.open); return this.open; } }
export function f(v: unknown): v is string { return new D().run; }

//// STC0082: a member that is given the value
export function f(v: unknown): v is string { const o = { m: false }; let p = v === null; assert(!p, String(p = true)); o.m = p; return o.m; }

//// STC0082: a member that is declared with the value
export function f(v: unknown): v is string { let p = v === null; assert(!p, String(p = true)); const o = { m: p }; return o.m; }

//// STC0082: a name given it by a pattern
export function f(v: unknown): v is string { let r = false; let p = v === null; assert(!p, String(p = true)); [r] = [p]; return r; }

//// STC0082: a condition by a name
class D { open = false; go(): void { this.open = true; } }
export function f(v: unknown): v is string { const d: { readonly open: boolean; go(): void } = new D(); const shut = !d.open; assert(shut); d.go(); assert(d.open); return d.open; }

//// STC0082: by a guard
class D { open = false; go(): void { this.open = true; } }
function isNo(x: unknown): x is false { return x === false; }
export function f(v: unknown): v is string { const d = new D(); assert(isNo(d.open)); d.go(); assert(d.open); return d.open; }

//// STC0082: by an element
export function f(v: unknown): v is string { const d = [false]; const go = (): void => { d[0] = true; }; assert(!d[0]); go(); assert(d[0]); return d[0]; }

//// STC0082: by Object.assign
export function f(v: unknown): v is string { const d = { open: false }; const go = (): void => { Object.assign(d, { open: true }); }; assert(!d.open); go(); assert(d.open); return d.open; }

//// STC0082: written by a computed key
export function f(v: unknown, k: "open"): v is string { const d = { open: false }; const go = (): void => { d[k] = true; }; assert(!d.open); go(); assert(d.open); return d.open; }

//// STC0082: written by a pattern
export function f(v: unknown): v is string { const d = { open: false }; const go = (): void => { [d.open] = [true]; }; assert(!d.open); go(); assert(d.open); return d.open; }

//// STC0082: by a getter
let n = 0; class D { get open(): boolean { return n++ > 0; } }
export function f(v: unknown): v is string { const d = new D(); assert(!d.open); assert(d.open); return d.open; }

//// STC0082: one operand
class D { open = false; go(): void { this.open = true; } }
export function f(v: unknown): v is string { const d = new D(); assert(!d.open); d.go(); assert(d.open); return d.open && true; }

//// ok: another union told out
type U = { k: "a"; n: number } | { k: "b"; s: string } | { k: "c" };
export function f(v: unknown, o: U, n: number): v is string { assert(n > 0); switch (o.k) { case "a": case "b": case "c": return typeof v === "string"; default: { const x: never = o; return x; } } }

//// ok: a member told out
type K = "a" | "b";
export function f(v: unknown, o: { readonly t: K }, n: number): v is string { assert(n > 0); if (o.t === "a") return typeof v === "string"; if (o.t === "b") return typeof v === "string"; const x: never = o.t; return x; }

//// ok: a member that satisfies never
type K = "a" | "b";
export function f(v: unknown, o: { t: K }, n: number): v is string { assert(n > 0); switch (o.t) { case "a": case "b": return typeof v === "string"; default: return o.t satisfies never; } }

//// ok: a local told out
type K = "a" | "b";
export function f(v: unknown, o: { t: K }, n: number): v is string { assert(n > 0); const t: K = o.t; switch (t) { case "a": case "b": return typeof v === "string"; default: { const x: never = t; return x; } } }

//// ok: a name of no written type
type K = "a" | "b";
export function f(v: unknown, t: K, n: number): v is string { assert(n > 0); switch (t) { case "a": case "b": return typeof v === "string"; default: { const x = t; return x; } } }

//// ok: an element of a loop
export function f(v: unknown, n: number): v is string { assert(n > 0); for (const t of ["a", "b"] as const) { if (t === "a") continue; if (t === "b") continue; return t; } return typeof v === "string"; }

//// ok: a written type argument
function g1<T>(): T { throw new Error("x"); }
export function f(v: unknown, n: number): v is string { assert(n > 0); if (n > 4) return g1<never>(); return typeof v === "string"; }

//// ok: a union tested by the assertion too
type U = { k: "a"; n: number } | { k: "b" } | { k: "c" };
function chk(c: boolean): asserts c { if (!c) throw new Error("x"); }
export function f(v: unknown, o: U | null): v is string { chk(o !== null); chk(o.k !== "c"); switch (o.k) { case "a": case "b": return typeof v === "string"; default: { const x: never = o; return x; } } }

//// ok: a let that is told out, given a value later
type K = "a" | "b";
export function f(v: unknown, o: { t: K }, n: number): v is string { let t: K; assert(n > 0); t = o.t; switch (t) { case "a": case "b": return typeof v === "string"; default: { const x: never = t; return x; } } }

//// ok: an array written beside
type U = { k: "a"; n: number } | { k: "b" };
export function f(v: unknown, o: U | null, xs: number[]): v is string { assert(o !== null); xs[xs.length - 1] = 2; assert(xs.length > 0); switch (o.k) { case "a": case "b": return typeof v === "string"; default: { const x: never = o; return x; } } }
"#,
    );
}

/// A call that writes a name before it tests it tells of the new value.
#[test]
fn a_copy_past_a_call_that_writes_before_it_tests() {
    check(
        r#"
//// ok: written in the condition before the test
class P { n = 1; m(): number { return 7; } }
function isPL(w: unknown, v: unknown): v is P { return v instanceof P; }
function chkL(w: unknown, c: boolean): asserts c { if (!c) throw new Error("x"); }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P(), new P());
export function f<T extends object>(v: T, q: T, r: T): T { chk((v = q) !== r && !(v instanceof P)); return Object.assign({}, v); }

//// ok: written in an argument before the condition
class P { n = 1; m(): number { return 7; } }
function isPL(w: unknown, v: unknown): v is P { return v instanceof P; }
function chkL(w: unknown, c: boolean): asserts c { if (!c) throw new Error("x"); }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P(), new P());
export function f<T extends object>(v: T, q: T, r: T): T { chkL(v = q, !(v instanceof P)); return Object.assign({}, v); }

//// ok: written in an argument before the value
class P { n = 1; m(): number { return 7; } }
function isPL(w: unknown, v: unknown): v is P { return v instanceof P; }
function chkL(w: unknown, c: boolean): asserts c { if (!c) throw new Error("x"); }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P(), new P());
export function f<T extends object>(v: T, q: T, r: T): T { if (isPL(v = q, v)) throw new Error("x"); return Object.assign({}, v); }

//// STC0037: written by a function made before the test and called past it
class P { n = 1; m(): number { return 7; } }
function isPL(w: unknown, v: unknown): v is P { return v instanceof P; }
function chkL(w: unknown, c: boolean): asserts c { if (!c) throw new Error("x"); }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P(), new P());
export function f<T extends object>(v: T, q: T, r: T): T { const run = (g: () => void): string => { g(); return ""; }; chk(!(v instanceof P), run(() => { v = q; })); return Object.assign({}, v); }

//// STC0037: written by a function in the condition
class P { n = 1; m(): number { return 7; } }
function isPL(w: unknown, v: unknown): v is P { return v instanceof P; }
function chkL(w: unknown, c: boolean): asserts c { if (!c) throw new Error("x"); }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P(), new P());
export function f<T extends object>(v: T, q: T, r: T): T { const go = [(): T => v]; chk((go[0] = (): T => (v = q)) !== undefined && !(v instanceof P), String(go[0]!())); return Object.assign({}, v); }

//// STC0037: a test before and one past
class P { n = 1; m(): number { return 7; } }
function isPL(w: unknown, v: unknown): v is P { return v instanceof P; }
function chkL(w: unknown, c: boolean): asserts c { if (!c) throw new Error("x"); }
function chk(c: boolean, m?: string): asserts c { if (!c) throw new Error("x"); }
export const h = (): P => f(new P(), new P(), new P());
export function f<T extends object>(v: T, q: T, r: T): T { chk(!(v instanceof P) && (v = q) !== r); return Object.assign({}, v); }
"#,
    );
}

/// Many assertions, one past another, in one body and in the ways of a loop,
/// and one of many tests, are read in bounded time.
#[test]
fn many_assertions_are_read_in_bounded_time() {
    let mut members = String::new();
    let mut body = String::new();
    let mut tests = String::from("true");
    for index in 0..150 {
        write!(members, "m{index}: string; ").unwrap();
        writeln!(
            body,
            "assert(\"m{index}\" in v && typeof v.m{index} === \"string\", \"m{index}\");"
        )
        .unwrap();
        write!(tests, " && v[{index}] !== null").unwrap();
    }
    let source = format!(
        "type T = {{ {members}}};\nexport function isT(v: unknown): v is T {{ assert(typeof v === \"object\" && v !== null);\n{body}return true; }}\nexport function all(v: unknown[]): v is string[] {{ assert({tests}); for (const e of v) {{ assert(typeof e === \"string\"); }} return true; }}\n"
    );
    let started = Instant::now();
    assert_eq!(errors(&source), []);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}
