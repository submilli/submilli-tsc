//! What a parameter, a call, a second name and the key of a `Map` tell of the empty arrays that a
//! program puts in its containers (row `array-invariance`, O-20; PRF-463, I-4046, I-4047).

mod common;

use std::time::{Duration, Instant};

use common::empties::{all_accepted, all_refused, among, errors_of_a_package};
use common::rows::checked;
use common::time_limits::time_limit;

/// What a function puts in a parameter, the argument of each of its calls has; and nothing else.
#[test]
fn a_parameter_has_what_each_call_gives_it() {
    all_refused(&[
        (
            "const c = [(b = [])]; each([c], (d) => { d.push((o = [])); }); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const f = (e: typeof c): void => { e.push((o = [])); }; f(c); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const f = (e: typeof c): void => { e[0] = (o = []); }; f(c); o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = new Map([["a", (b = [])]]); const f = (n: typeof c): void => { n.set("b", (o = [])); }; f(c); o.push(1); const t: string = c.get("b")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: [(b = [])] }; const f = (e: { x: typeof c.x }): void => { e.x.push((o = [])); }; f({ x: c.x }); o.push(1); const t: string = c.x[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { r: [(b = [])] }; const f = (z: typeof c): void => { z.r.reverse(); }; c.r.push((o = [])); o.push(1); f(c); const t: string = c.r[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; function f(k: boolean, e: typeof c): void { if (k) f(false, e); else e.push((o = [])); } f(true, c); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const g = (e: typeof c): void => { e.x = (o = []); }; const f = (e: typeof c): void => g(e); f(c); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; each(wrap(c).v.length > 0 ? [c] : [], (d) => { d.unshift((o = [])); }); o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = [(b = [])]; const f = (e: typeof c): void => { e.push((b = [])); }; f(c); b.push("s"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const d = [(o = [])]; const f = (e: typeof d): void => { e.push((o = [])); }; f(d); o.push(1); const t: string = c[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; each([c], (d) => { d.push((b = [])); }); b.push("s"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
    ]);
}

/// `push` by its name in brackets, `assign` by a name of its own, and an array made shorter.
#[test]
fn a_call_written_another_way_puts_an_array() {
    all_refused(&[
        (
            r#"const c = [(b = [])]; c["push"]((o = [])); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const { assign } = Object; assign(c, { x: (o = []) }); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; c.length = 0; c.push((o = [])); o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; c.pop(); c.push((o = [])); o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = [(b = [])]; c["push"]((b = [])); b.push("s"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; const { assign } = Object; assign(c, { x: (b = []) }); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        "const c = [(o = [])]; c.length = 0; c.push((o = [])); o.push(1); const t: string | number = c[0]![0]!; return String(t);",
    ]);
}

/// What `Object.assign`, `concat`, a spread and a function of one object give names what they are given.
#[test]
fn a_call_gives_another_name_of_what_it_is_given() {
    all_refused(&[
        (
            "const c = { x: (b = []) }; const d = Object.assign(c, { y: 1 }); d.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; [{ x: (b = []) }].concat(c)[1]!.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", (b = [])]]); const g = Object.assign({ b }, { m }); g.m.set("b", (o = [])); o.push(1); const t: string = m.get("b")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", [(b = [])]]]); m.get("a")!.push((o = [])); o.push(1); const t: string = m.get("a")![1]![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = { x: [] }; (m.x as { a: number }[]).push({ a: 1 }); const h = { ...(w ? m.x[0]! : { a: "q" }) }; const t: string = h.a; return t.toUpperCase();"#,
            &[("TS2352", "m.x as { a: number }[]")],
        ),
        (
            "function mk() { const r = { xs: (b = []) }; const s = r; return { r, s }; } const c = mk(); c.s.xs = (o = []); o.push(1); const t: string = c.r.xs[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; id({ c }).c.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; for (const e of [...[c]]) e.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const d = Object.assign(c, { y: 1 }); d.push((o = [])); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: (b = []) }; const d = Object.assign(c, { y: 1 }); d.x = (b = []); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        "const c = { x: (b = []) }; const d = { x: (o = []) }; const g = [d].concat([c]); g[0]!.x = (o = []); o.push(1); return String(g.length);",
        r#"const c = { x: (b = []) }; const d = Object.assign({ y: 1 }, c); d.x = (o = []); o.push(1); const t: string = c.x[0] ?? "q"; return t.toUpperCase();"#,
        r#"function mk() { const r = { xs: (b = []) }; const s = { xs: (b = []) }; return { r, s }; } const c = mk(); c.s.xs = (b = []); b.push("s"); const t: string = c.r.xs[0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const d = Object.assign(c, { y: 1 }); d.push((b = [])); b.push("s"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
    ]);
}

