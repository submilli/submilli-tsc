//! What another name, a container, a call and a cast give of an empty array (PRF-455, D-2102 to
//! D-2108; I-3987, I-3988, I-3990 to I-3993): an assignment to a member by a second name of the
//! object, or by an earlier call, what a call puts in a container, a `never` that the program writes
//! within another type, a part of what a cast puts in an array, and a value beside what an operator
//! made. Row `array-invariance` (O-20). An accepted program has no diagnostic in either mode, and
//! gives what Node gives; a refused one has the row's error in `submilli` mode alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::empties::{all_accepted, all_refused, among, errors_of_a_package};
use common::rows::checked;
use common::time_limits::time_limit;

/// An assignment to a member by another name of the object is one to the member: by a constant, a
/// pattern, a loop, a call, a parameter, a conditional, a container and a class's field (I-3987,
/// D-2105).
#[test]
fn another_name_of_an_object_gives_its_member_an_array() {
    all_refused(&[
        (
            "const c = { x: (b = []) }; const d = c; d.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: [] }; const d = c; d.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const g = () => c; g().x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const f = (e: typeof c): void => { e.x = (o = []); }; f(c); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; (w ? c : c).x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; (c as { x: SN[] }).x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; Object.assign(c, { x: (o = []) }); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { v: { x: (b = []) } }; const { v } = c; v.x = (o = []); o.push(1); const t: string = c.v.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; [c].forEach((d) => { d.x = (o = []); }); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; for (const d of [c]) d.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const d = id(c); d.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const e = wrap(c); e.v.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "class A { c = { x: (null as unknown as string[], []) }; }\nconst a = new A(); const d = a.c; d.x = (o = []); o.push(1); const t: string = a.c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "class A { c = { x: [] }; f(o: SN[]) { const d = this.c; d.x = (o = []); o.push(1); } }\nconst a = new A(); a.f(o); const t: string = a.c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const cs = [c]; cs[0]!.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const cs = [{ x: (b = []) }]; cs.push(c); cs[1]!.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; for (let i = 0; i < 2; i++) { const t: string = c.x[0] ?? "q"; t.toUpperCase(); (w ? c : c).x = (o = []); o.push(1); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            "const c = { v: { x: (b = []) } }; Object.assign(c.v, { x: (o = []) }); o.push(1); const t: string = c.v.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { v: { x: (b = []) } }; const d = c; Object.assign(d, { v: { x: (o = []) } }); o.push(1); const t: string = c.v.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { v: { x: (b = []) } }; const d = c; Object.assign(d, { v: { x: (o = []) } }); o.push(1); const { v } = c; const t: string = v.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { m: new Map([["a", (b = [])]]) }; const d = c; d.m.set("z", (o = [])); o.push(1); const t: string = c.m.get("z")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            "function f() { const c = { x: (b = []) }; const s = () => { c.x = (o = []); }; return { c, s }; } const r = f(); r.s(); o.push(1); const t: string = r.c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "function f() { const c = { x: (b = []) }; const g = (): string => { const t: string = c.x[0]!; return t.toUpperCase(); }; return { c, g }; } const r = f(); r.c.x = (o = []); o.push(1); return r.g();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const f = (): void => { const e = id(c); e.x = (o = []); }; f(); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; each([c], (e) => { e.x = (o = []); }); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
}

/// An assignment by another name is not met where the flow does not lead from it, where a later one
/// ends it, or where the object is another one.
#[test]
fn an_array_that_another_name_gives_elsewhere_is_not_met() {
    all_accepted(&[
        r#"const c = { x: (b = []) }; let d = c; d = { x: (b = []) }; d.x = (o = []); o.push(1); b.push("s"); const t: string = c.x[0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; const d = { ...c }; d.x = (o = []); o.push(1); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; const d = c; d.x = (o = []); d.x = (b = []); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; const d = c; d.x = (o = []); c.x = (b = []); b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r#"const d = { x: (b = []) }; d.x = (o = []); d.x = (b = []); const c = d; b.push("s"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; const t: string = c.x[0] ?? "a"; const d = c; d.x = (o = []); o.push(1); return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; const d = { x: (b = []) }; d.x = (o = []); o.push(1); const t: string = c.x[0] ?? "q"; return t.toUpperCase();"#,
        r#"function mk() { return { x: (b = []) }; } const c = mk(); const d = mk(); d.x = (o = []); o.push(1); const t: string = c.x[0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const d = [(o = [])]; d.push((o = [])); d[0] = (o = []); o.push(1); const t: string = c[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const d = c; const t: string = c[0]![0] ?? "q"; d.push((o = [])); d[0] = (o = []); o.push(1); return t.toUpperCase();"#,
        r#"const c = { x: (b = []) }; const f = (e: typeof c): void => { e.x = (b = []); }; f(c); b.push("x"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r#"const c = { x: (b = []), y: 1 }; const d = c; d.y = 2; d.x = (b = []); b.push("z"); const t: string = c.x[0]!; return t.toUpperCase() + String(c.y);"#,
        "const c = [[1], [2]]; const d = c; d.push([3]); d[0] = [4]; return String(c[0]![0]! + 1);",
        r#"const c = { x: (b = []) }; const d = { x: (o = []) }; for (const e of [d]) e.x = (o = []); o.push(1); const t: string = c.x[0] ?? "q"; return t.toUpperCase();"#,
        r#"function f() { const c = { x: (b = []) }; c.x = (o = []); c.x = (b = []); b.push("s"); return c; } const t: string = f().x[0]!; return t.toUpperCase();"#,
    ]);
}

/// What another module assigns or puts is met, whether the program's check comes to it before the
/// module that reads or after (D-2105): a site is decided as its own file's check ends.
#[test]
fn what_another_module_gives_is_met_in_any_order() {
    for (made, read, given) in [
        ("{ x: [] }", "c.x[0]!", "const d = c; d.x = (o = []);"),
        (
            "{ x: [] }",
            "c.x[0]!",
            "const f = (e: typeof c): void => { e.x = (o = []); }; f(c);",
        ),
        (
            "{ x: [] }",
            "c.x[0]!",
            "((e: typeof c): void => { e.x = (o = []); })(c);",
        ),
        ("[[]]", "c[1]![0]!", "c.push((o = []));"),
        (
            "{ x: [[]] }",
            "c.x[1]![0]!",
            "const g = () => c; g().x.push((o = []));",
        ),
    ] {
        let made = format!("export const c = {made};\n");
        let reads = format!(
            "import {{ c }} from \"./made\";
export function read(): string {{ const t: string = {read}; return t; }}
"
        );
        for (wide, count) in [("string | number", 1), ("string", 0)] {
            let gives = format!(
                "import {{ c }} from \"./made\";
let o: ({wide})[] = [];
export function give(): void {{ {given} }}
"
            );
            let reads = ("reads", reads.as_str());
            let gives = ("gives", gives.as_str());
            for modules in [[reads, gives], [gives, reads]] {
                let [first, second] = modules;
                let found = errors_of_a_package(&[first, second, ("made", made.as_str())]);
                assert_eq!(found.len(), count, "{given} {wide} {}: {found:?}", first.0);
            }
        }
    }
}

/// A call in a module that the program's check has not come to has its arguments recorded where
/// what the module assigns is asked for first.
#[test]
fn a_call_of_a_module_that_is_asked_for_first_is_lowered() {
    let holds = "export function hold(): string {
  let b: string[] = [];
  const c = { x: (b = []) };
  const d = c;
  d.x = (b = []);
  b.push(\"s\");
  const t: string = c.x[0]!;
  return t;
}
";
    let reads = "function at(raw: unknown, key: string): Record<string, unknown> {
  if (raw === null || typeof raw !== \"object\" || Array.isArray(raw)) return {};
  return (raw as Record<string, unknown>)[key] as Record<string, unknown>;
}
export function read(results: unknown[]): Record<string, string> {
  const first = results.length > 0 ? results[0] : null;
  const values = at(first, \"values\");
  const found: Record<string, string> = {};
  for (const key of Object.keys(values)) found[key] = String(values[key]);
  const names = at(values, \"names\");
  values[\"n\"] = at(names, \"n\");
  return found;
}
";
    for modules in [
        [("holds", holds), ("reads", reads)],
        [("reads", reads), ("holds", holds)],
    ] {
        let found = errors_of_a_package(&modules);
        assert!(found.is_empty(), "{found:?}");
    }
}

/// An element, or an array that has one, is given to no `never` that the program writes, within an
/// object, an array or a function (I-3988, D-2102); a cast to `never` is the program's word.
#[test]
fn a_written_never_takes_no_element() {
    all_refused(&[
        (
            "const c = (o = []); o.push(1); const u: { v: never } = { v: c[0]! }; const t: string = u.v; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "const c = (o = []); o.push(1); const u: never[] = c; const t: string = u[0]!; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "const c = (o = []); o.push(1); const u: { v: never } = { v: c[0]! }; const t: string = u.v; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "const c = (o = []); o.push(1); const u: never[] = c; const t: string = u[0]!; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "type N = { v: never }; const c = (o = []); o.push(1); const u: N = { v: c[0]! }; const t: string = u.v; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "interface N { v: never } const c = (o = []); o.push(1); const u: { n: N } = { n: { v: c[0]! } }; const t: string = u.n.v; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "type Box<T> = { v: T }; const c = (o = []); o.push(1); const u: Box<never> = { v: c[0]! }; const t: string = u.v; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            r#"const c = (o = []); o.push(1); const u: Record<"a", never> = { a: c[0]! }; const t: string = u.a; return t.toUpperCase();"#,
            &[("TS2322", "u")],
        ),
        (
            "const c = (o = []); o.push(1); const u: readonly never[] = c; const t: string = u[0]!; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "const c = (o = []); o.push(1); const u: [never] = [c[0]!]; const t: string = u[0]; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "const c = (o = []); o.push(1); const u: { v: never } = wrap(c[0]!); const t: string = u.v; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            "const c = (o = []); o.push(1); const u: never[] = []; u.push(c[0]!); const t: string = u[0]!; return t.toUpperCase();",
            &[("TS2345", "c[0]!")],
        ),
        (
            "const c = (o = []); o.push(1); const u: { v: never[] } = { v: [] }; u.v = c; const t: string = u.v[0]!; return t.toUpperCase();",
            &[("TS2322", "u.v"), ("TS2322", "t")],
        ),
        (
            "const c = (o = []); o.push(1); const g: () => never = () => c[0]!; const t: string = g(); return t.toUpperCase();",
            &[("TS2322", "g")],
        ),
        (
            "const c = (o = []); o.push(1); function f(u: { v: never }): string { const t: string = u.v; return t.toUpperCase(); } return f({ v: c[0]! });",
            &[("TS2345", "{ v: c[0]! }")],
        ),
        (
            "const c = (o = []); o.push(1); function f(): { v: never } { return { v: c[0]! }; } const t: string = f().v; return t.toUpperCase();",
            &[("TS2322", "return")],
        ),
        (
            "const c = { x: [] }; const u: never[] = c.x; (c.x as number[]).push(1); const t: string = u[0]!; return t.toUpperCase();",
            &[("TS2345", "1")],
        ),
        (
            "const c = { x: [] }; (c.x as number[]).push(1); const u: never[] = c.x; const t: string = u[0]!; return t.toUpperCase();",
            &[("TS2345", "1")],
        ),
        (
            "const u: never[] = (o = []); const t: string = u[0]!; return String(t);",
            &[("TS2322", "u")],
        ),
    ]);
    all_accepted(&[
        "const c = (o = []); o.push(1); const u: typeof c = c; return String(u.length);",
        "const c = (b = []); const u: never[] = []; return String(u.length + c.length);",
        r#"const c = (b = []); const d = [...c]; const u: { v: string } = { v: c[0] ?? "a" }; return u.v + d.length;"#,
        "const c = (o = []); o.push(1); const u: { v: never } = { v: c[0]! as never }; return String(u.v);",
        "const c = (b = []); const u: { v: never; w: string } = { v: id(null as never), w: c[0]! }; return String(u.w);",
        "const c = (o = []); o.push(1); const u: { v: never } = { v: c[0]! as never }; return String(u.v);",
    ]);
}

/// A part of an element whose array has readers alone, or what it returns, is of what they put there
/// (I-3990, D-2106).
#[test]
fn a_part_of_an_element_is_what_the_readers_put_there() {
    all_refused(&[
        (
            r#"type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: "a" }; const t: string = h.v; return t.toUpperCase();"#,
            &[("TS2345", "{ v: 1 }")],
        ),
        (
            r#"type F = () => string | number; const m = { x: [] }; (m.x as F[]).push(() => 1); const h = w ? m.x[0]! : () => "a"; const t: string = h(); return t.toUpperCase();"#,
            &[("TS2345", "() => 1")],
        ),
        (
            r#"type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: "a" }; const t: string = h.v; return t.toUpperCase();"#,
            &[("TS2345", "{ v: 1 }")],
        ),
        (
            r#"type F = () => string | number; const m = { x: [] }; (m.x as F[]).push(() => 1); const h = w ? m.x[0]! : () => "a"; const t: string = h(); return t.toUpperCase();"#,
            &[("TS2345", "() => 1")],
        ),
        (
            r#"type V = { v: string | number }; const m = { x: [] }; const g = (): string => { const h = w ? m.x[0]! : { v: "a" }; const t: string = h.v; return t.toUpperCase(); }; (m.x as V[]).push({ v: 1 }); return g();"#,
            &[("TS2345", "{ v: 1 }")],
        ),
        (
            r#"type V = { u: { v: string | number } }; const m = { x: [] }; (m.x as V[]).push({ u: { v: 1 } }); const h = w ? m.x[0]! : { u: { v: "a" } }; const { u: { v } } = h; const t: string = v; return t.toUpperCase();"#,
            &[("TS2345", "{ u: { v: 1 } }")],
        ),
        (
            r#"type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: "a" }; return h.v.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const m = { x: [] }; (m.x as number[][]).push([1]); const h = w ? m.x[0]! : ["a"]; const t: string = h[0]!; return t.toUpperCase();"#,
            &[("TS2352", "m.x as number[][]")],
        ),
        (
            r#"const m = { x: [] }; (m.x as number[][]).push([1]); const h = w ? m.x[0]! : ["a"]; let r = ""; for (const x of h) { const t: string = x; r += t.toUpperCase(); } return r;"#,
            &[("TS2352", "m.x as number[][]")],
        ),
        (
            "class A { xs = []; }\ntype V = { v: string | number }; const a = new A(); (a.xs as V[]).push({ v: 1 }); const h = w ? a.xs[0]! : { v: \"a\" }; const t: string = h.v; return t.toUpperCase();",
            &[("TS2345", "{ v: 1 }")],
        ),
        (
            r#"type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: "a" }; const k: { v: string } = h; return k.v.toUpperCase();"#,
            &[("TS2345", "{ v: 1 }")],
        ),
    ]);
    all_accepted(&[
        r#"type V = { v: string }; const m = { x: [] }; (m.x as V[]).push({ v: "1" }); const h = w ? m.x[0]! : { v: "a" }; const t: string = h.v; return t.toUpperCase();"#,
        r#"type F = () => string; const m = { x: [] }; (m.x as F[]).push(() => "1"); const h = w ? m.x[0]! : () => "a"; const t: string = h(); return t.toUpperCase();"#,
        r#"type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: "a" }; if (typeof h.v === "string") { const t: string = h.v; return t.toUpperCase(); } return "";"#,
        r#"const m = { x: [] }; (m.x as string[][]).push(["1"]); const h = w ? m.x[0]! : ["a"]; let r = ""; for (const x of h) { const t: string = x; r += t.toUpperCase(); } return r + h.length.toFixed() + h[0]!.length;"#,
        "type V = { v: string | number }; const m = { x: [] }; (m.x as V[]).push({ v: 1 }); const h = w ? m.x[0]! : { v: 2 }; return String(h.v * 2);",
        r#"type V = { v: string }; const m = { x: [] }; (m.x as V[]).push({ v: "b" }); const h = w ? m.x[0]! : { v: "a" }; const n: number = h.v.length; return h.v.trim() + n + (h.v + 1).toUpperCase();"#,
    ]);
}

/// A container has what a method, or `Object.assign`, puts in it from there on (I-3991, D-2104).
#[test]
fn a_container_has_what_a_call_puts_in_it() {
    all_refused(&[
        (
            "const c = [(b = [])]; c.push((o = [])); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = new Map([["a", (b = [])]]); c.set("b", (o = [])); o.push(1); const t: string = c.get("b")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            "class A { m = new Map([[\"k\", []]]); }\nconst a = new A(); (a.m.get(\"k\")! as number[]).push(1); const t: string = a.m.get(\"k\")![0]!; return t.toUpperCase();",
            &[("TS2352", r#"a.m.get("k")! as number[]"#)],
        ),
        (
            r#"const e = (o = []); o.push(1); const g = { b: "q" }; Object.assign(g, { b: e[0]! }); return g.b.toUpperCase();"#,
            &[("TS2322", "{ b: e[0]! }")],
        ),
        (
            r#"const m = new Map([["k", []]]); (m.get("k")! as number[]).push(1); const t: string = m.get("k")![0]!; return t.toUpperCase();"#,
            &[("TS2352", r#"m.get("k")! as number[]"#)],
        ),
        (
            r#"const m = new Map([["k", []]]); m.set("j", (o = [])); o.push(1); const t: string = m.get("j")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const s = new Set([(b = [])]); s.add((o = [])); o.push(1); let r = ""; for (const x of s) { const t: string = x[0] ?? "n"; r += t.toUpperCase(); } return r;"#,
            &[("TS2322", "t")],
        ),
        (
            "const xs = []; xs.push((o = [])); o.push(1); const t: string = xs[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const e = (o = []); o.push(1); const c = [(b = [])]; c.push([e[0]!]); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = new Map([["a", (b = [])]]).set("b", (o = [])); o.push(1); const t: string = c.get("b")![0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])].fill((o = [])); o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const s = new Set([(b = [])]).add((b = [])).add((o = [])); o.push(1); let r = ""; for (const x of s) { const t: string = x[0] ?? "n"; r += t.toUpperCase(); } return r;"#,
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])].concat([(o = [])]); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = Array.from([(b = [])]); c.push((o = [])); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])].toSpliced(0, 0, (o = [])); o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = [(b = [])].concat([(b = [])]).concat((b = [])); b.push("1"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
            &[("TS2345", "b = []")],
        ),
        (
            "const c = [(b = [])].with(0, (o = [])); o.push(1); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = new Map([["a", []]]); c.set("b", (o = [])); o.push(1); return upper(c.get("b")!);"#,
            &[("TS2345", r#"c.get("b")!"#)],
        ),
    ]);
    all_accepted(&[
        r#"const c = [(b = [])]; c.push((o = [])); o.push(1); const t: string = c[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const t: string = c[0]![0] ?? "q"; c.push((o = [])); o.push(1); return t.toUpperCase();"#,
        r#"const c = new Map([["a", (b = [])]]); const t: string = c.get("a")![0] ?? "q"; c.set("b", (o = [])); o.push(1); return t.toUpperCase();"#,
        r#"const c = new Map([["a", (b = [])]]); const m = new Map([["a", (o = [])]]); m.set("c", (o = [])); o.push(1); const t: string = c.get("a")![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = { xs: [(b = [])], ys: [(b = [])] }; c.ys.push((o = [])); o.push(1); const t: string = c.xs[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; c.push((b = [])); b.push("s"); let r = ""; for (const x of c) { const t: string = x[0] ?? "q"; r += t.toUpperCase(); } return r;"#,
        r#"const c = new Map([["a", (b = [])]]); c.set("b", (b = [])); b.push("s"); const t: string = c.get("b")![0]!; return t.toUpperCase();"#,
        r#"const m = new Map([["k", []]]); (m.get("k")! as string[]).push("x"); const t: string = m.get("k")![0]!; return t.toUpperCase();"#,
        r#"const e = (b = []); b.push("x"); const g = { b: "q" }; Object.assign(g, { b: e[0]! }); return g.b.toUpperCase();"#,
        r#"const e = (o = []); o.push(1); const g = { b: "q" }; Object.assign(g, { c: e[0]! }); return g.b.toUpperCase();"#,
        r#"const s = new Set([(b = [])]); s.add((b = [])); b.push("k"); let r = ""; for (const x of s) { const t: string = x[0] ?? "n"; r += t.toUpperCase(); } return r;"#,
        r#"const c = { x: (b = []) }; Object.assign(c, { x: (o = []) }); c.x = (b = []); b.push("x"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r#"const xs = []; xs.push((b = [])); b.push("1"); const t: string = xs[0]![0]!; return t.toUpperCase();"#,
        r#"const q = new Map([["a", 1]]); const m = new Map([["k", []]]); (m.get("k")! as SN[]).push("x"); const t: SN = m.get("k")![0]!; return String(t) + String(q.get("a"));"#,
        r#"const c = new Map([["a", (b = [])]]).set("b", (b = [])); b.push("1"); const t: string = c.get("b")![0]!; return t.toUpperCase();"#,
        r#"const c = new Map([["a", []]]); c.set("b", (b = [])); let r = ""; c.forEach((z) => { r += upper(z); }); return r;"#,
        r#"const c = new Map([["a", []]]); c.set("b", (b = [])); return upper(c.get("a")!);"#,
        r#"const c = new Map([["a", (b = [])]]); c.set("b", []); let r = ""; c.forEach((z) => { r += upper(z); }); return r;"#,
    ]);
}

/// The values of an object, a callback that a variable holds, a declared function as a value, and a
/// cast of a class's instance (I-3991, D-2107).
#[test]
fn calls_and_functions_give_on_what_they_take() {
    all_refused(&[
        (
            "const e = (o = []); o.push(1); const t: string = Object.values({ a: e[0]! })[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const e = (o = []); o.push(1); const t: string = Object.entries({ a: e[0]! })[0]![1]; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"type F = () => string | number; let q: F[] = []; const f = (q = []); q.push(() => 1); const h = w ? f[0]! : () => "a"; return ["x"].map(h)[0]!.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            "const e = (o = []); o.push(1); function g() { return e[0]!; } const m = { g }; const f: () => string = m.g; return f().toUpperCase();",
            &[("TS2322", "f")],
        ),
        (
            "const e = (o = []); o.push(1); function g() { return e[0]!; } const h = g; const f: () => string = h; return f().toUpperCase();",
            &[("TS2322", "f")],
        ),
        (
            "const e = (o = []); o.push(1); function g() { return e[0]!; } const fs: (() => string)[] = [g]; return fs[0]!().toUpperCase();",
            &[("TS2322", "fs")],
        ),
        (
            "const e = (o = []); o.push(1); function g() { return e[0]!; } const f: () => string = w ? g : g; return f().toUpperCase();",
            &[("TS2322", "f")],
        ),
        (
            "class A { xs = []; }\nconst a = new A(); (a.xs as number[]).push(1); const t = (a as { readonly xs: readonly string[] }).xs[0]!; return t.toUpperCase();",
            &[("TS2352", "a as { readonly xs: readonly string[] }")],
        ),
        (
            "const e = (o = []); o.push(1); function g() { return e[0]!; } const h = wrap(g).v; const t: string = h(); return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const e = (b = []); b.push("x"); const t: string = Object.values({ a: e[0]! })[0]!; return t.toUpperCase();"#,
        r#"const e = (b = []); b.push("x"); function g() { return e[0]!; } const m = { g }; const f: () => string = m.g; return f().toUpperCase();"#,
        r#"type F = () => string; let q: F[] = []; const f = (q = []); q.push(() => "1"); const h = w ? f[0]! : () => "a"; return ["x"].map(h)[0]!.toUpperCase();"#,
        "class A { xs = []; }\nconst a = new A(); (a.xs as string[]).push(\"x\"); const t = (a as { readonly xs: readonly string[] }).xs[0]!; return t.toUpperCase();",
        "const e = (o = []); o.push(1); function g() { return e[0]!; } const m = { g }; const f: () => SN = m.g; return String(f());",
        "function f0() { return f1; } function f1() { return f2; } function f2() { return f0; } const e = (o = []); o.push(1); return String(typeof f0());",
        r#"const e = (b = []); b.push("1"); function g() { return e[0]!; } const h = wrap(g).v; const t: string = h(); return t.toUpperCase();"#,
    ]);
}

/// An assignment of the function that reads, to a member of an object that outlives its call, is met
/// by a later call (I-3992, D-2103).
#[test]
fn an_earlier_call_of_the_function_gives_a_member_an_array() {
    all_refused(&[
        (
            r#"const c = { x: (b = []) }; function f(k: boolean): string { if (k) { c.x = (o = []); o.push(1); return ""; } const t: string = c.x[0]!; return t.toUpperCase(); } f(true); return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; function g(p: { x: string[] }): string { return p.x[0]!.toUpperCase(); } function f(k: boolean): string { if (k) { c.x = (o = []); o.push(1); return ""; } return g(c); } f(true); return f(false);"#,
            &[("TS2345", "c")],
        ),
        (
            r#"const c = { x: (b = []) }; function f(k: boolean): string { if (k) { c.x = (o = []); o.push(1); return ""; } const t: string = c.x[0]!; return t.toUpperCase(); } f(true); return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { x: (b = []) }; function g(p: { x: string[] }): string { return p.x[0]!.toUpperCase(); } function f(k: boolean): string { if (k) { c.x = (o = []); o.push(1); return ""; } return g(c); } f(true); return f(false);"#,
            &[("TS2345", "c")],
        ),
        (
            "class A { xs = []; f(k: boolean): string { let o: SN[] = []; if (k) { this.xs = (o = []); o.push(1); return \"\"; } const t: string = this.xs[0]!; return t.toUpperCase(); } }\nconst a = new A(); a.f(true); return a.f(false);",
            &[("TS2322", "t")],
        ),
        (
            r#"const c = { v: { x: (b = []) } }; function f(k: boolean): string { if (k) { c.v = { x: (o = []) }; o.push(1); return ""; } const t: string = c.v.x[0]!; return t.toUpperCase(); } f(true); return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            "const c = { x: (b = []) }; const g = (k: number): string => { if (k > 0) { c.x = (o = []); o.push(1); return g(k - 1); } const t: string = c.x[0]!; return t.toUpperCase(); }; return g(1);",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: (o = []) }; function f(): string { c.x = (b = []); b.push("s"); const t: string = c.x[0]!; c.x = (o = []); return t.toUpperCase(); } f(); return f();"#,
        r#"const c = { x: (b = []) }; function f(k: boolean): string { const e = { x: (b = []) }; if (k) { e.x = (o = []); o.push(1); return ""; } b.push("z"); const t: string = e.x[0]!; return t.toUpperCase(); } f(true); return f(false);"#,
        "class A { xs; constructor(k: boolean) { let b: string[] = []; let o: SN[] = []; if (k) { this.xs = (b = []); b.push(\"q\"); const t: string = this.xs[0]!; t.length; } else this.xs = (b = []); } }\nconst a = new A(true); return String(a.xs.length);",
    ]);
}

/// What a value may be beside what an operator made of an element stays what it is (I-3993, D-2108).
#[test]
fn a_value_beside_what_an_operator_made_is_related() {
    all_refused(&[
        (
            r#"const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : 5; return String(h + 1);"#,
            &[("TS2365", "h + 1")],
        ),
        (
            r#"const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : 5; return String(h + 1);"#,
            &[("TS2365", "h + 1")],
        ),
        (
            r#"const c = (b = []); b.push("s"); let h = 5; if (w) h = c[0]! + 1; return String(h + 1);"#,
            &[("TS2322", "h")],
        ),
        (
            r#"const c = (b = []); b.push("s"); let k = w ? c[0]! + 1 : 5; k += 1; return String(k);"#,
            &[("TS2365", "k += 1")],
        ),
        (
            r#"const c = (b = []); b.push("s"); return String((w ? c[0]! + 1 : 5) * 2);"#,
            &[("TS2362", "(w ? c[0]! + 1 : 5)")],
        ),
        (
            r#"const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : 5; return String(h + 1);"#,
            &[("TS2365", "h + 1")],
        ),
        (
            r#"const c = (b = []); b.push("s"); const h = w ? id(c[0]! + 1) : 5; return String(h + 1);"#,
            &[("TS2365", "h + 1")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : 5; if (typeof h === "number") return String(h + 1); return h;"#,
        r#"const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : 5; if (typeof h !== "number") return String(h + 1); return "";"#,
        r#"const c = (b = []); b.push("s"); const h = w ? c[0]! + 1 : c[0]! + 2; return String(h + 1);"#,
        r#"const c = (b = []); b.push("s"); let k = c[0]! + 1; for (let i = 0; i < 2; i++) k += 1; return String(k + 1);"#,
        r#"const c = (b = []); b.push("s"); const h = { v: c[0]! + 1 }; for (let i = 0; i < 2; i++) h.v = h.v + 1; return String(h.v);"#,
        r#"const c = (b = []); b.push("s"); let k = c[0]! + 1; let j = k + 1; for (let i = 0; i < 2; i++) { k = j + 1; j = k + 1; } return String(k + 1);"#,
    ]);
}

/// An array that is made at a call, by another name or in a collection, and that no place holds, is
/// no other object's (D-2102 to D-2107): each of these has arrays of its own, at the type that its
/// readers cast it to.
#[test]
fn an_array_that_no_place_holds_is_one_object_s_alone() {
    all_accepted(&[
        r#"function mk() { const r = { xs: [] }; return r; } const c = mk(); let q: number[]; c.xs = (q = []); q.push(1); const d = mk(); const t: string = d.xs[0] ?? "q"; return t.toUpperCase();"#,
        r#"const mk = () => { const r = { xs: [] }; return r; }; const c = mk(); const d = mk(); c.xs = []; (c.xs as number[]).push(1); (d.xs as string[]).push("s"); const t: string = d.xs[0]!; return t.toUpperCase();"#,
        r#"const mk = () => { const r = { xs: [] }; return r; }; const c = mk(); const d = mk(); c.xs = []; d.xs = []; (c.xs as number[]).push(1); (d.xs as string[]).push("s"); const t: string = d.xs[0]!; return t.toUpperCase();"#,
        r#"const c = [[], []]; c.push([]); (c[0] as number[]).push(1); (c[1] as string[]).push("s"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
        r#"const c = [[]]; c.push([]); (c[0] as number[]).push(1); const t: string = c[1]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = { rows: [[], []] }; c.rows.push([]); (c.rows[0] as number[]).push(1); (c.rows[1] as string[]).push("s"); const t: string = c.rows[1]![0]!; return t.toUpperCase();"#,
        r#"const c = [{ x: [] }, { x: [] }]; c.push({ x: [] }); (c[0]!.x as number[]).push(1); (c[1]!.x as string[]).push("s"); const t: string = c[1]!.x[0]!; return t.toUpperCase();"#,
        r#"const c = [[], []]; const d = c; d.push([]); (c[0] as number[]).push(1); (c[1] as string[]).push("s"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
        r#"const c = [[], []]; c.unshift([]); (c[0] as number[]).push(1); (c[1] as string[]).push("s"); const t: string = c[1]![0]!; return t.toUpperCase();"#,
        r#"const mk = () => new Map([["k", []]]); const c = mk(); const d = mk(); (c.get("k") as number[]).push(1); (d.get("k") as string[]).push("s"); const t: string = d.get("k")![0]!; return t.toUpperCase();"#,
        r#"const mk = () => { const s = new Map([["k", []]]); return s; }; const c = mk(); const d = mk(); (c.get("k") as number[]).push(1); (d.get("k") as string[]).push("s"); const t: string = d.get("k")![0]!; return t.toUpperCase();"#,
        r#"const m = new Map([["nums", []], ["strs", []]]); (m.get("nums") as number[]).push(1); (m.get("strs") as string[]).push("s"); const t: string = m.get("strs")![0]!; return t.toUpperCase();"#,
        r#"const [p, q] = [...new Set([[], []])]; (p as number[]).push(1); (q as string[]).push("s"); const t: string = q![0]!; return t.toUpperCase();"#,
        r#"const st = { buf: [] }; function both(): string { (st.buf as string[]).push("s"); const t: string = st.buf[0]!; st.buf = []; (st.buf as number[]).push(1); const n: number = st.buf[0]!; st.buf = []; return t.toUpperCase() + String(n + 1); } return both() + both();"#,
        "class S { buf = []; both(): string { (this.buf as string[]).push(\"s\"); const t: string = this.buf[0]!; this.buf = []; (this.buf as number[]).push(1); const n: number = this.buf[0]!; this.buf = []; return t.toUpperCase() + String(n + 1); } }\nconst s = new S(); return s.both() + s.both();",
        r#"const d1 = { x: [] }; const d2 = { x: [] }; [d1, d2].forEach((e) => { e.x = []; }); (d1.x as number[]).push(1); (d2.x as string[]).push("s"); const t: string = d2.x[0]!; return t.toUpperCase();"#,
        r#"const d1 = { x: [] }; const d2 = { x: [] }; for (const e of [d1, d2]) e.x = []; (d1.x as number[]).push(1); (d2.x as string[]).push("s"); const t: string = d2.x[0]!; return t.toUpperCase();"#,
        r#"const m = new Map([["k", []]]); (m.get("k") as number[]).push(1); m.set("k", []); const t: string = m.get("k")![0] ?? "q"; return t.toUpperCase();"#,
        r#"let m = new Map([["k", []]]); (m.get("k") as number[]).push(1); m = new Map([["k", []]]); const t: string = m.get("k")![0] ?? "q"; return t.toUpperCase();"#,
        r#"const m = new Map([["k", []]]); const d = m; d.set("k", []); (m.get("k") as number[]).push(1); d.set("k", []); const t: string = m.get("k")![0] ?? "q"; return t.toUpperCase();"#,
        r#"const m = new Map([["a", []], ["b", []]]); m.forEach((v) => { (v as number[]).push(1); }); const t: number = m.get("a")![0]!; return String(t + 1);"#,
    ]);
    all_refused(&[
        (
            "const c = { x: [] }; const d = c; d.x = []; (c.x as number[]).push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const mk = () => { const r = { xs: (b = []) }; return { r, get: (): string => r.xs[0] ?? "q" }; }; const c = mk(); c.r.xs = (o = []); o.push(1); return c.get().toUpperCase();"#,
            &[("TS2322", r#"r.xs[0] ?? "q""#)],
        ),
        (
            r#"const st = { buf: (b = []) }; function f(n: number): string { const t: string = st.buf[0] ?? "q"; if (n > 0) { st.buf = (o = []); o.push(1); f(n - 1); st.buf = (b = []); } return t.toUpperCase(); } return f(1);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const st = { buf: (b = []) }; function f(k: boolean): string { const t: string = st.buf[0] ?? "q"; st.buf = (o = []); o.push(1); if (k) throw new Error("x"); st.buf = (b = []); return t.toUpperCase(); } try { f(true); } catch (e) { b.push("z"); } return f(false);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const m = new Map([["k", []]]); const k = m.get("k")!; (k as number[]).push(1); const j = m.get("k")!; const t: string = j[0]!; return t.toUpperCase();"#,
            &[("TS2352", "k as number[]")],
        ),
    ]);
}

/// The error of a part of an element says what the whole of it is (D-2106).
#[test]
fn an_error_of_a_part_names_the_member() {
    let program = among(
        "type V = { v: string | number; n: number }; const m = { x: [] }; (m.x as V[]).push({ v: 1, n: 1 }); const h = w ? m.x[0]! : { v: \"a\" }; const t: string = h.v; return t.toUpperCase();",
    );
    let found = checked(&program, false);
    let [error] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(
        error.message,
        "Argument of type '{ v: number; n: number; }' is not assignable to parameter of type '{ v: string; }'."
    );
}

/// Of a variable with more assignments to its members than are told apart, those by another name
/// are not told either: nothing would be seen to end one (D-2105).
#[test]
fn past_the_limit_of_a_variable_s_assignments_none_by_another_name_is_told() {
    let program = |count: usize, last: &str| {
        let others = (0..count).map(|index| format!("c.y = {index};"));
        let others = others.collect::<Vec<_>>().join(" ");
        among(&format!(
            "const c = {{ x: (b = []), y: 1 }}; const d = c; d.x = (o = []); {last} o.push(1); {others} b.push(\"s\"); const t: string = c.x[0]!; return t.toUpperCase();"
        ))
    };
    for count in [1000, 1030] {
        assert!(checked(&program(count, "c.x = (b = []);"), false).is_empty());
    }
    assert_eq!(checked(&program(1000, ""), false).len(), 1);
    assert!(checked(&program(1030, ""), false).is_empty());
}

/// What `push` puts is past the elements that the literal lists, for as long as nothing moves the
/// array's own: one that is moved, or cast, within an element of it is another (D-2104).
#[test]
fn what_is_pushed_is_past_the_listed_elements() {
    all_accepted(&[
        "const c = [[]]; c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; return String(t + 1);",
        r#"const c = [(b = [])]; c.push((o = [])); o.push(1); b.push("s"); c[0]!.reverse(); const t: string = c[0]![0]!; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; c.push((o = [])); o.push(1); b.push("s"); c[1]!.sort(); const t: string = c[0]![0]!; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; c.push((o = [])); o.push(1); b.push("s"); c[0]! as string[]; const t: string = c[0]![0]!; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; let q: number[] = []; c.push((q = [])); q.push(1); b.push("s"); const t = c[0]! as string[]; return t[0]!.toUpperCase();"#,
        "const c = { rows: [[]] }; c.rows.push((b = [])); (c.rows[0] as number[]).push(1); const t: number = c.rows[0]![0]!; return String(t + 1);",
        "const c = [{ n: [] }]; c.push({ n: (b = []) }); (c[0]!.n as number[]).push(1); const t: number = c[0]!.n[0]!; return String(t + 1);",
        "const c = [[]]; const d = c; d.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; return String(t + 1);",
        r#"const c = [(b = [])]; const d = c; d.push((o = [])); o.push(1); b.push("s"); const t: string = c[0]![0]!; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const d = c[0]!; c.push((o = [])); o.push(1); b.push("s"); d.reverse(); const t: string = c[0]![0]!; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const l = { c }; c.push((o = [])); o.push(1); b.push("s"); l.c[0]!.reverse(); const t: string = c[0]![0]!; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; c.push((o = [])); o.push(1); const k = [...c].reverse(); b.push("s"); const t: string = c[0]![0]!; return t.toUpperCase();"#,
        "let c = [[]]; c.push((b = [])); (c[0] as number[]).push(1); const t: number = c[0]![0]!; return String(t + 1);",
        "const c = [[]]; c.push((b = [])); for (const r of c) { } const h = c[0]!; (h as number[]).push(1); const t: number = h[0]!; return String(t + 1);",
        r#"const c = [(b = [])]; const d = c; d.push((o = [])); o.push(1); const t: string = d[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = { r: [(b = [])] }; const r = c.r; r.push((o = [])); o.push(1); const t: string = r[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = { r: [(b = [])] }; const { r } = c; r.push((o = [])); o.push(1); const t: string = r[0]![0] ?? "q"; return t.toUpperCase();"#,
        "const c = [[]]; const d = c; d.push((b = [])); (d[0] as number[]).push(1); const t: number = d[0]![0]!; return String(t + 1);",
        r#"const c = [(b = [])]; const g = { c }; g.c.push((o = [])); o.push(1); const t: string = g.c[0]![0] ?? "q"; return t.toUpperCase();"#,
        r#"const c = [(b = [])]; const g = { l: c }; const { l: k } = g; k.push((o = [])); o.push(1); const t: string = k[0]![0] ?? "q"; return t.toUpperCase();"#,
    ]);
    all_refused(&[
        (
            "const c = [(b = [])]; c.push((o = [])); o.push(1); c.reverse(); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const d = c; c.push((o = [])); o.push(1); d.reverse(); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const l = { c }; c.push((o = [])); o.push(1); l.c.shift(); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const d = c; d.push((o = [])); o.push(1); c.shift(); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { rows: [(b = [])] }; const d = c.rows; c.rows.push((o = [])); o.push(1); d.reverse(); const t: string = c.rows[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { rows: [(b = [])] }; const { rows } = c; rows.push((o = [])); o.push(1); rows.reverse(); const t: string = c.rows[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const f = (e: typeof c): void => { e.reverse(); }; c.push((o = [])); o.push(1); f(c); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; c.push((o = [])); o.push(1); (c as string[][]).reverse(); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; c.push((o = [])); o.push(1); const g = { f: () => c }; g.f().reverse(); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; c.push((o = [])); o.push(1); each([c], (e) => { e.reverse(); }); const t: string = c[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const d = c; d.push((o = [])); o.push(1); c.reverse(); const t: string = d[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const d = c; const e = c; d.push((o = [])); o.push(1); e.reverse(); const t: string = d[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = { r: [(b = [])] }; const { r } = c; r.push((o = [])); o.push(1); c.r.shift(); const t: string = r[0]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const d = c; d.push((o = [])); o.push(1); const t: string = d[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "const c = [(b = [])]; const g = { c }; g.c.push((o = [])); o.push(1); const t: string = c[1]![0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
}

/// A function that gives functions is followed to what the last gives.
#[test]
fn what_a_function_of_many_levels_gives_is_told() {
    for count in [1, 5, 12] {
        let levels = "() => ".repeat(count);
        let program = format!(
            "function mk<T>(x: T): {levels}T {{ return {levels}x; }}
function main(): string {{
  let b: string[] = [];
  const c = (b = []); b.push(\"x\");
  const u: {levels}number = mk(c[0]!);
  return \"\";
}}
"
        );
        let found = checked(&program, false);
        let codes: Vec<String> = found.iter().map(|error| error.code.to_string()).collect();
        assert_eq!(codes, ["TS2322"], "{program}");
    }
}

/// Where the other name of a variable assigns more than is told apart, what it assigned is not told:
/// that it ended one of its own would not be seen.
#[test]
fn past_the_limit_of_another_name_s_assignments_none_of_them_is_told() {
    let many = |name: &str, count: usize| {
        let others = (0..count).map(|index| format!("{name}.y = {index};"));
        others.collect::<Vec<_>>().join(" ")
    };
    for count in [1000, 1030] {
        for (assigns, reads) in [("d", "c"), ("c", "d")] {
            let others = many(assigns, count);
            let program = among(&format!(
                "const c = {{ x: (b = []), y: 1 }}; const d = c; {assigns}.x = (o = []); {assigns}.x = (b = []); o.push(1); {others} b.push(\"s\"); const t: string = {reads}.x[0]!; return t.toUpperCase();"
            ));
            assert!(checked(&program, false).is_empty(), "{count} {assigns}");
        }
    }
}

/// What calls put in a class's field does not count against what is assigned to it.
#[test]
fn many_puts_in_a_field_leave_its_assignments_told() {
    for count in [1000, 1030] {
        let puts = "a.x.push(b[0]! as never); ".repeat(count);
        let program = among(&format!(
            "class A {{ x = []; get(): string {{ const t: string = this.x[0]!; return t.toUpperCase(); }} }}
const a = new A(); a.x = (o = []); o.push(1); {puts} return a.get();"
        ));
        let found = checked(&program, false);
        let codes: Vec<String> = found.iter().map(|error| error.code.to_string()).collect();
        assert_eq!(codes, ["TS2322"], "{count}");
    }
}

/// A function that returns itself has no last result.
#[test]
fn a_function_that_gives_itself_is_followed_to_an_end() {
    let program = "type F<T> = () => F<T>;
function mk<T>(x: T): F<T> { const f: F<T> = () => f; return f; }
function main(): string {
  let b: string[] = [];
  const c = (b = []);
  const u: F<never> = mk(c[0]!);
  const v: F<never[]> = mk(c);
  return \"\";
}
";
    assert!(checked(program, false).is_empty());
}

/// Many assignments by other names, puts and declared functions are followed in bounded time.
#[test]
fn many_names_and_puts_are_asked_in_bounded_time() {
    let numbered = |count: usize, one: &dyn Fn(usize) -> String| -> String {
        (0..count).map(one).collect::<Vec<_>>().join(" ")
    };
    let read = r#"{ const t: string = c.x[0] ?? "q"; }"#;
    for body in [
        format!(
            "const c = {{ x: (b = []) }}; const d = c; {} return \"\";",
            numbered(300, &|_| format!("d.x = (b = []); {read}"))
        ),
        format!(
            "const c0 = {{ x: (b = []) }}; {} return \"\";",
            numbered(250, &|index| format!(
                "const c{} = c{index}; c{}.x = (b = []); {{ const t: string = c{index}.x[0] ?? \"q\"; }}",
                index + 1,
                index + 1
            ))
        ),
        format!(
            "const c = {{ x: (b = []) }}; const c0 = [c]; {} const t: string = c.x[0] ?? \"q\"; return t;",
            numbered(100, &|index| format!(
                "const c{} = [c]; c{}.push(c{index}[0]!); c{}[1]!.x = (b = []);",
                index + 1,
                index + 1,
                index + 1
            ))
        ),
        format!(
            "const c = {{ x: (b = []) }}; {} return \"\";",
            numbered(300, &|_| {
                "id(c).x = (b = []); { const t: string = id(c).x[0] ?? \"q\"; }".to_owned()
            })
        ),
        format!(
            "const c = [(b = [])]; {} return \"\";",
            numbered(300, &|_| {
                "c.push((b = [])); { const t: string = c[9]![0] ?? \"q\"; }".to_owned()
            })
        ),
        format!(
            "const c = new Map([[\"a\", (b = [])]]); {} return \"\";",
            numbered(300, &|index| format!(
                "c.set(\"k{index}\", (b = [])); {{ const t: string = c.get(\"k{index}\")![0] ?? \"q\"; }}"
            ))
        ),
        format!(
            "const c = [(b = [])]; c.push({}); const t: string = c[9]![0] ?? \"q\"; return t;",
            vec!["(b = [])"; 2000].join(", ")
        ),
        format!(
            "const c = {{ x: (b = []) }}; {} return \"\";",
            numbered(400, &|index| format!(
                "const d{index} = c; d{index}.x = (b = []); {read}"
            ))
        ),
        format!(
            "const c = [(b = [])]; {} return \"\";",
            numbered(300, &|index| format!(
                "c.push((b = [])); {{ const t: string = c[{index}]![0] ?? \"q\"; }}"
            ))
        ),
        format!(
            "const d0 = [(b = [])]; {} return String(d40.length);",
            numbered(40, &|index| format!(
                "const d{} = [d{index}]; d{}.push({});",
                index + 1,
                index + 1,
                vec![format!("d{index}"); 16].join(", ")
            ))
        ),
        format!(
            "type V = {{ v: number; next: V; f: () => V }}; const mkv = (): V => {{ throw new Error(\"x\"); }}; const m = {{ x: [] }}; (m.x as V[]).push(mkv()); const h0 = w ? m.x[0]! : mkv(); {} return String(h80.v);",
            numbered(80, &|index| format!(
                "const h{} = w ? h{index}.next : h{index}.f();",
                index + 1
            ))
        ),
        format!(
            "const e = (b = []); {} const h: () => {{ c: string }} = f0; return h().c;",
            numbered(100, &|index| format!(
                "function f{index}() {{ return {{ a: f{}, b: f{}, c: e[0]! }}; }}",
                (index + 1) % 100,
                (index + 2) % 100
            ))
        ),
    ] {
        let started = Instant::now();
        assert!(checked(&among(&body), false).is_empty());
        assert!(
            started.elapsed() < time_limit(Duration::from_secs(3)),
            "{:?}: {}",
            started.elapsed(),
            body.get(..120).unwrap_or(&body)
        );
    }
}
