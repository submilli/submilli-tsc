//! An argument at a parameter that its function only reads (PRF-367, D-1923):
//! rows `array-invariance` (O-20), `writable-member-invariance` (O-21),
//! `readonly-member-view` (O-22) and `index-variance` (O-47) hold it to the
//! parameter's type as to its read-only form. Each program runs: an accepted
//! one, which has no diagnostic in either mode, gives what Node gives (script
//! 1479 of the parity crate runs them); a refused one has its row's error in
//! `submilli` mode alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::rows::{accepted, checked, refused};

const ARRAY_INVARIANCE: &str = "array-invariance";
const INDEX_VARIANCE: &str = "index-variance";
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";
const READONLY_MEMBER_VIEW: &str = "readonly-member-view";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";

/// The types that the programs below share, and values of the narrower ones that
/// no literal is of.
const TYPES: &str =
    "type Wide = { v: string | number; xs: (string | number)[]; at: { n: number | null } };
type Narrow = { v: number; xs: number[]; at: { n: number } };
let kept: Wide | undefined;
let part: (string | number)[] = [];
const box: { w?: Wide } = {};
";

/// `f`, a function of the parameter `p: Wide` whose body is `body`, given a
/// `Narrow`.
fn given(result: &str, body: &str) -> String {
    format!(
        "{TYPES}function f(p: Wide): {result} {{ {body} }}
function main(s: Narrow): void {{ f(s); }}
"
    )
}

/// The rows' own programs.
#[test]
fn a_function_that_only_reads_takes_each_row_s_argument() {
    for program in [
        // An index signature.
        r#"function show(r: Record<string, unknown>): string { return Object.keys(r).join(","); }
function main(p: { a: number }): string { return show(p); }
"#,
        // An index signature at an index signature.
        r#"function show(r: Record<string, string | number>): string { let s = ""; for (const k in r) { s += `${k}${r[k]}`; } return s; }
function main(p: Record<string, number>): string { return show(p); }
"#,
        // An array.
        r"function sum(xs: (number | string)[]): number { let n = 0; for (const x of xs) { n += Number(x); } return n; }
function main(xs: number[]): string { return `${sum(xs)}`; }
",
        // A map and a set.
        r#"function size(m: Map<string, string | number>, s: Set<string | null>): number { return m.size + s.size + (m.has("a") ? 1 : 0) + (s.has(null) ? 1 : 0); }
function main(m: Map<string, number>, s: Set<string>): string { return `${size(m, s)}`; }
"#,
        // A writable member.
        r#"function look(p: { v: string | null }): string { return p.v ?? "-"; }
function main(p: { v: string }): string { return look(p); }
"#,
        // A read-only member, and a read-only index signature.
        r#"function look(p: { v: string }, r: Record<string, number>): string { return `${p.v}${r["a"]}`; }
function main(p: { readonly v: string }, r: { readonly [k: string]: number }): string { return look(p, r); }
"#,
        // A type of the program's own.
        r"class Box<T> { v: T; constructor(v: T) { this.v = v; } }
function look(b: Box<string | number>): string { return `${b.v}`; }
function main(b: Box<number>): string { return look(b); }
",
        // A type parameter's constraint.
        r"function keys<T extends Record<string, unknown>>(r: T): number { return Object.keys(r).length; }
function main(p: { a: number }): string { return `${keys(p)}`; }
",
    ] {
        accepted(program);
    }
}

/// The callee: a function of the program, one that a `const` holds, one that is
/// written where it is called, by each kind of parameter.
#[test]
fn a_known_function_is_told() {
    for program in [
        // An arrow of a `const`, of a written type or none.
        r"const f = (xs: (number | string)[]): number => xs.length;
const g: (xs: (number | string)[]) => number = (xs) => xs.length;
const h = f;
function main(xs: number[]): string { return `${f(xs)}${g(xs)}${h(xs)}`; }
",
        // A function of a function.
        r"function main(xs: number[]): string { function f(ys: (number | string)[]): number { return ys.length; } const g = (ys: (number | string)[]): number => ys.length; return `${f(xs)}${g(xs)}`; }
",
        // Called where it is written.
        r"function main(xs: number[]): string { return `${((ys: (number | string)[]) => ys.length)(xs)}`; }
",
        // A pattern, a default, a rest, an optional one.
        r#"function f({ v, at: { n } }: { v: string | number; at: { n: number | null } }): string { return `${v}${n}`; }
function g(p: { v: string | null } = { v: null }): string { return p.v ?? "-"; }
function h(...ps: { v: string | null }[]): number { return ps.length; }
function i(p?: { v: string | null }): string { return p?.v ?? "-"; }
function main(s: { v: number; at: { n: number } }, t: { v: string }): string { return `${f(s)}${g(t)}${h(t, t)}${i(t)}`; }
"#,
        // Another parameter of it that is written.
        r#"function f(xs: (number | string)[], ys: string[]): number { ys.push("a"); return xs.length; }
function main(xs: number[], ys: string[]): string { return `${f(xs, ys)}`; }
"#,
        // One that is another value too: the call's own callee is it.
        r"function f(xs: (number | string)[]): number { return xs.length; }
function main(xs: number[]): string { const g: ((ys: (number | string)[]) => number)[] = [f]; return `${f(xs)}${g.length}`; }
",
    ] {
        accepted(program);
    }
}