/// What a `Map` has at a key that is told is of that key alone; at one that is not, it is any.
#[test]
fn a_map_has_an_array_at_each_key() {
    all_refused(&[
        (
            r#"const m = new Map([["k", []]]); (m.get("k") as number[]).push(1); const k = "k"; const t: string = m.get(k)![0]!; return t.toUpperCase();"#,
            &[("TS2352", r#"m.get("k") as number[]"#)],
        ),
        (
            r#"const m = new Map([["k", []]]); (m.get("k") as number[]).push(1); for (const [, v] of m) { const t: string = v[0]!; return t.toUpperCase(); } return "";"#,
            &[("TS2352", r#"m.get("k") as number[]"#)],
        ),
        (
            r#"const m = new Map([["k", []]]); (m.get("k") as number[]).push(1); const n = m; const t: string = n.get("k")![0]!; return t.toUpperCase();"#,
            &[("TS2352", r#"m.get("k") as number[]"#)],
        ),
        (
            r#"const m = new Map([["k", { x: [] }]]); (m.get("k")!.x as number[]).push(1); const t: string = m.get("k")!.x[0]!; return t.toUpperCase();"#,
            &[("TS2352", r#"m.get("k")!.x as number[]"#)],
        ),
        (
            r#"class A { m = new Map([["k", []]]); put(): void { (this.m.get("k") as number[]).push(1); } get(): string { const t: string = this.m.get("k")![0]!; return t.toUpperCase(); } }
const a = new A(); a.put(); return a.get();"#,
            &[("TS2352", r#"this.m.get("k") as number[]"#)],
        ),
        (
            r#"const m = new Map([["k", []]]); m.forEach((v) => { (v as number[]).push(1); }); const t: string = m.get("k")![0]!; return t.toUpperCase();"#,
            &[("TS2352", "v as number[]")],
        ),
        (
            r#"const m = new Map([["a", (b = [])]]); m.set("b", (o = [])); o.push(1); const t: string = m.get("b")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", (b = [])]]).set("b", (o = [])); o.push(1); const t: string = m.get("b")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", (b = [])]]); const k: string = w ? "a" : "b"; m.set(k, (o = [])); o.push(1); const t: string = m.get("a")![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", (b = [])]]); m.set("b", (o = [])); o.push(1); const k: string = w ? "a" : "b"; const t: string = m.get(k)![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", (b = [])], ["b", (o = [])]]); o.push(1); for (const [, v] of m) { const t: string = v[0] ?? "q"; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([[1, (b = [])], [2, (o = [])]]); o.push(1); const t: string = m.get(2)![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", [(b = [])]]]); m.set("a", [(o = [])]); m.get("a")!.unshift((b = [])); b.push("s"); o.push(1); const t: string = m.get("a")![1]![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", [(o = []), (b = [])]]]); m.get("a")!.reverse(); b.push("s"); o.push(1); const t: string = m.get("a")![1]![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", (b = [])], ["b", (o = [])]]); const d = Object.assign(m, { z: 1 }); o.push(1); const t: string = d.get("b")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", [(b = [])]]]); const d = Object.assign(m, { z: 1 }); d.get("a")!.push((o = [])); o.push(1); const t: string = m.get("a")![1]![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = id(new Map([["a", []]])); m.set("b", (b = [])); (m.get("a")! as number[]).push(1); const t: string = m.get("a")![0]!; return t.toUpperCase();"#,
            &[("TS2352", r#"m.get("a")! as number[]"#)],
        ),
    ]);
    all_accepted(&[
        r#"const m = new Map([["a", (b = [])]]); m.set("b", (o = [])); o.push(1); const t: string = m.get("a")![0] ?? "q"; return t.toUpperCase();"#,
        r#"const m = new Map([[1, (b = [])], [2, (o = [])]]); o.push(1); const t: string = m.get(1)![0] ?? "q"; return t.toUpperCase();"#,
        r#"const m = new Map([["a", (o = [])]]); m.set("a", (b = [])); b.push("s"); o.push(1); const t: string | number = m.get("a")![0] ?? "q"; return String(t);"#,
        r#"const m = new Map([["a", [(b = []), (b = [])]]]); m.get("a")!.reverse(); b.push("s"); const t: string = m.get("a")![0]![0]!; return t.toUpperCase();"#,
        r#"const m = new Map([["a", []]]); m.set("b", []); (m.get("a")! as number[]).push(1); const t: string = m.get("b")![0] ?? "q"; return t.toUpperCase();"#,
    ]);
}

/// An array that no place holds, put by a `push` or by an earlier call, has one element for all that read it there.
#[test]
fn a_bare_array_that_is_put_has_the_readers_of_its_place() {
    all_refused(&[
        (
            "const c = [[]]; c.push([]); (c[1] as number[]).push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2352", "c[1] as number[]")],
        ),
        (
            r#"const c = { x: (b = []) as never[] }; const f = (k: boolean): string => { if (k) { c.x = []; (c.x as number[]).push(1); return ""; } const t: string = c.x[0]!; return t.toUpperCase(); }; f(true); return f(false);"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = { x: [] }; const f = (k: boolean): string => { if (k) { c.x = []; (c.x as number[]).push(1); return ""; } const t: string = c.x[0]!; return t.toUpperCase(); }; f(true); return f(false);"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const s = new Set([[]]); for (const v of s) (v as number[]).push(1); for (const v of s) { const t: string = v[0]!; return t.toUpperCase(); } return "";"#,
            &[("TS2352", "v as number[]")],
        ),
    ]);
    all_accepted(&[
        r#"const c = [[]]; c.push([]); (c[1] as number[]).push(1); const t: string = c[0]![0] ?? "q"; return t.toUpperCase();"#,
        "const c = [[]]; c.push([]); (c[1] as number[]).push(1); const t: number = c[1]![0]!; return String(t + 1);",
        r#"const c = { x: [] }; const f = (k: boolean): string => { if (k) { c.x = []; (c.x as string[]).push("s"); return ""; } const t: string = c.x[0]!; return t.toUpperCase(); }; f(true); return f(false);"#,
        r#"const c = [[]]; c.push([]); c.pop(); (c[0] as number[]).push(1); c.push([]); const t: string = c[1]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const s = new Set([[]]); for (const v of s) (v as string[]).push("s"); for (const v of s) { const t: string = v[0]!; return t.toUpperCase(); } return "";"#,
    ]);
}

/// Past a `push`, an element of a field, a call, a spread, a parameter, a pattern or a `let` is the listed one.
#[test]
fn the_elements_that_a_literal_lists_stay_where_they_are() {
    all_refused(&[
        (
            "class A { m = [[]]; }\nconst a = new A(); a.m.push((b = [])); a.m.reverse(); (a.m[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "a.m[0] as number[]")],
        ),
        (
            "class A { m = [[]]; }\nconst a = new A(); a.m.push((o = [])); o.push(1); const t: string = a.m[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = id([[]]); c.push((b = [])); c.shift(); (c[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c[0] as number[]")],
        ),
        (
            "const c = [[]]; c.push((b = [])); (c.at(1) as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c.at(1) as number[]")],
        ),
        (
            "let c = [(b = [])]; c.push((o = [])); c = [(o = [])]; o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const g = (z: string[][]): void => {}; const f = (z: never[][]): string => { z.push((o = [])); o.push(1); const t: string = z[1]![0]!; return t.toUpperCase(); }; return f([[]]);",
            &[("TS2345", "o = []"), ("TS2322", "t")],
        ),
        (
            "const c = [(b = []), (o = [])]; c.splice(0, 0, (b = [])); o.push(1); const t: string = c[2]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "class A { m = [[]]; }\nconst a = new A(); a.m.push((b = [])); a.m.forEach((v, n, all) => { if (n === 0) all.reverse(); }); (a.m[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "a.m[0] as number[]")],
        ),
    ]);
    all_accepted(&[
        "class A { m = [[]]; }\nconst a = new A(); a.m.push((b = [])); (a.m[0] as number[]).push(1); const t: number = a.m[0]![0]!; return String(t + 1);",
        "const c = id([[]]); c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; return String(t + 1);",
        "const c = [...[[]]]; c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; return String(t + 1);",
        "const c = [[]]; c.push((b = [])); (c.at(0) as number[]).push(1); const t: number = c.at(0)![0]!; return String(t + 1);",
        "const f = (z: string[][][]): void => {}; const c = [[[]]]; const g = (z: typeof c): string => { z.push([(b = [])]); (z[0]![0] as number[]).push(1); const t: number = z[0]![0]![0]!; return String(t + 1); }; return g(c);",
        "const c = [[]]; const [p] = c; c.push((b = [])); (p as number[]).push(1); const t: number = p![0]!; return String(t + 1);",
        "let c = [[]]; c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; c = [[]]; return String(t + 1);",
        "class A { m = [[]]; }\nconst a = new A(); a.m.push((b = [])); a.m.forEach((v, n) => { v.length + n; }); (a.m[0] as number[]).push(1); const t: number = a.m[0]![0]!; return String(t + 1);",
    ]);
}

/// What a function assigns, and ends before it returns, no later call of it meets.
#[test]
fn a_call_leaves_what_is_there_at_its_end() {
    all_refused(&[
        (
            r#"const c = { x: (b = []) }; function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) return ""; c.x = (b = []); return t.toUpperCase(); } return f(true) + f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) f(false); c.x = (b = []); return t.toUpperCase(); } return f(true);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) throw new Error("x"); c.x = (b = []); return t.toUpperCase(); } try { f(true); } catch { } return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; function f(): string { const t: string = c.x[0] ?? "q"; c.x = (b = []); c.x = (o = []); o.push(1); return t.toUpperCase(); } return f() + f();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: (b = []) }; const f = (e: typeof c): void => { e.x = (o = []); o.push(1); }; f({ x: [] }); const t: string = c.x[0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; function f(): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); c.x = (b = []); return t.toUpperCase(); } return f() + f();"#,
    ]);
}

/// Two constants of one object are one name of it.
#[test]
fn a_second_name_ends_what_a_third_assigns() {
    all_refused(&[
        (
            "const c = { x: (b = []) }; const d = c; const e = c; d.x = (b = []); e.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const d = c; let e = c; if (w) e = { x: [] }; d.x = (o = []); e.x = (b = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: (b = []) }; const d = c; const e = c; e.x = (o = []); d.x = (b = []); o.push(1); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();"#,
    ]);
}

/// What is refused though it runs: a position past `unshift`, and an object that a function makes at each call (D-1990).
#[test]
fn two_kept_refusals_are_those_of_the_typed_twin() {
    all_refused(&[
        (
            "const c = [[]]; c.unshift((b = [])); (c[1] as number[]).push(1); const t: number = c[1]![0]!; return String(t + 1);",
            &[("TS2352", "c[1] as number[]"), ("TS2322", "t")],
        ),
        (
            r#"const f = (k: boolean): string => { const m = { k: [] }; const g = () => m.k; if (k) { (g() as number[]).push(1); return ""; } const t: string = g()[0] ?? "q"; return t.toUpperCase(); }; return f(true) + f(false);"#,
            &[("TS2352", "g() as number[]")],
        ),
    ]);
}

/// A generic function gives on what it is given, or to a function that it is given too: each that has the array may move its elements.
#[test]
fn a_function_that_gives_an_array_on_may_have_it_moved() {
    all_refused(&[
        (
            "const c = [[]]; c.push((b = [])); id(c).reverse(); (c[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c[0] as number[]")],
        ),
        (
            "const c = [[]]; c.push((b = [])); wrap(c).v.reverse(); (c[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c[0] as number[]")],
        ),
        (
            "const c = [[]]; c.push((b = [])); id({ v: c }).v.reverse(); (c[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c[0] as number[]")],
        ),
        (
            "const c = [[]]; c.push((b = [])); const tap = <X,>(x: X, f: (x: X) => void): X => { f(x); return x; }; tap(c, (z) => { z.reverse(); }); (c[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c[0] as number[]")],
        ),
        (
            "const c = [[]]; c.push((b = [])); let st: unknown; const kp = <X,>(x: X): void => { st = x; }; kp(c); (st as unknown[]).reverse(); (c[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c[0] as number[]")],
        ),
        (
            "const c = [[]]; c.push((b = [])); const kp = <X,>(x: X, y = x): X => y; kp(c).length = 0; c.push((b = [])); (c[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "c[0] as number[]")],
        ),
    ]);
    all_accepted(&[
        r#"const c = [(b = [])]; const g = <X,>(x: X, f: (x: X) => void): void => { f(x); }; g(c, (q) => { q.push((o = [])); }); o.push(1); const t: string = c[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; each([c], (q) => { q.push((o = [])); }); o.push(1); const t: string = c[0]![0] ?? "q"; return t.toUpperCase();"#,
    ]);
}

