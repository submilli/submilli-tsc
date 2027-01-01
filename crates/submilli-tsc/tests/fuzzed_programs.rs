//! The programs the fuzzer found the compiler to fail on (HRD-001,
//! `fuzz` of `crates/submilli-tsc-conformance`), each at its smallest: a
//! panic, a stack overflow, an internal failure or a run that did not end.
//! Each has its tree now, and its errors where it has any.
//!
//! What the programs TypeScript accepts mean is tested by their runs
//! (`1491_programs_the_fuzzer_found.ts` of the parity crate).

#![allow(clippy::unwrap_used)]

mod common;

use common::{check_script_with, runtime_groups};
use submilli_front_end::{
    FileId, FrontEnd, ModulePath, PackageDeclaration, PackageModule, PackageRequest,
    PackageSurface, ScriptRequest, Sources,
};
use submilli_tsc::{Features, TscFrontEnd};

/// Each a line `//// <codes>: <what the compiler failed on>` and its
/// program: the codes of its errors, each once, in order; `ok` for none.
const PROGRAMS: &str = r#"
//// TS2304: an element read by an unknown name of an object whose key is unknown too, tested for `null`
function read(x: { [Nope]: null }, i: Nope): void { if (x[i] !== null) { x[i]; } }
//// TS2307 TS2448: a `var` of no type beside an import of its name that resolves to nothing (I-3116)
import a from "./mod.cjs";
a; let a;
//// TS2322: the copy of a union of tuples
function copy(v: [number] | ["a", "b"]): void { const c: [number] | [string, string] = [...v]; if (c) {} }
//// TS2355 TS2532 TS2365: a call of a `this` that is a module's
let count = 0;
(items: []): number => { this.items.get(); count += items; };
//// TS2304 TS1005: a loop over a literal whose computed name and iterator are unknown (I-3512)
for ({ [mk]: (o), ...q = ([]) } of [([]), { [Symboliterator]() }]) {}
//// TS2318 TS2395 TS1141 TS1155 TS7005: an import whose specifier is no string beside an exported name
import source a from { type: "webassembly" };
export const a
//// TS2304 TS2322 TS4109 TS2536 TS2589: a recursive union copied by its own elements
type Recur<T> = (Nope extends ([]) ? {} : { [K in T]: Recur<[]> }) | [...Recur<T>[number][]];
function join<T>(l: Recur<T>[]): Recur<T> { return [...l]; }
//// TS2395: two aliases of one name
export type input<T> = T; type input = {};
//// TS2554: a private field of a construction with an argument too many
class C { #i = 1; m(): void { new C(1).#i; } }
//// TS2322: a value of a wrong initializer, tested by `instanceof`
function f(): void { const e: TypeError = "s"; if (e instanceof RangeError) { } e.name; }
//// TS2322: an assignment of a wrong type, tested by `instanceof`
function f(g: TypeError): string { let e: TypeError = g; e = "s"; if (e instanceof RangeError) { } return e.name; }
//// TS2339 STC0007: a default of a nested pattern that is the parameter's own default
function g() { var a: Partial<{}>; function f({ p: {} = a } = a) {} }
//// STC0075: an array's element updated where a test found a class with a member of its name
class M { 0 = 1; } function f(u: undefined[] | []): void { if (u instanceof M) { u[0]++; } }
//// STC0075: an element of a union of arrays written where a test found a class
class M { 0 = 1; } function f(u: number[] | [number]): void { if (u instanceof M) { u[0] += 1; } }
//// TS2300: a function beside a `const` of its name that a pattern declares
function e(x: number): number { return 1; } function main(): void { e(1); } const [e = 1] = [2];
//// TS2300: a function beside a variable of its name by an object pattern
function e<T>(x: T): number { return 1; } const { e } = { e: 2 }; function main(): void { e(1); e; }
//// TS2448 TS2454: a method of a union of classes, called before its variable's declaration
class A { m(): number { return 1; } } class B extends A {} class C extends A {}
function pick(): B | C { u.m(); const u = pick(); return u; }
//// TS2370 TS2536: a rest of a generic element or a tuple, called with nothing
function f<T>(...xs: T["a"] | [T]): number { return 1; } f();
//// ok: a generic rest's element called with a value
function f<T extends { a: number[] }>(...xs: T["a"] | [string]): number { return xs.length; } f(1, 2);
//// TS2393: two nested functions of one name, each with a body
function main() { function a<T>(x: T) { } function a() { } a; }
//// TS2393 TS2304: two nested functions of one name, each with a body, in a block
{ function run(p: P) { } function run() { { } } }
//// TS2526: a read by a path whose index is an unknown `this`
type P = { v: null }; type H<T> = { t: T };
function tested<T extends P>(vs: H<T>[], i: this) { (vs[i]?.t).v !== null ? (vs[i]?.t).v : 0 }
//// TS7006 TS2554: a computed write to a call's result by a key cast to a union
class Point { x: number = 1; y: number = 2; } function point(p): Point { return new Point(); }
function main(): void { point()[<"x" | "y">("y")] = 3; }
//// ok: an element by a generic key, joined to a text
interface I { s: number } function g<K extends "s">(i: I, k: K): string { return i[k] + "!"; }
//// ok: an element of `this` by a generic key, joined to a text
class S { x = 1; cat<K extends "x">(k: K): string { return this[k] + "!"; } }
//// ok: an element of a recursive intersection
type X = [] & { [k: string]: X }; function at(x: X, k: string): void { x[k]; }
//// TS2304 TS2558: a closure whose result is a call at a type parameter of a function around it
function via(f: (a: number) => string): (a: number) => string { () => get<B>(); return f; } function get<T, K extends T>(): [K] { throw new Error("no"); }
//// TS2554: a private static read by a field's initializer, of a construction with an argument too many
class C { static #s = 1; #i = C.#s; get(): number { return new C(("AA/b")).#i; } }
//// ok: a mapped type whose key's bound names the key
type E = { [T in keyof T]: undefined }; type V = { [T in keyof T]?: T }; function f(v: V): V { return v; }
//// STC0025: a method taken off a `this` that `in` narrowed
class C { x = 1; rest(): void { if ("y" in this) { const { rest } = this; } } }
//// TS2395: a stored read tested by `??` beside a merged declaration's error
export let E: number | undefined = 0; function f(xs: number[]): number { E = xs[5]; return E ?? 14; } class E { }
//// ok: a function value's rest of a generic intersection or an empty tuple
type F = <T extends unknown[]>(...xs: T & {} | []) => number; function m(v: F): number { return v("a"); }
//// ok: the length of a generic value that `Array.isArray` narrowed, in arithmetic
function f<T extends { length: T }>(o: Readonly<T>): number { return Array.isArray(o) ? o.length * 10 : 1; }
//// TS2355 TS2322 TS2872 TS2304: an `instanceof` in a condition of two texts
function main(): number { const e: TypeError = 2 ? ("t") : ("x"); if (e instanceof RangeError) for (w of []) {} (joined === "y" && e.name) }
//// TS7034 TS2307 TS7005 STC0007: an optional element of an unknown index after an unknown import of `undefined`
var undefined
import { undefined } from "./a"
(undefined)
//// TS2304 TS2532 TS18016: a private name read of `this` outside a class, by a function of a module
let log
function key<T>() { log += k } (String(this.#a))
//// ok: a generic function assigned by `??=`, `&&=` and `&&` where a plain function's type is declared
function g<T>(x: T): void { } function h(a: number): void { } type GH = typeof h;
function pick(k: GH | undefined): void { let kept: GH | undefined = k; kept ??= g; kept &&= g; const r: GH | undefined = k && g; }
//// TS7053 TS2304: a write by an unknown key to a recursive alias beside an empty tuple
type N = string | { length: N }; function f(u: N | []): void { u[k] = 7; }
//// ok: a call by a generic key of a value of `T & {}`
class A { m(): number { return 1; } n(): number { return 2; } } class B { m(): number { return 3; } n(): number { return 4; } }
function f<U extends A | B, T extends U, K extends "m" | "n">(c: T & {}, k: K): number { return c[k](); }
//// ok: an element of a match array that `instanceof` narrowed
function f(x: [] | RegExpMatchArray, i: number): void { if (x instanceof Uint8Array) { x[i]; } }
//// ok: a test of a member that a test before proved, of a parameter a stale read widened
interface Box { v: { a: number } | null } let b: boolean | null = null; function c(): void { b = true; }
function t(box: Box | string): void { if (typeof box === "object" && box.v) { !box.v && 1; } } function m(): void { if (b) { t(b && "q"); } }
//// TS2300: a cast to an enum one of whose members is declared twice
enum E { A, B = 1 } enum E { B = NaN } function g(u: unknown): E { return u as E; }
//// TS2536 TS2304 TS2744 STC0051: a default of a method's type parameter that names an alias of no tree
interface Fields { z: A[] } type Should<R extends N, N extends new () => object> = R[N] extends A ? R : never;
class A { where<R extends A2 = Should<R, N>>() { } }
//// ok: a write by a key of a literal type of a function that `instanceof` narrowed
class C { x = 1; } function f(u: () => C, k: "x"): void { if (u instanceof C) { u[k] = 9; } }
//// ok: an inherited signature whose type parameter has its parameter's name
interface Bar { <x>(x: x): x } interface Hello extends Bar { }
//// TS2304 TS2344: a loop over the keys of a `Pick` of an unknown type
class C { set(props: Pick<T, this>) { for (let k in props) { } } }
//// ok: an optional call of a member whose type is an interface's and a number's
interface N { (a: string): string } function f(h: { m?: N & 3 }): string | undefined { return h.m?.("s"); }
//// TS2300: an element read by an enum's member that is declared twice, tested before
enum E { One, One } function f(xs: (number | null)[]): number { return xs[E.One] !== null ? xs[E.One] : 0; }
//// TS2300: an alias that declares a type parameter twice
type Result<T, T, E> = { ok: E }; function f(r: Result<number, string>): void { }
//// TS2393 TS2345: a call of a function with two bodies, one of them a type guard
function f<T extends []>(b: T): b is T { return true; } function f<T>(x: T) { } f(4);
//// TS2304: an element read by a key with an unknown type
function a(xs: []): void { xs[a satisfies T]; }
//// ok: a call of a member of a refined type parameter beside another instance of its class
class Box<V> { v?: V; m(): number { return 1; } } function f<T extends Box<number>>(m: (T & { m(): number }) | Box<string>): number { return m.m(); }
//// TS2304: the rest arguments of a call of an unknown function, beside an empty tuple
function f<A extends []>(a: A, ...rest: A | []): void { f(b, ...a); }
//// ok: a class of the prelude at a literal's type and a default beside another
function f<T extends Map<"a">>(m: T | Map<string>): number { return m.size; }
//// STC0053 STC0082 STC0025: a predicate whose type holds a class as a value
class C {} class D { k = class {}; } function is(x: unknown): x is Readonly<D> { return x instanceof C; }
//// ok: a class at a literal's type beside one at its primitive
class B<A> { x = 1; a?: A; } function f<T extends B<"a">>(m: T | B<string>): number { return m.x; }
//// ok: a class at `never` beside another
class B<A> { x = 1; a?: A; } function f<T extends B<never>>(m: T | B<string>): number { return m.x; }
//// TS2370 TS2536 TS2339: a rest of a property no type parameter has, spread into
function counted<T>(...xs: T["a"] | []): number { return xs.length; } const sp: number[] = [1]; function main(): number { return counted(...sp); }
//// ok: a function value whose rest is one of two generic intersections
type R = <T extends number[], U extends string[]>(...xs: (T & {}) | (U & {})) => number; function r(d: R): number { return d(1) + d("a"); }
//// STC0075: an element of an array beside a string written where a test found a class
class Q { 0 = 6; } function w(u: number[] | string): void { if (u instanceof Q) { u[0] = 7; } }
//// TS7015 STC0082: a read of a property that no type has, narrowed by a predicate
type Json = Record<string, unknown>; function isObj(x: unknown): x is Json { return true; } function deep(r: "b"): unknown { return isObj(r["a"]) ? r["a"] : "none"; }
//// TS2304 TS2359: a static setter written by a pattern used as a value, in a class with an error
class X { static n = a instanceof {}; static set p(v: number) {} } function main(): number { const r = ([X.p] = [5]); return r.length; }
//// TS1184: a static block with a modifier of its own beside a static of a prelude class's name
class Base extends RegExp { static static {} static escape = (s: string) => s; }
//// ok: a spread into a rest of a generic intersection or an empty tuple
function counted<T extends number[]>(...xs: (T & { extra?: number }) | []): number { return xs.length; } function main(sp: number[]): number { return counted(...sp); }
//// ok: a member of a union whose type is an alias written for a class that names itself through another
class Leaf { twig(): (Twig & { length: number }) | string { return ""; } } class Twig { leaf(n: number): (Leaf & { size: number }) | undefined { return undefined; } } function main(): number { const leaf = new Leaf(); const found = leaf.twig(); return found.length; }
//// ok: a call through a cast, past its parameters, of a method or a field that is never one
function fail(): never { throw new Error("none"); } class A { m(): number { return 1; } } class C { m: never = fail(); } function signature(u: A | C): number { return (u.m as (x: 1, y?: string) => number)(1); }
//// TS2322 TS2339 STC0007: an array given to a variable that its module exports, asked what holds it
x = []; x.push; function f() { let y; (y = [], y); } export var x = 1;
//// ok: a call of a member of a union of intersections of two kinds of object
function g(v: (Uint8Array & number[]) | (RegExp & number[])): number { return v.push(1); }
//// TS2370: a rest of a property's type or an empty tuple, called with a value of neither
function c<T extends { a: {} }>(...xs: T["a"] | []) { } c("a");
//// TS2393 TS2355 TS2370 TS2345: a rest of a type parameter or a tuple, of a second body, called with a text
function wrap<T>(t: T, ...xs: [] | [T]): number { } function wrap<T extends {}>(t: T, ...xs: T | [string]) { } wrap({ a: [] }, "s");
//// ok: a generic function assigned by `&&=` where a function that takes a generic one is declared
type F = (x: <T>(x: T) => T) => string; const s = <T>(x: T): string => String(x); function h(k: F | undefined): void { let z: F | undefined = k; z &&= s; }
//// ok: a rest of an array of mapped types or a tuple, called with nothing
type R = <T extends string>(...xs: { [K in T]: number }[] | [string]) => number; function r(c: R): number { return c("a") + c(); }
"#;

#[test]
fn every_program_the_fuzzer_found_has_its_tree_and_its_errors() {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let mut wrong = Vec::new();
    for case in PROGRAMS.split("//// ").skip(1) {
        let (head, source) = case.split_once('\n').unwrap();
        let (wanted, what) = head.split_once(": ").unwrap();
        // (A syntax error ends the check before the rules.)
        let found =
            submilli_tsc::oracle::check_submilli_with(Features::BUILT, source, &request).unwrap();
        let mut codes: Vec<String> = Vec::new();
        for diagnostic in found.iter().flatten() {
            let code = diagnostic.code.to_string();
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
        let codes = match &found {
            None => "syntax".to_string(),
            Some(_) if codes.is_empty() => "ok".to_string(),
            Some(_) => codes.join(" "),
        };
        if codes != wanted {
            wrong.push(format!("{codes}: {what}"));
        }
        match check_script_with(Features::BUILT, source, FileId(0)) {
            Ok(checked) if wanted != "ok" || checked.diagnostics.is_empty() => {}
            answer => wrong.push(format!("{what}: {answer:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An import of an `export =` of a prototype's method beside an export of
/// its name: the kind of declaration no one had asked the meanings of.
#[test]
fn an_import_of_an_exported_prototype_method_beside_an_export_has_its_errors() {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let mut sources = Sources::new();
    let [index, other] = [
        (
            "index",
            "import foo = require(\"./a\"); export const foo = 1;",
        ),
        ("a", "class A { m() {} } export = A.prototype.m;"),
    ]
    .map(|(path, text)| (ModulePath::from(path), sources.add(path, text).unwrap()));
    let modules = [&index, &other].map(|(path, file)| PackageModule { path, file: *file });
    let request = PackageRequest {
        name: "@acme/imports",
        root_module: &index.0,
        modules: &modules,
        sources: &sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    };
    let checked = TscFrontEnd.check_package(&request).unwrap();
    assert!(
        checked.diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .starts_with("Individual declarations in merged")),
        "{:#?}",
        checked.diagnostics
    );
}

/// A source of 8,192 members assigned to a union of 4,097: past the pin's
/// limit of a relation, the walk of row `generic-value-conversions` asked it
/// of every pair of the two, hours of it.
#[test]
fn a_relation_of_large_unions_ends() {
    let names: Vec<String> = (0..4096).map(|name| format!("\"{name}\"")).collect();
    let source = format!(
        "type T = {} | number[];
type U = {{ a: string }} | {{ b: number }};
function f(x: T, y: T & U): void {{ x = y; }}",
        names.join(" | ")
    );
    let checked = check_script_with(Features::BUILT, &source, FileId(0)).unwrap();
    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
}

/// A union of hundreds of object types received as another, each member
/// settled by its discriminant, with a generic function among them: within
/// the walk's budget.
#[test]
fn a_large_union_that_holds_a_generic_function_is_received() {
    let union = |member: &dyn Fn(usize) -> String| -> String {
        (0..600).map(member).collect::<Vec<_>>().join(" | ")
    };
    let source = format!(
        "type A = {} | {{ k: \"fn\"; f: <T>(x: T) => T }};\n\
         type B = {} | {{ readonly k: \"fn\"; readonly f: <T>(x: T) => T }};\n\
         function f(a: readonly A[]): readonly B[] {{ return a; }}",
        union(&|k| format!("{{ k: \"k{k}\"; v: number }}")),
        union(&|k| format!("{{ readonly k: \"k{k}\"; readonly v: number | string }}")),
    );
    let checked = check_script_with(Features::BUILT, &source, FileId(0)).unwrap();
    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
}

/// The validator's depth of a view of a placeholder ends with the view: a
/// long program with errors is no tall one.
#[test]
fn many_views_of_placeholders_have_their_errors() {
    let mut source =
        "class A { m(): number { return 1; } } class B extends A {} class C extends A {}\n\
                      function f(): void {\n"
            .to_string();
    for _ in 0..2_100 {
        source.push_str("(nope as (B | C)).m();\n");
    }
    source.push_str("}\n");
    let checked = check_script_with(Features::BUILT, &source, FileId(0)).unwrap();
    assert_eq!(checked.diagnostics.len(), 2_100);
}

/// An expression whose type depends on itself, which the pin asks for until
/// its stack ends, ends in the limit of such checks (`Bound::CheckDepth`).
#[test]
fn a_type_that_depends_on_itself_without_an_end_is_a_limit() {
    for source in [
        "function f(a: string) { let b; [{ x: b } = {}] = b; }",
        "function f(a: string) { let b; [{ [a]: b } = []] = a ? b : f; }",
        "function f(a: string) { let b; [[b] = []] = a ? b : f; }",
    ] {
        let failure = check_script_with(Features::BUILT, source, FileId(0)).unwrap_err();
        assert!(
            format!("{failure:?}").contains("a chain of more than the compiler's limit of 131072"),
            "{source}: {failure:?}"
        );
    }
}