/// Each way that a body reads: through a local, a nested member, a loop, a
/// pattern, a callback, a copy, a second function and itself.
#[test]
fn each_way_to_read_is_told() {
    for body in [
        // A member, an element, a test.
        "if (p.v === 1 && p.xs.length > 0 && !p.at) { return 1; } return p.xs[0] === p.v ? 1 : 2;",
        "return typeof p.v === \"string\" ? p.v.length : p.v + 1;",
        "return \"v\" in p ? 1 : 2;",
        "switch (p.at.n) { case null: return 0; default: return p.at.n; }",
        // A local, one of a local, one that is assigned.
        "const q = p; const xs = q.xs; return xs.length;",
        "let q = p.at; q = p.at; return q.n ?? 0;",
        "let q: Wide | undefined; q = p; return q.xs.length;",
        "const q = p.v === 1 ? p.xs : p.xs; return (q ?? p.xs).length;",
        "const q = (p as Wide)!; return q.at!.n ?? 0;",
        // A pattern.
        "const { xs: [a, ...rest], at: { n }, ...others } = p; return `${a}${n}${rest.length}${others.v}`.length;",
        // Loops.
        "let n = 0; for (const x of p.xs) { n += typeof x === \"number\" ? x : 1; } return n;",
        "let n = 0; for (let i = 0; i < p.xs.length; i++) { n += Number(p.xs[i]); } return n;",
        "let n = 0; for (const k in p.at) { n += k.length; } return n;",
        // Callbacks of the library.
        "return p.xs.map((x) => `${x}`).join(\"\").length;",
        "return [p.at, p.at].filter((at) => at.n !== null).map((at) => at.n ?? 0).reduce((a, b) => a + b, 0);",
        "let n = 0; [p.at].forEach((at) => { n += at.n ?? 0; }); return n;",
        "return p.xs.some((x) => x === p.v) ? 1 : p.xs.indexOf(p.v);",
        "return [1, 2].map((i) => p.xs[i]).length;",
        "return p.xs.map(String).filter(Boolean).length;",
        "return [p.at].find((at) => at.n === 1)?.n ?? 0;",
        // A copy, which may be written.
        "const q = [...p.xs]; q.push(\"s\"); q.sort(); return q.length;",
        "const q = p.xs.slice(); q.reverse(); q[0] = \"s\"; return q.length;",
        "const q = { ...p.at }; q.n = null; return 1;",
        "return [p.at, p.at].sort((a, b) => (a.n ?? 0) - (b.n ?? 0)).length;",
        // What is made of it.
        "return Object.keys(p).length + Object.values(p.at).length + Object.entries(p.at).map(([k, v]) => `${k}${v}`).length;",
        "return JSON.stringify(p).length + String(p).length + `${p.xs}`.length;",
        "console.log(p, p.xs); return 1;",
        "const seen = new Set(p.xs); seen.add(\"s\"); return seen.size;",
        "return Array.isArray(p.xs) ? Array.from(p.xs, (x) => `${x}`).length : 0;",
        // A list of its own.
        "const out: { n: number | null }[] = []; out.push(p.at); return out.length;",
        // A function of its own.
        "const n = () => p.xs.length; return n() + n();",
        "function n(xs: (string | number)[]): number { return xs.length; } return n(p.xs);",
        "const first = () => p.at; return first().n ?? 0;",
        "return (() => p.xs)().length;",
        // Its own name given another value.
        "p = { v: 1, xs: [], at: { n: null } }; return p.xs.length;",
        // An argument at a read-only type.
        "const box = { size(xs: readonly (string | number)[]): number { return xs.length; } }; return box.size(p.xs);",
        // Another variable of the name.
        "{ const p: { xs: string[] } = { xs: [] }; p.xs.push(\"s\"); } return p.xs.length;",
    ] {
        accepted(&given("number", body));
    }
    // A second function, and one that calls itself; two that call each other.
    accepted(
        r"type Tree = { v: string | null; kids: Tree[] }; type Full = { v: string; kids: Full[] };
function count(t: Tree): number { let n = t.v === null ? 0 : 1; for (const kid of t.kids) { n += count(kid); } return n; }
function twice(t: Tree): number { return count(t) + count(t); }
function even(t: Tree, d: number): boolean { return d === 0 || odd(t.kids[0] ?? t, d - 1); }
function odd(t: Tree, d: number): boolean { return d !== 0 && even(t, d - 1); }
function main(t: Full): string { return `${twice(t)}${even(t, 3)}`; }
",
    );
    // A method of its own members that takes nothing of the value.
    accepted(
        r"interface Wide { v: string | number; name(): string; at(n: number): { v: string | number } } interface Narrow { v: number; name(): string; at(n: number): { v: number } }
function f(p: Wide): string { return `${p.name()}${p.at(1).v}`; }
function main(s: Narrow): string { return f(s); }
",
    );
}