/// What is read at a position before the array is moved is there; not in a loop.
#[test]
fn a_move_after_a_read_is_not_before_it() {
    all_refused(&[
        (
            r#"const c = [(b = []), (o = [])]; o.push(1); let s = ""; for (const k of [0, 1]) { const t: string = c[0]![0] ?? "q"; s += t.toUpperCase() + k; c.reverse(); } return s;"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = [(b = []), (o = [])]; o.push(1); const f = (): string => { const t: string = c[0]![0] ?? "q"; c.reverse(); return t.toUpperCase(); }; return f() + f();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = [(b = []), (o = [])]; o.push(1); const t: string = c[0]![0] ?? "q"; c.reverse(); return t.toUpperCase();"#,
        r#"const c = [(b = []), (o = [])]; o.push(1); const t: string = c[0]![0] ?? "q"; c.length = 0; return t.toUpperCase();"#,
    ]);
}

/// What loops over a `Map`, or is given it, has the arrays that it has.
#[test]
fn the_arrays_of_a_map_are_moved_by_what_has_it() {
    all_refused(&[
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); q.forEach((v) => { v.reverse(); }); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); for (const e of [q]) e.get("a")!.reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); new Map(q).get("a")!.reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); id(q).get("a")!.reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); wrap(q).v.get("a")!.reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); id(q.get("a")!).reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); new Map([["k", q]]).get("k")!.get("a")!.reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); q["get"]("a")!.reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); q.set("z", []).get("a")!.reverse(); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = [])]]]); q.get("a")!.push((o = [])); q.set("a", [(o = [])]); o.push(1); const t: string = q.get("a")![0]![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const q = new Map([["a", [(b = []), (o = [])]]]); q.has("a"); q.delete("z"); o.push(1); const t: string = q.get("a")![0]?.[0] ?? "q"; return t.toUpperCase();"#,
        r#"const q = new Map([["a", [(b = [])]]]); q.get("a")!.push((o = [])); o.push(1); const t: string = q.get("a")![0]![0] ?? "q"; return t.toUpperCase();"#,
    ]);
}

