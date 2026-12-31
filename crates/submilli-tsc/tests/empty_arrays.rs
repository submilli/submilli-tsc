//! An empty array that the site does not write (PRF-388, D-1966, I-3538): row
//! `array-invariance` (O-20) holds it to its own type as it holds each array, and a
//! `const` that holds one has the type that its uses agree on. Each program runs: an
//! accepted one gives what Node gives (script 1480 of the parity crate runs them),
//! and a refused one throws or reads what its type does not say.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{FileId, ModulePath, PackageDeclaration, Sources};
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_package_checked;

use common::rows::{accepted, checked, refused};

const ARRAY_INVARIANCE: &str = "array-invariance";

/// Functions that write (`n`, `s`) and that read (`rn`) an array, and an object's.
const FUNCTIONS: &str = "interface Nums { readonly a: number[] }
function n(p: number[]): void { p.push(1); }
function s(p: (number | string)[]): void { p.push(\"s\"); }
function rn(p: readonly number[]): number { return p.length; }
function on(p: { readonly a: number[] }): void { p.a.push(1); }
function os(p: { readonly a: (number | string)[] }): void { p.a.push(\"s\"); }
function orn(p: { readonly a: readonly number[] }): number { return p.a.length; }
";

fn main_of(body: &str) -> String {
    format!("{FUNCTIONS}function main(b: boolean): void {{ {body} }}\n")
}

/// Asserts that the first error of each body is row `array-invariance`'s, and that
/// TypeScript has none.
fn all_refused(bodies: &[&str]) {
    for body in bodies {
        let program = main_of(body);
        assert!(checked(&program, true).is_empty(), "pin: {body}");
        let found = checked(&program, false);
        assert!(!found.is_empty(), "{body}");
        for error in &found {
            assert_eq!(error.rule, Some(ARRAY_INVARIANCE), "{body}: {found:?}");
        }
    }
}

/// The issue's program, whose error is at the function that writes.
#[test]
fn an_empty_array_that_two_functions_take_at_two_types_is_refused() {
    refused(
        &main_of("const o = { a: [] }; os(o); orn(o);"),
        &[("TS2345", "o", ARRAY_INVARIANCE)],
    );
    all_refused(&[
        // In the other order, in a loop, past a closure.
        "const o = { a: [] }; orn(o); os(o); orn(o);",
        "const o = { a: [] }; for (let i = 0; i < 2; i++) { orn(o); os(o); }",
        "const o = { a: [] }; const f = () => os(o); f(); orn(o);",
        // The array itself, and one deeper.
        "const o = { a: [] }; s(o.a); rn(o.a);",
        "const o = { a: [] }; s(o.a); orn(o);",
        "const o = { b: { a: [] } }; os(o.b); rn(o.b.a);",
        "const o = [[]]; s(o[0]!); rn(o[0]!);",
        "const o = [{ a: [] }]; s(o[0]!.a); orn(o[0]!);",
        // One of each way out.
        "const o = b ? { a: [] } : { a: [] }; os(o); orn(o);",
        // A literal that holds it.
        "const o = { a: [] }; os({ a: o.a }); orn(o);",
        "const o = { a: [] }; const q = { x: o.a }; s(q.x); rn(o.a);",
        // A place of a type.
        "const o = { a: [] }; os(o); const q: Nums = o; orn(q);",
        "const o = { a: [] }; let q: number[] = []; q = o.a; s(o.a); rn(q);",
        "const o = { a: [] }; const g = (): Nums => o; os(o); orn(g());",
        "const o = { a: [] }; function g(): number[] { return o.a; } s(o.a); rn(g());",
        // Other names of it.
        "const o = { a: [] }; const v = o.a; s(v); rn(o.a);",
        "const o = { a: [] }; const { a } = o; s(o.a); rn(a);",
        "const o = { a: [] }; const { a: c } = o; s(c); rn(o.a);",
        "const o = { a: [] }; const p = o; os(p); orn(o);",
        "const o = { b: { a: [] } }; const { b: p } = o; const { a } = p; s(a); rn(o.b.a);",
        // A copy, which holds the array too.
        "const o = { a: [] }; os({ ...o }); orn(o);",
        "const o = { a: [] }; const p = { ...o }; os(p); orn(o);",
        "const o = { a: [] }; const p = { ...o }; s(p.a); rn(o.a);",
        // A read of an element, which TypeScript gives the type `never`.
        "const o = { a: [] }; on(o); for (const x of o.a) { const t: string = x; }",
        "const o = { a: [] }; on(o); const t: string = o.a[0]!;",
        "const o = { a: [] }; on(o); o.a.forEach((x) => { const t: string = x; });",
        "const o = { a: [] }; on(o); const t: string = o.a.pop()!;",
        // The value of an `&&`.
        "const o = { a: [] }; on(o); const z = o.a && o.a[0]; const t: string = z!;",
        // A copy of the array, made after a write.
        "const o = { a: [] }; s(o.a); rn([...o.a]);",
        "const o = { a: [] }; s(o.a); const c = [...o.a]; n(c); n(c);",
        // One that is not known to be a literal's: a `let`, a function's result.
        "let o = { a: [] }; os(o); orn(o); o = { a: [] };",
        "const f = () => ({ a: [] }); const o = f(); os(o); orn(o);",
    ]);
}

#[test]
fn an_empty_array_whose_uses_agree_is_accepted() {
    for body in [
        "const o = { a: [] }; on(o); orn(o); on(o);",
        "const o = { a: [] }; n(o.a); rn(o.a); on(o);",
        "const o = { a: [] }; os(o); s(o.a);",
        // Read alone, at any type.
        "const o = { a: [] }; orn(o); rn(o.a); console.log(o.a.length, JSON.stringify(o));",
        "const o = { a: [] }; on(o); if (o.a.length > 0) { console.log(1); }",
        "const o = { a: [] }; on(o); const c = [...o.a]; n(c); console.log(c.length, o.a.length);",
        // Tested alone.
        "const o = { a: [] }; on(o); if (o.a && b) { n(o.a); } if (!o) { return; }",
        "const o = { a: [] }; on(o); console.log(o.a ? 1 : 2, typeof o.a, `${o.a}`);",
        "const o = { a: [] }; on(o); for (const k in o) { console.log(k); } o.a && n(o.a);",
        // Each its own.
        "const o = { a: [], c: [] }; n(o.a); s(o.c); rn(o.a);",
        "const o = { b: { a: [] }, a: [] }; on(o.b); os(o);",
        // An element.
        "const o = [[]]; n(o[0]!); rn(o[0]!); n(o[0]!);",
        "const o = [{ a: [] }]; n(o[0]!.a); on(o[0]!);",
        "const o = { b: [[]] }; n(o.b[0]!); for (let i = 0; i < 1; i++) { n(o.b[i]!); }",
        // Read once.
        "const o = { a: [] }; os(o);",
        "const o = { a: [] }; os({ ...o });",
        // A place of a type.
        "const o = { a: [] }; on(o); const q: Nums = o; on(q);",
        "const o = { a: [] }; on(o); let q: number[] = [1]; q = o.a; rn(q);",
        "const o = { a: [] }; const g = (): Nums => o; on(g()); orn(g());",
        "const o = { a: [] }; function g(): number[] { n(o.a); return o.a; } rn(g());",
        // Other names.
        "const o = { a: [] }; const v = o.a; n(v); n(v); rn(o.a);",
        "const o = { a: [] }; const { a } = o; n(a); n(o.a); rn(a);",
        "const o = { a: [] }; const p = o; on(p); on(o); rn(p.a);",
        "const o = { b: { a: [] } }; const { b: p } = o; const { a } = p; n(a); on(p); rn(o.b.a);",
        "const o = { a: [] }; const q = { x: o.a }; n(q.x); n(o.a);",
        // Copies.
        "const o = { a: [] }; on(o); on({ ...o }); const p = { ...o }; on(p); on(p);",
        "const o = { a: [] }; n([...o.a]); n(o.a); const c = [...o.a]; n(c); n(c);",
        "const o = { a: [] }; os({ ...o, a: [1] }); on(o); on(o);",
        // An array of its own on each side.
        "const o = { a: [] }; const c = [...o.a]; const d = [...o.a]; n(c); n(c); s(d); s(d);",
        // Written where it is given.
        "os({ a: [] }); on({ a: [] }); n(b ? [] : [1]);",
        "const xs: number[] = []; s([...xs]); n(xs);",
        "const o: { a: number[] } = { a: [] }; on(o); orn(o);",
    ] {
        accepted(&main_of(body));
    }
}

/// A name that nothing reads: its value is read, from an object that a call replaced.
#[test]
fn a_part_that_a_call_took_away_is_not_named() {
    const LESS: &str =
        "function less(p: { a: { readonly c: number[] } }): void { p.a = { c: [1] }; }\n";
    for body in [
        "const o = { a: { b: [], c: [] } }; less(o); const v = [...o.a.b];",
        "const o = { a: { b: [], c: [] } }; less(o); const v = o.a.b;",
        "const o = { a: { b: [], c: [] } }; less(o); const { b: v } = o.a;",
    ] {
        let program = format!("{LESS}{}", main_of(body));
        assert!(checked(&program, true).is_empty(), "pin: {body}");
        assert!(!checked(&program, false).is_empty(), "{body}");
    }
    accepted(&format!(
        "{LESS}{}",
        main_of("const o = { a: { b: [], c: [] } }; less(o); const v = [...o.a.c]; n(o.a.c);")
    ));
}

/// A literal that the site writes beside a part that another place holds.
#[test]
fn an_empty_array_beside_one_held_elsewhere_is_told_apart() {
    let both = "function two(p: { readonly x: (number | string)[]; readonly y: (number | string)[] }): void { p.x.push(\"s\"); p.y.push(\"s\"); }\n";
    for (body, is_accepted) in [
        (
            "const o = { a: [] }; two({ x: [], y: o.a }); rn(o.a);",
            false,
        ),
        (
            "const o = { a: [] }; two({ x: o.a, y: [] }); rn(o.a);",
            false,
        ),
        ("const o = { a: [] }; two({ x: [], y: o.a }); s(o.a);", true),
        (
            "const q: (number | string)[] = []; two({ x: [], y: q }); s(q);",
            true,
        ),
        ("two({ x: [], y: [] });", true),
    ] {
        let program = format!("{both}{}", main_of(body));
        if is_accepted {
            accepted(&program);
            continue;
        }
        let found = checked(&program, false);
        assert!(!found.is_empty(), "{body}");
        assert!(
            found
                .iter()
                .all(|error| error.rule == Some(ARRAY_INVARIANCE)),
            "{body}: {found:?}"
        );
    }
}

/// TypeScript's own places of an empty array.
#[test]
fn an_empty_array_that_a_default_or_a_union_gives_is_accepted() {
    for program in [
        "function f(o: { r?: string[] }): number { const { r = [] } = o; r.push(\"a\"); return r.length; }\n",
        "function f({ r = [] }: { r?: string[] }): number { r.push(\"a\"); return r.length; }\n",
        "function f([a = []]: (string[] | undefined)[]): number { return a.length; }\n",
        "function f(o: { q?: { r?: string[] } }): number { const { q: { r = [] } = {} } = o; return r.length; }\n",
        "function f(m: Map<string, number[]>): void { const l = m.get(\"a\") ?? []; l.push(1); m.set(\"a\", l); m.set(\"b\", []); }\n",
        "function f(r: Record<string, number[]>): void { (r[\"a\"] ??= []).push(1); }\n",
        "function f(xs: number[]): number[][] { return xs.reduce<number[][]>((acc, x) => { acc.push([x]); return acc; }, []); }\n",
        "function f(): number[][] { return [1, 2].map(() => []); }\n",
        "function f(lists: { xs: (number | string)[] }): void { Object.assign(lists, { xs: [] }); }\n",
        "class C { xs: number[] = []; clear(): void { this.xs = []; } }\n",
        "function f(xs: number[] = []): number { xs.push(1); return xs.length; }\n",
        "function f(): [number[], string[]] { return [[], []]; }\n",
    ] {
        accepted(program);
    }
}

/// A default is a value of its own, wherever its pattern's types come from.
#[test]
fn a_default_of_a_contextual_pattern_is_told_by_what_it_writes() {
    for program in [
        "const f: (p: { r?: string[] }) => void = ({ r = [] }) => { r.push(\"a\"); };\n",
        "const f: (p: { q?: { r?: string[] } }) => void = ({ q: { r = [] } = {} } = {}) => { r.push(\"a\"); };\n",
        "const f: (p: { q?: Partial<Record<\"r\" | \"s\", string[]>> }) => void = ({ q: { r = [] } = {} }) => { r.push(\"a\"); };\n",
        "const { f: [f1, , f2] } = { f: [1, 2, 3] };\nconst { g: [g1, , ] = [] }: { g?: number[] } = {};\n",
        "const f: (p: [string[]?]) => void = ([r = []]) => { r.push(\"a\"); };\n",
        "const o: { f(p: { r?: string[] }): void } = { f({ r = [] }) { r.push(\"a\"); } };\n",
        "function f(ps: { r?: string[] }[]): number[] { return ps.map(({ r = [] }) => r.length); }\n",
        "function g(f: (p: { r?: string[] }) => void): void { f({}); }\ng(({ r = [] }) => { r.push(\"a\"); });\n",
    ] {
        accepted(program);
    }
    // One that another place holds.
    for (body, at) in [
        (
            "const f: (p: { r?: string[] }) => void = ({ r = e.xs }) => { r.push(\"a\"); };",
            "r",
        ),
        (
            "function f({ r = e.xs }: { r?: string[] }): void { r.push(\"a\"); }",
            "r",
        ),
        (
            "const f: (p: { a?: string[]; r?: string[] }) => void = ({ a = [], r = e.xs }) => { r.push(\"a\"); };",
            "r",
        ),
    ] {
        refused(
            &format!("const e = {{ xs: [] }};\n{body}\n"),
            &[("TS2322", at, ARRAY_INVARIANCE)],
        );
    }
}

/// `body`'s program of `count` lines, checked with no error.
fn timed(count: usize, line: impl Fn(&mut String, usize)) -> Duration {
    let mut body = String::new();
    for at in 0..count {
        line(&mut body, at);
    }
    let program = main_of(&body);
    let start = Instant::now();
    accepted(&program);
    start.elapsed()
}

#[test]
fn many_empty_arrays_and_their_names_are_told_in_linear_time() {
    let lines: [fn(&mut String, usize); 2] = [
        |body, at| {
            writeln!(body, "const o{at} = {{ a: [], b: {{ a: [] }} }}; const p{at} = {{ ...o{at} }}; on(o{at}); on(p{at}); const {{ b: q{at} }} = o{at}; on(q{at}); on(q{at});").unwrap();
        },
        |body, at| {
            writeln!(body, "const o{at} = {{ a: [] }}; const v{at} = o{at}.a; n(v{at}); n([...v{at}]); rn(o{at}.a);").unwrap();
        },
    ];
    for line in lines {
        timed(20, line);
        let (small, large) = (timed(100, line), timed(800, line));
        assert!(
            large < small * 8 * 4 + Duration::from_millis(500),
            "100: {small:?}, 800: {large:?}"
        );
    }
}

/// Past the reads and the names that are followed the error stays, and the work ends.
#[test]
fn what_is_not_followed_keeps_the_error() {
    let mut names = String::from("const v0 = { a: [] };\n");
    for at in 0..200 {
        writeln!(names, "const v{} = v{at}; on(v{});", at + 1, at + 1).unwrap();
    }
    let mut copies = String::from("const c0 = { a: [] };\n");
    for at in 0..60 {
        writeln!(
            copies,
            "const x{at} = {{ ...c{at} }}; const y{at} = {{ ...c{at} }}; const c{} = {{ ...x{at}, ...y{at} }}; on(c{});",
            at + 1,
            at + 1
        )
        .unwrap();
    }
    let reads = format!("const o = {{ a: [] }};\n{}", "n(o.a);\n".repeat(1_500));
    for body in [names, copies, reads] {
        let start = Instant::now();
        let found = checked(&main_of(&body), false);
        assert!(!found.is_empty());
        assert!(
            found
                .iter()
                .all(|error| error.rule == Some(ARRAY_INVARIANCE))
        );
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}

/// A spread, a statement that takes elements out and a name that is not read see
/// that the array is there, which what a view may write must leave so.
#[test]
fn what_a_view_may_write_is_still_an_array_where_it_is_read() {
    const WRITERS: &str = "function nul(p: { a: number[] | null }): void { p.a = null; }
function num(p: { a: number[] | number }): void { p.a = 1; }
function un(p: { a: unknown }): void { p.a = 1; }
function str(p: { a: number[] | string }): void { p.a = \"s\"; }
function big(p: { a: number[] | { b: number } }): void { p.a = { b: 1 }; }
function on(p: { a: number[] }): void { p.a = [1]; }
";
    for read in [
        "const w = [...g.a];",
        "const h = g; const w = [...h.a];",
        "const { a } = g; const w = [...a];",
        "const w = [1, ...g.a];",
        "const c = { ...g }; const w = [...c.a];",
        "g.a.pop();",
    ] {
        for write in ["nul", "num", "un", "str", "big"] {
            let program = format!(
                "{WRITERS}function main(): void {{ const g = {{ a: [] }}; {write}(g); {read} }}\n"
            );
            assert!(checked(&program, true).is_empty(), "pin: {program}");
            assert!(!checked(&program, false).is_empty(), "{program}");
        }
        accepted(&format!(
            "{WRITERS}function main(): void {{ const g = {{ a: [] }}; on(g); {read} }}\n"
        ));
    }
}

/// A statement that writes a new literal in the part, or that drops what it takes
/// out of the array, asks for no type of its own.
#[test]
fn a_part_that_is_written_anew_or_emptied_is_accepted() {
    for body in [
        "const o = { a: [] }; n(o.a); o.a = []; n(o.a);",
        "const o = { a: [] }; n(o.a); o.a = ([]); n(o.a);",
        "const o = { a: [] }; const { a } = o; n(a); o.a = []; n(o.a);",
        "const o = { v: { a: [] } }; n(o.v.a); o.v = { a: [] }; n(o.v.a); o.v.a = [];",
        "const o = { a: [] }; n(o.a); o.a.length = 0; n(o.a);",
        "const o = { a: [] }; n(o.a); o.a.pop(); o.a.shift(); o.a.sort(); o.a.reverse();",
        "const o = { a: [] }; n(o.a); o.a.splice(0); o.a.splice(0, 1); n(o.a);",
    ] {
        accepted(&main_of(body));
    }
    all_refused(&[
        "const o = { a: [] }; n(o.a); o.a = []; s(o.a);",
        "const o = { a: [] }; n(o.a); const x = [] as never[]; o.a = x; n(o.a);",
        "const o = { a: [] }; n(o.a); o.a.sort((x, y) => { const z: never = x; return 0; });",
        "const o = { a: [] }; n(o.a); const z: never = o.a.pop()!;",
    ]);
}

/// A later spread writes each member that its type requires, so the copy has none of
/// the first; one that it may lack stays the first's.
#[test]
fn a_later_spread_takes_the_place_of_a_member() {
    accepted(&main_of(
        "const o = { a: [] }; const q: { a: number[] } = { a: [1] }; on({ ...o, ...q }); os(o);",
    ));
    all_refused(&[
        "const o = { a: [] }; const q: { a?: number[] } = {}; on({ ...o, ...q }); os(o);",
        "const o = { a: [] }; const q: { a: number[] } = { a: [1] }; on({ ...q, ...o }); os(o);",
    ]);
}

/// Copies at one type are one view, whatever each has besides.
#[test]
fn many_copies_that_agree_are_one_view() {
    let mut body = String::from("const o = { a: [] }; on(o);\n");
    for at in 0..200 {
        writeln!(body, "const c{at} = {{ ...o, k{at}: 1 }}; on(c{at});").unwrap();
    }
    accepted(&main_of(&body));
}

/// The relation of two types with no value, which a class's heritage asks, is no
/// answer for that of an argument with an assignment in it: its key is another.
#[test]
fn a_relation_of_two_types_alone_answers_for_no_value() {
    let program = |heritage: &str, first: &str| {
        format!(
            "interface Pair<A, B> {{ readonly a: A; readonly b: B }}
function pairOf<A, B>(a: A, b: B): Pair<A, B> {{ return {{ a, b }}; }}
interface Has<T> {{ readonly p: Pair<number[], T> }}
abstract class Base<T> {{ constructor(readonly t: T) {{}} get p() {{ return pairOf([], this.t); }} }}
export abstract class A<T> extends Base<T>{heritage} {{ }}
function take<T>(o: {{ n: {{ v: number }}; p: Pair<number[], T> }}): void {{ o.p.a.push(1); }}
function read<T>(p: Pair<readonly string[], T>): string {{ return p.a.join(); }}
export function g<T>(t: T): string {{
  let y = {{ v: 1 }};
  const p = pairOf([], t);
  take<T>({{ n: {first}, p: p }});
  return read(p);
}}
"
        )
    };
    let found = checked(&program("", "(y = { v: 2 })"), false);
    assert!(!found.is_empty());
    for (heritage, first) in [
        (" implements Has<T>", "(y = { v: 2 })"),
        (" implements Has<T>", "y"),
    ] {
        let source = program(heritage, first);
        assert!(checked(&source, true).is_empty(), "pin: {source}");
        let refused = checked(&source, false);
        let place = u32::try_from(source.find("p: p }").unwrap()).unwrap();
        assert!(
            refused
                .iter()
                .any(|error| (place..=place + 3).contains(&error.span.start)),
            "{source}: {refused:?}"
        );
    }
}

/// The type that the uses agree on may be one of an index signature alone, which a
/// copy's members are then of.
#[test]
fn a_copy_of_one_given_to_an_index_signature_is_of_its_type() {
    const FUNCTIONS: &str =
        "function on(p: { readonly [k: string]: number[] }): void { p.a!.push(1); }
function om(p: { [k: string]: number[] }): void { p.a!.push(1); }
function os(p: { readonly [k: string]: string[] }): void { p.a!.push(\"s\"); }
function off(p: { [k: string]: number[] | undefined }): void { p.a = undefined; }
";
    let program = |body: &str| {
        format!("{FUNCTIONS}function main(): void {{ const o = {{ a: [] }}; {body} }}\n")
    };
    for body in [
        "on(o); on({ ...o });",
        "on({ ...o }); on(o);",
        "on(o); const c = { ...o }; on(c);",
        "on(o); on({ ...o, k: [1] });",
        "om(o); om({ ...o });",
    ] {
        accepted(&program(body));
    }
    for body in [
        "on(o); os({ ...o });",
        "on(o); const c = { ...o }; os(c);",
        "off(o); on({ ...o });",
    ] {
        assert!(checked(&program(body), true).is_empty(), "pin: {body}");
        assert!(!checked(&program(body), false).is_empty(), "{body}");
    }
}

/// An array that an assignment gave to a place is of that one's type (PRF-384, D-1948): what
/// reads it there agrees with it, and one that no place has beside it is asked by itself
/// (D-1971).
#[test]
fn an_empty_array_that_an_assignment_gave_is_of_the_type_of_its_place() {
    const GIVEN: &str = "type SN = string | number;
const id = <X>(x: X): X => x;
";
    let program = |body: &str| {
        format!("{GIVEN}export function main(w: boolean): unknown {{ let o: SN[] = []; {body} }}\n")
    };
    for body in [
        "const c = (o = []); const p: SN[] = c; const q: SN[] = c; return [p, q];",
        "const c = (o = []); const p: SN[] = id(c); return p;",
        "const p: SN[] = id(o = []); return p;",
        "const c = { x: (o = []), y: [] }; const p: SN[] = c.x; const q: string[] = c.y; return p.length + q.length;",
        "const c = { x: (o = []) }; const p: { readonly x: SN[] } = c; const q: SN[] = c.x; return [p, q];",
        "const c = { x: (o = []) }; const p: { x: SN[] } = c; const q: { x: SN[] } = c; return [p, q];",
        "const c = [(o = [])]; const p: SN[][] = c; const q: SN[] = c[0]!; return [p, q];",
        "const c = w ? (o = []) : []; const p: SN[] = c; const q: SN[] = c; return [p, q];",
        "const c = { x: (o = []) }; const d = { ...c }; const p: SN[] = d.x; return p;",
        "const f = () => ({ x: (o = []) }); const p: { readonly x: SN[] } = f(); return p;",
        "const c = [1].map(() => (o = [])); const p: SN[][] = c; return p;",
        "const c = (o = []); const p: readonly SN[] = [...c]; return p;",
        "const c = id(id(o = [])); const p: SN[] = c; const q: SN[] = c; return [p, q];",
        "const c = [1].map(() => id(o)); const p: SN[][] = c; return p;",
        "const k = (o = []); const p: SN[][] = Array.from([1], () => k); return p;",
        "const c = { x: (o = []) }; const f = (): SN[] => c.x; const g = (): SN[] => c.x; return [f, g];",
        // One that no place has, in a program where another has one.
        "const k = (o = []); const c = { a: [], b: [] }; const p: { readonly a: SN[]; readonly b: readonly SN[] } = c; const q: { readonly a: SN[] } = c; return [k, p, q];",
        // One within a literal, whose other use says no type.
        "const c = { x: (o = []) }; const p: { readonly x: SN[] } = c; return [p, c];",
        "const c = { x: (o = []) }; const p: { readonly x: SN[] } = c; return { v: c, p };",
        "const c = { x: (o = []) }; const p: { x: SN[] } = c; return [p, c];",
        "const p: { a: readonly SN[] } = id({ a: (o = []) }); return p;",
        "const c = { x: (o = []), y: (o = []) }; const p: { readonly x: SN[] } = c; return [p, c.y.length];",
        "const c = id({ a: (o = []) }); const p: SN[] = c.a; const q: SN[] = c.a; return [p, q];",
        "let z: SN[] | null = null; const c = (z = []); const p: SN[] = c; const q: SN[] = c; return [p, q, z];",
        // A place that only reads agrees with one that writes, and with readers.
        "let z: readonly SN[] = []; const c = (z = []); const p: SN[] = c; p.push(1); return z;",
        "let z: readonly SN[] = []; const p: SN[] = (z = []); return [p, z];",
        "let z: readonly SN[] = []; const c = (z = []); const p: readonly SN[] = c; return [p, c];",
    ] {
        accepted(&program(body));
    }
    for body in [
        "const c = (o = []); const p: string[] = id(c); return p;",
        "const p: string[] = id(o = []); return p;",
        "let c = (o = []); c = (o = []); const p: string[] = c; return p;",
        "const c = { x: (o = []), y: [] }; const q: string[] = c.y; const r: number[] = c.y; return q.length + r.length;",
        "const c = { x: (o = []), y: [] }; const p: { readonly x: SN[]; readonly y: string[] } = c; const q: number[] = c.y; return p.x.length + q.length;",
        "const c = [(o = []), []]; const q: string[] = c[1]!; const r: number[] = c[1]!; return q.length + r.length;",
        "const c = { x: (o = []) }; const p: { readonly x: string[] } = c; return p;",
        "const f = () => ({ x: (o = []) }); const p: { readonly x: string[] } = f(); return p;",
        "const c = [1].map(() => (o = [])); const p: string[][] = c; return p;",
        "const p: string[][] = [1].map(() => (o = [])); return p;",
        // What an arrow function gives as its body.
        "const c = { x: (o = []) }; const f = (): string[] => c.x; return f;",
        "const c = (o = []); const f = (): string[] => c; return f;",
        // A copy that is only read, of an element type that the place's is not related to.
        "const c = (o = []); const p: readonly boolean[] = [...c]; return p;",
        "const c = { x: (o = []) }; const p: readonly boolean[] = [...c.x]; return p;",
        "const p: string[] = id({ a: (o = []) }).a; return p;",
        "const k = (o = []); const p: string[][] = Array.from([1], () => k); return p;",
        // A place that only reads leaves two that write to agree.
        "let z: readonly SN[] = []; const c = (z = []); const p: string[] = c; const q: number[] = c; return p.length + q.length + z.length;",
        "let z: readonly SN[] = []; const k = (z = []); const c = k; const d = k; const p: string[] = c; const q: number[] = d; return p.length + q.length + z.length;",
        "let z: readonly SN[] = []; const c = { x: (z = []) }; const p: string[] = c.x; const q: number[] = c.x; return p.length + q.length + z.length;",
        // So does one that says nothing of an array, or that has it at two types.
        "let z: unknown = 1; const c = (z = []); const p: string[] = c; const q: number[] = c; return [p.length + q.length, z];",
        "let z: object = {}; const c = { x: (z = []) }; const p: string[] = c.x; const q: number[] = c.x; return [p.length + q.length, z];",
        "let z: string[] | number[] = []; const c = (z = []); const p: string[] = c; const q: number[] = c; return p.length + q.length + z.length;",
        "const c = { x: (o = []) }; const p: { readonly x: string[] } = c; return [p, c];",
    ] {
        let program = program(body);
        assert!(checked(&program, true).is_empty(), "pin: {body}");
        let found = checked(&program, false);
        assert!(!found.is_empty(), "{body}");
        for error in &found {
            assert_eq!(error.rule, Some(ARRAY_INVARIANCE), "{body}: {found:?}");
        }
    }
}

/// The errors of a package of the module `given` and of `main`, which reads it.
fn errors_of_a_package(given: &str, main: &str) -> Vec<String> {
    let modules = [("main", main), ("given", given)];
    let mut sources = Sources::new();
    let parsed: Vec<(ModulePath, FileId, SyntaxTree)> = modules
        .iter()
        .map(|(path, text)| {
            let file = sources.add(*path, *text).unwrap();
            let (tree, _) = SyntaxTree::parse(text, file).unwrap();
            (ModulePath::from(*path), file, tree)
        })
        .collect();
    let packages: BTreeMap<String, PackageDeclaration> = common::runtime()
        .into_iter()
        .map(|declaration| (declaration.package_name.clone(), declaration))
        .collect();
    let trees = parsed
        .iter()
        .map(|(path, file, tree)| (path.clone(), *file, tree))
        .collect();
    let main = ModulePath::from("main");
    let (_, _, found) = infer_package_checked(
        "@acme/app",
        main,
        trees,
        &sources,
        packages,
        BTreeMap::new(),
    )
    .unwrap();
    found.into_iter().map(|error| error.message).collect()
}

/// The place of what a module exports is asked for where another module reads it.
#[test]
fn an_empty_array_of_another_module_is_of_the_type_of_its_place() {
    let given = "let o: (string | number)[] = [];
export const c = (o = []);
export const d = { x: (o = []) };
";
    let errors = |body: &str| {
        let main = format!("import {{ c, d }} from \"./given\";\n{body}\n");
        errors_of_a_package(given, &main)
    };
    let agrees =
        "export const p: (string | number)[] = c; export const q: (string | number)[] = d.x;";
    assert!(errors(agrees).is_empty());
    for body in [
        "export const p: string[] = c; export const n = d.x.length;",
        "export const p: string[] = d.x; export const n = c.length;",
    ] {
        let found = errors(body);
        let [error] = found.as_slice() else {
            panic!("{body}: {found:?}");
        };
        assert!(
            error.contains("is not assignable to type"),
            "{body}: {error}"
        );
    }
}
