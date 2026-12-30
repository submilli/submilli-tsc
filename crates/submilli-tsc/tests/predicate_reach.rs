//! What the walk of an object of the guard's own (PRF-301, D-1738) may not take for told: a function
//! that the caller has, an accessor, `super`, and a type that says nothing of what it holds; and
//! the accessors that a package's caller writes (D-1739).
//!
//! A case is as in `predicate_callers.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{check_verdicts as check, check_verdicts_of_package};

const CLOSURES: &str = r#"
//// STC0083: callback given the caller's
export function f(v: string | number, h: (g: (x: { r: string[] }) => void) => void, k: () => void):
    v is string { let q: { r: string[] } = { r: ["a"] }; h((x) => { q = x; }); k(); const r = q.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: callback given the caller's, a list
export function f(v: string | number, h: (g: (x: { r: string[] }) => void) => void, k: () => void):
    v is string { const own: { r: string[] }[] = [{ r: ["a"] }]; h((x) => { own.push(x); }); k();
    for (const q of own) { const r = q.r; try { r.length; } catch { return false; } } return typeof
    v === "string"; }

//// STC0083: own put into the caller's by a callback
export function f(v: string | number, h: (g: (x: { p: { r: string[] } }) => void) => void, k:
    () => void): v is string { const o = { r: ["a"] }; h((x) => { x.p = o; }); k(); const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own pushed into the caller's by a callback
export function f(v: string | number, h: (g: (x: { r: string[] }[]) => void) => void, k:
    () => void): v is string { const o = { r: ["a"] }; h((x) => { x.push(o); }); k(); const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: callback of a const, called too
export function f(v: string | number, h: (g: (x: { r: string[] }) => void) => void, k: () => void):
    v is string { let q: { r: string[] } = { r: ["a"] }; const set = (x: { r: string[] }): void => {
    q = x; }; set({ r: ["b"] }); h(set); k(); const r = q.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: callback in an object given
export function f(v: string | number, h: (g: { set: (x: { r: string[] }) => void }) => void, k:
    () => void): v is string { let q: { r: string[] } = { r: ["a"] }; h({ set: (x) => { q = x; } });
    k(); const r = q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: method in an object given
export function f(v: string | number, h: (g: { set(x: { r: string[] }): void }) => void, k:
    () => void): v is string { let q: { r: string[] } = { r: ["a"] }; h({ set(x: { r: string[] }):
    void { q = x; } }); k(); const r = q.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: callback given on by a function of the program to the caller's
function on(g: (x: { r: string[] }) => void, h: (g: (x: { r: string[] }) => void) => void): void {
    h(g); }
export function f(v: string | number, h: (g: (x: { r: string[] }) => void) => void, k: () => void):
    v is string { let q: { r: string[] } = { r: ["a"] }; on((x) => { q = x; }, h); k(); const r =
    q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: callback given back to the caller's
export function f(v: string | number, h: (g: () => (x: { r: string[] }) => void) => void, k:
    () => void): v is string { let q: { r: string[] } = { r: ["a"] }; h(() => (x) => { q = x; });
    k(); const r = q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: callback of a const, called alone
export function f(v: string | number, k: () => void): v is string { let q: { r: string[] } = { r:
    ["a"] }; const set = (x: { r: string[] }): void => { q = x; }; set({ r: ["b"] }); k(); const r =
    q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: function declared within, called
export function f(v: string | number, k: () => void): v is string { let q: { r: string[] } = { r:
    ["a"] }; function set(x: { r: string[] }): void { q = x; } set({ r: ["b"] }); k(); const r =
    q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: clo map
export function f(v: string | number, reg: (g: (l: Map<string, { r: string[] }>) => void) => void,
    h: () => void): v is string { const o = { r: ["a"] }; reg((l) => { l.set("a", o); }); h(); const
    r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: clo pat
export function f(v: string | number, reg: (g: (l: { q: { r: string[] }[] }) => void) => void, h:
    () => void): v is string { const o = { r: ["a"] }; reg(({ q }) => { q.push(o); }); h(); const r
    = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: clo call
export function f(v: string | number, reg: (g: (l: (x: { r: string[] }) => void) => void) => void,
    h: () => void): v is string { const o = { r: ["a"] }; reg((l) => { l(o); }); h(); const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: clo ret list
export function f(v: string | number, reg: (g: () => { r: string[] }[]) => void, h: () => void):
    v is string { const o = { r: ["a"] }; reg(() => [o]); h(); const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: clo returned by fn
function mk(o: { r: string[] }): (l: { r: string[] }[]) => void { return (l) => { l.push(o); }; }
export function f(v: string | number, reg: (g: (l: { r: string[] }[]) => void) => void, h:
    () => void): v is string { const o = { r: ["a"] }; reg(mk(o)); h(); const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: clo list
export function f(v: string | number, reg: (g: ((l: { r: string[] }[]) => void)[]) => void, h:
    () => void): v is string { const o = { r: ["a"] }; reg([(l) => { l.push(o); }]); h(); const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: setter returned, no cast
export function mk(): { g: (v: string | number, h: () => void) => v is string; s: (q:
    string[][]) => void } { let cs: string[][] = [["a"]]; return { s: (q) => { cs = q; }, g: (v, h):
    v is string => { if (cs.length === 0) { return typeof v === "string"; } h(); const r = cs[0]!;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; } }; }

//// STC0083: swapped by another call
export function f(v: string | number, p: { r: string[] }, h: () => void): v is string { let q: { r:
    string[] } = { r: ["a"] }; const swap = (x: { r: string[] }): { r: string[] } => { const old =
    q; q = x; return old; }; swap(p); h(); const z = swap({ r: ["a"] }); const r = z.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own swapped out by another call
export function f(v: string | number, k: (q: { r: string[] }) => void, h: () => void): v is string {
    let q: { r: string[] } = { r: ["b"] }; const o = { r: ["a"] }; const swap = (x: { r: string[]
    }): { r: string[] } => { const old = q; q = x; return old; }; swap(o); k(swap({ r: ["a"] }));
    h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: swapped, not given
export function f(v: string | number, h: () => void): v is string { let q: { r: string[] } = { r:
    ["b"] }; const o = { r: ["a"] }; const swap = (x: { r: string[] }): { r: string[] } => { const
    old = q; q = x; return old; }; swap(o); swap({ r: ["a"] }); h(); const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: handed by two of one call
type Cb = (x: unknown, s: string[]) => void;
export function f(v: string | number): v is string { const own: string[][] = [["a"]]; const cb: Cb =
    (x: unknown, s: string[]): void => { own.push(s); }; cb(1, ["b"]); const none: string[] |
    undefined = undefined; const A = (g: Cb): void => { const B = (h: Cb): void => { g(h, none!); };
    B(cb); }; const P = (k: (g: Cb) => void): void => { k(cb); }; P(A); for (const r of own) { try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }
"#;

/// A function of the guard's that a function of the caller's is given, itself or by what holds it, is
/// called with whatever that likes; one that is called where it is told alone, with what those calls
/// give, each of them.
#[test]
fn what_a_function_that_the_caller_has_is_given_is_the_callers() {
    check(CLOSURES);
}

const ACCESSORS: &str = r#"
//// STC0083: getter result, no cast
const L: string[][] = [["a"]];
export function pop(): void { L.pop(); }
class B { get l(): string[][] { return L; } }
export function f(v: string | number, h: () => void): v is string { const b = new B(); if
    (b.l.length === 0) { return typeof v === "string"; } h(); const r = b.l[0]!; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: getter by pattern
class R { r: string[] = ["a"]; get self(): R { return this; } }
export function f(v: string | number, keep: (x: { r: string[] }) => void, h: () => void):
    v is string { const o = new R(); const { self } = o; keep(self); h(); const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: getter by interface
interface S { r: string[]; readonly self: { r: string[] } }
class R implements S { r: string[] = ["a"]; get self(): R { return this; } }
export function f(v: string | number, keep: (x: { r: string[] }) => void, h: () => void):
    v is string { const o: S = new R(); keep(o.self); h(); const r = o.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: setter keeps
const kept: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return kept; }
class B { get held(): { r: string[] } { return { r: [] }; } set held(x: { r: string[] }) {
    kept.push(x); } }
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] }; const b
    = new B(); b.held = o; h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: setter keeps, by an interface
const kept: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return kept; }
interface I { held: { r: string[] } }
class B implements I { get held(): { r: string[] } { return { r: [] }; } set held(x: { r: string[]
    }) { kept.push(x); } }
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] }; const b:
    I = new B(); b.held = o; h(); const r = o.r; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: setter only
const kept: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return kept; }
class B { set held(x: { r: string[] }) { kept.push(x); } }
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] }; const b
    = new B(); b.held = o; h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: setter this
class K { r: string[] = ["a"]; get n(): { r: string[] }[] { return []; } set n(q: { r: string[] }[])
    { q.push(this); } }
export function f(v: string | number, l: { r: string[] }[], h: () => void): v is string { const o =
    new K(); o.n = l; h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: assign to setter
const KP: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return KP; }
class B { get held(): { r: string[] } { return { r: [] }; } set held(x: { r: string[] }) {
    KP.push(x); } }
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] }; const b
    = new B(); Object.assign(b, { held: o }); h(); const r = o.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: getter static gives module
const q = { r: ["a"] };
export function leak(): { r: string[] } { return q; }
class B { static get l(): { r: string[] } { return q; } }
export function f(v: string | number, h: () => void): v is string { h(); const r = B.l.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: getter by pattern of module
const q = { r: ["a"] };
export function leak(): { r: string[] } { return q; }
class B { get l(): { r: string[] } { return q; } }
export function f(v: string | number, h: () => void): v is string { const b = new B(); h(); const {
    l } = b; const r = l.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: getter by loop
const q = { r: ["a"] };
export function leak(): { r: string[] } { return q; }
class B { get l(): { r: string[] } { return q; } }
export function f(v: string | number, h: () => void): v is string { h(); for (const { l } of [new
    B()]) { try { l.r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: getter inherited
const q = { r: ["a"] };
export function leak(): { r: string[] } { return q; }
class A { get l(): { r: string[] } { return q; } } class B extends A { }
export function f(v: string | number, h: () => void): v is string { const b = new B(); h(); const r
    = b.l.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: getter list elems
const q = { r: ["a"] };
export function leak(): { r: string[] } { return q; }
const L: string[][] = [["a"]];
export function pop(): void { L.pop(); }
class B { get l(): string[][] { return L; } }
export function f(v: string | number, h: () => void): v is string { const b = new B(); if
    (b.l.length === 0) { return typeof v === "string"; } h(); const r = b.l[0]!; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: iface member holds getter wrap
interface I { readonly me: { w: { r: string[] } }; r: string[] } class B implements I { r: string[]
    = ["a"]; get me(): { w: { r: string[] } } { return { w: this }; } }
export function f(v: string | number, keep: (x: { r: string[] }) => void, h: () => void):
    v is string { const o: I = new B(); keep(o.me.w); h(); const r = o.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: abstract getter
abstract class A { r: string[] = ["a"]; abstract readonly me: { r: string[] } } class B extends A {
    get me(): { r: string[] } { return this; } }
export function f(v: string | number, keep: (x: { r: string[] }) => void, h: () => void):
    v is string { const o: A = new B(); keep(o.me); h(); const r = o.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }
"#;

/// What a getter gives, and what a setter does with what it is given, by the class, a base, an
/// interface or a pattern.
#[test]
fn an_accessor_may_give_or_keep_the_object_itself() {
    check(ACCESSORS);
}

const BASES: &str = r#"
//// STC0083: super arg
class B { constructor(public w: { r: string[] }) { } }
class D extends B { constructor(a: { r: string[] }, b: { r: string[] }) { super(b); } }
export function f(v: string | number, p: { r: string[] }, h: () => void): v is string { const o =
    new D({ r: ["a"] }, p); h(); const r = o.w.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: super arg of this
class B { r: string[] = ["a"]; constructor(q: { r: string[] }[]) { q.push(this); } }
class K extends B { constructor(n: number, l: { r: string[] }[]) { super(l); } }
export function f(v: string | number, l: { r: string[] }[], h: () => void): v is string { const o =
    new K(1, l); h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: super method
const kept: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return kept; }
class B { r: string[] = ["a"]; give(): void { kept.push(this); } }
class D extends B { constructor() { super(); super.give(); } }
export function f(v: string | number, h: () => void): v is string { const o = new D(); h(); const r
    = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: derived, no parameters of the base
class B { r: string[] = ["a"]; }
class D extends B { constructor(n: number) { super(); } }
export function f(v: string | number, h: () => void): v is string { const b = new D(1); h(); const r
    = b.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: base's parameters, no constructor between
class B { constructor(public w: { r: string[] }) { } }
class D extends B { m(): number { return 1; } }
export function f(v: string | number, h: () => void): v is string { const b = new D({ r: ["a"] });
    h(); const r = b.w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: base's parameters, no constructor between
class B { constructor(public w: { r: string[] }) { } }
class D extends B { m(): number { return 1; } }
export function f(v: string | number, p: { r: string[] }, h: () => void): v is string { const b =
    new D(p); h(); const r = b.w.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: acc ctor cb base
class B { r: string[] = ["a"]; constructor(q: (x: { r: string[] }) => void) { q(this); } } class K
    extends B { constructor(l: (x: { r: string[] }) => void) { super(l); } }
export function f(v: string | number, l: (x: { r: string[] }) => void, h: () => void): v is string {
    const o = new K(l); h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: acc super ctor arg
class B { constructor(public w: { r: string[] }) { } } class K extends B { constructor(n: number, q:
    { r: string[] }) { super(q); } }
export function f(v: string | number, l: (x: { r: string[] }) => void, h: () => void): v is string {
    const o = { r: ["a"] }; const k = new K(1, o); l(k.w); h(); const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: acc super ctor kept
const KP: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return KP; }
class B { constructor(w: { r: string[] }) { KP.push(w); } } class K extends B { constructor(n:
    number, q: { r: string[] }) { super(q); } }
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] }; new K(1,
    o); h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: acc super method arg
const KP: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return KP; }
class B { p(w: { r: string[] }): void { KP.push(w); } } class K extends B { override p(w: { r:
    string[] }): void { super.p(w); } }
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] }; new
    K().p(o); h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: acc super method back
class B { p(w: { r: string[] }): { r: string[] } { return w; } } class K extends B { override p(w: {
    r: string[] }): { r: string[] } { return super.p(w); } }
export function f(v: string | number, q: { r: string[] }, h: () => void): v is string { const o =
    new K().p(q); h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: acc super getter back
class B { r: string[] = ["a"]; get me(): { r: string[] } { return this; } } class K extends B {
    get s(): { r: string[] } { return super.me; } }
export function f(v: string | number, l: (x: { r: string[] }) => void, h: () => void): v is string {
    const o = new K(); l(o.s); h(); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }
"#;

/// What a constructor gives its base's by `super(…)`, and what a method of the base's does.
#[test]
fn a_base_is_given_what_super_is_and_has_the_object() {
    check(BASES);
}

const NOTHING: &str = r#"
//// STC0083: function object
export function f(v: string | number, keep: (x: { r: string[] }) => void, h: () => void):
    v is string { const o = { r: ["a"] }; const g = Object.assign(() => 1, { o }); keep(g.o); h();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: as never
export function f(v: string | number, l: { r: string[] }[], h: () => void): v is string { const o =
    { r: ["a"] }; l.push(o as never); h(); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: callable with a member
export function f(v: string | number, o: (() => number) & { r: string[] }, h: () => void):
    v is string { h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: own callable given
export function f(v: string | number, h: (q: (() => number) & { r: string[] }) => void): v is string
    { const o = Object.assign(() => 1, { r: ["a"] }); h(o); const r = o.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: narrowed first
type C = (() => number) & { r: string[] };
export function f(v: string | number, o: C | { r: string[] }, h: () => void): v is string { if
    (typeof o === "function") { h(); const r1 = o.r; if (r1 === undefined) return typeof v ===
    "string"; return typeof v === "string"; } h(); const r = o.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: narrowed to a text first
export function f(v: string | number, o: string | { r: string[] }, h: () => void): v is string { if
    (typeof o === "string") { h(); const n = o.length; if (n > 4) return typeof v === "string";
    return typeof v === "string"; } h(); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: own cast to a text pushed
export function f(v: string | number, l: string[], h: () => void): v is string { const o = { r:
    ["a"] }; l.push(o as unknown as string); h(); const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: assign on fn
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, keep: (x: { held: P }) => void, h: () => void): v is string {
    const o: O = { r: ["a"] }; const box = Object.assign(() => 1, { held: o }); keep(box); h();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }
"#;

/// A function with members holds what they are; `never`, or a text by a cast, may be any object.
#[test]
fn what_a_type_says_nothing_of_may_hold_an_object() {
    check(NOTHING);
}

const HIDING: &str = r#"
//// STC0083: a type that does not name it
export function f(v: string | number, h: () => void): v is string { const o: { r: string[] } = {
    r: ["a"] }; const p: object = { r: undefined }; Object.assign(o, p); h(); const r = o.r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a narrower type
export function f(v: string | number, h: () => void): v is string { const o: { r: string[] } = {
    r: ["a"] }; const q = { k: 1, r: undefined }; const p: { k: number } = q; Object.assign(o, p);
    h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a const that a wider name is given more by
export function f(v: string | number, h: () => void): v is string {
    const q: { k: number; r?: string[] | undefined } = { k: 1 }; const p: { k: number } = q;
    q.r = undefined; const o: { r: string[]; k: number } = { r: ["a"], k: 2 }; Object.assign(o, p);
    h(); const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a const that a cast is given more by
export function f(v: string | number, h: () => void): v is string {
    const p: { k: number } = { k: 1 }; (p as { k: number; r?: string[] | undefined }).r = undefined;
    const o: { r: string[]; k: number } = { r: ["a"], k: 2 }; Object.assign(o, p);
    h(); const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: by a function
function up(o: { r: string[] }, p: object): void { Object.assign(o, p); }
export function f(v: string | number, h: () => void): v is string { const o: { r: string[] } = {
    r: ["a"] }; up(o, { r: undefined }); h(); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: what assign gives
export function f(v: string | number, h: () => void, p: object): v is string { const o: { r:
    string[] } = Object.assign({ r: ["a"] }, p); h(); const r = o.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a literal
export function f(v: string | number, h: () => void): v is string { const o: { r: string[]; k:
    number } = { r: ["a"], k: 1 }; Object.assign(o, { k: 2 }); h(); const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a const as its type says, which nothing asks
export function f(v: string | number, h: () => void): v is string { const o: { r: string[]; k:
    number } = { r: ["a"], k: 1 }; const p: { k: number } = { k: 2 }; Object.assign(o, p); h();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: the member too
export function f(v: string | number, h: () => void, p: { r: string[] }): v is string { const o: {
    r: string[] } = { r: ["a"] }; Object.assign(o, p); h(); const r = o.r; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: a spread before it
export function f(v: string | number, h: () => void, p: { k: number }): v is string { const o: {
    r: string[]; k: number } = { ...p, r: ["a"] }; h(); const r = o.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: a spread of a narrower type
export function f(v: string | number, h: () => void): v is string { const p: { k: number } = { k:
    1 }; const o: { r: string[] } = { r: ["a"], ...p }; h(); const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a module object
const N: { r: string[]; k: number } = { r: ["a"], k: 1 };
export function f(v: string | number, h: () => void, p: { k: number }): v is string { h(); const r
    = N.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a module object that a function gives back
const N: { r: string[] } = { r: ["a"] };
function mk(): { r: string[] } { return N; }
export function f(v: string | number, h: () => void): v is string {
    h(); const r = N.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a member of the name of what holds it
const N: { r: string[] } = { r: ["a"] };
export function f(v: string | number, h: () => void): v is string {
    const w: { w: { r: string[] } } = { w: N }; h(); const r = N.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a module object that is given more by a function
const N: { r: string[] } = { r: ["a"] };
function up(a: { r: string[] }, p: object): void { Object.assign(a, p); }
export function f(v: string | number, h: () => void): v is string {
    up(N, { k: 1 }); h(); const r = N.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a copy of a copy of what assign gave more
const x: object = { r: undefined };
const N: { r: string[] } = { r: ["a"] };
Object.assign(N, x);
export function f(v: string | number, h: () => void): v is string {
    const o: { r: string[] } = { ...N }; h(); const r = { ...o }.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: assign of what assign gave more
const x: object = { r: undefined };
const N: { r: string[] } = { r: ["a"] };
Object.assign(N, x);
export function f(v: string | number, h: () => void): v is string {
    const o: { r: string[] } = { r: ["b"] }; Object.assign(o, N); h(); const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: cast to a function that keeps it
const M: { w: { r: string[] } } = { w: { r: ["a"] } };
function set(q: { r: string[] }): void { M.w = q; }
set({} as { r: string[] });
export function f(v: string | number, h: () => void): v is string { h(); const r = M.w.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast of a name
const M: { w: { r: string[] } } = { w: { r: ["a"] } };
function set(q: { r: string[] }): void { M.w = q; }
const z: { r?: string[] | undefined } = { r: undefined }; set(z as { r: string[] });
export function f(v: string | number, h: () => void): v is string { h(); const r = M.w.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast that a function gives
const M: { w: { r: string[] } } = { w: { r: ["a"] } };
function set(q: { r: string[] }): void { M.w = q; }
function mk(): { r: string[] } { return {} as { r: string[] }; }
set(mk());
export function f(v: string | number, h: () => void): v is string { h(); const r = M.w.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: no cast
const M: { w: { r: string[] } } = { w: { r: ["a"] } };
function set(q: { r: string[] }): void { M.w = q; }
set({ r: ["b"] });
export function f(v: string | number, h: () => void): v is string { h(); const r = M.w.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: cast to less
interface A { r: string[] }
interface B extends A { k: number }
const M: { w: A } = { w: { r: ["a"] } };
function set(q: A): void { M.w = q; }
const b: B = { r: ["b"], k: 1 }; set(b as A);
export function f(v: string | number, h: () => void): v is string { h(); const r = M.w.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// What a cast hides, or `Object.assign` copies past the type of its source, may be missing where a
/// function gave it on: a row of it is told by the base's question alone.
#[test]
fn an_object_that_is_given_more_than_its_type_says_is_not_told() {
    check(HIDING);
}

const ASKED_AGAIN: &str = r#"
//// STC0083: a copy of what is missing, stored too
type P = { r: string[] }; type O = { p: P };
export function f(v: string | number): v is string { const none: P | undefined = undefined; const
    own: string[][] = [["a"]]; const q: O = { p: { r: [] } }; q.p = none!; const cp =
    (): string[] => ({ ...q.p }).r; own.push(cp()); const r = cp(); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a copy of what is there, stored too
type P = { r: string[] }; type O = { p: P };
export function f(v: string | number): v is string { const own: string[][] = [["a"]]; const q: O =
    { p: { r: [] } }; const cp = (): string[] => ({ ...q.p }).r; own.push(cp()); const r = cp();
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a literal beside many that give one another what they hold
class Node1 { next: Node1 | null = null; constructor(public v: { r: string[] }) { }
 push(x: { r: string[] }): Node1 { const n = new Node1(x); n.next = this; return n; }
 last(): { r: string[] } { let n: Node1 = this; while (n.next !== null) { n = n.next; }
    return n.v; } }
class Bag { #l: { r: string[] }[] = [];
 merge(b: Bag): void { for (const x of b.#l.slice()) { this.#l.push(x); } } }
class Box<T> { private v: T; constructor(v: T) { this.v = v; }
 get(): T { return this.v; }
 set(x: T): void { this.v = x; }
 map<U>(g: (x: T) => U): Box<U> { return new Box(g(this.v)); } }
function pair<X, Y>(a: X, b: Y): { a: X; b: Y } { return { a, b }; }
export function f(v: string | number, g: (x: { r: string[] }) => void): v is string { const o: {
    r: string[] } = { r: ["o"] };
 const q0: { r: string[] } = new Node1(o).last();
 const x3 = new Box<{ r: string[] }>({ ...q0 });
 x3.set(pair(q0, pair(o, o).a).a);
 g(x3.get());
 const r = { r: ["a"] }.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: a copy of what a pattern takes of a literal
export function f(v: string | number): v is string { const { w: q } = { w: { r: ["a"] } };
    const r = { ...q }.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a copy of what a pattern takes of a list
export function f(v: string | number, o: { r: string[] }, p: { r: string[] }): v is string {
    const [a, b] = [o, p]; const r = { ...a }.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a copy of nothing that a pattern takes
export function f(v: string | number): v is string { const none: { r: string[] } | undefined = undefined;
    const { w: q } = { w: none! }; const r = { ...q }.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }
"#;

/// What was told of a copy while its stores were asked is told again, and what is made where it is
/// stored is there however many rounds the stores take.
#[test]
fn what_was_told_before_the_stores_were_is_told_again() {
    check(ASKED_AGAIN);
}

const PACKAGE: &str = r#"
//// STC0083: getters nested
export function f(v: string | number, o: { r: string[] }, x: { y: { get n(): number } }):
    v is string { const { y: { n } } = x; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: Object.values
export function f(v: string | number, o: { r: string[] }, x: { get n(): number }): v is string {
    const s = Object.values(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: Object.assign to setter
export function f(v: string | number, o: { r: string[] }, x: { get n(): number; set n(q: number) }):
    v is string { Object.assign(x, { n: 1 }); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: toSorted
export function f(v: string | number, o: { r: string[] }, x: { toString(): string }[]): v is string
    { const s = x.toSorted(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: param pattern
function g({ n }: { get n(): number }): number { return n; }
export function f(v: string | number, o: { r: string[] }, x: { get n(): number }): v is string {
    g(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: for pattern
export function f(v: string | number, o: { r: string[] }, x: { get n(): number }[]): v is string {
    for (const { n } of x) { } const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: get pat nested
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { y: { get n(): number } }): v is string { const { y:
    { n } } = x; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: get pat for
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { get n(): number }[]): v is string { for (const { n
    } of x) { } const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: get pat param
interface P { r: string[] }
interface O { r: string[] }
function g({ n }: { get n(): number }): number { return n; }
export function f(v: string | number, o: O, x: { get n(): number }): v is string { g(x); const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: get pat cb
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { get n(): number }[]): v is string { const s =
    x.map(({ n }) => n); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: get rest
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { get n(): number; k: number }): v is string { const
    { k, ...s } = x; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: get values
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { get n(): number }): v is string { const s =
    Object.values(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: get entries
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { get n(): number }): v is string { const s =
    Object.entries(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: get assign
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { get n(): number }): v is string { const s =
    Object.assign({ z: 1 }, x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: set assign
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { get n(): number; set n(x: number) }): v is string {
    Object.assign(x, { n: 1 }); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: toString sort
interface P { r: string[] }
interface O { r: string[] }
export function f(v: string | number, o: O, x: { toString(): string }[]): v is string {
    x.toSorted(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: the method of an object made there, of a module object
const N: { r: string[] } = { r: ["a"] };
class K { constructor(public q: { r: string[] }) { } go(): void { } }
export function f(v: string | number, h: () => void): v is string {
    new K(N).go(); h(); const r = N.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: the method of an object made there keeps it
const kept: { r: string[] }[] = [];
export function got(): { r: string[] }[] { return kept; }
class K { constructor(public q: { r: string[] }) { } go(): void { kept.push(this.q); } }
export function f(v: string | number, h: () => void): v is string {
    const o: { r: string[] } = { r: ["a"] }; const k = new K(o); k.go(); h();
    const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: the method of an object made there by a class that extends the one that is named
class B { constructor(public q: { r: string[] }) { } go(): void { } }
class K extends B { override go(): void { delete (this.q as { r?: string[] }).r; } }
export function f(v: string | number, h: () => void): v is string {
    const o: { r: string[] } = { r: ["a"] }; const k: B = new K(o); k.go(); h();
    const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }
"#;

/// The getter or the setter that a caller of a package wrote is run by each pattern, and by what
/// lists or copies the members.
#[test]
fn a_package_reads_what_a_type_declares_as_an_accessor_by_patterns_and_copies() {
    check_verdicts_of_package(PACKAGE);
}

/// The uses of `this` of a method are found once, however many calls of it and names there are.
#[test]
fn a_large_method_that_is_called_often_is_read_once() {
    let mut body = String::new();
    for at in 0..6000 {
        let _ = writeln!(body, "    s = s * 3 + (s - {});", at % 10);
    }
    let mut guard = String::from("  const a0 = new K();\n");
    for at in 1..40 {
        let _ = writeln!(guard, "  const a{at} = a0;");
    }
    for _ in 0..300 {
        guard.push_str("  a0.go();\n");
    }
    guard.push_str("  h();\n");
    for at in 0..40 {
        let _ = writeln!(
            guard,
            "  try {{ if (a{at}.r.length > 3) {{ }} }} catch {{ return false; }}"
        );
    }
    let source = format!(
        "class K {{\n  r: string[] = [\"a\"];\n  go(): void {{\n    let s = 0;\n{body}  }}\n}}\nexport function f(v: string | number, h: () => void): v is string {{\n{guard}  return typeof v === \"string\";\n}}\n"
    );
    let started = Instant::now();
    check(&format!("//// ok: many calls\n{source}"));
    let spent = started.elapsed();
    assert!(spent < Duration::from_secs(20), "{spent:?}");
}