/// The member of an enum is a key as its value is; and `get` in brackets is a `get`.
#[test]
fn a_key_is_the_value_that_it_has() {
    all_refused(&[
        (
            r#"enum E { A = "a", B = "b" } const m = new Map([["a", (b = [])]]); m.set(E.A, (o = [])); o.push(1); const t: string = m.get("a")![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"enum E { A = 1, B = 2 } const m = new Map([[1, (b = [])]]); m.set(E.A, (o = [])); o.push(1); const t: string = m.get(1)![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["a", (b = [])]]); m.set("b", (o = [])); o.push(1); const t: string = m["get"]("b")![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); o.push(1); const t: string = q.get("a")!["at"](1)![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const m = new Map([["a", (b = [])]]); m.set("b", (o = [])); o.push(1); const t: string = m["get"]("a")![0] ?? "q"; return t.toUpperCase();"#,
    ]);
}

/// A cast of a `Map`, or of an array that it has, names one type for all that is there.
#[test]
fn a_cast_of_a_map_is_of_all_its_values() {
    all_refused(&[
        (
            r#"const m = new Map([["a", (b = [])], ["b", (o = [])]]); o.push(1); const t: string = (m as ReadonlyMap<string, never[]>).get("b")![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2352", "m as ReadonlyMap<string, never[]>")],
        ),
        (
            r#"const q = new Map([["a", [(b = []), (o = [])]]]); o.push(1); const t: string = (q.get("a")! as readonly never[][])[1]![0] ?? "q"; return t.toUpperCase();"#,
            &[("TS2352", r#"q.get("a")! as readonly never[][]"#)],
        ),
    ]);
    all_accepted(&[
        r#"const m = new Map([["a", (b = [])]]); b.push("s"); const t: string = (m as ReadonlyMap<string, string[]>).get("a")![0] ?? "q"; return t.toUpperCase();"#,
    ]);
}

/// What a function assigned before an error is there when it is called again.
#[test]
fn a_function_ends_wherever_it_may_give_an_error() {
    all_refused(&[
        (
            r#"const c = { x: (b = []) }; const z = BigInt(0); function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) { const y = 1n / z; } c.x = (b = []); return t.toUpperCase(); } try { f(true); } catch { }  return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; const z = BigInt(-1); function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) { const y = 2n ** z; } c.x = (b = []); return t.toUpperCase(); } try { f(true); } catch { }  return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; const s: string[] = [], z: number = -1; function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) { s.length = z; } c.x = (b = []); return t.toUpperCase(); } try { f(true); } catch { }  return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; const s: string[] = []; function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) { const y = s.with(9, "a"); } c.x = (b = []); return t.toUpperCase(); } try { f(true); } catch { }  return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) };  function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) { late + 1; } c.x = (b = []); return t.toUpperCase(); } try { f(true); } catch { } const late = 1; return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; const u = { v: 1 } as { v: number } | undefined; function f(k: boolean): string { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) { const { v } = (k ? undefined : u) as { v: number }; } c.x = (b = []); return t.toUpperCase(); } try { f(true); } catch { }  return f(false);"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: (b = []) }; const late = 1; const f = (k: boolean): string => { const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) { late + 1; } c.x = (b = []); return t.toUpperCase(); }; return f(true) + f(false);"#,
    ]);
}

/// The array of a class's field is moved by a method in brackets, and by what reads each member.
#[test]
fn a_field_is_moved_by_no_name_too() {
    all_refused(&[
        (
            r#"class A { m = [[]]; }
const a = new A(); a.m.push((b = [])); a.m["reverse"](); (a.m[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();"#,
            &[("TS2352", "a.m[0] as number[]")],
        ),
        (
            "class A { m = [[]]; }\nconst a = new A(); a.m.push((b = [])); Object.values({ ...a })[0]!.reverse(); (a.m[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "a.m[0] as number[]")],
        ),
        (
            "class A { m = [[]]; }\nconst a = new A(); a.m.push((b = [])); const q: object = a; for (const v of Object.values(q)) (v as unknown[]).reverse(); (a.m[0] as number[]).push(1); const t: string = b[0]!; return t.toUpperCase();",
            &[("TS2352", "a.m[0] as number[]")],
        ),
    ]);
    all_accepted(&[r#"class A { m = [[]]; }
const a = new A(); a.m.push((b = [])); const n = Object.values({ k: 1 }).length; (a.m[0] as number[]).push(n); b.push("s"); const t: string = b[0]!; return t.toUpperCase();"#]);
}

/// A write of any kind to an array's `length`, and a shorthand member read before its declaration,
/// may give an error; a write of another member or element does not.
#[test]
fn a_function_ends_where_a_length_is_written_or_a_name_is_not_there_yet() {
    let left = |before: &str, ending: &str, last: &str| {
        format!(
            r#"const c = {{ x: (b = []) }}; const ss: string[] = []; const n: number = -1; const key = "length"; {before} function f(k: boolean): string {{ const t: string = c.x[0] ?? "q"; c.x = (o = []); o.push(1); if (k) {{ {ending} }} c.x = (b = []); return t.toUpperCase(); }} {last}"#
        )
    };
    let caught = "try { f(true); } catch { } return f(false);";
    let refused = [
        "ss.length--;",
        "--ss.length;",
        "ss.length -= 1;",
        "[ss.length] = [n];",
        "({ n: ss.length } = { n });",
        "[ss.length = 2] = [n];",
        "for (ss.length of [n]) { }",
        "ss.length = 1.5;",
        "ss.length = 99999999999;",
        "ss[key] = n;",
    ]
    .map(|ending| left("", ending, caught));
    let late = left(
        "",
        "const z = { late }; z.late;",
        "try { f(true); } catch { } const late = 1; return f(false);",
    );
    let refused: Vec<(&str, &[(&str, &str)])> = (refused.iter().chain([&late]))
        .map(|program| (program.as_str(), &[("TS2322", "t")][..]))
        .collect();
    all_refused(&refused);
    let before =
        "let i = 0; const numbers = [1, 2, 3]; const wide = { length: 1 }; const early = 1;";
    let accepted = [
        "ss.length = 3;",
        "numbers[i] = 2;",
        "i++;",
        "wide[key] = n;",
        "const z = { early }; z.early;",
        "for (i of [1, 2]) { }",
    ]
    .map(|ending| left(before, ending, caught));
    all_accepted(&accepted.each_ref().map(String::as_str));
}

/// `m[g]("b")` of a constant `g` is the `get` that it names.
#[test]
fn a_method_by_a_constants_name_is_that_method() {
    let of = |rest: &str| {
        format!(
            r#"const m = new Map([["a", (b = [])]]); m.set("b", (o = [])); o.push(1); {rest}![0] ?? "q"; return t.toUpperCase();"#
        )
    };
    let refused = [
        r#"const g = "get"; const t: string = m[g]("b")"#,
        r#"const g = "get" as const; const h = g; const t: string = m[h]("b")"#,
        r#"const k = { g: "get" } as const; const t: string = m[k.g]("b")"#,
        r#"const t: string = m["get" as const]("b")"#,
    ]
    .map(of);
    let refused: Vec<(&str, &[(&str, &str)])> = (refused.iter())
        .map(|program| (program.as_str(), &[("TS2322", "t")][..]))
        .collect();
    all_refused(&refused);
    all_accepted(&[&of(r#"const g = "get"; const t: string = m[g]("a")"#)]);
}

/// `Object.values` by another name reads each member of a class's field too.
#[test]
fn what_reads_each_member_may_have_another_name() {
    let of = |moved: &str, rest: &str| {
        format!(
            "class A {{ m = [[]]; }}\nconst a = new A(); a.m.push((b = [])); {moved} (a.m[0] as number[]).push(1); {rest}"
        )
    };
    let refused = [
        "const { values: vs } = Object; vs({ ...a })[0]!.reverse();",
        "const vs = Object.values; vs({ ...a })[0]!.reverse();",
        "const ob = Object; const { values: vs } = ob; vs({ ...a })[0]!.reverse();",
        "const h = { v: Object.values }; h.v({ ...a })[0]!.reverse();",
    ]
    .map(|moved| of(moved, "const t: string = b[0]!; return t.toUpperCase();"));
    let refused: Vec<(&str, &[(&str, &str)])> = (refused.iter())
        .map(|program| (program.as_str(), &[("TS2352", "a.m[0] as number[]")][..]))
        .collect();
    all_refused(&refused);
    let accepted = [
        "const { keys } = Object; keys({ a: 1 });",
        "const ob = Object; ob.keys(a);",
    ]
    .map(|moved| {
        of(
            moved,
            "const t: number = a.m[0]![0]!; return String(t + 1);",
        )
    });
    all_accepted(&accepted.each_ref().map(String::as_str));
}

/// A text, and an array of bytes, have an `at` of their own.
#[test]
fn an_at_of_no_array_is_none_of_its_parts() {
    all_accepted(&[
        r#"const c = { x: (b = []) }; c.x = (b = []); const f = (s: string): string => s.at(0) ?? ""; const t: string = c.x[0] ?? f("q"); return t.toUpperCase();"#,
        r#"const c = { u: new Uint8Array(4), x: [(b = [])] }; c.u.at(0); const t: string = c.x[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const r = { text: new Map([["k", "v"]]), rows: [["a"]] }; const f = r.text.get("k")!.at(0); r.rows.push([]); const t: string = r.rows.at(0)!.at(0) ?? f ?? ""; return t.toUpperCase();"#,
    ]);
}

/// What a file asks of the calls of its functions checks none in a file that is checked after it.
#[test]
fn a_call_in_a_file_to_come_is_not_checked_before_it() {
    let given = "let b: string[] = []; export const c = { x: (b = []) };
export const f = (e: typeof c): void => { e.x = (b = []); const t: string = e.x[0] ?? \"q\"; }; f(c);
class Keeps { m = [[]]; }
const a = new Keeps(); a.m.push([]); (a.m[0] as number[]).push(1);
export const t: string = c.x[0] ?? \"q\";";
    for main in [
        "import { f, c } from \"./given\"; f(c);
export class C { n = 0; run(): string { const d = (this.n += 10); return [d].join(\",\"); } }",
        "import { f as g, c } from \"./given\"; g(c);
export function f<P>(xs: P[], n: (x: P) => P[]): P[] { return xs.flatMap((x) => n(x)); }
export const ys: number[] = f([1], (x) => [x, x + 1]);
export const zs: (string | number)[] = [0].map((i) => i < ys.length ? ys[i]! : i);",
        // Each of these has a name whose type is found in the file's own turn.
        "import { f, c } from \"./given\";
export class C { n = 0; run(): number { const d = (this.n += 10); f([c].at(d)!); return d; } }",
        "import { f, c } from \"./given\";
export class C { n = 0; run(): number { const d = (this.n += 10); f([c].slice(d)[0]!); return d; } }",
        "import { f, c } from \"./given\";
export class C { n = 0; run(): number { const d = (this.n += 10); const g = [c].filter((z) => z.x.length > d); f(g[0]!); return d; } }",
        "function assign(d: number, e: number): number { return d + e; }
export function run(s: { n: number }): number { const d = (s.n += 10); return assign(1, d); }",
        "export class C { n = 0; m: string[] = []; run(): number { const d = (this.n += 10); this.m[\"push\"](String(d)); return d; } }",
    ] {
        let found = errors_of_a_package(&[("main", main), ("given", given)]);
        assert!(found.is_empty(), "{found:?}: {main}");
    }
}

/// An `at`, and an element of a `Map`'s array, is of any element where another file may move it: what an
/// exported variable has, by whatever name it is exported.
#[test]
fn the_elements_of_an_exported_container_may_be_moved_anywhere() {
    let arrays = "let b: string[] = []; let o: (string | number)[] = [];";
    for (made, array, element) in [
        ("[(b = []), (o = [])]", "c", ".at(0)!"),
        ("{ k: [(b = []), (o = [])] }", "c.k", ".at(0)!"),
        ("[[(b = []), (o = [])]]", "c[0]!", ".at(0)!"),
        (
            r#"new Map([["a", [(b = []), (o = [])]]])"#,
            r#"c.get("a")!"#,
            "[0]!",
        ),
    ] {
        let read = format!(
            r#"export const read = (): string => {{ const t: string = {array}{element}[0] ?? "q"; return t; }};"#
        );
        for (exported, export, import) in [
            ("export ", "", "{ c, read }"),
            ("", "export { c };", "{ c, read }"),
            ("", "export { c as d };", "{ d as c, read }"),
        ] {
            let given = format!("{arrays} {exported}const c = {made}; o.push(1); {export} {read}");
            let main = format!("import {import} from \"./given\"; {array}.reverse(); read();");
            for modules in [
                [("main", main.as_str()), ("given", given.as_str())],
                [("given", given.as_str()), ("main", main.as_str())],
            ] {
                let found = errors_of_a_package(&modules);
                assert_eq!(found.len(), 1, "{found:?}: {given}");
            }
            let own = format!("{given} {array}.reverse(); read();");
            let found = errors_of_a_package(&[("main", &own)]);
            assert_eq!(found.len(), 1, "{found:?}: {own}");
        }
        // (One that no other file names is moved by its own alone.)
        let own = format!("{arrays} const c = {made}; o.push(1); {read}");
        let found = errors_of_a_package(&[("main", &own)]);
        assert!(found.is_empty(), "{found:?}: {own}");
    }
}

/// The same where the other file has it by another name, a box or a function that gives it; and of an
/// index past an `at`.
#[test]
fn another_name_of_a_container_that_is_exported_may_move_it_too() {
    let arrays = "let b: string[] = []; let o: (string | number)[] = [];";
    for (exported, import, moved) in [
        ("const d = c; export { d };", "d", "d"),
        ("export const d = c;", "d", "d"),
        ("const d = { z: c }; export { d };", "d", "d.z"),
        ("export function d(): typeof c { return c; }", "d", "d()"),
    ] {
        for (made, array, read) in [
            ("[(b = []), (o = [])]", "", "c.at(0)!"),
            ("[[(b = []), (o = [])]]", "[0]!", "c.at(0)![0]!"),
            ("[{ k: [(b = []), (o = [])] }]", "[0]!.k", "c.at(0)!.k[0]!"),
        ] {
            let given = format!(
                r#"{arrays} const c = {made}; o.push(1); {exported}
export const read = (): string => {{ const t: string = {read}[0] ?? "q"; return t; }};"#
            );
            let main = format!(
                "import {{ {import}, read }} from \"./given\"; {moved}{array}.reverse(); read();"
            );
            let found = errors_of_a_package(&[("main", &main), ("given", &given)]);
            assert_eq!(found.len(), 1, "{found:?}: {given}");
        }
    }
}

/// What an `at` or a `get` gives is of any element too where another name has the array: a constant's,
/// a pattern's, a box's or a parameter's.
#[test]
fn a_second_name_of_an_array_does_not_tell_its_elements() {
    for (made, array, moved) in [
        ("{ k: [(b = []), (o = [])] }", "c.k", "c.k.reverse();"),
        ("[[(b = []), (o = [])]]", "c.at(0)!", "c[0]!.reverse();"),
        (
            r#"new Map([["a", [(b = []), (o = [])]]])"#,
            r#"c.get("a")!"#,
            r#"c.get("a")!.reverse();"#,
        ),
    ] {
        for (held, name) in [
            ("const v = A;", "v"),
            ("const v = { z: A };", "v.z"),
            ("const [v] = [A];", "v"),
            ("const v = id(A);", "v"),
            ("const v = w ? A : A;", "v"),
        ] {
            let held = held.replace('A', array);
            let read = format!(r#"const t: string = {name}.at(0)![0] ?? "q";"#);
            all_refused(&[(
                &format!(
                    "const c = {made}; o.push(1); {held} {moved} {read} return t.toUpperCase();"
                ),
                &[("TS2322", "t")],
            )]);
        }
    }
    // (By an index, past an `at`; and what another assigns or puts there.)
    for program in [
        "const c = [[(b = []), (o = [])]]; o.push(1); const v = c.at(0)!; c[0]!.reverse(); const t: string = v[0]![0] ?? \"q\";",
        "const c = [{ k: [(b = []), (b = [])] }]; c.at(0)!.k[1] = (o = []); o.push(1); const v = c.at(0)!.k; c.at(0)!.k.reverse(); const t: string = v[0]![0] ?? \"q\";",
        "const c = id([{ x: (b = []) }]); c.push({ x: (o = []) }); c[0]!.x = (b = []); o.push(1); const t: string = c.at(1)!.x[0] ?? \"q\";",
        "const c = id([(b = [])]); c.push((o = [])); c[0] = (b = []); o.push(1); const t: string = c.at(1)![0] ?? \"q\";",
    ] {
        all_refused(&[(
            &format!("{program} return t.toUpperCase();"),
            &[("TS2322", "t")],
        )]);
    }
}

/// A bare `[]` that is moved and read by `at` is of the type that the program casts it to.
#[test]
fn a_bare_array_that_is_moved_is_read_by_at_as_any() {
    for made in ["[(b = []), []]", "[[], []]"] {
        all_refused(&[(
            &format!(
                r#"const c = {made}; (c[1] as number[]).push(1); c.reverse(); const t: string = c.at(0)![0] ?? "q"; return t.toUpperCase();"#
            ),
            &[("TS2352", "c[1] as number[]")],
        )]);
    }
}

/// An `at` is of any element where a function that is not known has what its array is within.
#[test]
fn an_at_within_what_a_callback_has_is_of_any_element() {
    let made = "const c = { k: [(b = []), (o = [])] }; o.push(1);";
    let read = r#"const t: string = c.k.at(0)![0] ?? "q"; return t.toUpperCase();"#;
    for moved in [
        "const ap = (f: (x: typeof c) => void): void => { f(c); }; ap((x) => { x.k.reverse(); });",
        "const ap = (f: (x: typeof c) => void): void => { f(c); }; const g = (x: typeof c): void => { x.k.reverse(); }; ap(g);",
        "const ap = (d: typeof c, f: (x: typeof c) => void): void => { f(d); }; ap(c, (x) => { x.k.reverse(); });",
        "const ap = (f: (x: { v: typeof c }) => void): void => { f({ v: c }); }; ap((x) => { x.v.k.reverse(); });",
    ] {
        all_refused(&[(&format!("{made} {moved} {read}"), &[("TS2322", "t")])]);
    }
    all_accepted(&[&format!(
        "{made} const f = (x: typeof c): number => x.k.length; f(c); {read}"
    )]);
}

/// What a file to come assigns at a key is to the member that the key's type says, and to no other.
#[test]
fn a_key_in_a_file_to_come_is_told_by_its_type() {
    let given = "let b: string[] = []; let n: (string | number)[] = [];
export const c = { x: (b = []), y: (n = []) };
export const read = (): string => { const t: string = c.x[0] ?? \"q\"; return t; };";
    for (key, count) in [("x", 1), ("y", 0)] {
        for target in [
            format!("enum K {{ A = \"{key}\" }} each([c], (d) => {{ d[K.A] = (o = []); }});"),
            format!("const k = \"{key}\" as const; each([c], (d) => {{ d[k] = (o = []); }});"),
            format!("const k = \"{key}\"; const l = k; c[l] = (o = []);"),
        ] {
            let main = format!(
                "import {{ c }} from \"./given\"; let o: (string | number)[] = [];
function each<X>(xs: X[], f: (x: X) => void): void {{ for (const x of xs) f(x); }}
{target} o.push(1);"
            );
            for modules in [
                [("main", main.as_str()), ("given", given)],
                [("given", given), ("main", main.as_str())],
            ] {
                let found = errors_of_a_package(&modules);
                assert_eq!(found.len(), count, "{found:?}: {main}");
            }
        }
    }
}

/// A bare array that a `Map` has at a key is of the type that a place holds at another, where a
/// parameter has the `Map` too: its reads of it are not told.
#[test]
fn a_bare_array_of_a_map_that_a_parameter_has_is_of_the_type_of_the_others() {
    let made =
        r#"const c = new Map([["a", []], ["b", (b = [])]]); (c.get("a")! as number[]).push(1);"#;
    let read = r#"const t: string = z.get("a")?.[0] ?? "q"; return t.toUpperCase();"#;
    all_refused(&[(
        &format!("{made} const f = (z: typeof c): string => {{ {read} }}; return f(c);"),
        &[("TS2352", r#"c.get("a")! as number[]"#)],
    )]);
    all_accepted(&[
        &format!("{made} return String(c.size);"),
        r#"const c = new Map([["a", []], ["b", (b = [])]]); b.push("s"); const f = (z: typeof c): string => { const t: string = z.get("b")![0] ?? "q"; return t.toUpperCase(); }; return f(c);"#,
    ]);
}

/// An `at` of an array whose elements the program moves is of any of them.
#[test]
fn an_at_of_an_array_that_is_moved_is_of_any_element() {
    let of = |made: &str, read: &str| {
        format!(
            r#"{made} b.push("t"); o.push(1); const t: string = {read}![0] ?? "q"; return t.toUpperCase();"#
        )
    };
    let refused = [
        (
            "const c = [(b = []), (b = [])]; c[0] = (o = []); c.reverse();",
            "c.at(1)",
        ),
        (
            "const c = [(b = [])]; c[0] = (o = []); c.unshift((b = []));",
            "c.at(1)",
        ),
        (
            "const c = [(b = []), (b = [])]; const d = c; d[0] = (o = []); d.reverse();",
            "c.at(1)",
        ),
        (
            "const c = [(b = []), (b = [])]; c[0] = (o = []); id(c).reverse();",
            "c.at(1)",
        ),
        (
            "const c = [[(b = []), (b = [])]]; c.at(0)![0] = (o = []); c.at(0)!.reverse();",
            "c.at(0)!.at(1)",
        ),
        (
            "const c = { m: [(b = []), (b = [])] }; c.m[0] = (o = []); c.m.reverse();",
            "c.m.at(1)",
        ),
    ]
    .map(|(made, read)| of(made, read));
    let refused: Vec<(&str, &[(&str, &str)])> = (refused.iter())
        .map(|program| (program.as_str(), &[("TS2322", "t")][..]))
        .collect();
    all_refused(&refused);
    let accepted = [
        ("const c = [(b = []), (o = [])];", "c.at(0)"),
        ("const c = [(b = [])]; c.push((o = []));", "c.at(0)"),
        (
            "const c = [(b = []), (b = [])]; c[1] = (o = []);",
            "c.at(0)",
        ),
        (
            "const c = [[(b = [])]]; c.at(0)!.push((o = []));",
            "c.at(0)!.at(0)",
        ),
    ]
    .map(|(made, read)| of(made, read));
    all_accepted(&accepted.each_ref().map(String::as_str));
}

/// Many calls, keys, names, exits and listed values are followed in bounded time.
#[test]
fn many_calls_and_keys_are_asked_in_bounded_time() {
    let numbered = |count: usize, one: &dyn Fn(usize) -> String| -> String {
        (0..count).map(one).collect::<Vec<_>>().join(" ")
    };
    let read = r#"{ const t: string = c.x[0] ?? "q"; }"#;
    for body in [
        // Calls of one function, each of which gives its parameter the object.
        format!(
            "const c = {{ x: (b = []) }}; const f = (e: typeof c): void => {{ e.x = (b = []); }}; {} return \"\";",
            numbered(300, &|_| format!("f(c); {read}"))
        ),
        // Functions that give one parameter to the next.
        format!(
            "const c = {{ x: (b = []) }}; function f120(e: typeof c): void {{ e.x = (b = []); }} {} f0(c); {read} return \"\";",
            numbered(120, &|index| format!(
                "function f{index}(e: typeof c): void {{ f{}(e); f{}(e); }}",
                index + 1,
                index + 1
            ))
        ),
        // Callbacks of a generic function.
        format!(
            "const c = [(b = [])]; {} return \"\";",
            numbered(200, &|index| format!(
                "each([c], (d) => {{ d.push((b = [])); }}); {{ const t: string = c[{index}]![0] ?? \"q\"; }}"
            ))
        ),
        // Keys of one `Map`, each with a part that is put and read.
        format!(
            "const m = new Map([{}]); {} return \"\";",
            numbered(200, &|index| format!("[\"k{index}\", [(b = [])]],")),
            numbered(200, &|index| format!(
                "m.get(\"k{index}\")!.push((b = [])); {{ const t: string = m.get(\"k{index}\")![1]![0] ?? \"q\"; }}"
            ))
        ),
        // Bare arrays under one key and under many.
        format!(
            "const m = new Map([[\"k\", []]]); {} return \"\";",
            numbered(200, &|index| format!(
                "m.set(\"k\", []); m.set(\"k{index}\", []); {{ const t: string = m.get(\"k{index}\")![0] ?? \"q\"; }}"
            ))
        ),
        // A function of many ends.
        format!(
            "const c = {{ x: (b = []) }}; function f(k: number): string {{ const t: string = c.x[0] ?? \"q\"; {} return t; }} return f(1) + f(2);",
            numbered(200, &|index| format!(
                "c.x = (b = []); if (k === {index}) return t;"
            ))
        ),
        // A chain of names, each of the last.
        format!(
            "const c0 = [[]]; {} c200.push((b = [])); {{ const t: string = c0[1]![0] ?? \"q\"; }} return \"\";",
            numbered(200, &|index| format!("const c{} = c{index};", index + 1))
        ),
        // A chain of `at`.
        format!(
            "const c = {}(b = []){}; c{}.push((b = [])); const t: string = c{}[0] ?? \"q\"; return t;",
            "[".repeat(24),
            "]".repeat(24),
            ".at(0)!".repeat(23),
            ".at(0)!".repeat(24)
        ),
        // A parameter that is assigned many times, of a function that is called as many.
        format!(
            "const c = {{ x: (b = []) }}; function f(e: typeof c): void {{ {} }} {} return \"\";",
            "e.x = (b = []); { const t: string = e.x[0] ?? \"q\"; }".repeat(200),
            "f(c); ".repeat(200)
        ),
        // Elements that spreads and functions list.
        format!(
            "const c0 = [(b = [])]; {} c60.push((b = [])); const t: string = c60[0]![0] ?? \"q\"; return t;",
            numbered(60, &|index| format!(
                "const c{} = [...c{index}, ...c{index}];",
                index + 1
            ))
        ),
    ] {
        let started = Instant::now();
        let found = checked(&among(&body), false);
        assert!(found.is_empty(), "{found:?}: {body}");
        assert!(
            started.elapsed() < time_limit(Duration::from_secs(3)),
            "{:?}: {}",
            started.elapsed(),
            body.get(..120).unwrap_or(&body)
        );
    }
}
