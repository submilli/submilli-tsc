//! A part that two targets of a pattern take, or a target and the use of the
//! assignment's own value (PRF-372, D-1913 to D-1916, I-3418): rows
//! `array-invariance` (O-20) and `writable-member-invariance` (O-21). An accepted
//! program has no diagnostic in either mode, and gives what Node gives (script 1479
//! of the parity crate runs them); a refused one has its row's error in `submilli`
//! mode alone, and throws in Node, by a value that another place wrote.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::rows::{accepted, checked, refused};

const ARRAY_INVARIANCE: &str = "array-invariance";
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";

/// `body` in a function, among a wide array `a` and a narrow one `b`.
fn among(body: &str) -> String {
    format!(
        "type K = \"a\" | \"b\"; type SN = string | number;\nfunction upper(xs: string[]): string {{ return xs.map((x) => x.toUpperCase()).join(); }}\nfunction main(w: boolean): string {{\nlet a: SN[] = []; let b: string[] = [];\n{body}\n}}\n"
    )
}

/// Asserts that each program has an error at each of these texts, of the row.
fn all_refused(programs: &[(&str, &[&str], &str)]) {
    for &(body, at, row) in programs {
        let errors: Vec<_> = at.iter().map(|&at| ("TS2322", at, row)).collect();
        refused(&among(body), &errors);
    }
}

fn all_accepted(programs: &[&str]) {
    for body in programs {
        accepted(&among(body));
    }
}

