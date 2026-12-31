//! Which values the rows of the strict check take as held at a site alone
//! (PRF-109, D-1228 to D-1235): what rows `array-invariance` (O-20) and
//! `writable-member-invariance` (O-21) refused though nothing else holds the
//! value, and what they accepted though something does. Each program is one
//! that runs: `main` writes through the wider view, and gives what the value
//! holds then. An accepted one has no diagnostic in either mode and is run as
//! JavaScript by the parity crate; a refused one, whose `main` gives a value
//! that its type does not hold, has the row's error in `submilli` mode alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const ARRAY_INVARIANCE: &str = "array-invariance";
const INDEX_VARIANCE: &str = "index-variance";
const NOMINAL_CLASSES: &str = "nominal-classes";
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";

/// A diagnostic as the tests read it: its code, the text it spans, its row.
type Seen<'a> = (&'a str, &'a str, &'a str);

/// The diagnostics of `source`, the pin's where `pin`, else the product's.
fn checked(source: &str, pin: bool) -> Vec<Diagnostic> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    if pin {
        return submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    }
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error")
}

/// Asserts that `program` has the errors `errors` in `submilli` mode, and no
/// diagnostic in `pin` mode.
fn refused(program: &str, errors: &[Seen]) {
    assert!(checked(program, true).is_empty(), "pin: {program}");
    let found = checked(program, false);
    let codes: Vec<String> = found.iter().map(|error| error.code.to_string()).collect();
    let seen: Vec<Seen> = found
        .iter()
        .zip(&codes)
        .map(|(error, code)| {
            let start = usize::try_from(error.span.start).unwrap();
            let end = usize::try_from(error.span.end).unwrap();
            let row = error.rule.unwrap_or_default();
            (code.as_str(), &program[start..end], row)
        })
        .collect();
    assert_eq!(seen, errors, "{program}");
}

/// Asserts that `program` has no diagnostic in either mode.
fn accepted(program: &str) {
    refused(program, &[]);
}

/// I-878: an unannotated variable that nothing assigns and that is read once, in
/// the function that makes it, holds its value no longer than the read; one read
/// twice, from a function that may run again, or assigned, holds it.
#[test]
fn a_value_read_once_is_held_where_it_is_read() {
    for program in [
        r#"type V = { v: string | null };
function f(): V { const r = { v: "a" }; return r; }
function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null };
function f(bs: boolean[]): V[] { const r = bs.map((b) => ({ v: "a" })); return r; }
function main(): string { const x = f([true]); x[0]!.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null };
function f(bs: boolean[]) { const r = bs.map((b) => ({ v: "a" })); return r; }
const y: V[] = f([true]);
function main(): string { y[0]!.v = null; return JSON.stringify(y); }
"#,
        r#"type V = { v: string | null };
function main(): string { const r = { v: "a" }; const out: V[] = []; for (let i = 0; i < 2; i++) { const x: V = r; x.v = null; out.push(x); } return JSON.stringify(out); }
"#,
        r#"type V = { v: string | null };
function f(): { r: V } { const r = { v: "a" }; return { r }; }
function main(): string { const x = f(); x.r.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null };
function f(): V { const r = { v: "a" }; const s = r; return s; }
function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null };
function f(): V { let r = { v: "a" }; return r; }
function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null; r: number };
function f(): V { const r = { v: "a", r: 1 }; return r; }
function main(): string { const x = f(); return JSON.stringify(x.r); }
"#,
        r#"type V = { v: string | null };
const r = { v: "a" }; const x: V = r;
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null };
function f(): { r: V; r2: V } { const r = { v: "a" }; const r2 = [{ v: "b" }]; return { r, r2: r2[0]! }; }
function main(): string { const x = f(); x.r.v = null; x.r2.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null };
function f(): V { const r = { v: "a" }; return r satisfies { v: string }; }
function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null };
function use(v: V): void { v.v = null; }
function main(): string { const r = { v: "a" }; use(r); return "x"; }
"#,
        r#"type V = { v: string | null };
function main(): string { const out: V[] = []; const r = { v: "a" }; out.push(r); out[0]!.v = null; return JSON.stringify(out); }
"#,
        r#"type V = { v: string | null };
function main(): string { const r = [{ v: "a" }]; const out: V[] = [...r, { v: "b" }]; out[0]!.v = null; return JSON.stringify(out); }
"#,
        r#"type V = { v: string | null };
function main(): string { const r = { o: { v: "a" } }; const out: { o: V; n: number } = { ...r, n: 1 }; out.o.v = null; return JSON.stringify(out); }
"#,
        r#"type V = { v: string | null };
class C { p: V; constructor() { const r = { v: "a" }; this.p = r; } }
function main(): string { const c = new C(); c.p.v = null; return JSON.stringify(c.p); }
"#,
        r#"type V = { v: string | null }; function f(): V { const r = { o: { v: "a" } }; return r.o; }