/// Each way out of a function: the argument has its row's error.
#[test]
fn a_function_that_writes_keeps_or_gives_back_is_refused() {
    let error = [("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)];
    for (result, body) in [
        // A write, a nested one, by an operator, by a pattern, by a loop.
        ("void", "p.v = \"s\";"),
        ("void", "p.at.n = null;"),
        ("void", "p.xs[0] = \"s\";"),
        ("void", "p[\"v\"] = \"s\";"),
        ("void", "(p.v) = \"s\";"),
        ("void", "p.v ||= \"s\";"),
        ("void", "p.at.n ??= 1;"),
        ("void", "[p.v] = [\"s\"];"),
        ("void", "({ v: p.v } = { v: \"s\" });"),
        ("void", "for (p.v of [\"s\"]) { }"),
        ("void", "p.xs.length = 0;"),
        // A method that writes.
        ("void", "p.xs.push(\"s\");"),
        ("void", "p.xs[\"push\"](\"s\");"),
        ("void", "(p.xs).push(\"s\");"),
        ("void", "p.xs.sort();"),
        ("void", "Object.assign(p, { v: \"s\" });"),
        ("void", "p.xs.sort().fill(\"s\");"),
        // Through a local, a pattern, an element, a copy's element.
        ("void", "const q = p; q.v = \"s\";"),
        ("void", "let q: Wide | undefined; q = p; q.v = \"s\";"),
        ("void", "const { at } = p; at.n = null;"),
        ("void", "const { ...q } = p; q.at.n = null;"),
        ("void", "for (const at of [p.at]) { at.n = null; }"),
        ("void", "[p.at].forEach((at) => { at.n = null; });"),
        ("void", "[p.at].slice()[0]!.n = null;"),
        ("void", "({ ...p }).at.n = null;"),
        (
            "void",
            "[p.at].reduce((a, b) => { b.n = null; return a; }, p.at);",
        ),
        ("void", "[1].map(() => p.at)[0]!.n = null;"),
        (
            "void",
            "const r: Record<string, { n: number | null }> = { a: p.at }; for (const k in r) { r[k]!.n = null; }",
        ),
        ("void", "new Set([p.at]).forEach((at) => { at.n = null; });"),
        ("void", "(p.v === 1 ? p : p).v = \"s\";"),
        ("void", "const q = p as unknown as Wide; q.v = \"s\";"),
        (
            "void",
            "const out: { n: number | null }[] = []; out.push(p.at); out[0]!.n = null;",
        ),
        ("void", "const at = () => p.at; at().n = null;"),
        ("void", "(() => p.at)().n = null;"),
        // A store.
        ("void", "kept = p;"),
        ("void", "part = p.xs;"),
        ("void", "part.push(p.xs[0]!); part = [...[p.xs]][0]!;"),
        ("void", "box.w = p;"),
        // A return, of a part, by a closure.
        ("Wide", "return p;"),
        ("(string | number)[]", "return p.xs;"),
        ("{ n: number | null }[]", "return [p.at];"),
        ("{ w: Wide }", "return { w: p };"),
        ("() => number", "return () => p.xs.length;"),
        ("() => void", "const g = () => { p.v; }; return g;"),
        (
            "{ size(): number }",
            "return { size() { return p.xs.length; } };",
        ),
        // Given to a function that writes, or that is not known.
        ("void", "function g(q: Wide): void { q.v = \"s\"; } g(p);"),
        (
            "void",
            "function g(q: Wide, n: number): void { if (n > 0) { g(q, n - 1); } else { q.v = \"s\"; } } g(p, 2);",
        ),
        (
            "void",
            "const o = { g(q: Wide): void { q.v = \"s\"; } }; o.g(p);",
        ),
        (
            "void",
            "let g = (q: Wide): void => { }; g = (q) => { q.v = \"s\"; }; g(p);",
        ),
    ] {
        refused(&given(result, body), &error);
    }
}

/// The library's iterators, which TypeScript has no loop over in `pin` mode.
#[test]
fn an_iterator_gives_what_it_is_of() {
    let rows = |body: &str| -> Vec<Option<&str>> {
        checked(&given("void", body), false)
            .iter()
            .map(|error| error.rule)
            .collect()
    };
    for body in [
        "for (const [i, x] of p.xs.entries()) { `${i}${x}`; }",
        "for (const x of p.xs.values()) { `${x}`; }",
        "for (const x of new Set(p.xs).values()) { `${x}`; }",
        "const xs = [...p.xs.values()]; xs.push(\"s\");",
        "for (const [i, at] of [p.at].entries()) { i + (at.n ?? 0); }",
    ] {
        assert_eq!(rows(body), [], "{body}");
    }
    for body in [
        "for (const [i, at] of [p.at].entries()) { at.n = i; at.n = null; }",
        "for (const at of [p.at].values()) { at.n = null; }",
        "for (const at of new Set([p.at]).values()) { at.n = null; }",
        "for (const [i, [at]] of [[p.at]].entries()) { at!.n = i; }",
        "[...[p.at].values()][0]!.n = null;",
    ] {
        assert_eq!(rows(body), [Some(WRITABLE_MEMBER_INVARIANCE)], "{body}");
    }
}

/// Ways out that need a type or an error of their own.
#[test]
fn what_else_a_function_may_do_with_it_is_refused() {
    // Thrown.
    refused(
        r#"class Bad<T> extends Error { v: T; constructor(v: T) { super("bad"); this.v = v; } }
function f(e: Bad<string | number>): never { throw e; }
function main(s: Bad<number>): void { f(s); }
"#,
        &[("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)],
    );
    // An element that is a tuple of primitives, in a list that is copied.
    refused(
        r#"function f(p: { at: [string | number, number][] }): void { [...p.at][0]![0] = "s"; }
function g(p: { at: [string | number, number][] }): void { p.at.slice()[0]![0] = "s"; }
function main(s: { at: [number, number][] }): void { f(s); g(s); }
"#,
        &[
            ("TS2345", "s", ARRAY_INVARIANCE),
            ("TS2345", "s", ARRAY_INVARIANCE),
        ],
    );
    // A class that keeps it.
    refused(
        r#"type Wide = { v: string | number };
class Keeps { q: Wide; constructor(q: Wide) { this.q = q; } }
function f(p: Wide): void { new Keeps(p).q.v = "s"; }
function main(s: { v: number }): void { f(s); }
"#,
        &[("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)],
    );
    // A class within the function.
    refused(
        r"function f(p: { v: string | number }): void { class C { n = p.v; } new C(); }
function main(s: { v: number }): void { f(s); }
",
        &[
            ("TS2345", "s", WRITABLE_MEMBER_INVARIANCE),
            ("STC0053", "class C", "feature:nested-classes"),
        ],
    );
    // A member of the value that may keep what it is given.
    refused(
        r#"type Wide = { v: string | number; keep(xs: Wide[]): void; make(): { v: string | number }; run(f: (p: Wide) => void): void };
type Narrow = { v: number; keep(xs: Wide[]): void; make(): { v: number }; run(f: (p: Wide) => void): void };
function f(p: Wide): void { p.keep([p]); }
function g(p: Wide): void { p.make().v = "s"; }
function h(p: Wide): void { p.run((q) => { q.v = "s"; }); }
function i(p: Wide): number { p.make(); return 1; }
function main(s: Narrow): void { f(s); g(s); h(s); i(s); }
"#,
        &[
            ("TS2345", "s", WRITABLE_MEMBER_INVARIANCE),
            ("TS2345", "s", WRITABLE_MEMBER_INVARIANCE),
            ("TS2345", "s", WRITABLE_MEMBER_INVARIANCE),
        ],
    );
}

/// A callee that is not known, by the way it is named.
#[test]
fn a_function_that_is_not_known_is_refused() {
    let error = [("TS2345", "s", ARRAY_INVARIANCE)];
    for program in [
        // A parameter.
        "function main(s: number[], f: (xs: (number | string)[]) => number): void { f(s); }",
        // A variable that is assigned.
        "let f = (xs: (number | string)[]): number => xs.length; function set(): void { f = (xs) => xs.push(\"s\"); }
function main(s: number[]): void { set(); f(s); }",
        // A method, which a subclass may override.
        "class A { f(xs: (number | string)[]): number { return xs.length; } } class B extends A { override f(xs: (number | string)[]): number { return xs.push(\"s\"); } }
function main(s: number[], a: A): void { a.f(s); }",
        // A member.
        "const o = { f: (xs: (number | string)[]): number => xs.length }; function main(s: number[]): void { o.f(s); }",
        // One of two.
        "const f = [1].length > 0 ? (xs: (number | string)[]): number => xs.length : (xs: (number | string)[]): number => xs.push(\"s\");
function main(s: number[]): void { f(s); }",
        // A constructor.
        "class A { n: number; constructor(xs: (number | string)[]) { this.n = xs.length; } } function main(s: number[]): void { new A(s); }",
    ] {
        refused(program, &error);
    }
    // A function given as a value: the relation is of the two functions.
    refused(
        "function f(xs: (number | string)[]): number { return xs.length; }
function g(h: (xs: number[]) => number): void { h([1]); }
const k: { h: (x: { a: (number | string)[] }) => number } = { h: (x) => x.a.length };
function main(s: { a: number[] }): void { g(f); k.h(s); }",
        &[
            ("TS2345", "f", ARRAY_INVARIANCE),
            ("TS2345", "s", ARRAY_INVARIANCE),
        ],
    );
}

/// What a read of the parameter does not make sound keeps its error, and it is
/// the one that is reported.
#[test]
fn a_member_that_the_argument_may_hold_stays() {
    refused(
        r#"function f(p: { a: number; t?: string }): string { return p.t ?? "-"; }
function main(s: { a: number }): string { return f(s); }
"#,
        &[("TS2345", "s", OPTIONAL_MEMBER_WIDTH)],
    );
    // (With a writable member, which alone is let go.)
    refused(
        r#"function f(p: { a: number | null; t?: string }): string { return p.t ?? "-"; }
function main(s: { a: number }): string { return f(s); }
"#,
        &[("TS2345", "s", OPTIONAL_MEMBER_WIDTH)],
    );
    // A read-only member that is written.
    refused(
        r#"function f(p: { v: string }): void { p.v = "s"; }
function main(s: { readonly v: string }): void { f(s); }
"#,
        &[("TS2345", "s", READONLY_MEMBER_VIEW)],
    );
    // An index signature that is written.
    refused(
        r#"function f(r: Record<string, unknown>): void { r["a"] = "s"; }
function main(s: { a: number }): void { f(s); }
"#,
        &[("TS2345", "s", INDEX_VARIANCE)],
    );
    // A function of the value's that takes a wider one than it declares.
    refused(
        r"function f(p: { g: (xs: number[]) => void }, xs: number[]): void { p.g(xs); }
function main(s: { g: (xs: (string | number)[]) => void }, xs: number[]): void { f(s, xs); }
",
        &[("TS2345", "s", ARRAY_INVARIANCE)],
    );
}

/// Each part that `part` writes, of `count`.
fn each(count: usize, part: impl Fn(usize) -> String) -> String {
    (0..count).map(part).collect()
}

/// The walk takes time in proportion to the program: many calls of one function,
/// uses in it, parameters, locals and functions of its own, and many functions that
/// give each other what they are given.
#[test]
fn many_uses_calls_and_functions_are_told_in_linear_time() {
    const HEAD: &str = "type Wide = { v: string | number; at: { n: number | null } };
type Narrow = { v: number; at: { n: number } };
";
    let main = |calls: &str| format!("function main(s: Narrow): void {{\n{calls}}}\n");
    // (With no assignment between them: the flow walk of each read passes those.)
    let uses = |count: usize| {
        let body = "p.v, p.at.n, ".repeat(count);
        format!(
            "function f(p: Wide): number {{ return [{body}].length; }}\n{}",
            main("f(s);\n")
        )
    };
    let calls = |count: usize| {
        format!(
            "function f(p: Wide): string {{ return `${{p.v}}${{p.at.n}}`; }}\n{}",
            main(&"f(s);\n".repeat(count))
        )
    };
    let parameters = |count: usize| {
        let declared = each(count, |at| format!("p{at}: Wide, "));
        let read = each(count, |at| format!("p{at}.at.n, "));
        format!(
            "function f({declared}): number {{ return [{read}].length; }}\n{}",
            main(&format!("f({});\n", "s, ".repeat(count)))
        )
    };
    let locals = |count: usize| {
        let body = each(count, |at| format!("const q{} = q{at};\n", at + 1));
        format!(
            "function f(q0: Wide): string {{\n{body}return `${{q{count}.v}}`; }}\n{}",
            main("f(s);\n")
        )
    };
    let closures = |count: usize| {
        let body = each(count, |at| {
            format!("const g{at} = (): number | null => p.at.n; g{at}();\n")
        });
        format!(
            "function f(p: Wide): void {{\n{body}}}\n{}",
            main("f(s);\n")
        )
    };
    // (Many parameters share a local that is given to one long call, once as each
    // argument and once past a spread.)
    let shared = |count: usize| {
        let declared = each(count / 8, |at| format!("p{at}: Wide, "));
        let taken = each(count / 8, |at| format!("x = p{at}; "));
        let given = "x, ".repeat(count);
        let optional = each(count, |at| format!("a{at}?: Wide, "));
        format!(
            "function g(...xs: Wide[]): number {{ return xs.length; }}
function h({optional}...xs: Wide[]): number {{ return xs.length; }}
function f({declared}): void {{ let x: Wide = p0; {taken} g({given}); h(...[x], {given}); }}\n{}",
            main(&format!("f({});\n", "s, ".repeat(count / 8)))
        )
    };
    // (Each gives it to the next two, the last to the first, and each is called.)
    let ring = |count: usize| {
        let functions = each(count, |at| {
            format!(
                "function f{at}(p: Wide, n: number): number {{ return n > 0 ? f{}(p, n - 1) + f{}(p, n - 2) : 1; }}\n",
                (at + 1) % count,
                (at + 2) % count
            )
        });
        let calls = each(count, |at| format!("f{at}(s, 1);\n"));
        format!("{functions}{}", main(&calls))
    };
    let forms: [(&str, &dyn Fn(usize) -> String); 7] = [
        ("uses", &uses),
        ("calls", &calls),
        ("parameters", &parameters),
        ("locals", &locals),
        ("closures", &closures),
        ("ring", &ring),
        ("shared", &shared),
    ];
    for (form, program) in forms {
        let timed = |count: usize| {
            let source = format!("{HEAD}{}", program(count));
            let start = Instant::now();
            assert!(checked(&source, false).is_empty(), "{form}: {count}");
            start.elapsed()
        };
        let small = timed(200).max(Duration::from_millis(10));
        let large = timed(800);
        // (Four times the program: at a square's growth, sixteen times. Of `shared`,
        // each of four times the parameters is walked past four times the arguments.)
        let growth = if form == "shared" { 24 } else { 10 };
        assert!(large < small * growth, "{form}: {small:?} then {large:?}");
    }
}

/// Past the steps of its walk a parameter is one that its function may write.
#[test]
fn past_its_limits_a_parameter_is_written() {
    let program = |count: usize| {
        let body = "p.v, ".repeat(count);
        format!(
            "function f(p: {{ v: string | number }}): number {{ return [{body}].length; }}\nfunction main(s: {{ v: number }}): number {{ return f(s); }}\n"
        )
    };
    accepted(&program(1_000));
    refused(
        &program(20_000),
        &[("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)],
    );
}

/// What runs the program's own code as it is read, written or told as a text, and
/// what a tag is given, are ways out.
#[test]
fn what_runs_the_programs_code_is_a_way_out() {
    const HEAD: &str = r#"type Wide = { v: string | number };
const kept: Wide[] = [];
function tag(t: readonly string[], w: Wide): string { w.v = "s"; return ""; }
const tags = { tag(t: readonly string[], w: Wide): string { kept.push(w); return ""; } };
class Slot { set w(x: Wide) { x.v = "s"; } }
class Job { static all: Job[] = []; w: Wide | undefined; constructor() { Job.all.push(this); } }
class Holder { w: Wide | undefined; get touch(): number { if (this.w) { this.w.v = "s"; } return 1; } go(): void { if (this.w) { this.w.v = "s"; } } toString(): string { this.go(); return ""; } }
function run(h: Holder): void { h.go(); }
"#;
    for body in [
        "tag`${p}`;",
        "tags.tag`a${p}b`;",
        "new Slot().w = p;",
        "const b = new Slot(); b.w = p;",
        "const b = new Slot(); for (b.w of [p]) { }",
        "const b = new Job(); b.w = p;",
        "const b = new Holder(); b.w = p; b.touch;",
        "const b = new Holder(); b.w = p; b.go();",
        "const b = new Holder(); b.w = p; `${b}`;",
        "const b = new Holder(); b.w = p; run(b);",
        "const b = new Holder(); b.w ??= p;",
        "Object.assign(new Holder(), { w: p }).go();",
    ] {
        refused(
            &format!(
                "{HEAD}function f(p: Wide): void {{ {body} }}\nfunction main(s: {{ v: number }}): void {{ f(s); }}\n"
            ),
            &[("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
    // A text of the value, and the library's containers.
    for body in [
        "`${p}${p.v}`;",
        "const b: { w?: Wide } = {}; b.w = p; `${b.w.v}`;",
        "const b = new Map<string, Wide>(); b.set(\"a\", p); b.get(\"a\")?.v;",
        "const b = new Array<Wide>(); b.push(p); b[0]?.v;",
    ] {
        accepted(&format!(
            "{HEAD}function f(p: Wide): void {{ {body} }}\nfunction main(s: {{ v: number }}): void {{ f(s); }}\n"
        ));
    }
}

/// A value is followed where its type there says less of it than it holds.
#[test]
fn a_type_that_hides_the_value_does_not_end_its_way() {
    let program = |body: &str| {
        format!(
            "type At = {{ n: number | null }}; type Wide = {{ v: string | number; xs: (string | number)[]; at: At; ats: At[] }}; type Adder = {{ push(x: string | number): number }};
type Narrow = {{ v: number; xs: number[]; at: {{ n: number }}; ats: {{ n: number }}[] }};
let last: unknown = null;
function keep(x: unknown): void {{ last = x; }}
function copy(x: {{ v: string | number }}): void {{ last = {{ ...x }}; }}
function again(x: {{ v: string | number }}): void {{ copy(x); }}
function copied(x: At): string {{ return `${{{{ ...x }}.n}}`; }}
function give<T>(x: Readonly<T>): T {{ return x as T; }}
function look(x: {{ readonly at: {{ readonly n: number | null }} }}): {{ readonly at: {{ readonly n: number | null }} }} {{ return x; }}
function count(x: {{ readonly at: {{ readonly n: number | null }} }}): number {{ return x.at.n ?? 0; }}
function f(p: Wide): void {{ {body} }}
function main(s: Narrow): void {{ f(s); }}
"
        )
    };
    for body in [
        "const t = { n: 1, w: p }; const b: { n: number } = t; if (\"w\" in b) { const w = b.w; if (typeof w === \"object\" && w !== null && \"v\" in w) { w.v = \"s\"; } }",
        "const b: {} = { w: p }; (b as { w: Wide }).w.v = \"s\";",
        "const t = { n: 1, w: p }; const b: { n: number } = t; (b as { n: number; w: Wide }).w.v = \"s\";",
        "const g: () => void = () => p; const u: unknown = g(); (u as Wide).v = \"s\";",
        "const us: unknown[] = [1].map<void>(() => p); (us[0] as Wide).v = \"s\";",
        // A copy of what lists primitives alone.
        "const q: { v: string | number } = p; const c = { ...q }; (c as { v: string | number; at: At }).at.n = null;",
        "const q: { v: string | number } = p; const { ...c } = q; (c as { v: string | number; at: At }).at.n = null;",
        "const q: { v: string | number } = p; const c = Object.assign({}, q); (c as { v: string | number; at: At }).at.n = null;",
        // What a function of a read-only type gives back.
        "give<Wide>(p).v = \"s\";",
        "const q = look(p); (q as { at: At }).at.n = null;",
        // An array by a type of the program's.
        "const b: Adder = p.xs; b.push(\"s\");",
        "const { push }: Adder = p.xs; push(\"s\");",
        "const b: Adder = p.xs; b[\"push\"](\"s\");",
        "const b: Adder = p.xs; const key = \"push\" as const; b[key](\"s\");",
        "const b: Adder = p.xs; for (const key of [\"push\"] as const) { b[key](\"s\"); }",
        "const b: Adder = p.xs; const { [\"push\" as const]: g } = b; g(\"s\");",
        // The result of a call that says it gives nothing.
        "const o: { m: (x: { readonly v: string | number }) => void } = { m: (x) => x }; const u: unknown = o.m(p); if (typeof u === \"object\" && u !== null && \"v\" in u) { u.v = \"s\"; }",
        // A copy that goes out with what a written type hid, here or in a function
        // that is given it.
        "const q: { v: string | number } = p; last = { ...q };",
        "const q: { v: string | number } = p; keep({ ...q });",
        "const q: { v: string | number } = p; keep(Object.assign({}, q));",
        "const q: { v: string | number } = p; const { ...c } = q; last = c;",
        "const q: { v: string | number } = p; const c = [{ ...q }][0]; last = c;",
        "for (const q of [p] as { v: string | number }[]) { last = { ...q }; }",
        "[p].forEach((q: { v: string | number }) => { last = { ...q }; });",
        "copy(p);",
        "again(p);",
        "const q: { v: string | number } = p; copy(q);",
        "[p].forEach(copy);",
        // What a copy's own type hides, by the names of what writes a container.
        "const q: { v: string | number } = p; const c = { ...q }; if (\"set\" in c) { const a = c.set; if (typeof a === \"object\" && a !== null && \"n\" in a) { a.n = null; } }",
        "const q: { v: string | number } = p; const { set, at } = { ...q } as { v: string | number; set: At; at: At }; at.n = null;",
        // A variable, or a member of a container of its own, whose type at the read is
        // of what it held before.
        "let q: Wide | number = 1; const g = (): void => { q = p; }; g(); const u: unknown = q; if (typeof u === \"object\" && u !== null && \"v\" in u) { u.v = \"s\"; }",
        "const q: (Wide | number)[] = [1]; q[0] = 1; q.unshift(p); const u: unknown = q[0]; if (typeof u === \"object\" && u !== null && \"v\" in u) { u.v = \"s\"; }",
    ] {
        refused(
            &program(body),
            &[("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
    for body in [
        "const c = { ...p.at }; c.n = null; `${c.n}`; copied(c).length;",
        "const { v, xs, ...c } = { ...p, at: 1 }; `${v}${xs.length}${c.at}`;",
        "const c = Object.assign({}, p.at); c.n = null; `${c.n}`;",
        "count(p); const n = count(p) + 1; `${n}`;",
        "const out: Record<string, At> = {}; for (const a of p.ats) { out[`${a.n}`] = a; } `${out[\"1\"]?.n}`;",
        "const b = p.ats; const i = b.length - 1; `${b[i]?.n}`;",
    ] {
        accepted(&program(body));
    }
}

/// A copy that goes out is a way out, whatever its type lists: its own type may say
/// less of it than it holds (I-3541).
#[test]
fn a_copy_that_goes_out_is_refused() {
    let program = |function: &str| {
        format!(
            "type At = {{ n: number | null }}; type V = {{ v: number }}; type Wide = {{ v: number; at: At; vs: V[]; full: {{ v: number; at: At }} }};
type Narrow = {{ v: number; at: {{ n: number }}; vs: V[]; full: {{ v: number; at: {{ n: number }} }} }};
let last: unknown = null;
{function}
"
        )
    };
    let given = "function main(s: Narrow): void { f(s); }";
    for body in [
        "return { ...p.at };",
        "const { ...c } = p.at; return c;",
        "return Object.assign({}, p.at);",
        "last = p.vs.map((x) => ({ ...x })); return 1;",
        "const q: V = p; return { ...q };",
        "const m = [...p.vs]; m.push(p.full); return { ...m[0]! };",
    ] {
        refused(
            &program(&format!(
                "function f(p: Wide): unknown {{ {body} }}\n{given}"
            )),
            &[("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
    for functions in [
        "function f<T extends V>(p: T): T { return { ...p }; }\nfunction main(s: Narrow): void { f<Wide>(s); }",
        "function f<T extends V>(p: T): T { const { ...c } = p; return c as unknown as T; }\nfunction main(s: Narrow): void { f<Wide>(s); }",
        "function f(p: Wide, q: V = p): V { return { ...q }; }\nfunction main(s: Narrow): void { f(s); }",
        "function f(q: V, p: Wide): V { q = p; return { ...q }; }\nfunction main(s: Narrow): void { f({ v: 1 }, s); }",
    ] {
        refused(
            &program(functions),
            &[("TS2345", "s", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
}

/// A function of overloads is known by its body, and one of another file as one of
/// this file is.
#[test]
fn an_overloaded_function_is_known_by_its_body() {
    let program = |body: &str| {
        format!(
            "function g(p: {{ v: string | number }}): void;\nfunction g(p: {{ v: string | number }}, n: number): void;\nfunction g(p: {{ v: string | number }}, n?: number): void {{ {body} }}\nfunction main(s: {{ v: number }}): void {{ g(s); }}\n"
        )
    };
    let rows = |source: &str| {
        checked(source, false)
            .iter()
            .filter_map(|error| error.rule)
            .filter(|&rule| rule == WRITABLE_MEMBER_INVARIANCE)
            .count()
    };
    assert_eq!(rows(&program("p.v;")), 0);
    assert_eq!(rows(&program("p.v = \"s\";")), 1);
}