/// Two targets take one part, by one name however written, by one that may be any,
/// or one within what the other takes: the error is the wider one's.
#[test]
fn a_part_that_two_targets_take_is_refused_at_the_wider() {
    all_refused(&[
        // The issue's, in either order.
        (
            r#"({ x: a, x: b } = { x: ["a"] }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"({ x: b, x: a } = { x: ["a"] }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // The name in a string, computed, a number, and of a shorthand.
        (
            r#"({ "x": a, ["x"]: b } = { x: ["a"] }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"({ 0: a, "0": b } = [["a"]]); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"({ a, a: b } = { a: ["a"] }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // A name that may be any: the pattern's own type is told, too.
        (
            r#"const k: "x" | "y" = w ? "x" : "y"; ({ [k]: a, x: b } = { x: ["a"], y: ["b"] }); a.push(1); return upper(b);"#,
            &["{ [k]: a, x: b }", "a"],
            ARRAY_INVARIANCE,
        ),
        // An object.
        (
            r#"let o: { v: SN } = { v: 1 }; let p: { v: string } = { v: "" }; ({ x: o, x: p } = { x: { v: "a" } }); o.v = 1; return upper([p.v]);"#,
            &["o"],
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // The one a part of what the other takes.
        (
            r#"let o: { y: SN[] } = { y: [] }; ({ x: o, x: { y: b } } = { x: { y: ["a"] } }); o.y.push(1); return upper(b);"#,
            &["o"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let o: { y: string[] } = { y: [] }; ({ x: { y: a }, x: o } = { x: { y: ["a"] } }); a.push(1); return upper(o.y);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let o: SN[][] = []; ({ x: o, x: [b] } = { x: [["a"]] }); o[0]!.push(1); return upper(b);"#,
            &["o"],
            ARRAY_INVARIANCE,
        ),
        // A rest's, of the members the pattern leaves.
        (
            r#"let o: { y: SN[] } = { y: [] }; let r: { y: string[] } = { y: [] }; ({ x: o, x: { ...r } } = { x: { y: ["a"] } }); o.y.push(1); return upper(r.y);"#,
            &["o"],
            ARRAY_INVARIANCE,
        ),
        // Of each way out of the value, in a spread, and by a default's pattern.
        (
            r#"({ x: a, x: b } = w ? { x: ["a"] } : { x: ["b"] }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"({ x: a, x: b } = { ...{ x: ["a"] } }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"({ x: { y: a, y: b } = { y: ["p"] } } = { x: { y: ["a"] } }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // A `const` of the literal, and what a function makes.
        (
            r#"const o = ["a"]; ({ x: a, x: b } = { x: o }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const mk = () => ["a"]; ({ x: a, x: b } = { x: mk() }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // A loop's pattern.
        (
            r#"let s = ""; for ({ x: a, x: b } of [{ x: ["a"] }]) { a.push(1); s += upper(b); } return s;"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // Members as the targets.
        (
            r#"const o: { a: SN[]; b: string[] } = { a: [], b: [] }; ({ x: o.a, x: o.b } = { x: ["a"] }); o.a.push(1); return upper(o.b);"#,
            &["o.a"],
            ARRAY_INVARIANCE,
        ),
        // A target of no type of its own.
        (
            r#"let z; ({ x: a, x: z } = { x: ["a"] }); a.push(1); return upper(z);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // Neither type is the value's: an empty array's.
        (
            r"let n: number[] = []; ({ x: n, x: b } = { x: [] }); n.push(1); return upper(b);",
            &["n", "b"],
            ARRAY_INVARIANCE,
        ),
        // Of two that a value of one type may be told by.
        (
            r#"let o: { v: number; t?: string } = { v: 0 }; let p: { v: number; t?: string[] } = { v: 0 }; ({ x: o, x: p } = { x: { v: 1 } }); o.t = "s"; return upper(p.t ?? []);"#,
            &["o", "p"],
            OPTIONAL_MEMBER_WIDTH,
        ),
    ]);
}

/// The assignment's own value has the part, wherever it goes.
#[test]
fn a_part_of_an_assignment_whose_value_is_used_is_refused() {
    all_refused(&[
        (
            r#"const c = ({ x: a } = { x: ["a"] }); a.push(1); return upper(c.x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const c = ([a] = [["a"]]); a.push(1); return upper(c[0]!);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const f = (p: { x: string[] }) => { a.push(1); return upper(p.x); }; return f({ x: a } = { x: ["a"] });"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"({ x: b } = { x: a } = { x: ["a"] }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const f = () => ({ x: a } = { x: ["a"] }); const c = f(); a.push(1); return upper(c.x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const f = () => { return ({ x: a } = { x: ["a"] }); }; const c = f(); a.push(1); return upper(c.x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const c = ({ x: a } = { x: ["a"] }).x; a.push(1); return upper(c);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const { x } = ({ x: a } = { x: ["a"] }); a.push(1); return upper(x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const c = w ? ({ x: a } = { x: ["a"] }) : { x: ["r"] }; a.push(1); return upper(c.x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const c = { k: ({ x: a } = { x: ["a"] }) }; a.push(1); return upper(c.k.x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const c = ({ x: { y: a } = { y: ["p"] } } = { x: { y: ["a"] } }); a.push(1); return upper(c.x.y);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // At a type of one value, which the target's others are not.
        (
            r#"let k: K[] = []; const c = ({ x: k } = { x: ["a"] }); k.push("b"); const one: "a"[] = c.x; return one.join();"#,
            &["k"],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// Where a type serves all that hold a part, or no other place does, each target
/// takes it.
#[test]
fn a_part_that_no_place_sees_otherwise_is_accepted() {
    all_accepted(&[
        // One target, or one a part.
        r#"({ x: a } = { x: ["a"] }); a.push(1); return a.join();"#,
        r#"({ x: a, y: b } = { x: ["a"], y: ["b"] }); a.push(1); return upper(b);"#,
        r#"let c: SN[] = []; [a, c] = [["a"], ["b"]]; a.push(1); c.push(2); return a.join() + c.join();"#,
        r#"let r: { y: string[] } = { y: [] }; ({ x: a, ...r } = { x: ["a"], y: ["b"] }); a.push(1); return upper(r.y);"#,
        r#"let s = ""; for ({ x: a } of [{ x: ["a"] }]) { a.push(1); s += a.join(); } return s;"#,
        // Each default is its own target's.
        r#"const e: { x?: string[] } = {}; ({ x: b = ["p"], x: b = ["q"] } = e); return upper(b);"#,
        // Two of one type, or of one that only reads.
        r#"let c: SN[] = []; ({ x: a, x: c } = { x: ["a"] }); a.push(1); return c.join();"#,
        r#"let c: readonly SN[] = []; ({ x: b, x: c } = { x: ["a"] }); b.push("z"); return c.join();"#,
        r#"let c: readonly SN[] = []; ({ x: a, x: c } = { x: ["a"] }); a.push(1); return c.join();"#,
        r#"let c: SN[] | null = null; ({ x: a, x: c } = { x: ["a"] }); a.push(1); return c.join();"#,
        r#"let c: string[] = []; ({ x: b, x: c } = { x: [] }); b.push("z"); return upper(c);"#,
        r#"let o: { y: SN[] } = { y: [] }; ({ x: o, x: { y: a } } = { x: { y: ["a"] } }); a.push(1); return o.y.join();"#,
        r#"let o: [number, SN[]] = [0, []]; let n = 0; ({ x: o, x: [n, a] } = { x: [1, ["a"]] }); a.push(n); return o[1].join();"#,
        r#"let o: { y: SN[]; z: string } = { y: [], z: "" }; let r: { z: string } = { z: "" }; ({ x: o, x: { y: a, ...r } } = { x: { y: ["a"], z: "k" } }); a.push(1); return o.y.join() + r.z;"#,
        // One that adds a member that no other lists.
        r#"let o: { v: number; t?: string } = { v: 0 }; let p: { v: number } = { v: 0 }; ({ x: o, x: p } = { x: { v: 1 } }); o.t = "s"; return `${p.v}`;"#,
        r#"let o: { v: number; t?: string } = { v: 0 }; const c = ({ x: o } = { x: { v: 1 } }); o.t = "s"; return `${c.x.v}`;"#,
        // What each call of a function makes is its caller's.
        r#"let f: () => SN[] = () => []; let g: () => string[] = () => []; ({ x: f, x: g } = { x: () => ["q"] }); f().push(1); return upper(g());"#,
        // The value goes nowhere.
        r#"w && ({ x: a } = { x: ["a"] }); a.push(1); return a.join();"#,
        r#"if ({ x: a } = { x: ["a"] }) a.push(1); return a.join();"#,
        r#"for ({ x: a } = { x: ["a"] }; a.length < 3; ) a.push(1); return a.join();"#,
        r#"const run = (f: () => void) => { f(); }; run(() => ({ x: a } = { x: ["a"] })); a.push(1); return a.join();"#,
        r#"const run = (f: () => void) => { f(); }; run(() => { return ({ x: a } = { x: ["a"] }); }); a.push(1); return a.join();"#,
        r#"const c = ({ x: a } = { x: ["a"] }) === null; a.push(1); return `${c}`;"#,
        // It is read for another part, or a primitive.
        r#"let c: number[] = []; const d = ({ x: a, y: c } = { x: ["a"], y: [1] }).y; a.push(1); return `${d.length}`;"#,
        r#"const n = ({ x: a } = { x: ["a"] }).x.length; a.push(1); return `${n}`;"#,
        r#"let c: string[] = []; const [, d] = ([a, c] = [["a"], ["b"]]); a.push(1); return upper(d);"#,
        r#"let c: string[] = []; [, b] = [a, c] = [["a"], ["b"]]; a.push(1); return upper(b);"#,
        r#"const c = ({ x: a } = { x: ["a"] }).x[0]; a.push(1); return `${c}`;"#,
        r#"const c = ({ x: a } = { x: ["a"] })?.x?.[0]!; a.push(1); return c;"#,
        r#"const i = 0; const c = ({ x: a } = { x: ["a"] }).x[i]!; a.push(1); return c;"#,
        r#"let i = 0; const c = ({ x: a } = { x: ["a", "b"] }).x[i + 1]!; const d = ({ x: a } = { x: ["a"] }).x[i++]!; a.push(1); return c + d;"#,
        r#"const c = ({ x: a } = { x: ["a", "b"] }).x[a.length - 1]; const d = ({ x: a } = { x: ["a", "b"] }).x.join(`${1} `); a.push(1); return `${c}${d}`;"#,
        r#"const c = ({ x: a } = { x: ["a"] }).x.at(-1)!; a.push(1); return c;"#,
        r#"const c = ({ x: a } = { x: ["a"] }).x.join(); a.push(1); return c;"#,
        r#"const c = ({ x: a } = { x: ["a"] }).x.indexOf("a"); a.push(1); return `${c}`;"#,
        r#"const c = `${({ x: a } = { x: ["a"] }).x[0]}`; a.push(1); return c;"#,
        r#"for (const k in ({ x: a } = { x: ["a"] })) { a.push(k); } return a.join();"#,
        r#"switch (({ x: a } = { x: ["a"] })) { default: a.push(1); } return a.join();"#,
        // An empty array, whose use says nothing of its elements.
        r#"const c = ([b] = [[]]); b.push("z"); return `${c.length}`;"#,
        r"const f = () => ([a, b] = [[], []]); f(); a.push(1); return upper(b);",
    ]);
}

/// The assignment of an outer pattern is of the same value, whatever that pattern names,
/// so its use holds what an inner one's target takes.
#[test]
fn the_use_of_a_chain_holds_what_its_inner_pattern_takes() {
    for body in [
        r#"const mk = () => ({ x: ["a"], n: 1 }); let n = 0; const d = ({ n } = { x: a } = mk()); a.push(1); return upper(d.x);"#,
        r#"let n = 0; const d = ({ y: n } = { x: a } = { x: ["a"], y: 1 } as { x: string[]; y: number }); a.push(1); return upper(d.x);"#,
        r#"const mk = () => ({ x: ["a"], n: 1 }); let n = 0; const d = ({ n } = { x: a } = mk()).x; a.push(1); return upper(d);"#,
        r#"const mk = () => ({ x: ["a"], n: 1 }); let n = 0; let s: { x: string[]; n: number } = { x: [], n: 0 }; s = { n } = { x: a } = mk(); a.push(1); return upper(s.x);"#,
        r#"let n = 0; const d = ([, n] = [a] = [["a"], 1]); a.push(1); return upper(d[0]);"#,
        r#"let n = 0; const d = ([, n] = [, n] = [a] = [["a"], 1]); a.push(1); return upper(d[0]);"#,
        r#"const d = ({} = { x: a } = { x: ["a"] }); a.push(1); return upper(d.x);"#,
        r#"let n = 0; const [c] = ([, n] = [a] = [["a"], 3]); a.push(1); return upper(c);"#,
    ] {
        all_refused(&[(body, &["a"], ARRAY_INVARIANCE)]);
    }
    all_accepted(&[
        r#"let n = 0; [, n] = [a] = [["a"], 3]; a.push(n); return a.join();"#,
        r#"let n = 0; const m = ([, n] = [a] = [["a"], 3])[1]; a.push(m); return a.join();"#,
        r#"let n = 0; const run = (f: () => void) => { f(); }; run(() => ([, n] = [a] = [["a"], 3])); a.push(n); return a.join();"#,
    ]);
}

/// A function that only a `satisfies`, or an assignment whose value is used, gives a
/// `void` result keeps its own type, and its callers the value.
#[test]
fn a_function_of_its_own_type_gives_its_callers_the_value() {
    for body in [
        r#"const mk = () => ({ x: ["a"] }); const h = { on: () => ({ x: a } = mk()) } satisfies { on: () => void }; const c = h.on(); a.push(1); return upper(c.x);"#,
        r#"const h = { on: () => { return ({ x: a } = { x: ["a"] }); } } satisfies { on: () => void }; const c = h.on(); a.push(1); return upper(c.x);"#,
        r#"const h = { on() { return ({ x: a } = { x: ["a"] }); } } satisfies { on(): void }; const c = h.on(); a.push(1); return upper(c.x);"#,
        r#"const h = { on: () => ({ x: a } = { x: ["a"] }) } as const satisfies { on: () => void }; const c = h.on(); a.push(1); return upper(c.x);"#,
        r#"const h = [() => ({ x: a } = { x: ["a"] })] satisfies (() => void)[]; const c = h[0]!(); a.push(1); return upper(c.x);"#,
        r#"const h = (() => () => ({ x: a } = { x: ["a"] })) satisfies () => () => void; const c = h()(); a.push(1); return upper(c.x);"#,
        r#"const h = (() => () => { return ({ x: a } = { x: ["a"] }); }) satisfies () => () => void; const c = h()(); a.push(1); return upper(c.x);"#,
        r#"const mk = () => ({ x: ["a"] }); const h = (() => ({ x: a } = mk()))! satisfies () => void; const c = h(); a.push(1); return upper(c.x);"#,
        r#"const mk = () => ({ x: ["a"] }); const h = { ...{ on: () => ({ x: a } = mk()) } } satisfies { on: () => void }; const c = h.on(); a.push(1); return upper(c.x);"#,
        r#"const h = [...[() => ({ x: a } = { x: ["a"] })]] satisfies (() => void)[]; const c = h[0]!(); a.push(1); return upper(c.x);"#,
        r#"const h = (() => (() => ({ x: a } = { x: ["a"] }))()) satisfies () => void; const c = h(); a.push(1); return upper(c.x);"#,
        r#"let v: () => void = () => {}; let s: () => { x: string[] } = () => ({ x: [] }); s = v = () => ({ x: a } = { x: ["a"] }); const c = s(); a.push(1); return upper(c.x);"#,
        r#"let s: () => { x: string[] } = () => ({ x: [] }); s = (() => ({ x: a } = { x: ["a"] })) satisfies () => void; const c = s(); a.push(1); return upper(c.x);"#,
        r#"function mk() { return () => ({ x: a } = { x: ["a"] }); } const c = mk()(); a.push(1); return upper(c.x);"#,
        r#"function mk() { return (() => ({ x: a } = { x: ["a"] })) satisfies () => void; } const c = mk()(); a.push(1); return upper(c.x);"#,
        r#"let s: () => void = () => {}; const h = (s = () => ({ x: a } = { x: ["a"] })); const c = h(); a.push(1); return upper(c.x);"#,
        r#"const h = { on: () => ({ x: a } = { x: ["a"] }) } satisfies { on: () => unknown }; const c = h.on(); a.push(1); return upper(c.x);"#,
    ] {
        all_refused(&[(body, &["a"], ARRAY_INVARIANCE)]);
    }
    all_accepted(&[
        r#"const h: () => void = (() => ({ x: a } = { x: ["a"] })) satisfies () => void; h(); a.push(1); return a.join();"#,
        r#"const h: { on: () => void } = { on: () => ({ x: a } = { x: ["a"] }) } satisfies { on: () => void }; h.on(); a.push(1); return a.join();"#,
        r#"const h: (() => void)[] = [() => ({ x: a } = { x: ["a"] })] satisfies (() => void)[]; h[0]!(); a.push(1); return a.join();"#,
        r#"let s: () => void = () => {}; s = () => ({ x: a } = { x: ["a"] }); s(); a.push(1); return a.join();"#,
        r#"let s: () => void = () => {}; w && (s = () => ({ x: a } = { x: ["a"] })); s(); a.push(1); return a.join();"#,
        r#"let s: () => void = () => {}; void (s = () => ({ x: a } = { x: ["a"] })); s(); a.push(1); return a.join();"#,
        r#"let s: (() => void) | null = null; if (s = w ? () => ({ x: a } = { x: ["a"] }) : null) s(); a.push(1); return a.join();"#,
        r#"let s: () => void = () => {}; if ((s = () => ({ x: a } = { x: ["a"] })) !== null) s(); a.push(1); return a.join();"#,
        r#"let s: () => void = () => {}; for (s = () => ({ x: a } = { x: ["a"] }); a.length < 1; ) s(); a.push(1); return a.join();"#,
        r#"let n = 0; let s: () => void = () => {}; n = 1, s = () => ({ x: a } = { x: ["a"] }); s(); a.push(n); return a.join();"#,
        r#"let s: () => void = () => {}; let v: () => void = () => {}; s = v = () => ({ x: a } = { x: ["a"] }); s(); v(); a.push(1); return a.join();"#,
        r#"let s: () => void = () => {}; [1].forEach(() => (s = () => ({ x: a } = { x: ["a"] }))); s(); a.push(1); return a.join();"#,
        r#"let s: (() => void) | null = null; s ??= () => ({ x: a } = { x: ["a"] }); s(); a.push(1); return a.join();"#,
        r#"let s: () => void = () => {}; const v: { on?: () => void } = {}; ({ on: s = () => ({ x: a } = { x: ["a"] }) } = v); s(); a.push(1); return a.join();"#,
        r#"const f = (g: () => void = () => ({ x: a } = { x: ["a"] })) => { g(); }; f(); a.push(1); return a.join();"#,
        r#"const h: { on: () => void } = { ...{ on: () => ({ x: a } = { x: ["a"] }) } }; h.on(); a.push(1); return a.join();"#,
        r#"function mk(): () => void { return () => ({ x: a } = { x: ["a"] }); } mk()(); a.push(1); return a.join();"#,
        r#"function mk(): { on: () => void } { return { on: () => ({ x: a } = { x: ["a"] }) }; } mk().on(); a.push(1); return a.join();"#,
        r#"function mk(): (() => void)[] { return [() => { return ({ x: a } = { x: ["a"] }); }]; } mk()[0]!(); a.push(1); return a.join();"#,
        r#"const h = (() => ({ x: a } = { x: ["a"] })) as () => void; h(); a.push(1); return a.join();"#,
        r#"const run = (f: () => void) => { f(); }; run(() => (() => ({ x: a } = { x: ["a"] }))()); a.push(1); return a.join();"#,
        r#"const h = { on: (): void => { ({ x: a } = { x: ["a"] }); } } satisfies { on: () => void }; h.on(); a.push(1); return a.join();"#,
    ]);
}

/// A method is as a function: what it returns has the result type that it declares. A
/// member that is an index may be an accessor's, which runs before the element is read.
#[test]
fn a_method_declares_its_result_and_an_accessor_runs_code() {
    let head = "type SN = string | number;\n";
    accepted(&format!(
        r#"{head}class C {{
  a: SN[] = [];
  mk(): () => void {{ return () => ({{ x: this.a }} = {{ x: ["a"] }}); }}
}}
function main(): string {{ const c = new C(); c.mk()(); c.a.push(1); return c.a.join(); }}
"#
    ));
    refused(
        &format!(
            r#"{head}class C {{
  a: SN[] = [];
  get i(): number {{ this.a[0] = 1; return 0; }}
}}
function main(): string {{
  const c = new C(); const s = ({{ x: c.a }} = {{ x: ["a"] }}).x[c.i]!; return s.toUpperCase();
}}
"#
        ),
        &[("TS2322", "c.a", ARRAY_INVARIANCE)],
    );
}

/// A place of `unknown` says nothing of the value: a cast asks for it at run time.
#[test]
fn a_place_of_unknown_holds_no_part() {
    all_accepted(&[
        r#"const c: unknown = ({ x: a } = { x: ["a"] }); a.push(1); return c === null ? "" : a.join();"#,
        r#"let c: unknown = null; c = { x: a } = { x: ["a"] }; a.push(1); return c === null ? "" : a.join();"#,
        r#"let c: unknown = null; let d: unknown = null; d = c = { x: a } = { x: ["a"] }; a.push(1); return c === d ? a.join() : "";"#,
        r#"let c: unknown = null; const e: { y?: number } = {}; ({ y: c = ({ x: a } = { x: ["a"] }) } = e); a.push(1); return c === null ? "" : a.join();"#,
        r#"let c: unknown = null; const e: number[] = []; [c = ({ x: a } = { x: ["a"] })] = e; a.push(1); return c === null ? "" : a.join();"#,
        r#"const l: unknown[] = []; l.push({ x: a } = { x: ["a"] }); a.push(1); return a.join();"#,
        r#"const f = (x: string, ...xs: unknown[]) => x + String(xs.length); f("q", { x: a } = { x: ["a"] }); a.push(1); return a.join();"#,
        r#"const h: () => unknown = () => ({ x: a } = { x: ["a"] }); h(); a.push(1); return a.join();"#,
        r#"const c = ({ x: a } = { x: ["a"] }) instanceof Array; a.push(1); return `${c}`;"#,
    ]);
    for body in [
        r#"const id = <T>(x: T): T => x; const c = id({ x: a } = { x: ["a"] }); a.push(1); return upper(c.x);"#,
        // (A default goes to its target, at that one's type.)
        r#"let c: { x: string[] } = { x: [] }; const e: { y?: { x: string[] } } = {}; ({ y: c = ({ x: a } = { x: ["a"] }) } = e); a.push(1); return upper(c.x);"#,
        r#"const e: { y?: { x: string[] } } = {}; ({ y: { x: b } = ({ x: a } = { x: ["a"] }) } = e); a.push(1); return upper(b);"#,
        // (An assignment is of its value, whatever its target says.)
        r#"let u: unknown = null; const c = (u = { x: a } = { x: ["a"] }); a.push(1); return upper(c.x);"#,
        r#"let u: unknown = null; const c = (u = ({ x: a } = { x: ["a"] }).x); a.push(1); return upper(c);"#,
        r#"const id = <T extends unknown>(x: T): T => x; const c = id({ x: a } = { x: ["a"] }); a.push(1); return upper(c.x);"#,
    ] {
        all_refused(&[(body, &["a"], ARRAY_INVARIANCE)]);
    }
}

/// What is read of the value of a pattern's assignment is held there where it is no
/// primitive, or where a function sees it.
#[test]
fn a_part_that_is_read_of_the_value_is_held() {
    for (body, row) in [
        (
            r#"let o: { v: SN }[] = []; const c = ({ x: o } = { x: [{ v: "a" }] }).x[0]!; o[0]!.v = 1; return upper([c.v]);"#,
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            r#"let o: SN[] = []; let r = ""; ({ x: o } = { x: ["a", "b"] }).x.forEach((x) => { o[1] = 1; r += x.toUpperCase(); }); return r;"#,
            ARRAY_INVARIANCE,
        ),
        // (An index or an argument runs before the element is read.)
        (
            r#"let o: SN[] = []; const g = () => { o[0] = 1; return 0; }; const c = ({ x: o } = { x: ["a"] }).x[g()]!; return upper([c]);"#,
            ARRAY_INVARIANCE,
        ),
        (
            r#"let o: SN[] = []; const c = ({ x: o } = { x: ["a"] }).x.at((o.push(1), -1))!; return upper([c]);"#,
            ARRAY_INVARIANCE,
        ),
        (
            r#"let o: { v: SN }[] = []; const g = () => { o[0]!.v = 1; return 0; }; const c = ({ x: o } = { x: [{ v: "a" }] }).x[g()]!.v; return upper([c]);"#,
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            r#"let o: SN[] = []; const c = ({ x: o } = { x: ["a"] }).x.reverse(); o.push(1); return upper(c);"#,
            ARRAY_INVARIANCE,
        ),
    ] {
        all_refused(&[(body, &["o"], row)]);
    }
}

/// A value that has no part of its own there, `undefined`, gives a target nothing: the
/// default on the way does, whose own site relates it.
#[test]
fn a_part_of_no_value_is_its_defaults() {
    all_accepted(&[
        r#"const c = ({ x: { y: a } = { y: ["p"] } } = { x: undefined }); a.push(1); return c.x === undefined ? a.join() : "";"#,
        r#"const c = ([{ y: a } = { y: ["p"] }] = [undefined]); a.push(1); return `${c.length}`;"#,
        r#"const f = (e: { x?: { y: SN[] } }) => ({ x: { y: a } = { y: ["p"] } } = e); f({ x: { y: [2] } }); a.push(1); return a.join();"#,
        r#"let c: SN[] = []; ({ x: { y: a } = { y: ["p"] }, x: { y: c } = { y: ["q"] } } = { x: undefined }); a.push(1); return c.join();"#,
        r#"const mk = () => ({ x: w ? { y: ["r"] } : undefined }); ({ x: { y: a } = { y: ["p"] } } = mk()); a.push(1); return a.join();"#,
    ]);
    all_refused(&[
        (
            r#"({ x: { y: a } = { y: ["p"] }, x: { y: b } = { y: ["q"] } } = { x: w ? { y: ["r"] } : undefined }); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const mk = () => ({ x: w ? { y: ["r"] } : undefined }); const c = ({ x: { y: a } = { y: ["p"] } } = mk()); a.push(1); return upper(c.x!.y);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// TypeScript checks no pattern of a rest that is not the last, nor of an array's rest
/// with an initializer: nothing asked of one adds an error to its own.
#[test]
fn a_pattern_that_typescript_does_not_check_is_not_asked_of() {
    let head = "let a: string[] = []; let b: string[] = []; let u = { x: [\"\"] };\n";
    for (body, code) in [
        (
            r#"for ([...{ y: b, x: u, [a]: b, [zz]: b }, ...b] of [["q"]]) {}"#,
            "TS2462",
        ),
        (
            r#"for ({ ...{ [zz]: a, y: a }, x: b } of [{ x: ["q"], y: ["r"] }]) {}"#,
            "TS2462",
        ),
        (
            r#"for ({ ...{ [a]: a, y: a }, x: b } of [{ x: ["q"], y: ["r"] }]) {}"#,
            "TS2462",
        ),
        (
            r#"for ({ ...{ x: { y: a } = { y: zz } }, x: b, x: a } of [{ x: ["q"], y: ["r"] }]) {}"#,
            "TS2462",
        ),
        (
            r#"for ([a, ...{ y: a = zz, y: b } = ["z"]] of [[["q"]]]) {}"#,
            "TS1186",
        ),
        (
            r#"for ({ [zz]() {}, y: a, x: b } of [{ x: ["q"], y: ["r"] }]) {}"#,
            "TS1136",
        ),
        (
            r#"for ({ get [a]() { return 1; }, y: a, x: b } of [{ x: ["q"], y: ["r"] }]) {}"#,
            "TS1136",
        ),
    ] {
        let found: Vec<String> = checked(&format!("{head}{body}\n"), false)
            .iter()
            .map(|seen| seen.code.to_string())
            .filter(|code| code.starts_with("TS"))
            .collect();
        assert_eq!(found, [code], "{body}");
    }
}

/// A literal under a cast is told in a pattern as elsewhere (it replaces D-1885): refused
/// where another place has the type that the cast names (`cast_literals.rs`).
#[test]
fn a_cast_in_a_part_that_is_one_targets_is_told_by_what_it_is_of() {
    all_accepted(&[
        r#"({ x: b } = { x: ["a"] as K[] }); b.push("z"); return upper(b);"#,
        r#"let c: string[] = []; [b, c] = [["a"] as K[], ["b"] as K[]]; b.push("z"); return upper(b) + upper(c);"#,
        r#"let o: { v: string } = { v: "" }; for (o of [{ v: "a" } as { v: K }]) { o.v = "z"; } return o.v;"#,
        r#"for ({ x: b } of [{ x: ["a"] as K[] }]) { b.push("z"); } return upper(b);"#,
        r#"({ x: b = ["d"] } = { x: ["a"] as K[] }); b.push("z"); return upper(b);"#,
        r#"let c: string[] = []; ({ x: b, x: c } = { x: ["a"] as K[] }); b.push("z"); return upper(c);"#,
        r#"({ x: b } = { x: ["a"] } as { x: K[] }); b.push("z"); return upper(b);"#,
    ]);
    all_refused(&[(
        r#"const ks: K[] = ["a"]; ({ x: b } = { x: ks as K[] }); b.push("z"); return ks.join();"#,
        &["b"],
        ARRAY_INVARIANCE,
    )]);
}

/// A member that is not written there, of a value that is made and that nothing
/// else holds, is its target's too.
#[test]
fn a_member_of_a_made_value_is_its_targets() {
    all_accepted(&[
        r#"const mk = () => ({ x: ["a"] }); ({ x: a } = mk()); a.push(1); return a.join();"#,
        r#"const mk = () => ({ x: { y: ["a"] } }); ({ x: { y: a } } = mk()); a.push(1); return a.join();"#,
        r#"const o = { x: ["a"] }; ({ x: a } = o); a.push(1); return a.join();"#,
        r#"let c: SN[] = []; const o = { x: ["a"] }; ({ x: a, x: c } = o); a.push(1); return c.join();"#,
        r#"const l = [{ x: ["a"] }]; for ({ x: a } of l) { a.push(1); } return a.join();"#,
        r#"const mk = () => (w ? { x: ["q"] } : { x: undefined }); ({ x: a = ["d"] } = mk()); a.push(1); return a.join();"#,
    ]);
    all_refused(&[
        // Two targets, the value's use, another read, and what the function keeps.
        (
            r#"const mk = () => ({ x: ["a"] }); ({ x: a, x: b } = mk()); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const o = { x: ["a"] }; const c = ({ x: a } = o); a.push(1); return upper(c.x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const o = { x: ["a"] }; ({ x: a } = o); a.push(1); return upper(o.x);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const k = ["a"]; const mk = () => ({ x: k }); ({ x: a } = mk()); a.push(1); return upper(k);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // Two parts of a made value may be one.
        (
            r#"const mk = () => { const k = ["a"]; return { x: k, y: k }; }; ({ x: a, y: b } = mk()); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const mk = (): { x: string[]; y: string[] } => { const k = ["a"]; return { x: k, y: k }; }; const c = ({ x: a } = mk()).y; a.push(1); return upper(c);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        // One element of an array may be another too.
        (
            r#"[a, b] = new Array<string[]>(2).fill(["a"]); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const mk = () => ({ x: new Array<string[]>(2).fill(["a"]) }); ({ x: [a, b] } = mk()); a.push(1); return upper(b);"#,
            &["a"],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// A part of an assignment's value is held at the assignment's place too, at the type
/// that the place gives it.
#[test]
fn a_part_of_an_assignments_value_is_held_at_its_place() {
    all_refused(&[
        (
            r#"let s: { y: SN[] } = { y: [] }; [{ y: b }] = [(s = { y: ["a"] })]; s.y.push(1); return upper(b);"#,
            &["b"],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { y: SN[] | null } | null = null; [{ y: b }] = [(s = { y: ["a"] })]; s.y?.push(1); return upper(b);"#,
            &["b"],
            ARRAY_INVARIANCE,
        ),
    ]);
    all_accepted(&[
        r#"let s: { y: string[] } = { y: [] }; [{ y: b }] = [(s = { y: ["a"] })]; s.y.push("z"); return upper(b);"#,
        r#"let s: { y: SN[] } = { y: [] }; let c: readonly SN[] = []; [{ y: c }] = [(s = { y: ["a"] })]; s.y.push(1); return c.join();"#,
        r#"let s: { y: SN } = { y: 1 }; let c = ""; [{ y: c }] = [(s = { y: "a" })]; s.y = 2; return c;"#,
    ]);
}

/// `count` items by `item`, joined by `with`.
fn each(count: usize, with: &str, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(with)
}

fn timed(program: &str) -> Duration {
    let start = Instant::now();
    let found = checked(program, false);
    let time = start.elapsed();
    assert!(found.is_empty(), "{:?}", found.first());
    time
}

/// Many targets of one name, many names within what another takes, many
/// statements, many values of a loop, and patterns within patterns are told in a
/// time that a square of the count bounds, as the check of a pattern is.
#[test]
fn many_targets_of_one_part_are_told_in_bounded_time() {
    let head = "type SN = string | number;\n";
    let targets = |count: usize| each(count, "\n", |at| format!("let a{at}: SN[] = [];"));
    let names = |count: usize| {
        let pattern = each(count, ", ", |at| format!("x: a{at}"));
        format!(
            "{}\n({{ {pattern} }} = {{ x: [\"q\"] }});\n",
            targets(count)
        )
    };
    let within = |count: usize| {
        let count = count / 4;
        let ty = each(count, "; ", |at| format!("y{at}: SN[]"));
        let pattern = each(count, ", ", |at| format!("y{at}: a{at}"));
        let value = each(count, ", ", |at| format!("y{at}: [\"q\"]"));
        format!(
            "{}\nfunction f(z: {{ {ty} }}): void {{ ({{ x: z, x: {{ {pattern} }} }} = {{ x: {{ {value} }} }}); }}\n",
            targets(count)
        )
    };
    let statements = |count: usize| {
        let body = "({ x: a0, x: a1 } = { x: [\"q\"] });\n".repeat(count);
        format!("{}\n{body}", targets(2))
    };
    let values = |count: usize| {
        let of = each(count, ", ", |_| "{ x: [\"q\"] }".to_string());
        format!("{}\nfor ({{ x: a0, x: a1 }} of [{of}]) {{}}\n", targets(2))
    };
    let deep = |count: usize| {
        let depth = count / 20;
        let nest = |inner: &str| format!("{}{inner}{}", "{ x: ".repeat(depth), " }".repeat(depth));
        format!(
            "{}\n({{ x: {}, x: {} }} = {{ x: {} }});\n",
            targets(2),
            nest("a0"),
            nest("a1"),
            nest("[\"q\"]")
        )
    };
    // Functions within functions, each the value of an assignment that is returned.
    let functions = |count: usize| {
        let depth = count / 4;
        format!(
            "{}\nlet s: () => void = () => {{}};\nconst h: () => void = {}() => ({{ x: a0 }} = {{ x: [\"q\"] }}){};\nh();\n",
            targets(1),
            "() => (s = ".repeat(depth),
            ")".repeat(depth)
        )
    };
    let forms: [(&str, &dyn Fn(usize) -> String); 6] = [
        ("functions", &functions),
        ("names", &names),
        ("within", &within),
        ("statements", &statements),
        ("values", &values),
        ("deep", &deep),
    ];
    for (form, program) in forms {
        let small = timed(&format!("{head}{}", program(250))).max(Duration::from_millis(5));
        let large = timed(&format!("{head}{}", program(1000)));
        assert!(large < small * 30, "{form}: {small:?} then {large:?}");
    }
}

/// The values within a pattern's value, or a default's, are not checked anew by the whole
/// pattern for each target; nor are the parentheses around a loop's array walked twice.
#[test]
fn the_values_of_a_nested_pattern_are_checked_once() {
    let head = "type SN = string | number;\n";
    let targets = each(100, "\n", |at| format!("let a{at}: SN[] = [];"));
    let nest = |from: usize, item: &dyn Fn(usize) -> String| {
        let names = each(50, ", ", |at| format!("y{at}: {}", item(at + from)));
        format!("{}{{ {names} }}{}", "{ x: ".repeat(50), " }".repeat(50))
    };
    let (one, other) = (
        nest(0, &|at| format!("a{at}")),
        nest(50, &|at| format!("a{at}")),
    );
    let value = nest(0, &|_| "[\"q\"]".to_string());
    let apart = timed(&format!(
        "{head}{targets}\n({{ x: {one}, y: {other} }} = {{ x: {value}, y: {value} }});\n"
    ))
    .max(Duration::from_millis(20));
    let shared = timed(&format!(
        "{head}{targets}\n({{ x: {one}, x: {other} }} = {{ x: {value} }});\n"
    ));
    assert!(shared < apart * 6, "{apart:?} then {shared:?}");
    let defaults = timed(&format!(
        "{head}{targets}\nfunction f(v: {{ x?: undefined }}): void {{ ({{ x: {one} = {value}, x: {other} = {value} }} = v); }}\n"
    ));
    assert!(defaults < apart * 6, "{apart:?} then {defaults:?}");
}

/// Past the values that a target is followed to, a loop's are told by what its array
/// makes; past that too, they are held at their own type.
#[test]
fn past_its_limits_a_shared_part_is_held_at_its_own_type() {
    let looped = |count: usize| {
        let values = each(count, ", ", |_| "{ x: [\"q\"] }".to_string());
        format!(
            "type SN = string | number; let a: SN[] = []; let b: SN[] = [];\nfor ({{ x: a, x: b }} of [{values}]) {{ a.push(1); }}\nb;\n"
        )
    };
    accepted(&looped(200));
    accepted(&looped(600));
    let found = checked(&looped(3000), false);
    assert!(!found.is_empty());
    for error in found {
        assert_eq!(error.rule, Some(ARRAY_INVARIANCE), "{error:?}");
    }
}