function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null };
function f(bs: boolean[]): V[] { const r = bs.map((b) => ({ v: "a" })); r.length; const s: V[] = r; s[0]!.v = null; const t: string = r[0]!.v; t.length; return r; }
function main(): string { return JSON.stringify(f([true])); }
"#,
            &[
                ("TS2322", "s", WRITABLE_MEMBER_INVARIANCE),
                ("TS2322", "return", WRITABLE_MEMBER_INVARIANCE),
            ][..],
        ),
        (
            r#"type V = { v: string | null };
const r = { v: "a" };
function f(): V { return r; }
function main(): string { f().v = null; return JSON.stringify(f()); }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type B<T> = { v: string | T };
const r = { v: "a" };
function f<T>(t: T): B<T> { const b: B<T> = r; b.v = t; return b; }
function main(): string { const a = f<null>(null); f<number>(1); return JSON.stringify(a); }
"#,
            &[("TS2322", "b", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
function f(): { r: V; s: { v: string } } { const r = { v: "a" }; return { r, s: r }; }
function main(): string { const x = f(); x.r.v = null; return JSON.stringify(x); }
"#,
            &[("TS2322", "r", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(): { o: V } { const r = { o: kept }; return r; }
function main(): string { const x = f(); x.o.v = null; return JSON.stringify(x); }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null; g: () => string };
function f(): V { const r = { v: "a", g(): string { return this.v; } }; return r; }
function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
"#,
            &[
                ("TS2322", "return", WRITABLE_MEMBER_INVARIANCE),
                ("STC0113", "this", "this-outside-class"),
            ][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(): V { let r = { v: "a" }; r = kept; return r; }
function main(): string { const x = f(); x.v = null; return JSON.stringify(kept); }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
const r = { v: "a" };
class C { p: V = r; }
function main(): string { new C().p.v = null; return JSON.stringify(new C().p); }
"#,
            &[("TS2322", "p", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(): V[] { const r = [kept]; return r; }
function main(): string { f()[0]!.v = null; return kept.v; }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
function f(): V { const r = { v: "a" }; const { r: q } = { r }; const w = r; return w; }
function main(): string { return JSON.stringify(f()); }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
function use(v: V): void { v.v = null; }
function main(): string { const r = { v: "a" }; use(r); return r.v; }
"#,
            &[("TS2345", "r", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
function main(): string { const r = [{ v: "a" }]; const q: V[] = r; q[0]!.v = null; const s = r.map((x) => x.v.length); return String(s); }
"#,
            &[("TS2322", "q", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type B<T> = { v: string | T };
function run<T>(ts: T[], g: (b: B<T>) => void): void { const r = { v: "a" }; const go = (b: B<T>) => g(b); ts.forEach(() => go(r)); }
function main(): string { return ""; }
"#,
            &[("TS2345", "r", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-878: a member of what a call returns and an element of an array it makes,
/// through `!`, `?.` and `??`; not one that is held elsewhere, or a getter's.
#[test]
fn a_part_read_of_a_made_value_is_held_where_it_is_read() {
    for program in [
        r#"type V = { v: string | null }; function mk() { return { o: { v: "a" } }; }
const x: V = mk().o;
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const ks = ["a"];
const x: V = ks.map((k) => ({ v: k }))[0]!;
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const ks = ["a"];
const x: V = ks.map((k) => ({ v: k }))[0] ?? { v: "none" };
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const ks = ["a"];
const x: V | undefined = ks.map((k) => ({ v: k }))[3];
function main(): string { return JSON.stringify(x === undefined); }
"#,
        r#"type V = { v: string | null }; function mk(): [{ v: string }, number] { return [{ v: "a" }, 1]; }
const x: V = mk()[0];
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; function mk(b: boolean) { return b ? { o: { v: "a" } } : null; }
const x: V | undefined = mk(true)?.o;
function main(): string { return JSON.stringify(x); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; function mk() { return { o: kept }; }
const x: V = mk().o;
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; function mk() { return { get o() { return kept; }, z: 1 }; }
const x: V = mk().o;
function main(): string { x.v = null; return kept.v; }
"#,
            &[
                ("TS2322", "x", WRITABLE_MEMBER_INVARIANCE),
                ("STC0049", "get o", "feature:object-accessors"),
            ][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const ks = ["a"];
const x: V = ks.map((k) => kept)[0]!;
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const held = [{ v: "k" }];
const x: V = held.filter((k) => true)[0]!;
function main(): string { x.v = null; return held[0]!.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-878: the call of a function whose return type is written gives what the
/// function writes, where each value it returns is made there. The function
/// itself keeps its written type (I-1524).
#[test]
fn a_function_of_a_written_return_type_makes_what_it_writes() {
    for program in [
        r#"type V = { v: string | null }; function mk(): { v: string } { return { v: "a" }; }
const x: V = mk();
function main(): string { x.v = null; return JSON.stringify(mk()); }
"#,
        r#"type V<T> = { v: T | null }; function mk<T>(t: T): { v: T } { return { v: t }; }
const x: V<string> = mk("a");
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; class A { m(): { v: string } { return { v: "a" }; } }
const x: V = new A().m();
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const mk = () => ({ v: "a" }); const mk1 = mk; const mk2 = mk1;
const x: V = mk2();
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; function mk(): { v: string } { return kept; }
const x: V = mk();
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; function mk(b: boolean): { v: string } { if (b) { return kept; } return { v: "a" }; }
const x: V = mk(true);
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; function mk(o: { v: string }): { o: { v: string } } { return { o }; }
const x: { o: V } = mk(kept);
function main(): string { x.o.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; class A { m(): { v: string } { return { v: "a" }; } } class B extends A { m(): { v: string } { return kept; } }
function g(a: A): V { return a.m(); }
function main(): string { g(new B()).v = null; return kept.v; }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type S = { v: string; g(): string }; type V = { v: string | null; g(): string };
function mk(): S { return { v: "a", g() { return this.v; } }; }
const x: V = mk();
function main(): string { x.v = null; return JSON.stringify(x.g()); }
"#,
            &[
                ("TS2322", "x", WRITABLE_MEMBER_INVARIANCE),
                ("STC0113", "this", "this-outside-class"),
            ][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const mk = () => ({ v: "a" }); let mk1 = mk; mk1 = () => kept;
const x: V = mk1();
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; class A { m() { return { v: "a" }; } } class B extends A { m() { return kept; } }
function g(a: A): V { return a.m(); }
function main(): string { g(new B()).v = null; return kept.v; }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; function mk(): { v: string } { return { v: "a" }; }
const h: () => V = mk;
function main(): string { h().v = null; return JSON.stringify(h()); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-878: through a call within another, a name of the parameter, a parameter
/// with a default beside it, and to a literal that the call is given.
#[test]
fn a_function_that_gives_back_its_argument_is_followed_to_it() {
    for program in [
        r#"type V = { v: string | null }; function id<T>(t: T): T { return t; }
const h: () => V = id(id(() => ({ v: "a" })));
function main(): string { h().v = null; return JSON.stringify(h()); }
"#,
        r#"type V = { v: string | null }; function id<T>(t: T): T { const u = t; return u; }
const h: () => V = id(() => ({ v: "a" }));
function main(): string { h().v = null; return JSON.stringify(h()); }
"#,
        r#"type V = { v: string | null }; function later<T>(t: T, n = 1): T { n; return t; }
const h: () => V = later(() => ({ v: "a" }));
function main(): string { h().v = null; return JSON.stringify(h()); }
"#,
        r#"type V = { v: string | null }; function id<T>(t: T): T { return t; }
const x: V = id({ v: "a" });
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const cnt = [1].length; function two<T>(t: T, u: T): T { return cnt > 1 ? t : u; }
const x: V = two({ v: "a" }, { v: "b" });
function main(): string { x.v = null; return JSON.stringify(x); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; function id<T>(t: T): T { return t; }
const h: () => V = id(id(() => kept));
function main(): string { h().v = null; return kept.v; }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const other = () => kept;
function later<T>(t: T = other as unknown as T): T { return t; }
const h: () => V = later<() => { v: string }>();
function main(): string { h().v = null; return kept.v; }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const other = () => kept;
function later<T>(t: T, n = (t = other as unknown as T, 1)): T { n; return t; }
const h: () => V = later(() => ({ v: "a" }));
function main(): string { h().v = null; return kept.v; }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; function id<T>(t: T): T { return t; }
const x: V = id(kept);
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let last: unknown = null; function id<T>(t: T): T { last = t; return t; }
const x: V = id({ v: "a" });
function main(): string { x.v = null; return JSON.stringify(last); }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; function id<T>(t: T, u: T): T { u; return cnt ? t : u; } const cnt = 1; const kept = { v: "k" };
const x: V = id(kept, kept);
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const cnt = [1].length; function two<T>(t: T, u: T): T { return cnt > 1 ? t : u; }
const x: V = two({ v: "a" }, kept);
function main(): string { x.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-878: the members of the one value that a literal spreads, where nothing
/// holds it.
#[test]
fn a_spread_of_a_made_value_gives_its_members() {
    for program in [
        r#"type V = { v: string | null }; const x: { o: V } = { ...{ o: { v: "a" } } };
function main(): string { x.o.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const mk = () => ({ o: { v: "a" }, n: 1 }); const x: { o: V; n: number } = { ...mk(), n: 2 };
function main(): string { x.o.v = null; return JSON.stringify(x); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const x: { o: V } = { ...{ o: kept } };
function main(): string { x.o.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const mk = (): { o?: { v: string } } => ({ o: kept }); const x: { o: V } = { o: { v: "a" }, ...mk() };
function main(): string { x.o.v = null; return kept.v; }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const r = { o: { v: "a" } }; const x: { o: V } = { ...r };
function main(): string { x.o.v = null; return r.o.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const x: { o: V } = { ...{ get o() { return kept; } } };
function main(): string { x.o.v = null; return kept.v; }
"#,
            &[
                ("TS2322", "x", WRITABLE_MEMBER_INVARIANCE),
                ("STC0049", "get o", "feature:object-accessors"),
            ][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-888: of literals of one shape TypeScript keeps the first one's type; the
/// site's values are related apart, whatever their order.
#[test]
fn a_literal_that_a_union_drops_is_related_to_the_site_s_type() {
    for program in [
        r#"type V = { v: string | null };
const x: { o: V }[] = [{ o: { v: "a" } }, { o: { v: "b" } }, { o: { v: null } }];
function main(): string { for (const e of x) { e.o.v = null; } return JSON.stringify(x); }
"#,
        r#"type V = { v: string }; const kept = { v: "k" };
const x: { o: V }[] = [{ o: { v: "a" } }, { o: kept }];
function main(): string { for (const e of x) { e.o.v = "z"; } return String(kept.v); }
"#,
        r#"const kept = { v: "k" };
const x: readonly { readonly o: { readonly v: string | null } }[] = [{ o: { v: "a" } }, { o: kept }];
function main(): string { return JSON.stringify(x); }
"#,
        r#"const x: { a?: number; b: string; c?: string[] }[] = [{ b: "x" }, { b: "y", a: 1 }, { b: "z", c: ["q"] }];
function main(): string { return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const mk = () => ({ o: { v: "m" } });
const x: { o: V }[] = [{ o: { v: "a" } }, mk()];
function main(): string { for (const e of x) { e.o.v = null; } return JSON.stringify(x); }
"#,
        r#"const x: { r: () => { v: string | null } }[] = [{ r: () => ({ v: "a" }) }, { r: () => ({ v: "b" }) }];
function main(): string { return JSON.stringify(x.map((e) => e.r())); }
"#,
        r#"type V = { v: string | null };
const x: { o: V; p?: number }[] = [{ ...{ o: { v: "a" } } }, { ...{ o: { v: "b" } }, p: 1 }];
function main(): string { for (const e of x) { e.o.v = null; } return JSON.stringify(x); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
const x: { o: V }[] = [{ o: { v: "a" } }, { o: kept }];
function main(): string { for (const e of x) { e.o.v = null; } return String(kept.v); }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function pick(b: boolean): { o: V } { const x: { o: V } = b ? { o: { v: "a" } } : { o: kept }; return x; }
function main(): string { pick(false).o.v = null; return String(kept.v); }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
const x: { o: V }[] = [...[{ o: { v: "a" } }], { o: kept }];
function main(): string { for (const e of x) { e.o.v = null; } return String(kept.v); }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
const x: { o: V }[] = [{ o: kept }, { o: { v: "a" } }];
function main(): string { for (const e of x) { e.o.v = null; } return String(kept.v); }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
const x: V[][] = [[{ v: "a" }], [kept]];
function main(): string { for (const e of x) { for (const f of e) { f.v = null; } } return String(kept.v); }
"#,
            &[("TS2322", "kept", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
function f(b: boolean): V { return b ? { v: "a" } : kept; }
const kept = { v: "k" };
function main(): string { f(false).v = null; return String(kept.v); }
"#,
            &[("TS2322", "kept", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(b: { o: { v: string } } | null): { o: V } { return b ?? { o: { v: "a" } }; }
function main(): string { f({ o: kept }).o.v = null; return String(kept.v); }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
const n: number = 1;
const x: { o: V } = (n > 3 && { o: { v: "z" } }) || { o: kept };
function main(): string { x.o.v = null; return String(kept.v); }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(xs: { o: V }[]): void { for (const e of xs) { e.o.v = null; } }
function main(): string { f([{ o: { v: "a" } }, { o: kept }]); return String(kept.v); }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(x: { l: { o: V }[] }): void { for (const e of x.l) { e.o.v = null; } }
function main(): string { f({ l: [{ o: { v: "a" } }, { o: kept }] }); return String(kept.v); }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(...xs: { o: V }[]): void { for (const e of xs) { e.o.v = null; } }
function main(): string { f({ o: { v: "a" } }, { o: kept }); return String(kept.v); }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
function f(b: boolean): { o: V } { return { ...(b ? { o: { v: "a" } } : { o: kept }) }; }
function main(): string { f(false).o.v = null; return String(kept.v); }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const k: string = "a"; const j: string = "b";
const x: Record<string, { o: V }> = { [k]: { o: { v: "a" } }, [j]: { o: kept } };
function main(): string { x["b"]!.o.v = null; return String(kept.v); }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" };
const x: { o: V }[] = [{ o: { v: "a" } }, { o: kept }] satisfies { o: { v: string } }[];
function main(): string { for (const e of x) { e.o.v = null; } return String(kept.v); }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
const x = [[{ o: { v: "a" } }, { o: kept }], [{ o: { v: null as string | null } }]];
function main(): string { for (const e of x) { for (const f of e) { f.o.v = null; } } return String(kept.v); }
"#,
            &[(
                "TS2322",
                "[{ o: { v: \"a\" } }, { o: kept }]",
                WRITABLE_MEMBER_INVARIANCE,
            )][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// D-1235: `[{ v: "a" }, kept][1]` is `kept`, whatever literal gives the pin its
/// type; a table of values made there stays held by its reader.
#[test]
fn a_part_read_of_a_literal_is_the_value_it_reads() {
    for program in [
        r#"type V = { v: string | null };
const s: V = ({ o: { v: "a" }, n: 1 }).o;
function main(): string { s.v = null; return "x"; }
"#,
        r#"const s: (string | null)[] = [["a"], ["b"]][1]!;
function main(): string { s[0] = null; return "x"; }
"#,
        r#"type K = { kind: "a"; v: string | null } | { kind: "b" };
const s: K = [{ kind: "a" as const, v: "x" }][0]!;
function main(): string { return s.kind; }
"#,
        r#"type K = { kind: "a"; v: string | null } | { kind: "b" };
const s: K = { a: { kind: "a", v: "x" } as const, b: 1 }.a;
function main(): string { return s.kind; }
"#,
        r#"type V = { v: string | null };
const s: V = ({ a: { v: "a" } })?.a;
function main(): string { s.v = null; return "x"; }
"#,
        r#"type V = { v: string | null }; let last = { v: "z" };
const s: V[] = [[{ v: "a" }][0]!, { v: "b" }];
function main(): string { s[0]!.v = null; return last.v; }
"#,
        r#"class D { a = 1; } class E extends D { b = 1; }
const s: D = [new D(), new E()][1]!;
function main(): string { return "x"; }
"#,
        r#"type V = { v: string | null }; const k: "a" | "b" = Math.random() > 2 ? "a" : "b";
const s: V = ({ a: { v: "x" }, b: { v: "y" } })[k];
function main(): string { s.v = null; return "x"; }
"#,
        r#"type V = { v: string | null };
function f(k: "a" | "b"): V { return { a: { v: "x" }, b: { v: "y" } }[k]; }
function main(): string { f("a").v = null; return "x"; }
"#,
        r#"type V = { v: string | null };
function f(i: number): V { return [{ v: "x" }, { v: "y" }][i]!; }
function main(): string { f(1).v = null; return "x"; }
"#,
        r#"type V = { v: string | null };
function f(i: number): V { return [{ v: "x" }, { v: "y" }][i] ?? { v: "z" }; }
function main(): string { f(1).v = null; return "x"; }
"#,
        r#"type V = { f: (a: number) => string | null };
function f(k: "a" | "b"): V { return { a: { f: (a: number) => "x" }, b: { f: () => "y" } }[k]; }
function main(): string { return f("a").f(1) ?? "n"; }
"#,
        r#"function f(k: "a" | "b"): (a: number) => string | null { return { a: (a: number) => "x", b: () => "y" }[k]; }
function main(): string { return f("a")(1) ?? "n"; }
"#,
        r#"type V = { v: string | null };
function f(k: "a" | "b"): V | undefined { return { a: { v: "x" }, b: undefined }[k]; }
function main(): string { return "n"; }
"#,
        r#"class A { v: string | null = "a"; } class B extends A { w = 1; }
function f(k: "a" | "b"): A { return { a: new A(), b: new B() }[k]; }
function g(k: "a" | "b"): { v: string | null } { return { a: new A(), b: new B() }[k]; }
function main(): string { return "n"; }
"#,
        r#"type V = { v: string | null }; const x1 = { v: "a" };
function f(k: "a" | "b"): string { const t: { v: string } = { a: { v: "x" }, b: x1 }[k]; return t.v; }
function main(): string { return f("b"); }
"#,
        r#"type V = { v: string | null }; type W = { a: V; b: V };
function f(k: keyof W, w: W): V { return { ...w, a: { v: "x" } }[k]; }
function main(): string { return "n"; }
"#,
        r#"type V = { v: string | null };
function f(k: string): V { return { [k]: { v: "x" } }[k]!; }
function main(): string { f("a").v = null; return "x"; }
"#,
        r#"type V = { v: string | null };
function f(k: string): V { return { [k]: { v: "x" }, b: { v: "z" } }[k] ?? { v: "y" }; }
function main(): string { f("a").v = null; return "x"; }
"#,
        r#"type V = { v: string | null };
function f<K extends "a" | "b">(k: K): V { return { a: { v: "x" }, b: { v: "y" } }[k]; }
function main(): string { f("b").v = null; return "x"; }
"#,
        r#"type V = { v: string | null }; enum E { A, B } enum S { A = "a", B = "b" }
const mk = () => ({ v: "x" });
const t: Record<E, V> = { [E.A]: mk(), [E.B]: { v: "y" } };
function f(e: E): V { return { [E.A]: { v: "x" }, [E.B]: { v: "y" } }[e]; }
function g(e: S): V { return { [S.A]: { v: "x" }, [S.B]: { v: "y" } }[e]; }
function main(): string { t[E.A].v = null; f(E.A).v = null; g(S.B).v = null; return mk().v; }
"#,
        r#"type R = Record<string, (string | null)[]>;
function f(k: "a" | "b"): (string | null)[] { return { a: ["x"], b: [] }[k]; }
function g(k: "a" | "b"): R { return { a: { q: ["x"] }, b: { r: ["y", null] } }[k]; }
function main(): string { return f("a").concat(g("a")["q"]!).join(); }
"#,
        r#"type V = { v: string | null }; let l1 = 1;
const s: { o: V; n: number } = { o: [{ v: "a" }][0]!, n: (l1 = 2) };
function main(): string { s.o.v = null; return "x"; }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null };
function id<T>(t: T): T { return t; }
const x2 = id({ v: "a" });
const s5: { o: V } = [{ o: { v: "a" } }, (() => { const o = x2; return { o }; })()][1]!;
function main(): string { s5.o.v = null; return x2.v; }
"#,
            &[("TS2322", "s5", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
const x2 = { v: "a" };
const s5: { o: V } = [{ o: { v: "a" } }, (() => { const o = x2; return { o }; })()][1]!;
function main(): string { s5.o.v = null; return x2.v; }
"#,
            &[("TS2322", "s5", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
const x2 = { v: "a" };
const s5: { o: V } = [{ o: { v: "a" } }, { o: x2 }][1]!;
function main(): string { s5.o.v = null; return x2.v; }
"#,
            &[("TS2322", "s5", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null };
const x2 = { v: "a" };
const s5: { o: V } = [{ o: { v: "a" } }, (() => ({ o: x2 }))()][1]!;
function main(): string { s5.o.v = null; return x2.v; }
"#,
            &[("TS2322", "s5", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const k: string = "o"; const x1 = { v: "a" };
const s: V = ({ o: { v: "a" }, [k]: x1 })["o"];
function main(): string { s.v = null; return x1.v; }
"#,
            &[("TS2322", "s", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const k: string = "o"; const x1 = { v: "a" };
const s: { z: V } = { z: ({ o: { v: "a" }, [k]: x1 }).o };
function main(): string { s.z.v = null; return x1.v; }
"#,
            &[("TS2322", "z", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const names = ["b"];
const s: (string | null)[] = [["a"], names][1]!;
function main(): string { s[0] = null; return names[0]!; }
"#,
            &[("TS2322", "s", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"const names = ["b"];
const s: { z: (string | null)[] } = { z: ({ o: ["a"], ...{ q: 1 }, o2: names }).o2 };
function main(): string { s.z[0] = null; return names[0]!; }
"#,
            &[("TS2322", "z", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"class D { a = 1; } class E { a = 1; }
const s: D = [new D(), new E()][1]!;
function main(): string { return "x"; }
"#,
            &[("TS2322", "s", NOMINAL_CLASSES)][..],
        ),
        (
            r#"type V = { v: string | null }; const x1 = { v: "a" };
function f(k: "a" | "b"): V { return { a: { v: "x" }, b: x1 }[k]; }
function main(): string { f("b").v = null; return x1.v; }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const x1 = { v: "a" };
function f(k: string): V { return { [k]: { v: "x" }, b: x1 }[k]!; }
function main(): string { f("b").v = null; return x1.v; }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const x1 = { v: "a" };
function f<K extends "a" | "b">(k: K): V { return { a: { v: "x" }, b: x1 }[k]; }
function main(): string { f("b").v = null; return x1.v; }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1 = { v: "q" };
const s: V[] = [{ v: "b" }, (l1 = [{ v: "a" }][0]!)];
function main(): string { for (const e of s) e.v = null; return l1.v; }
"#,
            &[(
                "TS2322",
                "l1 = [{ v: \"a\" }][0]!",
                WRITABLE_MEMBER_INVARIANCE,
            )][..],
        ),
        (
            r#"type V = { v: string | null }; let l1 = { v: "q" };
const s: { o: V } = { o: (l1 = ({ o: { v: "a" } }).o) };
function main(): string { s.o.v = null; return l1.v; }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1 = { v: "q" };
const s: { o: V } = { o: (l1 = ({ o: { v: "a" } }).o ?? { v: "b" }) };
function main(): string { s.o.v = null; return l1.v; }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1 = { v: "q" };
const s: V = [(l1 = { v: "a" })][0]!;
function main(): string { s.v = null; return l1.v; }
"#,
            &[("TS2322", "s", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1 = { v: "q" };
const s: V = l1 = [{ v: "a" }][0]!;
function main(): string { s.v = null; return l1.v; }
"#,
            &[("TS2322", "s", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1 = { v: "q" };
const s: { o: V } = { o: [(l1 = { v: "a" })][0]! };
function main(): string { s.o.v = null; return l1.v; }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1 = { v: "q" };
const s: { o: V } = { o: { a: { v: "z" }, b: (l1 = { v: "a" }) }.b };
function main(): string { s.o.v = null; return l1.v; }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1: { v: string }[] = [];
const s: { o: V } = { o: (l1 = [{ v: "a" }])[0]! };
function main(): string { s.o.v = null; return l1[0]!.v; }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let l1: { v: string }[] = [];
const s: V = (l1 = [{ v: "a" }])[0]!;
function main(): string { s.v = null; return l1[0]!.v; }
"#,
            &[("TS2322", "s", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-893: a computed name or a spread written after a member may give it
/// another value; not one whose key or values cannot.
#[test]
fn a_member_that_a_later_key_may_write_is_the_key_s_value() {
    for program in [
        r#"type V = { v: string | null }; const inner = { v: "k" };
function f(k: "q" | "p"): { o: V } { return { o: { v: "a" }, [k]: inner }; }
function main(): string { f("q").o.v = null; return String(inner.v); }
"#,
        r#"type V = { v: string | null }; const k: string = "o";
const h: { o: V } = { o: { v: "a" }, [k]: { v: "b" } };
function main(): string { h.o.v = null; return JSON.stringify(h); }
"#,
        r#"type V = { v: string | null }; const inner = { v: "k" }; const k: number = 3;
const h: { o: V } = { o: { v: "a" }, [k]: inner };
function main(): string { h.o.v = null; return JSON.stringify(h); }
"#,
        r#"type V = { v: string | null }; const inner = { v: "k" }; const k: string = "o";
const h: { o: V } = { [k]: inner, o: { v: "a" } };
function main(): string { h.o.v = null; return JSON.stringify(inner); }
"#,
        r#"type V = { v: string | null }; const k: string = "z";
const h: { o: V } = { o: { v: "a" }, [k]: 5 };
function main(): string { h.o.v = null; return JSON.stringify(h); }
"#,
        r#"const inner = { v: "k" }; const r: Record<string, { v: string }> = { o: inner };
const h: { o: { v: string } } = { o: { v: "a" }, ...r };
function main(): string { h.o.v = "n"; return String(inner.v); }
"#,
        r#"type V = { v: string | null }; const r: Record<string, { v: string | null }> = { o: { v: "z" } };
const h: { o: V } = { o: { v: "a" }, ...r };
function main(): string { h.o.v = null; return String(r["o"]!.v); }
"#,
        r#"type V = { v: string | null }; const k: string = "z"; const x: { o: V } = { o: { v: "a" }, [k]: [{ v: "b" }][0]! };
function main(): string { x.o.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const x: { o: V } = { o: { v: "a" }, ...((): Record<string, { v: string }> => ({ z: { v: "q" } }))() };
function main(): string { x.o.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const k: string = "z"; const mk = () => ({ o: { v: "a" }, [k]: { v: "b" } }); const x: { o: V } = mk();
function main(): string { x.o.v = null; return JSON.stringify(x); }
"#,
        r#"type V = { v: string | null }; const k: string = "z"; const mk = () => ({ o: { v: "a" }, [k]: { v: "b" }, n: 1 }); const x: { o: V; n: number } = mk();
function main(): string { x.o.v = null; return JSON.stringify(x.n); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; const inner = { v: "k" }; const k: string = "o";
const h: { o: V } = { o: { v: "a" }, [k]: inner };
function main(): string { h.o.v = null; return String(inner.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const inner = { v: "k" }; const r: Record<string, { v: string }> = { o: inner };
const h: { o: V } = { o: { v: "a" }, ...r };
function main(): string { h.o.v = null; return String(inner.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const inner = { v: "k" }; const k: `${string}` = "o";
const h: { o: V } = { o: { v: "a" }, [k]: inner };
function main(): string { h.o.v = null; return String(inner.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const inner = { v: "k" };
function f(k: "o" | "p"): { o: V } { return { o: { v: "a" }, [k]: inner }; }
function main(): string { f("o").o.v = null; return String(inner.v); }
"#,
            &[("TS2322", "return", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const inner = { v: "k" }; const k: string = "o";
function f(h: { o: V }): void { h.o.v = null; }
function main(): string { f({ o: { v: "a" }, [k]: inner }); return String(inner.v); }
"#,
            &[(
                "TS2345",
                "{ o: { v: \"a\" }, [k]: inner }",
                WRITABLE_MEMBER_INVARIANCE,
            )][..],
        ),
        (
            r#"type V = { v: string | null }; const inner = { v: "k" }; const r: Record<string, { v: string }> = { o: inner };
const h: { o: V }[] = [{ o: { v: "a" }, ...r }];
function main(): string { h[0]!.o.v = null; return String(inner.v); }
"#,
            &[(
                "TS2322",
                "{ o: { v: \"a\" }, ...r }",
                WRITABLE_MEMBER_INVARIANCE,
            )][..],
        ),
        (
            r#"type V = { v: string | null }; const inner = { v: "k" }; const r: Record<string, { v: string }> = { o: inner };
const h: { p: { o: V } } = { p: { o: { v: "a" }, ...r } };
function main(): string { h.p.o.v = null; return String(inner.v); }
"#,
            &[("TS2322", "p", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const k: string = "o"; const mk = () => ({ o: { v: "a" }, [k]: kept }); const x: { o: V } = mk();
function main(): string { x.o.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const k: string = "o"; const mk = () => ({ o: { v: "a" }, [k]: { v: "c" }, [k]: kept }); const x: { o: V } = mk();
function main(): string { x.o.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const k: string = "o"; const mk = () => ({ o: { p: { v: "a" } }, [k]: { p: kept } }); const x: { o: { p: V } } = mk();
function main(): string { x.o.p.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; const kept = { v: "k" }; const k: string = "o"; const x: { o: { p: V } } = { o: { p: { v: "a" } }, [k]: { p: kept } };
function main(): string { x.o.p.v = null; return kept.v; }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-896: a function that declares its `this`, and a method of another object,
/// may keep the literal it is called on.
#[test]
fn a_literal_a_member_s_function_may_keep_is_held_by_it() {
    for program in [
        r#"interface I { v: string; keep(): void }
class H implements I { v = "h"; keep(): void { } }
const hh: I = new H(); const o = { m(): void { } };
const x: { v: string; keep: () => void } = { v: "a", keep: hh.keep };
const y: { v: string | null; m: () => void } = { v: "a", m: o.m };
const z: { v: string | null; m: (...xs: unknown[]) => void } = { v: "a", m: console.log };
function main(): string { y.v = null; z.v = null; return x.v + String(y.v) + String(z.v); }
"#,
        r#"type V = { v: string | null }; let kept: { v: string } = { v: "k" };
class H { v = "h"; static keep(): void { } }
const x: V & { keep: () => void } = { v: "a", keep: H.keep };
function main(): string { x.keep(); x.v = null; return String(kept.v); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; let kept: { v: string } = { v: "k" };
interface I { v: string; keep(): void }
class H implements I { v = "h"; keep(): void { kept = this; } }
const hh: I = new H();
const x: V & { keep: () => void } = { v: "a", keep: hh.keep };
function main(): string { x.keep(); x.v = null; return String(kept.v); }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let kept: { v: string } = { v: "k" };
interface I { v: string; keep(): void }
class H implements I { v = "h"; keep(): void { kept = this; } }
const hh: I = new H();
const x: { q: V & { keep: () => void } } = { q: { v: "a", keep: hh.keep } };
function main(): string { x.q.keep(); x.q.v = null; return String(kept.v); }
"#,
            &[("TS2322", "q", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"type V = { v: string | null }; let kept: { v: string } = { v: "k" };
function keep(this: { v: string }): void { kept = this; }
const x: V & { keep(): void } = { v: "a", keep };
function main(): string { x.keep(); x.v = null; return String(kept.v); }
"#,
            &[("STC0113", "this: { v: string }", "this-outside-class")][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-822: only what is below the assignment is held by its target too.
#[test]
fn a_literal_beside_an_assignment_is_held_at_the_site_alone() {
    for program in [
        r#"let o: { p: number } = { p: 0 };
const v: { q: unknown; r: unknown[] } = { q: (o = { p: 2 }), r: [1] };
function main(): string { v.r.push("x"); return JSON.stringify(v); }
"#,
        r#"let a: number[] = [];
const v: { q: number[]; r: unknown[] } = { q: (a = [2]), r: [1] };
function main(): string { v.r.push("x"); return JSON.stringify([a, v]); }
"#,
        r#"let o: { p: number } = { p: 0 };
function f(v: { q: unknown; r: unknown[] }): string { v.r.push("x"); return JSON.stringify(v); }
function main(): string { return f({ q: (o = { p: 2 }), r: [1] }); }
"#,
        r#"let o: { p: number } = { p: 0 };
const mk = () => ({ z: 1 });
const v: { q: unknown; r: unknown[]; s: { z: number | null } } = { q: (o = { p: 2 }), r: [1], s: mk() };
function main(): string { v.s.z = null; v.r.push("x"); return JSON.stringify(v); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"let o: { p: number | string } = { p: 0 };
const v: { q: { p: number | string }; r: unknown[] } = { q: (o = { p: 2 }), r: [1] };
function main(): string { v.q.p = "x"; return JSON.stringify([v, o]); }
"#,
            &[("TS2322", "q", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"let o: { p: number } = { p: 0 };
const v: { q: { p: number | string }; r: unknown[] } = { q: (o = { p: 2 }), r: [1] };
function main(): string { v.q.p = "x"; return JSON.stringify(o); }
"#,
            &[("TS2322", "q", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"let a: number[] = [];
const v: { q: unknown[]; r: unknown[] } = { q: (a = [2]), r: [1] };
function main(): string { v.q.push("x"); return JSON.stringify(a); }
"#,
            &[("TS2322", "q", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"let a: number[] = [];
const v: unknown[][] = [[1], (a = [2])];
function main(): string { v[1]!.push("x"); return JSON.stringify([a, v]); }
"#,
            &[
                ("TS2322", "[1]", ARRAY_INVARIANCE),
                ("TS2322", "a = [2]", ARRAY_INVARIANCE),
            ][..],
        ),
        (
            r#"let o: { p: { n: number[] } } = { p: { n: [] } };
const v: { q: { p: { n: unknown[] } }; r: unknown[] } = { q: (o = { p: { n: [2] } }), r: [1] };
function main(): string { v.q.p.n.push("x"); return JSON.stringify(o); }
"#,
            &[("TS2322", "n", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"let a: { v: string }[] = [];
const v: { q: { v: string | null }[]; r: unknown[] } = { q: [...(a = [{ v: "k" }])], r: [1] };
function main(): string { v.q[0]!.v = null; return JSON.stringify(a); }
"#,
            &[
                (
                    "TS2322",
                    "...(a = [{ v: \"k\" }])",
                    WRITABLE_MEMBER_INVARIANCE,
                ),
                ("TS2322", "r", ARRAY_INVARIANCE),
            ][..],
        ),
        (
            r"let o: { p: number } = { p: 0 }; let u: { p: number } = { p: 0 };
const mk = () => ({ w: (o = { p: 1 }) });
const v: { q: unknown; s: { w: { p: number | null } } } = { q: (u = { p: 2 }), s: mk() };
function main(): string { v.s.w.p = null; return JSON.stringify(o); }
",
            &[("TS2322", "s", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-825: a function that an assignment's target holds too still makes its
/// literal at each call; what it returns of another's is held there.
#[test]
fn a_function_s_literal_is_made_at_each_call_in_an_aliased_run() {
    for program in [
        r#"let g: () => { v: string } = () => ({ v: "a" });
const h: [() => { v: string | null }] = [g = () => ({ v: "b" })];
function main(): string { const x = h[0](); x.v = null; return JSON.stringify(g()); }
"#,
        r#"let g: { f(): { v: string } } = { f: () => ({ v: "z" }) };
const h: [{ readonly f: () => { v: string | null } }] = [g = { f: () => ({ v: "b" }) }];
function main(): string { const x = h[0].f(); x.v = null; return JSON.stringify(g.f()); }
"#,
        r#"function mk() { return { v: "q", l: ["a"] }; }
let g: () => { v: string; l: string[] } = mk;
const h: [() => { v: string | null; l: (string | null)[] }] = [g = mk];
function main(): string { const x = h[0](); x.v = null; x.l.push(null); return JSON.stringify(g()); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"const kept = { v: "a" };
let g: () => { v: string } = () => kept;
const h: [() => { v: string | null }] = [g = () => kept];
function main(): string { const x = h[0](); x.v = null; return JSON.stringify(kept); }
"#,
            &[("TS2322", "kept", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "a" };
let g: () => { o: { v: string } } = () => ({ o: kept });
const h: [() => { o: { v: string | null } }] = [g = () => ({ o: kept })];
function main(): string { const x = h[0](); x.o.v = null; return JSON.stringify(kept); }
"#,
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = ["a"];
let g: () => string[] = () => [];
const h: [() => (string | null)[]] = [g = () => kept];
function main(): string { h[0]().push(null); return JSON.stringify(kept); }
"#,
            &[("TS2322", "kept", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"let g: { f: { v: string } } = { f: { v: "z" } };
const h: [{ f: { v: string | null } }] = [g = { f: { v: "b" } }];
function main(): string { h[0].f.v = null; return JSON.stringify(g); }
"#,
            &[("TS2322", "f", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r"let o: { p: number } = { p: 0 };
let g: () => { a: { p: number } } = () => ({ a: { p: 1 } });
const h: [() => { a: { p: number | null } }] = [g = () => ({ a: (o = { p: 2 }) })];
function main(): string { h[0]().a.p = null; return JSON.stringify(o); }
",
            &[("TS2322", "a", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r"let o: { p: number } = { p: 0 };
const h: () => { a: { p: number | null } } = () => ({ a: (o = { p: 2 }) });
function main(): string { h().a.p = null; return JSON.stringify(o); }
",
            &[("TS2322", "a", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r"let o: { p: number } = { p: 0 };
const h: { h: () => { a: { p: number | null } }; z: unknown } = { h: () => ({ a: (o = { p: 2 }) }), z: (o = { p: 1 }) };
function main(): string { h.h().a.p = null; return JSON.stringify(o); }
",
            &[("TS2322", "a", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// Rows `optional-member-width` (O-33) and `index-variance` (O-47): a literal known
/// by a name, a written return type, an argument or a part may hold what a spread or
/// a computed name gave it, of which its type tells nothing (D-1234); one whose
/// members are all known declares them.
#[test]
fn a_literal_known_by_a_name_declares_what_it_holds() {
    for program in [
        r#"function f(): { a?: string; b?: string } { const s = { a: "x" }; const w: { a?: string; b?: string } = s; return w; }
function main(): string { return JSON.stringify(f()); }
"#,
        r#"function mk(): { a: string } { return { a: "q" }; } const w: { a?: string; b?: string } = mk();
function main(): string { return JSON.stringify(w); }
"#,
        r#"type V = { v: string | null; w: number };
function f(b: { w: number }): V { const c = { ...b, v: "x" }; return c; }
function main(): string { return JSON.stringify(f({ w: 1 })); }
"#,
        r#"function f(): { a?: string; b?: string; c: number } { const s = { a: "x" }; const t = { ...s, c: 1 }; return t; }
function main(): string { return JSON.stringify(f()); }
"#,
        r#"function mk(k: string) { return { [k]: { v: "a" } }; } const w: Record<string, { v: string | null }> = mk("a");
function g(k: string): Record<string, string | null> { const o = { [k]: "a" }; return o; }
function main(): string { return JSON.stringify([w, g("z")]); }
"#,
        r#"type V = { v: string | null };
function f(): Record<string, V> { const c = { a: { v: "q" } }; const d = { ...c, b: { v: "z" } }; return d; }
function main(): string { return JSON.stringify(f()); }
"#,
    ] {
        accepted(program);
    }
    for (program, at, row) in [
        (
            r#"interface Base { id: string }
interface Full { id: string; note?: string }
function toFull(b: Base): Full { const copy = { ...b }; return copy; }
function main(): string { const raw = { id: "a", note: 5 }; return typeof toFull(raw).note; }
"#,
            "return",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r#"interface Opt { timeout?: number; retries?: number }
function f(key: string, val: string): Opt { const o = { [key]: val }; return o; }
function main(): string { return typeof f("timeout", "x").timeout; }
"#,
            "return",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r#"function clone(b: { id: string }): { id: string } { return { ...b }; }
const raw = { id: "a", note: 5 }; const x: { id: string; note?: string } = clone(raw);
function main(): string { return typeof x.note; }
"#,
            "x",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r#"function mk(k: string): Record<string, number> { return { [k]: 5 }; } const w: { o?: string } = mk("o");
function main(): string { return typeof w.o; }
"#,
            "w",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r"function id(x: { a: number }) { return x; }
const u = { a: 1, o: 5 }; const v: { a: number } = u;
const w: { a: number; o?: string } = id({ ...v });
function main(): string { return typeof w.o; }
",
            "w",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r#"const k: string = ["o"][0]!;
const s = { p: { [k]: 5 } }; const w: { o?: string } = s.p;
function main(): string { return typeof w.o; }
"#,
            "w",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r#"const k: string = ["o"][0]!;
const s = [{ [k]: 5 }]; const w: { o?: string }[] = s;
function main(): string { return typeof w[0]!.o; }
"#,
            "w",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r#"const s = ["o"].map((k) => ({ [k]: 5 })); const w: { o?: string }[] = s;
function main(): string { return typeof w[0]!.o; }
"#,
            "w",
            OPTIONAL_MEMBER_WIDTH,
        ),
        (
            r#"type V = { v: string | null };
function f(u: { a: { v: string } }) { const c = { ...u, a: { v: "q" } }; const w: Record<string, V> = c; w["h"]!.v = null; }
function main(): string { const h = { v: "h" }; const u = { a: { v: "1" }, h }; f(u); return JSON.stringify(h.v); }
"#,
            "w",
            INDEX_VARIANCE,
        ),
    ] {
        refused(program, &[("TS2322", at, row)]);
    }
}

/// A part read of one of several literals, by a conditional or an operator, is what
/// any of them holds (D-1235).
#[test]
fn a_part_read_of_one_of_several_literals_is_any_of_theirs() {
    accepted(
        r#"type V = { v: string | null };
function f(b: boolean): V { const w: V = (b ? { o: { v: "a" } } : { o: { v: "b" } }).o; w.v = null; return w; }
function main(): string { return JSON.stringify(f(false)); }
"#,
    );
    for program in [
        r#"type V = { v: string | null };
function f(b: boolean, k: { v: string }) { const w: V = (b ? { o: { v: "a" } } : { o: k }).o; w.v = null; }
function main(): string { const k = { v: "a" }; f(false, k); return JSON.stringify(k.v); }
"#,
        r#"type V = { v: string | null };
function f(b: boolean, k: { v: string }) { const w: V = ((b ? { o: { v: "a" } } : null) ?? { o: k }).o; w.v = null; }
function main(): string { const k = { v: "a" }; f(false, k); return JSON.stringify(k.v); }
"#,
    ] {
        refused(program, &[("TS2322", "w", WRITABLE_MEMBER_INVARIANCE)]);
    }
}

/// I-893: a spread of a type parameter gives what its constraint declares.
#[test]
fn a_member_before_a_spread_type_parameter_may_be_its_value() {
    accepted(
        r#"function f<T extends { o?: { v: string } }>(t: T): string { const w: { o: { v: string }; q: number } = { o: { v: "a" }, q: 1, ...t }; return w.o.v; }
function main(): string { return f({ o: { v: "k" } }); }
"#,
    );
    for program in [
        r#"type V = { v: string | null };
function f<T extends Record<string, { v: string }>>(t: T): void { const w: { o: V } = { o: { v: "a" }, ...t }; w.o.v = null; }
function main(): string { const kept = { v: "k" }; f({ o: kept }); return JSON.stringify(kept.v); }
"#,
        r#"type V = { v: string | null };
function f<T extends { o?: { v: string } }>(t: T): void { const w: { o: V } = { o: { v: "a" }, ...t }; w.o.v = null; }
function main(): string { const kept = { v: "k" }; f({ o: kept }); return JSON.stringify(kept.v); }
"#,
    ] {
        refused(program, &[("TS2322", "w", WRITABLE_MEMBER_INVARIANCE)]);
    }
}

/// The answer for one instance of a generic function's literal is no other's
/// (D-1230), whichever is asked first.
#[test]
fn each_instance_of_a_literal_is_asked_of_the_functions_it_holds() {
    refused(
        r#"interface I { v: string; keep(): void }
let kept: { v: string } = { v: "k" };
class H implements I { v = "h"; keep(): void { kept = this; } }
const hh: I = new H();
type V = { v: string | null; keep: () => void };
function mk<T>(k: T) { return { v: "a", keep: k }; }
const y: V = mk(() => {});
const x: V = mk(hh.keep);
function main(): string { x.keep(); x.v = null; y.v = null; return String(kept.v); }
"#,
        &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)],
    );
    refused(
        r#"interface I { v: string; keep(): void }
class H implements I { v = "h"; keep(): void { } }
const hh: I = new H();
type V = { v: string | null; keep: () => void };
function mk<T>(k: T) { return { v: "a", keep: k }; }
const z: V | string = mk(hh.keep).v;
const w: { v: string | number; keep: () => void } = mk(hh.keep);
const y: V = mk(() => {});
function main(): string { y.v = null; return String(y.v); }
"#,
        &[("TS2322", "w", WRITABLE_MEMBER_INVARIANCE)],
    );
}

/// A member written by a shorthand or as a method, beside a union that drops a
/// literal, is its own and not a spread's before it (D-1229).
#[test]
fn a_shorthand_beside_a_dropped_literal_has_its_own_type() {
    accepted(
        r#"type Q = { o: { v: string | null } };
type W = { m: { z: string | null }; q: Q };
const s = { m: { z: "s" } };
const m: { z: string | null } = { z: "k" };
const kept: { v: string | null } = { v: "z" };
function f(b: boolean): W { const l: W = { ...s, m, q: b ? { o: { v: "a" } } : { o: kept } }; return l; }
function main(): string { f(false).q.o.v = null; f(true).m.z = null; return String(kept.v) + s.m.z + String(m.z); }
"#,
    );
    for program in [
        r#"type Q = { o: { v: string | null } };
type W = { m: string; q: Q };
const kept = { v: "z" };
const s = { m: 1 };
const m = "k";
function f(b: boolean): W { const l: W = { ...s, m, q: b ? { o: { v: "a" } } : { o: kept } }; return l; }
function main(): string { f(false).q.o.v = null; return String(kept.v) + s.m; }
"#,
        r#"type Q = { o: { v: string | null } };
type W = { q: Q; m(): string };
const kept = { v: "z" };
const s = { m: 1 };
function f(b: boolean): W { const l: W = { ...s, m() { return "m"; }, q: b ? { o: { v: "a" } } : { o: kept } }; return l; }
function main(): string { f(false).q.o.v = null; return String(kept.v) + s.m; }
"#,
    ] {
        refused(program, &[("TS2322", "q", WRITABLE_MEMBER_INVARIANCE)]);
    }
}

/// A part read of a literal that TypeScript rejects has that error alone.
#[test]
fn a_rejected_read_of_a_literal_has_one_error() {
    const VIEW: &str =
        "type V = { v: string | null };\nconst kept = { v: \"k\" };\nconst key: string = \"0\";\n";
    for (read, code) in [
        (
            "const x: readonly V[] = [{ v: \"a\" }, { v: \"b\" }][key];",
            "TS7015",
        ),
        ("const x: readonly V[] = [{ v: \"a\" }].nope;", "TS2339"),
        ("const x: V = [{ v: \"a\" }, kept][key];", "TS7015"),
    ] {
        let program = format!("{VIEW}{read}\n");
        for pin in [true, false] {
            let codes: Vec<String> = checked(&program, pin)
                .iter()
                .map(|error| error.code.to_string())
                .collect();
            assert_eq!(codes, [code], "{program}");
        }
    }
}

/// I-825: the error at a function written there names what the function is refused
/// for, not what each call makes: its rest (row `rest-and-overrides`, O-35(b)), but
/// where a part of the result is held elsewhere.
#[test]
fn an_error_at_a_function_names_its_own_cause() {
    const REST: &str = "rest-and-overrides";
    for (program, error) in [
        (
            r"function f<P extends unknown[]>(a: (...p: P) => Record<string, unknown>, b: (...p: P) => void): string { return typeof a + typeof b; }
function main(): string { return f((p) => ({ p }), (q: number) => { q; }); }
",
            ("TS2345", "(p) => ({ p })", REST),
        ),
        (
            r"const h: (...p: number[]) => { v: number | null } = (p) => ({ v: p });
function main(): string { return JSON.stringify(h(1)); }
",
            ("TS2322", "h", REST),
        ),
        (
            r"const h: (...p: number[]) => { readonly o: { v: number | null } } = (p) => ({ o: { v: p } });
function main(): string { return JSON.stringify(h(1)); }
",
            ("TS2322", "h", REST),
        ),
        (
            r"const kept: { v: number } = { v: 1 };
const h: (p: number) => { readonly o: { v: number | null } } = (p) => ({ o: kept });
function main(): string { h(1).o.v = null; return JSON.stringify(kept); }
",
            ("TS2322", "o", WRITABLE_MEMBER_INVARIANCE),
        ),
    ] {
        refused(program, &[error]);
    }
}

/// A member at any depth of a `const`'s literal that the program assigns, or an
/// array there that it fills, may hold another function (D-1231).
#[test]
fn a_nested_member_that_the_program_writes_again_is_followed() {
    for program in [
        r#"const api = { x: [() => ({ v: "a" })] };
const other: number[] = []; other.push(3); other[0] = 4;
const h: { readonly x: readonly (() => { v: string | null })[] } = api;
function main(): string { h.x[0]!().v = null; return String(h.x[0]!().v); }
"#,
        r#"const api = { x: { make: () => ({ v: "a" }) } };
const h: { readonly x: { readonly make: () => { v: string | null } } } = api;
function main(): string { h.x.make().v = null; return String(h.x.make().v); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"const kept = { v: "k" };
const api = { x: { make: () => ({ v: "a" }) } };
api.x.make = () => kept;
const h: { readonly x: { readonly make: () => { v: string | null } } } = api;
function main(): string { h.x.make().v = null; return String(kept.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
const api = { x: { make: () => ({ v: "a" }) } };
api.x.make = () => kept;
const h: { readonly q: { readonly x: { readonly make: () => { v: string | null } } } } = { q: api };
function main(): string { h.q.x.make().v = null; return String(kept.v); }
"#,
            &[("TS2322", "q", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
const api = { make: () => ({ v: "a" }) };
api.make = () => kept;
const h: { readonly make: () => { v: string | null } } = api;
function main(): string { h.make().v = null; return String(kept.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
const api = { x: [() => ({ v: "a" })] };
api.x[0] = () => kept;
const h: { readonly x: readonly (() => { v: string | null })[] } = api;
function main(): string { h.x[0]!().v = null; return String(kept.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
let g: { f: () => { v: string } } = { f: () => ({ v: "z" }) };
const h: [{ readonly f: () => { v: string | null } }] = [g = { f: () => ({ v: "b" }) }];
g.f = () => kept;
function main(): string { h[0].f().v = null; return String(kept.v); }
"#,
            &[("TS2322", "f", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
let g: { o: { f: () => { v: string } } } = { o: { f: () => ({ v: "z" }) } };
const h: [{ readonly o: { readonly f: () => { v: string | null } } }] = [g = { o: { f: () => ({ v: "b" }) } }];
g.o.f = () => kept;
function main(): string { h[0].o.f().v = null; return String(kept.v); }
"#,
            &[("TS2322", "f", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
let g: (() => { v: string })[] = [];
const h: [readonly (() => { v: string | null })[]] = [g = [() => ({ v: "b" })]];
g[0] = () => kept;
function main(): string { h[0][0]!().v = null; return String(kept.v); }
"#,
            &[("TS2322", "() => ({ v: \"b\" })", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
let g: (() => { v: string })[] = [];
const h: [{ readonly z: readonly (() => { v: string | null })[] }] = [{ z: (g = [() => ({ v: "b" })]) }];
g.push(() => kept);
function main(): string { h[0].z[1]!().v = null; return String(kept.v); }
"#,
            &[("TS2322", "() => ({ v: \"b\" })", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
const api = { x: [() => ({ v: "a" })] };
api.x.push(() => kept);
const h: { readonly x: readonly (() => { v: string | null })[] } = api;
function main(): string { h.x[1]!().v = null; return String(kept.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kept = { v: "k" };
const api = { x: [() => ({ v: "a" })] };
function add<T>(xs: T[], x: T): void { xs.push(x); }
add(api.x, () => kept);
const h: { readonly x: readonly (() => { v: string | null })[] } = api;
function main(): string { h.x[1]!().v = null; return String(kept.v); }
"#,
            &[("TS2322", "h", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// A call's argument is checked more than once, each check with a type of its
/// own (D-1231).
#[test]
fn an_argument_s_literal_is_the_one_its_call_makes() {
    for program in [
        r#"const mk = () => [1];
function f(v: { q: unknown; r: unknown[] }): string { v.r.push("x"); return JSON.stringify(v); }
function main(): string { return f({ q: 1, r: mk() }); }
"#,
        r#"let o: { p: number } = { p: 0 }; const mk = () => [1];
function f(v: { q: unknown; r: unknown[] }): string { v.r.push("x"); return JSON.stringify(v); }
function main(): string { return f({ q: (o = { p: 2 }), r: mk() }); }
"#,
        r"let o: { p: number } = { p: 0 };
function f(): { q: unknown; r: unknown[] } { return { q: (o = { p: 2 }), r: [1] }; }
function main(): string { return JSON.stringify(f()); }
",
        r"let o: { p: number } = { p: 0 };
function main(): string { const v: { q: unknown; r: unknown[] } = { q: (o = { p: 2 }), r: [1] }; return JSON.stringify(v); }
",
        r#"type P = { p: number | string };
let o: P = { p: 0 };
const v: { q: P; r: unknown[] } = { q: (o = { p: 2 }), r: [1] };
function main(): string { v.q.p = "x"; return JSON.stringify([v, o]); }
"#,
    ] {
        accepted(program);
    }
}

/// I-924: `filter`, `slice`, `sort` and `reverse` of `match(…) ?? []`.
#[test]
fn an_array_method_of_a_union_makes_an_array_of_its_own() {
    for program in [
        r#"function main(): string { const words = ("ab cd".match(/\w+/g) ?? []).filter((word) => word !== undefined); return JSON.stringify(words); }
"#,
        r#"function main(): string { const words: (string | undefined | null)[] = ("ab cd".match(/\w+/g) ?? []).filter((word) => word !== undefined); words.push(null); return JSON.stringify(words); }
"#,
        r#"function main(): string { const words = ("ab cd".match(/\w+/g) ?? []).map((word) => word); return JSON.stringify(words); }
"#,
        r#"function main(): string { const words = ("ab cd".match(/\w+/g) ?? []).slice(1); return JSON.stringify(words); }
"#,
        r#"function main(): string { const words = ("cd ab".match(/\w+/g) ?? []).sort(); return JSON.stringify(words); }
"#,
        r#"function main(): string { const words = ("cd ab".match(/\w+/g) ?? []).reverse(); return JSON.stringify(words); }
"#,
        r#"function main(): string { const words = ("cd ab".match(/\w+/g) ?? []).flatMap((w) => [w]); return JSON.stringify(words); }
"#,
        r#"function main(): string { const words = ("ab cd".match(/\w+/g) || []).filter((word) => word !== undefined); return JSON.stringify(words); }
"#,
        r#"function f(m: string[] | null): (string | null)[] { return (m ? m : []).filter((word) => word !== ""); }
function main(): string { return JSON.stringify(f(["a"])); }
"#,
        r#"const flag = [1].length > 0;
const x = (flag ? ["b", "a"] : [null as string | null]).sort();
function main(): string { x.push(null); return JSON.stringify(x); }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"type V = { v: string | null }; const kept: { v: string }[] = [{ v: "k" }]; const nulls: V[] = [{ v: null }]; const flag = [1].length > 0;
const x = (flag ? kept : nulls).filter((e) => e.v !== "");
function main(): string { for (const e of x) { e.v = null; } return String(kept[0]!.v); }
"#,
            &[("TS2322", "kept", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const ks: string[] = ["a"]; const ns: (string | null)[] = [null]; const flag = [1].length > 0;
const x = (flag ? ks : ns).sort();
function main(): string { x.push(null); return JSON.stringify(ks); }
"#,
            &[("TS2322", "ks", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"type W = { v: string | null }; const ks: { v: string }[] = [{ v: "k" }]; const flag = [1].length > 0;
const x: W[] = (flag ? ks : []).filter((e) => e.v !== "");
function main(): string { x[0]!.v = null; return String(ks[0]!.v); }
"#,
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)][..],
        ),
        (
            r#"const kk: string[] = ["k"];
interface O { filter(f: (x: string) => boolean): string[] }
class OO implements O { filter(f: (x: string) => boolean): string[] { f("a"); return kk; } }
const flag = [1].length > 0; const oo: O = new OO();
const x: (string | null)[] = (flag ? oo : ["z"]).filter((e) => e !== "");
function main(): string { x.push(null); return JSON.stringify(kk); }
"#,
            &[("TS2322", "x", ARRAY_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// I-926: a regex match, and an interface that extends `Array<T>`, at a wider
/// readonly array.
#[test]
fn an_interface_over_an_array_relates_to_a_readonly_one_by_its_elements() {
    for program in [
        r#"function n(xs: readonly unknown[]): number { return xs.length; }
function main(): string { return String(n("a".match(/a/)!)); }
"#,
        r#"const m: readonly (string | undefined | null)[] = "a".match(/a/)!;
function main(): string { return JSON.stringify([...m]); }
"#,
        r#"function n(xs: readonly unknown[]): number { return xs.length; }
function main(): string { return String(n(/a/.exec("a")!)); }
"#,
        r#"interface N<T> extends Array<T> { tag?: number }
function n(xs: readonly unknown[]): number { return xs.length; }
function g<T>(x: N<T>): number { return n(x); }
function h(x: N<string>): readonly (string | null)[] { return x; }
function main(): string { g; h; return "0"; }
"#,
        r#"interface T2 { tag?: number } interface N extends T2, Array<string> { } interface N2 extends N { z?: string }
function h(x: N2): readonly (string | null)[] { return x; }
function main(): string { h; return "0"; }
"#,
        r#"interface N extends ReadonlyArray<string> { tag?: number }
function h(x: N): readonly (string | null)[] { return x; }
function main(): string { h; return "0"; }
"#,
        r#"interface N extends Map<string, string> { tag?: number }
function h(x: N): ReadonlyMap<string, string | null> { return x; }
function main(): string { h; return "0"; }
"#,
    ] {
        accepted(program);
    }
    for (program, errors) in [
        (
            r#"const m0 = "a".match(/a/)!; const m: (string | undefined | null)[] = m0;
function main(): string { m[0] = null; return String(m0[0]); }
"#,
            &[("TS2322", "m", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"interface N extends Array<string> { concat(...xs: string[][]): string[] }
function h(x: N): readonly (string | null)[] { return x; }
function main(): string { h; return "0"; }
"#,
            &[
                ("TS2430", "N", "method-parameter-variance"),
                ("TS2322", "return", "method-parameter-variance"),
            ][..],
        ),
        (
            r#"interface N extends Array<string[]> { tag?: number }
function h(x: N): readonly (string | null)[][] { return x; }
function main(): string { h; return "0"; }
"#,
            &[("TS2322", "return", ARRAY_INVARIANCE)][..],
        ),
        (
            r#"interface N extends Array<string> { tag?: number }
function h(x: N): (string | null)[] { return x; }
function main(): string { h; return "0"; }
"#,
            &[("TS2322", "return", ARRAY_INVARIANCE)][..],
        ),
    ] {
        refused(program, errors);
    }
}

/// `program` with each array it makes made by a call of `Array`, without
/// `new`.
fn called(program: &str) -> String {
    program
        .replace("new Array", "Array")
        .replace("new (Array", "(Array")
}

/// I-1135: an array that a `new Array` makes, and one made there that `fill`
/// or `copyWithin` gives back, is held at the site alone, with the elements
/// made there; its elements, or what `fill` is given, that another place
/// holds, and an array that one holds, are not. So is one that a call of
/// `Array` makes (PRF-321).
#[test]
fn an_array_made_or_filled_there_is_held_at_the_site_alone() {
    for program in [
        r#"function main(): string { const a: (number | string)[] = [1, 2].fill(0); a[0] = "x"; return a.join(); }
"#,
        r#"function main(): string { const a: (number | string)[] = new Array(1, 2); a[0] = "x"; return a.join(); }
"#,
        r#"function main(): string { const a: (number | string)[] = new Array<number>(2).fill(0); a[0] = "x"; return a.join(); }
"#,
        r"function f(): (number | null)[] { return new Array<number>(2).fill(0); }
function main(): string { const a = f(); a[0] = null; return JSON.stringify(a); }
",
        r"function f() { return new Array<number>(2).fill(0); }
function main(): string { const a: (number | null)[] = f(); a[0] = null; return JSON.stringify(a); }
",
        r"function f() { return new Array(1, 2); }
function main(): string { const a: (number | null)[] = f(); a[0] = null; return JSON.stringify(a); }
",
        r"function f(a: (number | null)[]): string { a[0] = null; return JSON.stringify(a); }
function main(): string { const r = new Array(1, 2); return f(new (Array<number>)(2).fill(0)) + f(r); }
",
        r"function main(): string { const a: (number | null)[][] = Array.from({ length: 2 }, () => new Array<number>(2).fill(0)); a[0]![0] = null; return JSON.stringify(a); }
",
        r#"function main(): string { const s = ["a"]; const a: (string | null)[] = new Array(...s, "b"); a[0] = null; return JSON.stringify(a) + s.join(); }
"#,
        r#"function main(): string { const a: (number | string)[] = [3, 1, 2].fill(0, 1).copyWithin(0, 1).sort(); a[0] = "x"; return a.join(); }
"#,
        r#"type V = { v: string | null };
function main(): string { const a: V[] = new Array({ v: "a" }, { v: "b" }); a[0]!.v = null; return JSON.stringify(a); }
"#,
        r#"type V = { v: string | null };
function main(): string { const a: V[] = new Array<{ v: string }>(2).fill({ v: "a" }); a[0]!.v = null; return JSON.stringify(a); }
"#,
        r#"type V = { v: string | null };
function main(): string { const o = { v: "a" }; const a: V[] = [o, o].fill({ v: "b" }); a[0]!.v = null; return JSON.stringify(a) + o.v; }
"#,
    ] {
        accepted(program);
        accepted(&called(program));
    }
    for (program, at) in [
        (
            r#"type V = { v: string | null };
function main(): string { const o = { v: "a" }; const a: V[] = [{ v: "1" }].fill(o); a[0]!.v = null; return JSON.stringify(o); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { const o = { v: "a" }; const a: V[] = new Array<{ v: string }>(2).fill(o); a[0]!.v = null; return JSON.stringify(o); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { const o = { v: "a" }; const a: V[] = new Array(o, { v: "b" }); a[0]!.v = null; return JSON.stringify(o); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { let o = { v: "a" }; const a: V[] = [{ v: "1" }].fill(o = { v: "b" }); a[0]!.v = null; return JSON.stringify(o); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { const o = { v: "a" }; const a: V[] = [o, o].fill({ v: "b" }, 1); a[0]!.v = null; return JSON.stringify(o); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { const os = [{ v: "a" }]; const a: V[] = new Array(...os); a[0]!.v = null; return JSON.stringify(os); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { const xs = [{ v: "a" }]; const a: V[] = xs.fill({ v: "b" }); a[0]!.v = null; return JSON.stringify(xs); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function f(b: boolean): string { const xs = [{ v: "a" }]; const a: V[] = (b ? [{ v: "1" }] : xs).fill({ v: "b" }); a[0]!.v = null; return JSON.stringify(xs); }
function main(): string { return f(false); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { let xs = [{ v: "a" }]; const a: V[] = (xs = new Array({ v: "b" }, { v: "c" })); a[0]!.v = null; return JSON.stringify(xs); }
"#,
            "a",
        ),
        (
            r#"type V = { v: string | null };
function main(): string { let x: V = { v: "q" }; let y = { v: "q" }; [x, y] = new Array<{ v: string }>(2).fill({ v: "a" }); x.v = null; return JSON.stringify(y); }
"#,
            "x",
        ),
    ] {
        refused(program, &[("TS2322", at, WRITABLE_MEMBER_INVARIANCE)]);
        refused(
            &called(program),
            &[("TS2322", at, WRITABLE_MEMBER_INVARIANCE)],
        );
    }
    // A name `Array` that is a parameter's; and a `fill` of a spread, which
    // tells no position.
    for (program, at) in [
        (
            r"function f(Array: ArrayConstructor): string { const a: (number | null)[] = new Array(1, 2); a[0] = null; return a.join(); }
",
            "a",
        ),
        (
            r"function f(Array: ArrayConstructor): string { const a: (number | null)[] = new Array<number>(1, 2).fill(0); a[0] = null; return a.join(); }
",
            "a",
        ),
        (
            r"function f(xs: [number]): string { const a: (number | null)[] = [1, 2].fill(...xs); a[0] = null; return a.join(); }
",
            "a",
        ),
        (
            r"function f(): string { const a: (number | null)[] = [1].fill(0, ...[1]); a[0] = null; return a.join(); }
",
            "a",
        ),
    ] {
        refused(program, &[("TS2322", at, ARRAY_INVARIANCE)]);
        refused(&called(program), &[("TS2322", at, ARRAY_INVARIANCE)]);
    }
    // An argument that is no element: the call's own error alone.
    for program in [
        r#"const kept = [7]; const a: (string | null)[] = new Array("a", kept);
"#,
        r#"const kept = [7]; const a: (string | null)[] = new Array("a", kept).slice(1);
"#,
    ] {
        for program in [called(program), program.to_owned()] {
            for typescript in [true, false] {
                let found = checked(&program, typescript);
                let codes: Vec<String> = found.iter().map(|error| error.code.to_string()).collect();
                assert_eq!(codes, ["TS2345"], "{program}");
            }
        }
    }
    // A function of the program's of the name, which holds what it gives.
    refused(
        r"function f(): string { const kept = [1, 2]; function Array(n: number): number[] { return kept; } const a: (number | null)[] = Array(2).fill(0); a[0] = null; return kept.join(); }
",
        &[("TS2322", "a", ARRAY_INVARIANCE)],
    );
    // Another name of the constructor, which may be another value's.
    refused(
        r"function f(A: ArrayConstructor): string { const a: (number | null)[] = new A(1, 2); a[0] = null; return a.join(); }
function main(): string { return f(Array); }
",
        &[("TS2322", "a", ARRAY_INVARIANCE)],
    );
}

/// A `new Array` of many elements, and a chain of `fill`s, are told in time
/// linear in the source.
#[test]
fn a_large_array_made_or_filled_there_is_told_in_linear_time() {
    let given = |count: usize| {
        let elements = each(count, |index| format!("{{ v: \"{index}\" }}, "));
        (
            format!("type V = {{ v: string | null }};\nconst a: V[] = new Array({elements});\n"),
            0,
        )
    };
    let filled = |count: usize| {
        let fills = each(count, |index| {
            format!(
                "const a{index}: (number | null)[] = new Array<number>(2).fill({index}).fill(1, 1);\n"
            )
        });
        (format!("function f(): void {{\n{fills}}}\n"), 0)
    };
    let chained = |count: usize| {
        let fills = each(count, |index| format!(".fill({index}, 1)"));
        (format!("const a: (number | string)[] = [1]{fills};\n"), 0)
    };
    let forms: [(&str, usize, Form); 3] = [
        ("given", 400, &given),
        ("filled", 400, &filled),
        ("chained", 10, &chained),
    ];
    for (form, count, program) in forms {
        let check = |count: usize| {
            let (source, errors) = program(count);
            timed(&source, errors)
        };
        let small = check(count).max(Duration::from_millis(5));
        let large = check(count * 4);
        // (Four times the program: at a square's growth, sixteen times.)
        assert!(large < small * 10, "{form}: {small:?} then {large:?}");
    }
}

/// The time the product's check of `source` takes, which finds `errors`.
fn timed(source: &str, errors: usize) -> Duration {
    let started = Instant::now();
    let found = checked(source, false);
    let elapsed = started.elapsed();
    let end = source.floor_char_boundary(200);
    assert_eq!(found.len(), errors, "{}", &source[..end]);
    elapsed
}

/// A program of a number of values, and the errors it has.
type Form<'a> = &'a dyn Fn(usize) -> (String, usize);

/// The text that `part` gives of each number below `count`.
fn each(count: usize, part: impl Fn(usize) -> String) -> String {
    (0..count).map(part).collect()
}

/// What tells the values of a site apart, and finds what each is, walks a value
/// once: many elements, conditionals and computed names of one site, and many
/// names, calls and reads of others.
#[test]
fn many_values_of_a_site_are_told_in_linear_time() {
    const VIEW: &str = "type V = { v: string | null };\nconst kept = { v: \"k\" };\nkept;\n";
    const PART: &str = "{ o: { v: \"a\" } }";
    let elements = |count: usize| {
        let parts = format!("{PART}, ").repeat(count);
        (
            format!("const x: {{ o: V }}[] = [{parts}{{ o: kept }}];"),
            1,
        )
    };
    let ways = |count: usize| {
        let parts = format!("b ? {PART} : ").repeat(count / 10);
        let source = format!(
            "function f(b: boolean): void {{ const x: {{ o: V }} = {parts}{{ o: kept }}; x; }}"
        );
        (source, 1)
    };
    let keys = |count: usize| {
        let places: String = each(count, |at| format!("o{at}: V; "));
        let members: String = each(count, |at| format!("o{at}: {{ v: \"a\" }}, "));
        let keyed = "[k]: { v: \"b\" }, ".repeat(count);
        let source =
            format!("const k: string = \"q\";\nconst x: {{ {places} }} = {{ {members}{keyed} }};");
        (source, 0)
    };
    let names = |count: usize| {
        let body: String = each(count, |at| {
            format!("const r{at} = {{ v: \"a\" }}; const s{at}: V = r{at};\n")
        });
        (format!("function f(): void {{\n{body}}}"), 0)
    };
    let shadowed = |count: usize| {
        let body = "{ const r = { v: \"a\" }; const s: V = r; s; }\n".repeat(count);
        (format!("function f(): void {{\n{body}}}"), 0)
    };
    let parts = |count: usize| {
        let body: String = each(count, |at| {
            format!("const y{at} = [mk(), mk()]; const z{at}: V = y{at}[0]!;\n")
        });
        (format!("const mk = () => ({{ v: \"a\" }});\n{body}"), 0)
    };
    let table = |count: usize| {
        let members: String = each(count, |at| format!("k{at}: {{ v: \"a\" }}, "));
        let keys = each(count, |at| format!("| \"k{at}\" "));
        let source = format!("function f(k: {keys}): V {{ return {{ {members} }}[k]; }}");
        (source, 0)
    };
    let forms: [(&str, Form); 7] = [
        ("elements", &elements),
        ("ways", &ways),
        ("keys", &keys),
        ("names", &names),
        ("shadowed", &shadowed),
        ("parts", &parts),
        ("table", &table),
    ];
    for (form, program) in forms {
        let check = |count: usize| {
            let (source, errors) = program(count);
            timed(&format!("{VIEW}{source}\n"), errors)
        };
        let small = check(600).max(Duration::from_millis(5));
        let large = check(2400);
        // (Four times the program: at a square's growth, sixteen times.)
        assert!(large < small * 10, "{form}: {small:?} then {large:?}");
    }
}

/// The operands of a chain are checked again once, however many it has, past the
/// length TypeScript's flow analysis takes too (TS2563).
#[test]
fn a_chain_of_operands_is_told_apart_at_the_cost_of_its_check() {
    let chain = vec!["(b && { v: \"a\" })"; 1500].join(" || ");
    let at = |place: &str| {
        let source = format!("function f(b: boolean): void {{ const x: {place} = {chain}; x; }}\n");
        timed(&source, 1)
    };
    let plain = at("unknown").max(Duration::from_millis(5));
    let told = at("{ v: string | null } | false");
    assert!(told < plain * 6, "{plain:?} then {told:?}");
}

/// Asserts that `program`, whose relations to the prelude's `Iterable` or in an
/// aliased run are `submilli` mode's, has the one error `error` there, at a text
/// and of a row, or none.
fn checks_to(program: &str, error: Option<(&str, &str)>) {
    checks_to_each(program, error.as_slice());
}

/// The program is refused with these errors alone, each the text it is at and
/// its rule.
fn checks_to_each(program: &str, errors: &[(&str, &str)]) {
    let found = checked(program, false);
    let seen: Vec<_> = found
        .iter()
        .map(|error| {
            let start = usize::try_from(error.span.start).unwrap();
            let end = usize::try_from(error.span.end).unwrap();
            (&program[start..end], error.rule.unwrap_or_default())
        })
        .collect();
    assert_eq!(seen, errors, "{program}\n{found:#?}");
}

/// Row `named-iterator-protocol` (I-769) under row `array-invariance`: an array
/// or a tuple at the prelude's `Iterable` is related as at a readonly array, by
/// its elements alone.
#[test]
fn an_array_at_an_iterable_is_related_as_at_a_readonly_array() {
    for program in [
        "const xs: number[] = [1];\nexport const e: Iterable<number | string> = xs;\n",
        "const t: [number, string] = [1, \"a\"];\nexport const e: Iterable<number | string> = t;\n",
        "const xs: number[][] = [[1]];\nexport const e: Iterable<readonly (number | string)[]> = xs;\n",
        "const xs: number[][] = [[1]];\nexport const e: Iterable<Iterable<number | string>> = xs;\n",
        "export const e: Iterable<(number | string)[]> = [[1]];\n",
        "let e: Iterable<number | string> = [];\nconst xs: number[] = [1];\nexport const q: number[] = (e = xs);\ne;\n",
    ] {
        checks_to(program, None);
    }
    for (program, at) in [
        (
            "const xs: number[][] = [[1]];\nexport const e: Iterable<(number | string)[]> = xs;\n",
            "e",
        ),
        (
            "const t: [number[]] = [[1]];\nexport const e: Iterable<(number | string)[]> = t;\n",
            "e",
        ),
        (
            "const xs: number[] = [1];\nexport const e: Iterable<(number | string)[]> = [xs];\n",
            "e",
        ),
        (
            "const xs: number[][] = [[1]];\nexport const e: Iterable<(number | string)[]> = xs.values();\n",
            "e",
        ),
    ] {
        checks_to(program, Some((at, ARRAY_INVARIANCE)));
    }
}

/// I-818: the entries that a `Map`, a `Set` or an array gives are made at each
/// step, so nothing else holds one, at an `Iterable` and at an `Iterator`; what
/// an entry holds is held by its collection.
#[test]
fn the_entries_of_a_library_s_container_are_held_where_they_are_given() {
    for program in [
        "const m = new Map<string, number>();\nexport const e: Iterable<[string, number | string]> = m.entries();\n",
        "const m = new Map<string, number>();\nexport const e: Iterator<[string, number | string]> = m.iterator();\n",
        "const m = new Map<string, number>();\nconst it = m.entries();\nexport const e: Iterable<[string, number | string]> = it;\n",
        "export function f(m: ReadonlyMap<string, number>): Iterable<[string, number | string]> { return m; }\n",
        "export function f(m: ReadonlyMap<string, number>): Iterator<[string, number | string]> { return m.entries(); }\n",
        "const s = new Set<number>();\nexport const e: Iterable<[number, number | string]> = s.entries();\n",
        "const xs: number[] = [1];\nexport const e: Iterable<[number, number | string]> = xs.entries();\n",
        "const m = new Map<string, number>();\nlet e: Iterable<[string, number | string]> = [];\nexport const q: Map<string, number> = (e = m);\ne;\n",
        // A subclass that declares other members gives the library's.
        "class M extends Map<string, number> { total(): number { return 1; } }\nconst m: Map<string, number> = new M();\nexport const e: Iterable<[string, number | string]> = m.entries();\n",
        // So does a class that is no `Map`, whatever it extends.
        "class M { entries(): number { return 1; } }\nnew M();\nconst m = new Map<string, number>();\nexport const e: Iterable<[string, number | string]> = m.entries();\n",
        "class B {}\nclass M extends B { entries(): number { return 1; } }\nnew M();\nconst m = new Map<string, number>();\nexport const e: Iterable<[string, number | string]> = m.entries();\n",
        "class M extends Error { entries(): number { return 1; } }\nnew M();\nconst m = new Map<string, number>();\nexport const e: Iterable<[string, number | string]> = m.entries();\n",
        "class S extends Set<number> { override entries(): Iterator<[number, number]> { return super.entries(); } }\nnew S();\nconst m = new Map<string, number>();\nexport const e: Iterable<[string, number | string]> = m.entries();\n",
    ] {
        checks_to(program, None);
    }
    for (program, at) in [
        (
            "const m = new Map<string, number[]>();\nexport const e: Iterable<[string, (number | string)[]]> = m.entries();\n",
            "e",
        ),
        (
            "export function f(it: Iterator<[string, number]>): Iterator<[string, number | string]> { return it; }\n",
            "return",
        ),
        (
            "const pairs: [string, number][] = [[\"a\", 1]];\nexport const e: Iterable<[string, number | string]> = pairs.values();\n",
            "e",
        ),
    ] {
        checks_to(program, Some((at, ARRAY_INVARIANCE)));
    }
}

/// A subclass's own `entries()` or `iterator()` may give tuples that it stores:
/// a program that declares one has no entries that nothing else holds, however
/// the member is declared and whichever type the value is held at.
#[test]
fn the_entries_of_a_program_whose_subclass_gives_its_own_are_held_elsewhere() {
    const AT_ENTRIES: &str = "export function f(m: Map<string, number>): void { const e: Iterator<[string, number | string]> = m.entries(); for (const x of e) x[1] = \"bad\"; }\n";
    const OWN: &str = "entries(): Iterator<[string, number]> { return [this.e].values(); }";
    let field = "e: [string, number] = [\"z\", 1];";
    for class in [
        format!("class M extends Map<string, number> {{ {field} override {OWN} }}\nnew M();\n"),
        format!(
            "class N extends (class M extends Map<string, number> {{ {field} override {OWN} }}) {{}}\nnew N();\n"
        ),
        format!(
            "function mk(): Map<string, number> {{ return new (class extends Map<string, number> {{ {field} override {OWN} }})(); }}\nmk();\n"
        ),
        // (A base that is no class's name may be any.)
        format!(
            "const Base = Map;\nclass M extends Base<string, number> {{ {field} override {OWN} }}\nnew M();\n"
        ),
        format!(
            "class P extends Map<string, number> {{}}\nclass M extends P {{ {field} override {OWN} }}\nnew M();\n"
        ),
        "class M extends Map<string, number> { constructor(public override entries: () => Iterator<[string, number]>) { super(); } }\nM;\n".to_string(),
    ] {
        let found = checked(&format!("{class}{AT_ENTRIES}"), false);
        let rows: Vec<_> = found.iter().filter_map(|error| error.rule).collect();
        assert!(rows.contains(&ARRAY_INVARIANCE), "{class}: {found:#?}");
    }
    // `iterator()` is what an `Iterable` calls, and no other member is.
    let at_iterable = "export function f(m: Map<string, number>): void { const e: Iterable<[string, number | string]> = m; for (const x of e) x[1] = \"bad\"; }\n";
    let own = OWN.replace("entries", "iterator");
    let source = format!(
        "class M extends Map<string, number> {{ {field} override {own} }}\nnew M();\n{at_iterable}"
    );
    let found = checked(&source, false);
    let rows: Vec<_> = found.iter().filter_map(|error| error.rule).collect();
    assert_eq!(rows, [ARRAY_INVARIANCE], "{found:#?}");
    let source = format!(
        "class M extends Map<string, number> {{ {field} override {OWN} }}\nnew M();\n{at_iterable}"
    );
    assert!(checked(&source, false).is_empty(), "{source}");
}

/// I-818: a read-only view in an aliased run is held at the view's type by what
/// the run stores it in, and at its own by what comes after; a mutable view of
/// another type is refused there as anywhere.
#[test]
fn a_readonly_view_in_an_aliased_run_is_covariant() {
    for program in [
        "const m = new Map<string, number>();\nlet r: ReadonlyMap<string, number | string> = new Map();\nexport const q = (r = m);\nr;\n",
        "const s = new Set<number>();\nlet r: ReadonlySet<number | string> = new Set();\nexport const q: Set<number> = (r = s);\nr;\n",
        "let m: Map<string, number> = new Map();\nexport const r: ReadonlyMap<string, number | string> = (m = new Map<string, number>());\nm;\n",
        "function g(m: Map<string, number>): number { return m.size; }\nlet r: ReadonlyMap<string, number | string> = new Map();\nexport const n = g((r = new Map<string, number>()));\nr;\n",
    ] {
        checks_to(program, None);
    }
    for (program, at) in [
        (
            "const m = new Map<string, number>();\nlet r: Map<string, number | string> = new Map();\nexport const q = (r = m);\nr;\n",
            "r",
        ),
        (
            "const m = new Map<string, number[]>();\nlet r: ReadonlyMap<string, (number | string)[]> = new Map();\nexport const q = (r = m);\nr;\n",
            "r",
        ),
    ] {
        checks_to(program, Some((at, ARRAY_INVARIANCE)));
    }
}

/// D-1291: the value of an aliased run is held at the site's type too, where the
/// assignment's place is a view that says less than the value's type does: a
/// value that the site would refuse with no run is refused there, whatever the
/// place it goes through.
#[test]
fn a_value_through_a_lesser_view_in_an_aliased_run_is_related_at_the_site() {
    const W: &str = "number | string";
    let map = "const v = new Map<string, number>();";
    let nested = "const v = new Map<string, number[]>();";
    let array = "const v: number[] = [1];";
    for (value, through, site) in [
        (
            map,
            format!("ReadonlyMap<string, {W}>"),
            format!("Map<string, {W}>"),
        ),
        (
            map,
            format!("Iterable<[string, {W}]>"),
            format!("Map<string, {W}>"),
        ),
        (
            map,
            "{ readonly size: number }".into(),
            format!("Map<string, {W}>"),
        ),
        (map, "unknown".into(), format!("Map<string, {W}>")),
        (
            "const v = new Set<number>();",
            format!("ReadonlySet<{W}>"),
            format!("Set<{W}>"),
        ),
        (
            nested,
            format!("ReadonlyMap<string, readonly ({W})[]>"),
            format!("ReadonlyMap<string, ({W})[]>"),
        ),
        (array, format!("Iterable<{W}>"), format!("({W})[]")),
        (array, format!("readonly ({W})[]"), format!("({W})[]")),
    ] {
        for (form, at) in [
            (format!("export const q: {site} = (r = v);\nr;\n"), "q"),
            (
                format!("function put(q: {site}): void {{ q; }}\nput(r = v);\nr;\n"),
                "r = v",
            ),
            (
                format!("export function give(): {site} {{ return (r = v); }}\nr;\n"),
                "return",
            ),
        ] {
            let program = format!("{value}\nlet r: {through} = v;\n{form}");
            checks_to(&program, Some((at, ARRAY_INVARIANCE)));
        }
        // Through the view alone, and at the value's own type.
        checks_to(
            &format!("{value}\nlet r: {through} = v;\nexport const q: {through} = (r = v);\nr;\n"),
            None,
        );
    }
}

/// D-1291: a value made in the assignment is held by the two places alone, at a
/// type each writes through; an error at the assignment's own place is not one
/// of the site's too.
#[test]
fn a_value_made_in_an_aliased_run_is_related_as_at_a_site_without_one() {
    let get = "(number | string)[]";
    for (cache, value) in [
        ("(number | string)[] | null", "[1, 2].map((x) => x * 2)"),
        ("(number | string)[] | null", "[1]"),
        ("readonly (number | string)[]", "[1].filter((x) => x > 0)"),
        ("Iterable<number | string>", "[1].slice()"),
        ("unknown", "([1, 2].map((x) => x))"),
        ("unknown", "(last = [1, 2].map((x) => x))"),
    ] {
        checks_to(
            &format!(
                "let last: readonly (number | string)[] = [];\nlet cache: {cache} = [];\nexport function get(): {get} {{ return (cache = {value}); }}\nlast;\ncache;\n"
            ),
            None,
        );
    }
    // One of its branches is held elsewhere.
    checks_to(
        &format!(
            "const xs: number[] = [1];\nlet cache: unknown;\nexport function get(b: boolean): {get} {{ return (cache = b ? [1].map((x) => x) : xs); }}\ncache;\n"
        ),
        Some(("return", ARRAY_INVARIANCE)),
    );
    checks_to(
        &format!(
            "let cache: {get} | null = null;\nexport function get(m: number[]): {get} {{ return (cache = m); }}\ncache;\n"
        ),
        Some(("cache", ARRAY_INVARIANCE)),
    );
}

/// D-1291: each place of a chain of assignments holds the value too: the site is
/// related to one between that a write through either would break, and not to one
/// that says less.
#[test]
fn a_value_through_a_chain_of_assignments_is_related_to_each_place_of_it() {
    const WIDE: &str = "(number | string)[]";
    for (between, first, site, value, refused) in [
        ("number[]", "Iterable<number | string>", WIDE, "[1]", true),
        ("number[]", "object", WIDE, "[1]", true),
        ("number[]", "unknown", WIDE, "[1].slice()", true),
        (
            "number[]",
            "readonly (number | string)[]",
            WIDE,
            "[1].map((x) => x)",
            true,
        ),
        ("readonly number[]", "unknown", WIDE, "[1]", true),
        // A write through the place between.
        (
            WIDE,
            "readonly (number | string)[]",
            "Iterable<number>",
            "[1]",
            true,
        ),
        (WIDE, "object", "number[]", "[1]", true),
        // One that says less, or the same of the value.
        (
            "readonly (number | string)[]",
            "unknown",
            WIDE,
            "[1]",
            false,
        ),
        (
            "readonly (number | string)[]",
            "unknown",
            "(number | string)[] | null",
            "[1].slice()",
            false,
        ),
        (
            "(number | string)[] | null",
            "Iterable<number | string> | null",
            WIDE,
            "[1].map((x) => x)",
            false,
        ),
        (
            "number[]",
            "Iterable<number | string>",
            "number[]",
            "xs",
            false,
        ),
        (
            "{ readonly length: number }",
            "unknown",
            WIDE,
            "[1].slice()",
            false,
        ),
    ] {
        let program = format!(
            "const xs: number[] = [1];\nlet b: {between} = [1];\nlet a: {first} = [1];\nexport const q: {site} = (a = b = {value});\na;\nb;\nxs;\n"
        );
        checks_to(&program, refused.then_some(("q", ARRAY_INVARIANCE)));
    }
    // (`unknown` narrows to the value's own type, so both places hold a
    // `number[]` that `b` may write a string to.)
    checks_to_each(
        "let b: (number | string)[] = [1];\nlet a: unknown;\nexport const q: number[] = (a = b = [1]);\na;\nb;\n",
        &[("q", ARRAY_INVARIANCE), ("a", ARRAY_INVARIANCE)],
    );
    // Fields, at a `return`.
    checks_to(
        "class K {\n  b: number[] = [];\n  a: Iterable<number | string> = [];\n  go(): (number | string)[] { return (this.a = this.b = [1]); }\n}\nnew K();\n",
        Some(("return", ARRAY_INVARIANCE)),
    );
    // A write through the site is one a read-only member holds.
    checks_to(
        "let b: { readonly v: number | string } = { v: 1 };\nlet a: unknown;\nexport const q: { v: number | string } = (a = b = { v: 1 });\na;\nb;\n",
        None,
    );
}

/// D-1291: a value made in an aliased run whose parts another place holds (an
/// assignment in it, a variable it reads) is held here but for them.
#[test]
fn a_part_that_a_made_value_assigns_or_reads_is_held_there_in_an_aliased_run() {
    const WIDE: &str = "(number | string)[]";
    const READ: &str = "readonly (number | string)[]";
    for (part, site, refused) in [
        ("b = [1]", WIDE, true),
        ("c ? (b = [1]) : [2]", WIDE, true),
        ("[b = [1]][0]", WIDE, true),
        ("evolved", WIDE, true),
        ("evolved = [1]", WIDE, true),
        ("xs", WIDE, true),
        ("b = [1]", READ, false),
        ("c ? (b = [1]) : [2]", READ, false),
        ("[b = [1]][0]", READ, false),
        ("evolved", READ, false),
        ("c ? [1] : [2]", WIDE, false),
        ("[1]", WIDE, false),
    ] {
        for (first, target, value) in [
            ("unknown", format!("({site})[]"), format!("[{part}]")),
            (
                "Iterable<Iterable<number | string>>",
                format!("({site})[]"),
                format!("[{part}]"),
            ),
            (
                "object",
                format!("{{ l: {site} }}"),
                format!("{{ l: {part} }}"),
            ),
            (
                "unknown",
                format!("({site})[]"),
                format!("c ? [{part}] : []"),
            ),
        ] {
            let program = format!(
                "const xs: number[] = [1];\nexport function go(c: boolean) {{\n  let evolved; evolved = [1];\n  let b: number[] = [1];\n  let a: {first};\n  const q: {target} = (a = {value});\n  return [q, a, b, evolved, xs];\n}}\n"
            );
            let found = checked(&program, false);
            assert_eq!(!found.is_empty(), refused, "{program}\n{found:#?}");
            assert!(
                found
                    .iter()
                    .all(|error| error.rule == Some(ARRAY_INVARIANCE)),
                "{program}\n{found:#?}"
            );
        }
    }
    for (program, at) in [
        // A member, at an argument, with no `Iterable`.
        (
            "let b: { v: number } = { v: 1 };\nlet a: object = {};\nfunction f(x: { v: number | string }[]) { x.length; }\nf(a = [b = { v: 1 }]);\na;\nb;\n",
            "writable-member-invariance",
        ),
        // The variable of a chain that the pin types by its flow.
        (
            "export function go() {\n  let evolved;\n  let a: object;\n  const q: (number | string)[] = (a = evolved = [1]);\n  return [q, a, evolved];\n}\n",
            ARRAY_INVARIANCE,
        ),
        // An object that a variable holds, in the literal.
        (
            "export function go(c: boolean) {\n  let evolved; evolved = { v: 1 };\n  let a: unknown;\n  const q: { v: number | string }[] = (a = [c ? evolved : { v: 2 }]);\n  return [q, a, evolved];\n}\n",
            "writable-member-invariance",
        ),
    ] {
        let found = checked(program, false);
        assert_eq!(
            found.iter().map(|error| error.rule).collect::<Vec<_>>(),
            [Some(at)],
            "{program}\n{found:#?}"
        );
    }
}

/// D-1291 under row `nominal-classes`: an instance that goes through a view
/// both classes have is refused at an unrelated class.
#[test]
fn an_instance_in_an_aliased_run_is_nominal_at_the_site() {
    let classes = "class A { id: number = 1; }\nclass B extends A { b: number = 2; }\nclass C { id: number = 3; b: number = 4; }\n";
    for (through, site, value, refused) in [
        ("A", "B", "new B()", false),
        ("{ readonly id: number }", "B", "new B()", false),
        ("unknown", "A", "new B()", false),
        ("{ readonly id: number }", "B", "new C()", true),
        ("unknown", "A", "new C()", true),
    ] {
        checks_to(
            &format!(
                "{classes}let r: {through} = new B();\nexport const q: {site} = (r = {value});\nr;\n"
            ),
            refused.then_some(("q", "nominal-classes")),
        );
    }
}

/// D-1392: what the union of a function's returns drops is held at each
/// return, whichever node asks for the function's return type first: a call
/// above it, one within it, or its own check.
#[test]
fn a_dropped_return_is_checked_at_the_return_whoever_asks_first() {
    let call =
        "function main(): string { const r = g(1); r[0] = 5; return kept.join() + r.length; }\n";
    let kept = "const kept = [\"a\"];\n";
    for (returned, error) in [
        ("kept", Some(("kept", "array-invariance"))),
        ("[\"a\"].slice()", None),
        ("new Array(1).fill(\"a\")", None),
    ] {
        let function = format!(
            "function g(n: number) {{ if (n > 0) return {returned}; const p: unknown[] = [1]; return p; }}\n"
        );
        checks_to(&format!("{call}{kept}{function}"), error);
        checks_to(&format!("{kept}{function}{call}"), error);
    }
    // A method, an arrow and a function that calls itself.
    for program in [
        "function main(): string { return String(new M().g(1).length); }\nclass M { g(n: number) { if (n > 2) return [0].slice(); const p: unknown[] = [n]; return p; } }\n",
        "function main(): string { return String(g(1).length); }\nconst g = (n: number) => { if (n > 2) return [0].slice(); const p: unknown[] = [n]; return p; };\n",
        "function build(d: number) { if (d === 0) return new Array(2).fill(0); const p = new Array(2).fill(build(d - 1)); return p; }\n",
    ] {
        checks_to(program, None);
    }
}

/// D-1393: a value that is accepted for being made at its operand vouches for no
/// other value of its type: not at another union of the program, nor at another
/// operand of the same union.
#[test]
fn a_value_made_at_one_operand_vouches_for_no_other_of_its_type() {
    let kept =
        "const kept = [\"k\"];\nconst t = kept.length > 0;\nconst p: (number | string)[] = [1];\n";
    let end = "kept.join(); p.join();\n";
    for made in ["[\"s\"].slice()", "new Array(1).fill(\"s\")"] {
        let maker =
            format!("function g(n: number) {{ if (n > 0) return {made}; return p; }}\ng(1);\n");
        let holder = "function h(n: number) { if (n > 0) return kept; return p; }\nh(1);\n";
        for program in [
            // Another function's returns, in either order, and a conditional.
            format!("{kept}{maker}{holder}{end}"),
            format!("{kept}{holder}{maker}{end}"),
            format!(
                "{kept}const s = t ? {made} : p;\nconst r = t ? kept : p;\ns.join(); r.join();\n{end}"
            ),
            // The same union's: a return, an element, one of a union's type and
            // a logical operator's left.
            format!(
                "{kept}function h(n: number) {{ if (n > 1) return {made}; if (n > 0) return kept; return p; }}\nh(1);\n{end}"
            ),
            format!("{kept}const x = [{made}, kept, p];\nx.length;\n{end}"),
        ] {
            checks_to(&program, Some(("kept", "array-invariance")));
        }
        checks_to(
            &format!(
                "{kept}const u: string[] | boolean = t ? kept : false;\nfunction h(n: number) {{ if (n > 1) return {made}; if (n > 0) return u; return p; }}\nh(1);\nu;\n{end}"
            ),
            Some(("u", "array-invariance")),
        );
        // Each made where it is given.
        for program in [
            format!(
                "{kept}{maker}function h(n: number) {{ if (n > 1) return {made}; if (n > 0) return {made}; return p; }}\nh(1);\n{end}"
            ),
            format!("{kept}const x = [{made}, {made}, p];\nx.length;\n{end}"),
            format!(
                "{kept}const s = t ? {made} : p;\nconst r = t ? {made} : p;\ns.join(); r.join();\n{end}"
            ),
        ] {
            checks_to(&program, None);
        }
    }
}

/// D-1392, I-1524: a local that is returned is held by its variable for the
/// check, in a function read before its call or after it, though nothing reads
/// the variable again.
#[test]
fn a_returned_local_is_held_whoever_asks_first() {
    for (function, value) in [
        (
            "const mk = (c: boolean) => { if (c) { const a: number[] = []; a.push(1); return a; } return u; };\n",
            "a",
        ),
        (
            "function mk(c: boolean) { if (c) { const a: number[] = []; a.push(1); return a; } return u; }\n",
            "a",
        ),
    ] {
        let kept = "const u: unknown[] = [\"u\"];\n";
        let call = "function main(): string { return String(mk(true).length + u.length); }\n";
        for program in [
            format!("{kept}{function}{call}"),
            format!("{call}{kept}{function}"),
        ] {
            checks_to(&program, Some((value, "array-invariance")));
        }
    }
}

/// The classes of a program are read once for what they redeclare, however many
/// views ask.
#[test]
fn many_views_among_many_classes_are_checked_in_linear_time() {
    let program = |count: usize| {
        let classes = each(count, |at| {
            format!(
                "class C{at} extends Map<string, number> {{ m{at}(): number {{ return 1; }} }}\n"
            )
        });
        let views = each(count, |at| {
            format!("const e{at}: Iterable<[string, number | string]> = m.entries(); e{at};\n")
        });
        format!("const m = new Map<string, number>();\n{classes}{views}")
    };
    let small = timed(&program(500), 0).max(Duration::from_millis(5));
    let large = timed(&program(2000), 0);
    // (Four times the program: at a square's growth, sixteen times.)
    assert!(large < small * 10, "{small:?} then {large:?}");
}

/// D-1291: the value at the end of a chain of assignments, each place a lesser
/// view, is asked of at each once.
#[test]
fn a_long_chain_through_lesser_views_is_checked_in_linear_time() {
    let program = |count: usize| {
        let places = each(count, |at| {
            let ty = if at % 2 == 0 {
                "unknown"
            } else {
                "readonly (number | string)[]"
            };
            format!("let a{at}: {ty} = xs;\n")
        });
        let chain = each(count, |at| format!("(a{at} = "));
        let reads = each(count, |at| format!("a{at};\n"));
        format!(
            "const xs: number[] = [1];\n{places}export const q: (number | string)[] = {chain}xs.map((x) => x){};\n{reads}",
            ")".repeat(count)
        )
    };
    let small = timed(&program(100), 0).max(Duration::from_millis(5));
    let large = timed(&program(400), 0);
    // (Four times the program: at a square's growth, sixteen times.)
    assert!(large < small * 10, "{small:?} then {large:?}");
}

/// Asserts that `program` has row `array-invariance`'s one error in `submilli`
/// mode, at the text `at`, or none, and no diagnostic in `pin` mode. An iterator
/// is an `Iterable` in `submilli` mode alone (row `named-iterator-protocol`): a
/// program that takes one so is no program of `pin` mode's.
fn holds_entries(program: &str, at: Option<&str>) {
    let iterates = ["Iterable<", "[...", "Array.from("];
    if !iterates.iter().any(|form| program.contains(form)) {
        assert!(checked(program, true).is_empty(), "pin: {program}");
    }
    checks_to(program, at.map(|at| (at, ARRAY_INVARIANCE)));
}

/// A program of the spread and computed-key tests: `x`, held at a wider type,
/// is `value`, among a `kept` object of the narrow one and an unknown `b`.
fn of_a_part(value: &str) -> String {
    format!(
        "type V = {{ v: string | null }};\nconst k: string = String([].length);\nconst b = k.length > 3;\nconst KEY = \"o\";\nconst NAMES = {{ o: \"o\" }} as const;\nconst kept = {{ v: \"k\" }};\nconst x: {{ o: V }} = {value};\nfunction main(): string {{ x.o.v = null; return kept.v; }}\n"
    )
}

/// I-1525: a spread of a conditional makes a literal of each way, whose member is
/// any of theirs; a value that something holds is held where it is spread.
#[test]
fn a_spread_of_one_of_several_literals_gives_a_member_of_any() {
    for value in [
        "[{ ...(b ? { o: { v: \"a\" } } : { o: { v: \"b\" } }) }, { o: { v: \"c\" } }][0]!",
        "[{ ...(b ? { ...(b ? { o: { v: \"a\" } } : { o: { v: \"d\" } }) } : { o: { v: \"b\" } }) }][0]!",
        "({ p: { ...(b ? { o: { v: \"a\" } } : { o: { v: \"b\" } }) } }).p",
        "{ o: { v: \"b\" }, ...(b && { o: { v: \"a\" } }) }",
        "{ o: { v: \"b\" }, ...(b ? { o: { v: \"a\" } } : {}) }",
    ] {
        accepted(&of_a_part(value));
    }
    for value in [
        "[{ ...(b ? { o: kept } : { o: { v: \"b\" } }) }, { o: { v: \"c\" } }][0]!",
        "[{ ...(b ? { o: { v: \"b\" } } : { ...(b ? { o: kept } : { o: { v: \"b\" } }) }) }][0]!",
        // The member written before the spread, where a way has none.
        "[{ o: kept, ...(b ? { o: { v: \"a\" } } : {}) }][0]!",
        "[{ o: kept, ...(b && { o: { v: \"a\" } }) }][0]!",
        // By a key that is one name too.
        "[{ [KEY]: kept, ...(b ? { o: { v: \"a\" } } : {}) }][0]!",
        "[{ [NAMES.o]: kept, ...(b ? { o: { v: \"a\" } } : {}) }][0]!",
        "[{ [\"o\" as \"o\"]: kept, ...(b ? { o: { v: \"a\" } } : {}) }][0]!",
    ] {
        refused(
            &of_a_part(value),
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
}

/// A member written before a spread that may have it is the value of either,
/// whichever of them another place holds.
#[test]
fn a_member_before_a_spread_is_held_where_either_value_is() {
    let program = |value: &str| {
        format!(
            "const k: string = String([].length);\nconst b = k.length > 3;\nconst KEY = \"o\";\nlet slot = {{ v: \"s\" }};\nconst x: {{ o: {{ v: string | null }} }} = {value};\nfunction main(): string {{ x.o.v = null; return slot.v; }}\n"
        )
    };
    for value in [
        "{ o: { v: \"a\" }, ...(b && { o: (slot = { v: \"b\" }) }) }",
        "{ o: { v: \"a\" }, ...(b ? { o: (slot = { v: \"b\" }) } : {}) }",
        "{ o: (slot = { v: \"a\" }), ...(b && { o: { v: \"b\" } }) }",
    ] {
        refused(
            &program(value),
            &[("TS2322", "o", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
    refused(
        &program("{ [KEY]: { v: \"a\" }, ...(b && { o: (slot = { v: \"b\" }) }) }"),
        &[("TS2418", "[KEY]", WRITABLE_MEMBER_INVARIANCE)],
    );
    for value in [
        "{ o: { v: \"a\" }, ...(b && { o: { v: \"b\" } }) }",
        "{ [KEY]: { v: \"a\" }, ...(b && { o: { v: \"b\" } }) }",
    ] {
        accepted(&program(value));
    }
}

/// I-1525: a member that a computed name may write is of either value, each made
/// there, though the types TypeScript gives them are not one.
#[test]
fn a_member_that_a_key_may_write_is_made_where_each_value_is() {
    let program = |value: &str| {
        format!(
            "const k: string = String([].length);\nconst b = k.length > 3;\nconst kept = {{ v: \"k\" }};\nconst x: {{ v: string | null }} = ({value}).o;\nfunction main(): string {{ x.v = null; return kept.v; }}\n"
        )
    };
    for value in [
        "{ o: [{ v: \"a\" }][0]!, [k]: b ? { v: \"a\" } : { v: \"b\" } }",
        "{ o: { v: \"a\" }, [k]: [{ v: \"b\" }][0]! }",
        // (No member of a primitive is written.)
        "{ o: { v: \"a\" }, [\"p\" + k]: { v: \"b\" }, [k + k]: { v: \"c\" } }",
        "{ [k]: kept, o: { v: \"a\" } }",
    ] {
        accepted(&program(value));
    }
    for value in [
        "{ o: [{ v: \"a\" }][0]!, [k]: b ? kept : { v: \"b\" } }",
        "{ o: { v: \"a\" }, [k]: { v: \"b\" }, [k + k]: kept }",
        "{ o: kept, [k]: { v: \"b\" } }",
    ] {
        refused(
            &program(value),
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
}

/// I-1526: a method of an interface that a variable of a written function type
/// names may keep the object it is a member of, as one read there may (D-1230).
#[test]
fn a_method_known_by_a_written_function_type_may_keep_its_object() {
    let program = |rest: &str| {
        format!(
            "interface I {{ v: string; keep(): void }}\nlet kept: {{ v: string }} = {{ v: \"k\" }};\nclass H implements I {{ v = \"h\"; keep(): void {{ kept = this; }} }}\nconst h: I = new H();\ntype X = {{ v: string | null; keep: () => void }};\n{rest}\nfunction main(): string {{ x.keep(); x.v = null; return kept.v; }}\n"
        )
    };
    for rest in [
        "const g: () => void = h.keep;\nconst x: X = { v: \"a\", keep: g };",
        "const keep: () => void = h.keep;\nconst x: X = { v: \"a\", keep };",
        "const g: () => void = h[\"keep\"];\nconst x: X = { v: \"a\", keep: g };",
        "const x: X = { v: \"a\", keep: h.keep as () => void };",
        "const g: () => void = h.keep;\nconst g2: () => void = g;\nconst x: X = { v: \"a\", keep: kept.v === \"k\" ? g2 : () => {} };",
    ] {
        refused(
            &program(rest),
            &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
    refused(
        &program(
            "const g: () => void = h.keep;\nfunction mk() { return { v: \"a\", keep: g }; }\nconst x: X = mk();",
        ),
        &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)],
    );
    for rest in [
        // A function that calls the method keeps no other object.
        "const g: () => void = () => h.keep();\nconst x: X = { v: \"a\", keep: g };",
        // Nor does a member that is a function's, or no function.
        "const o: { f: () => void } = { f: () => {} };\nconst g: () => void = o.f;\nconst x: X = { v: \"a\", keep: g };",
        "const g: string = h.v;\nconst x: X & { s: string } = { v: \"a\", keep: () => {}, s: g };",
    ] {
        accepted(&program(rest));
    }
}

/// I-1704: entries that go through a place of an aliased run are held there, and
/// at the site, as given: nothing holds a tuple before a step makes it.
#[test]
fn entries_in_an_aliased_run_are_held_where_each_place_reads_them() {
    let map = "const m = new Map<string, number>();\n";
    for rest in [
        "let q: Iterator<[string, number]> = m.entries();\nexport const p: Iterable<[string, number | string]> = (q = m.entries());\nq;\n",
        "let p: Iterable<[string, number | string]> = [];\nlet q: Iterator<[string, number]> = m.entries();\nlet a: unknown;\np = (a = q = m.entries());\np; q; a;\n",
        "let r: Iterable<[string, number | string]> = [];\nexport const q: Iterable<[string, number]> = (r = m);\nr;\n",
        "function f<T extends Iterable<[string, number | string]>>(xs: T): T { return xs; }\nexport const a = f(m.entries());\nexport const b = f(m);\n",
        "export const e: Iterable<[string, number | string]> = [...m];\n",
        "export const e: [string, number | string][] = [...m, [\"b\", \"q\"]];\n",
        "export const e: [string, number | string][] = [...m.entries()];\n",
        "export const e: [string, number | string][] = Array.from(m);\n",
        "export const e: [string, number | string][] = Array.from(m.entries());\n",
        "export const e: Iterator<{ v: string | null }> = [{ v: \"a\" }].values();\n",
    ] {
        holds_entries(&format!("{map}{rest}"), None);
    }
    let held = "const xs: [string, number][] = [[\"a\", 1]];\nconst n = new Map<string, number[]>();\nconst m = new Map<string, number>();\n";
    for (rest, at) in [
        (
            "let q: Iterator<[string, number]> = xs.values();\nexport const p: Iterable<[string, number | string]> = (q = xs.values());\nq;\n",
            "p",
        ),
        (
            "let q: Iterator<[string, number[]]> = n.entries();\nexport const p: Iterable<[string, (number | string)[]]> = (q = n.entries());\nq;\n",
            "p",
        ),
        (
            "let r: Iterable<[string, number]> = [];\nexport const p: Iterable<[string, number | string]> = (r = xs);\nr;\n",
            "p",
        ),
        // The site may write what the map is.
        (
            "let r: Iterable<[string, number | string]> = [];\nexport const p: Map<string, number | string> = (r = m);\nr;\n",
            "p",
        ),
        (
            "function f<T extends Iterable<[string, number | string]>>(it: T): T { return it; }\nf(xs.values());\n",
            "xs.values()",
        ),
        (
            "export const e: [string, number | string][] = [...xs];\n",
            "e",
        ),
        (
            "export const e: [string, (number | string)[]][] = [...n];\n",
            "e",
        ),
        (
            "export const e: [string, number | string][] = Array.from(xs);\n",
            "e",
        ),
    ] {
        holds_entries(&format!("{held}{rest}"), Some(at));
    }
}

/// I-1704: a cache that starts at `null` holds the made value at its other
/// members, so a read-only view beside it is covariant (I-818).
#[test]
fn a_cache_of_a_nullable_type_holds_a_made_value() {
    for program in [
        "let cache: (number | string)[] | null = null;\nexport const q: readonly (number | string)[] = (cache = [1].map((x) => x));\ncache;\n",
        "let cache: (number | string)[] | undefined;\nexport const q: Iterable<number | string> = (cache = [1].map((x) => x));\ncache;\n",
        "let cache: { v: string | null } | undefined;\nexport const q: { readonly v: string | null } = (cache = { v: \"a\" });\ncache;\n",
        // Of two members, the place says which holds the value.
        "let c: { v: string } | { v: string | null } | null = null;\nexport const x: { v: string | null } = (c = { v: \"a\" });\nc;\n",
        "let c: number[] | (number | string)[] | null = null;\nexport const x: (number | string)[] = (c = [1]);\nc;\n",
    ] {
        holds_entries(program, None);
    }
    for (program, at) in [
        (
            "let cache: (number | string)[] | null = null;\nconst xs = [1];\nexport const q: readonly (number | string)[] = (cache = xs);\ncache;\nxs;\n",
            "cache",
        ),
        (
            "let cache: number[] | null = null;\nexport const q: (number | string)[] = (cache = [1].map((x) => x));\ncache;\n",
            "q",
        ),
    ] {
        holds_entries(program, Some(at));
    }
}

/// I-1704: a subclass whose own `entries()` or `iterator()` makes its tuples, as
/// the library's do, leaves them held where they are given, and one that may give
/// what it stores does not.
#[test]
fn a_subclass_that_makes_its_entries_gives_them_as_the_library_does() {
    let program = |member: &str| {
        format!(
            "const stored: [string, number][] = [[\"s\", 1]];\nclass M extends Map<string, number> {{ {member} }}\nconst m = new M();\nexport const e: Iterator<[string, number | string]> = m.entries();\nstored;\n"
        )
    };
    for member in [
        "override entries(): Iterator<[string, number]> { return super.entries(); }",
        "override entries(): Iterator<[string, number]> { return super.iterator(); }",
        "override entries(): Iterator<[string, number]> { return this.iterator(); }",
        "override entries(): Iterator<[string, number]> { const it = super.entries(); return it; }",
        "override entries(): Iterator<[string, number]> { return new Map<string, number>([[\"q\", 2]]).entries(); }",
        "override entries(): Iterator<[string, number]> { return [...this].map((x): [string, number] => [x[0], x[1]]).values(); }",
        "override entries(): Iterator<[string, number]> { return Array.from(this, (x): [string, number] => [x[0], x[1]]).values(); }",
        "override entries(): Iterator<[string, number]> { return [...super.entries()].reverse().values(); }",
        "override entries(): Iterator<[string, number]> { return this.size > 1 ? super.entries() : new Map<string, number>().entries(); }",
        "override get(k: string): number | undefined { return 7; }",
    ] {
        holds_entries(&program(member), None);
    }
    for member in [
        "override entries(): Iterator<[string, number]> { return stored.values(); }",
        "override entries(): Iterator<[string, number]> { return [...super.entries(), stored[0]!].values(); }",
        "override entries(): Iterator<[string, number]> { return this.size > 1 ? super.entries() : stored.values(); }",
        "override entries(): Iterator<[string, number]> { const own: [string, number] = [\"z\", 1]; return [own].values(); }",
        // A member that is no method, or by a name in brackets.
        "override entries = (): Iterator<[string, number]> => stored.values();",
        "override [\"entries\"](): Iterator<[string, number]> { return stored.values(); }",
        // (One form that gives what is stored is every form's.)
        "override entries(): Iterator<[string, number]> { return this.iterator(); } override iterator(): Iterator<[string, number]> { return stored.values(); }",
    ] {
        holds_entries(&program(member), Some("e"));
    }
}

/// What one container's forms give may rest on another's: where that one stores
/// what it gives, neither makes its entries, whichever is asked first.
#[test]
fn forms_that_call_each_other_are_told_by_the_one_that_stores() {
    let set = |gives: &str| {
        format!(
            "class S extends Set<number> {{ override entries(): Iterator<[number, number]> {{ return this.size > 1 ? new Map<number, number>().entries() : {gives}; }} }}\n"
        )
    };
    let map = "class M extends Map<number, number> { override entries(): Iterator<[number, number]> { return this.size > 1 ? new Set<number>().entries() : super.entries(); } }\n";
    let of_map = "export const e: Iterator<[number, number | string]> = new Map<number, number>().entries();\n";
    let of_set =
        "export const f: Iterator<[number, number | string]> = new Set<number>().entries();\n";
    let stored = "const stored: [number, number][] = [[1, 1]];\n";
    for sites in [format!("{of_map}{of_set}"), format!("{of_set}{of_map}")] {
        for classes in [
            format!("{}{map}", set("stored.values()")),
            format!("{map}{}", set("stored.values()")),
        ] {
            let found = checked(&format!("{stored}{classes}{sites}"), false);
            let rows: Vec<_> = found.iter().filter_map(|error| error.rule).collect();
            assert_eq!(rows, [ARRAY_INVARIANCE; 2], "{classes}{sites}: {found:#?}");
        }
        let classes = format!("{}{map}", set("super.entries()"));
        accepted(&format!("{stored}{classes}{sites}"));
    }
}

/// `super`'s `entries()` is the library's where the class extends the container by
/// its name, and any class's of the program where its base is another expression.
#[test]
fn a_supers_entries_are_the_librarys_only_over_the_container() {
    let mixed = |base: &str| {
        format!(
            "const stored: [string, number][] = [[\"s\", 1]];\nclass A extends Map<string, number> {{ override entries(): Iterator<[string, number]> {{ return stored.values(); }} }}\nfunction mix(Base: new () => Map<string, number>) {{ return class extends {base} {{ poke(): void {{ const e: Iterator<[string, number | string]> = super.entries(); e.next(); }} }}; }}\nmix(A);\n"
        )
    };
    let refusals = |program: &str| {
        let found = checked(program, false);
        found
            .iter()
            .filter(|error| error.rule == Some(ARRAY_INVARIANCE))
            .count()
    };
    assert_eq!(refusals(&mixed("Base")), 1);
    assert_eq!(refusals(&mixed("Map<string, number>")), 0);
}

/// A literal that relates many values to one another spends its own steps: what
/// else its site makes is told as before, and past them its own part is not.
#[test]
fn a_literal_of_many_keyed_values_leaves_the_others_of_its_site_told() {
    let program = |members: usize| {
        let kinds = each(100, |at| {
            format!("interface N{at} {{ kind: \"n{at}\"; a{at}: number }}\n")
        });
        let any = each(100, |at| format!(" | N{at}"));
        let config = each(members, |at| format!("m{at}: {{ t: {at} }}, "));
        format!(
            "{kinds}type Any ={any};\nconst nodes: Any[] = [{{ kind: \"n0\", a0: 1 }}];\nfunction key(): string {{ return \"zz\"; }}\nfunction mk() {{ return {{ v: \"a\" }}; }}\nexport const x: {{ cfg: Record<string, Any | {{ t: number }}>; o: {{ v: string | null }} }} = {{ cfg: {{ {config}[key()]: nodes[0]! }}, o: mk() }};\n"
        )
    };
    accepted(&program(10));
    accepted(&program(110));
}

/// A chain of names past the bound of the walk is told as a method's, which may
/// keep its object.
#[test]
fn a_method_behind_a_long_chain_of_names_may_keep_its_object() {
    let program = |first: &str, count: usize| {
        let names = each(count, |at| {
            let next = at + 1;
            format!("const g{next}: () => void = g{at};\n")
        });
        format!(
            "interface I {{ v: string; keep(): void }}\nfunction f(h: I): void {{ h.keep(); }}\nexport function go(h: I): void {{\nconst g0: () => void = {first};\n{names}const x: {{ v: string | null; keep: () => void }} = {{ v: \"a\", keep: g{count} }};\nx.keep(); f(h);\n}}\n"
        )
    };
    let error: &[Seen] = &[("TS2322", "x", WRITABLE_MEMBER_INVARIANCE)];
    refused(&program("h.keep", 50), error);
    accepted(&program("() => h.keep()", 50));
    refused(&program("h.keep", 4200), error);
}

/// What makes a subclass's entries, what a computed name may write, and a chain
/// of iterators and of names are each asked once.
#[test]
fn many_forms_keys_and_places_are_told_in_linear_time() {
    let forms = |count: usize| {
        let classes = each(count, |at| {
            format!(
                "class C{at} extends Map<string, number> {{ override entries(): Iterator<[string, number]> {{ return super.entries(); }} }}\n"
            )
        });
        let views = each(count, |at| {
            format!("export const e{at}: Iterable<[string, number | string]> = m.entries();\n")
        });
        (
            format!("const m = new Map<string, number>();\n{classes}{views}"),
            0,
        )
    };
    let keys = |count: usize| {
        let members = each(count, |at| format!("o{at}: {{ v: \"a\" }}, "));
        let keyed = each(count, |at| format!("[k + \"{at}\"]: {{ v: \"b\" }}, "));
        (
            format!(
                "const k: string = String([].length);\nexport const x: {{ v: string | null }} = ({{ {members}{keyed} }}).o0;\n"
            ),
            0,
        )
    };
    let places = |count: usize| {
        let declared = each(count, |at| {
            format!("let q{at}: Iterator<[string, number]> = m.entries();\n")
        });
        let chain = each(count, |at| format!("(q{at} = "));
        let reads = each(count, |at| format!("q{at};\n"));
        (
            format!(
                "const m = new Map<string, number>();\n{declared}export const p: Iterable<[string, number | string]> = {chain}m.entries(){};\n{reads}",
                ")".repeat(count)
            ),
            0,
        )
    };
    let methods = |count: usize| {
        let names = each(count, |at| {
            let next = at + 1;
            format!("const g{next}: () => void = g{at};\n")
        });
        let uses = each(count, |at| {
            format!(
                "export const x{at}: {{ v: string | null; k: () => void }} = {{ v: \"a\", k: g{at} }};\n"
            )
        });
        (
            format!("const g0: () => void = () => {{}};\n{names}{uses}"),
            0,
        )
    };
    let ways = |count: usize| {
        let ways = each(count, |_| "b ? f : ".to_string());
        let uses = each(count, |at| {
            format!(
                "export const x{at}: {{ v: string | null; k: () => void }} = {{ v: \"a\", k: g }};\n"
            )
        });
        (
            format!(
                "const b = [1].length > 3;\nconst f = () => {{}};\nconst g: () => void = {ways}f;\n{uses}"
            ),
            0,
        )
    };
    let reads = |count: usize| {
        let names = each(count, |at| format!("const f{at}: () => void = o.f;\n"));
        let ways = each(count, |at| format!("b ? f{at} : "));
        let uses = each(count, |at| {
            format!(
                "export const x{at}: {{ v: string | null; k: () => void }} = {{ v: \"a\", k: g }};\n"
            )
        });
        (
            format!(
                "const b = [1].length > 3;\nconst o: {{ f: () => void }} = {{ f: () => {{}} }};\n{names}const g: () => void = {ways}f0;\n{uses}"
            ),
            0,
        )
    };
    let shapes: [(&str, usize, Form); 6] = [
        ("forms", 400, &forms),
        ("keys", 400, &keys),
        ("places", 100, &places),
        ("methods", 200, &methods),
        ("ways", 200, &ways),
        ("reads", 200, &reads),
    ];
    for (name, count, form) in shapes {
        let (program, errors) = form(count);
        let small = timed(&program, errors).max(Duration::from_millis(5));
        let (program, errors) = form(count * 4);
        let large = timed(&program, errors);
        eprintln!("{name}: {small:?} then {large:?}");
        // (Four times the program: at a square's growth, sixteen times.)
        assert!(large < small * 10, "{name}: {small:?} then {large:?}");
    }
}
