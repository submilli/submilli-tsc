//! Where the value of an `Object.assign` with a `Record` goes (PRF-273, row
//! `object-assign-record-source`, O-596): `r[j] = r[k]` is accepted where the
//! program shows that no one reads the value by TypeScript's signature, and is
//! TypeScript's TS2322 of what `r` holds elsewhere (D-1629, D-1647). TypeScript
//! accepts each program here but those of
//! `a_target_in_parentheses_is_typescripts`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};

const FILE: FileId = FileId(4);

/// The text that each error of `source` is at, with its message: the front
/// end's, the lowering's included.
fn found(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = common::typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

/// The codes that `pin` mode gives `source`: TypeScript's.
fn in_pin_mode(source: &str) -> Vec<String> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    submilli_tsc::oracle::check_pin_structured(source, &request)
        .unwrap()
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect()
}

/// That both modes accept `source`.
fn accepted(source: &str) {
    assert_eq!(found(source), [], "{source}");
    assert!(in_pin_mode(source).is_empty(), "{source}");
}

/// That TypeScript accepts `source`, and that it has the one error of a write of
/// what `r` holds here.
fn refused(source: &str) {
    assert_eq!(
        found(source),
        [(
            "r[j]".to_string(),
            "Type 'string | number' is not assignable to type 'number'.".to_string()
        )],
        "{source}"
    );
    assert!(in_pin_mode(source).is_empty(), "{source}");
}

/// The functions that the programs share: those that give a value back or list
/// it, and none that reads a member by a signature.
const DECLARED: &str = "type Rec = Record<string, number>;
type Wide = { readonly [k: string]: string | number };
const m: Rec = { q: 4, y: 6 };
const yes = (): boolean => true;
function id<T>(v: T): T { return v; }
function list(v: Rec): string { return Object.keys(v).join(); }
function read(v: Rec): number { return v.y ?? 0; }
";

/// A program that declares `declared` and uses `r`, which a key writes, as
/// `body` does.
fn program(declared: &str, body: &str) -> String {
    format!(
        "{DECLARED}{declared}\nfunction f(j: string, k: string): void {{ const r = Object.assign({{ z: \"a\" as string | number }}, m); r[j] = r[k]; {body} console.log(list(m), read(m), id(yes())); }}\nconsole.log(f);\n"
    )
}

fn all_accepted(programs: &[(&str, &str)]) {
    for (declared, body) in programs {
        accepted(&program(declared, body));
    }
}

fn all_refused(programs: &[(&str, &str)]) {
    for (declared, body) in programs {
        refused(&program(declared, body));
    }
}

#[test]
fn a_value_is_followed_through_a_generic_function() {
    all_accepted(&[
        ("", "const c = id(r); c[j] = c[k]; console.log(c[j], c.z);"),
        (
            "function idc<T extends Rec>(v: T): T { return v; }",
            "const c = idc(r); c[j] = c[k]; console.log(c[j]);",
        ),
        (
            "function second<A, B>(a: A, b: B): B { console.log(a); return b; }",
            "const c = second(1, r); c[j] = c[k]; console.log(c[j]);",
        ),
        (
            "function wrap<T>(v: T) { return { v }; }",
            "const c = wrap(r).v; console.log(list(c), c.z);",
        ),
        (
            "function via<T, U>(v: T, g: (t: T) => U): U { return g(v); }",
            "console.log(via(r, (t) => Object.keys(t).length));",
        ),
        (
            "function pick<T>(a: T, b: boolean): T { if (b) { return a; } return a; }",
            "console.log(list(pick(r, true)));",
        ),
    ]);
    all_refused(&[
        ("", "console.log(id(r).y);"),
        ("", "const c = id(r); console.log(read(c));"),
        // A type that is given is what the value is read by.
        ("", "const c = id<Rec>(r); console.log(c[j]);"),
        (
            "function via<T, U>(v: T, g: (t: T) => U): U { return g(v); }",
            "console.log(via(r, (t) => t.y));",
        ),
        // Another argument tells the type too.
        (
            "function first<T>(a: T, b: T): T { console.log(b); return a; }",
            "const c = first(r, m); console.log(c[j]);",
        ),
    ]);
}

#[test]
fn a_value_is_followed_through_a_choice() {
    all_accepted(&[
        (
            "",
            "const c = yes() ? r : r; c[j] = c[k]; console.log(c[j], c.z);",
        ),
        (
            "",
            "const c = yes() ? r : { ...r }; console.log(c[j], c.z);",
        ),
        (
            "",
            "const c = r ?? r; const d = r || r; console.log(c[j], d.z);",
        ),
        ("", "const c = yes() ? r : m; console.log(list(c));"),
        ("", "const c = yes() && r; console.log(typeof c);"),
        (
            "",
            "const c = (yes(), r); c[j] = c[k]; if (c) { console.log(!c); }",
        ),
        (
            "",
            "const c = yes() ? r : undefined; console.log(c?.[j], c?.z);",
        ),
    ]);
    all_refused(&[
        ("", "const c = yes() ? r : m; console.log(c.y);"),
        ("", "const c = yes() ? r : m; console.log(c[j]);"),
        ("", "console.log((yes() ? r : r).y);"),
        ("", "const c = r ?? r; console.log(read(c));"),
        // (The other is of members of its own.)
        (
            "",
            "const s = Object.assign({ z: \"b\" as string | number }, m); const c = yes() ? s : r; console.log(c[j]);",
        ),
    ]);
}

#[test]
fn a_value_is_followed_through_a_let_and_its_assignments() {
    all_accepted(&[
        ("", "let c = r; c[j] = c[k]; console.log(c[j], c.z);"),
        (
            "",
            "let c = r; c = r; c = { ...r }; c[k] = c[j]; console.log(c.z);",
        ),
        ("", "let c: Rec | null = null; c = r; console.log(list(c));"),
        ("", "let c; c = r; console.log(typeof c);"),
        ("", "let c = m; c = r; console.log(list(c));"),
        // (The name is another value's from there: no part of `r`.)
        (
            "",
            "let z: string | number = 1; ({ z } = r); console.log(z);",
        ),
    ]);
    all_refused(&[
        ("", "let c = r; console.log(c.y);"),
        ("", "let c = m; c = r; console.log(c.y);"),
        ("", "let c = m; c = r; console.log(c[j]);"),
        (
            "let kept: Rec = m; const last = () => kept.y;",
            "kept = r; console.log(last());",
        ),
        (
            "const o = { v: m }; const last = () => o.v.y;",
            "o.v = r; console.log(last());",
        ),
        (
            "",
            "let y: number | undefined = 1; ({ y } = r); console.log(y);",
        ),
        ("", "let c = m; const d = (c = r); console.log(d.y);"),
    ]);
    // A `let` that `Object.assign` makes, and that is made again.
    let made = |body: &str| {
        format!(
            "{DECLARED}function f(j: string, k: string): void {{ let r = Object.assign({{ z: \"a\" as string | number }}, m); r[j] = r[k]; {body} console.log(r.z, list(m), read(m), id(yes())); }}\nconsole.log(f);\n"
        )
    };
    accepted(&made(
        "r = Object.assign({ z: \"b\" as string | number }, m); r[k] = r[j];",
    ));
    accepted(&made(
        "let c = r; r = Object.assign({ z: \"b\" as string | number }, m); c = r; c[j] = c[k]; console.log(c[j], c.z);",
    ));
    refused(&made(
        "let c = r; r = Object.assign({ z: \"b\" as string | number }, m); c = r; console.log(c.y);",
    ));
    // Not the call's value: what it holds is not known.
    refused(&made("r = { z: 1, y: 2, ...m };"));
}

#[test]
fn a_value_is_followed_through_a_pattern() {
    all_accepted(&[
        ("", "const { z } = r; console.log(z);"),
        (
            "",
            "const { z: a, ...rest } = r; console.log(a, list(rest), rest);",
        ),
        (
            "",
            "const { v: { z }, v } = { v: r }; console.log(z, v[j]);",
        ),
        (
            "const show = ({ z }: { z: string | number }): string => `${z}`;",
            "console.log(show(r));",
        ),
        (
            "function show({ v }: { v: Rec }): string { return list(v); }",
            "console.log(show({ v: r }));",
        ),
    ]);
    all_refused(&[
        ("", "const { y } = r; console.log(y);"),
        ("", "const { z, ...rest } = r; console.log(z, rest.y);"),
        ("", "const { z, ...rest } = r; console.log(z, rest[j]);"),
        ("", "const { v } = { v: r }; console.log(v.y);"),
        ("", "const { v = m } = { v: r }; console.log(v[j]);"),
        ("", "const { [\"y\" as string]: y } = r; console.log(y);"),
        (
            "function show({ y }: Rec): number { return y ?? 0; }",
            "console.log(show(r));",
        ),
        (
            "function show({ v }: { v: Rec }): number { return read(v); }",
            "console.log(show({ v: r }));",
        ),
    ]);
}

#[test]
fn a_value_is_followed_through_a_member_of_a_literal() {
    all_accepted(&[
        ("", "const o = { r }; console.log(o.r[j], o.r.z, o);"),
        (
            "",
            "const o = { p: r, n: 1 }; const { p } = o; console.log(p[j], o.n);",
        ),
        (
            "",
            "const o = { p: { q: r } }; const c = { ...o }; console.log(list(c.p.q));",
        ),
        (
            "",
            "const g = () => ({ r }); console.log(JSON.stringify(g()), g().r.z);",
        ),
        (
            "",
            "const o = { p: r }; const { ...c } = o; console.log(c.p.z);",
        ),
        (
            "interface Box { v: Rec; n?: number }",
            "const o: Box = { v: r }; console.log(list(o.v), o.n);",
        ),
    ]);
    all_refused(&[
        ("", "const o = { r }; console.log(o.r.y);"),
        ("", "const o = { r }; console.log(o[\"r\"].y);"),
        (
            "",
            "const o = { p: { q: r } }; const c = { ...o }; console.log(read(c.p.q));",
        ),
        (
            "",
            "const o = { p: r }; const key: \"p\" = \"p\"; console.log(o[key].y);",
        ),
        (
            "",
            "const o: Record<string, Rec> = { p: r }; console.log(o[k]?.y);",
        ),
        (
            "interface Box { v: Rec }",
            "const o: Box = { v: r }; console.log(o.v[j]);",
        ),
        ("", "const g = () => ({ r }); console.log(g().r.y);"),
        // Not followed: an array may give it to anyone.
        ("", "const a = [r]; console.log(a.length);"),
    ]);
}

#[test]
fn a_write_by_a_name_that_no_call_is_told_for_is_not_followed() {
    // I-2756: each is TypeScript's where it writes onto `r` itself.
    for (body, at) in [
        ("const o = { r }; o.r[j] = o.r[k];", "o.r[j]"),
        ("const { p } = { p: r }; p[j] = p[k];", "p[j]"),
    ] {
        let source = program("", body);
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [one] if one.0 == at),
            "{source}\n{found:?}"
        );
        assert!(in_pin_mode(&source).is_empty(), "{source}");
    }
}

#[test]
fn a_value_is_followed_into_methods_and_callbacks() {
    all_accepted(&[
        (
            "class C { show(v: Rec): string { return list(v); } again(v: Rec): string { return this.show(v); } }",
            "const c = new C(); console.log(c.show(r), new C().again(r));",
        ),
        (
            "class C { back<T>(v: T): T { return v; } }",
            "const c = new C().back(r); c[j] = c[k]; console.log(c[j]);",
        ),
        (
            "const tool = { show(v: Rec): string { return list(v); }, log: (v: Rec): string => typeof v };",
            "console.log(tool.show(r), tool.log(r));",
        ),
        (
            "function call(g: (v: Rec) => string): (v: Rec) => string { return g; } function run(g: (v: Rec) => string, v: Rec): string { return g(v); }",
            "console.log(run((v) => Object.keys(v).join(), r), run(list, r), call(list)(m));",
        ),
        // (A callback of no parameter reads nothing.)
        (
            "function run(g: (v: Rec) => number, v: Rec): number { return g(v); }",
            "console.log(run(() => 1, r));",
        ),
        (
            "class C { #n = 1; list(v: Rec): string { return `${this.#n}${Object.keys(v).join()}`; } }",
            "console.log(new C().list(r));",
        ),
    ]);
    all_refused(&[
        (
            "class C { show(v: Rec): number { return v.y ?? 0; } }",
            "console.log(new C().show(r));",
        ),
        // A class below overrides it, or another object has the member.
        (
            "class C { show(v: Rec): string { return list(v); } } class D extends C { show(v: Rec): string { return `${v.y}`; } }",
            "const c: C = new D(); console.log(c.show(r));",
        ),
        (
            "interface Shows { show(v: Rec): string } const o: Shows = { show: (v) => `${v.y}` };",
            "console.log(o.show(r));",
        ),
        (
            "class C { show(v: Rec): string { return `${v.y}`; } again(v: Rec): string { return this.show(v); } }",
            "console.log(new C().again(r));",
        ),
        // A member that is assigned, by its name or by a key, or whose name or
        // value is not told.
        (
            "const tool = { show: (v: Rec): string => list(v) }; tool.show = (v) => `${v.y}`;",
            "console.log(tool.show(r));",
        ),
        (
            "const tool = { show: (v: Rec): string => list(v) }; const at: keyof typeof tool = \"show\"; tool[at] = (v) => `${v.y}`;",
            "console.log(tool.show(r));",
        ),
        (
            "const reads = (v: Rec): string => `${v.y}`; const made = [reads]; const tool = { show: made[0]! };",
            "console.log(tool.show(r));",
        ),
        (
            "function run(g: (v: Rec) => number, v: Rec): number { return g(v); }",
            "console.log(run((v) => v.y ?? 0, r));",
        ),
        (
            "function run(g: (v: Rec) => number, v: Rec): number { return g(v); }",
            "console.log(run(read, r));",
        ),
        (
            "function run(g: (v: Rec) => number, v: Rec): number { g = read; return g(v); }",
            "console.log(run(() => 1, r));",
        ),
        (
            "export function run(g: (v: Rec) => number, v: Rec): number { return g(v); }",
            "console.log(run(() => 1, r));",
        ),
        (
            "class C { constructor(public v: Rec) {} }",
            "console.log(new C(r).v.y);",
        ),
        (
            "class C { back(v: Rec): Rec { return v; } }",
            "console.log(new C().back(r).y);",
        ),
    ]);
}

#[test]
fn a_key_that_a_test_leaves_a_string_reads_every_member() {
    all_accepted(&[
        ("", "if (j > \"a\") { r[k] = r[j]; console.log(r[j]); }"),
        (
            "",
            "if (j) { console.log(r[j]); } if (j.length < 5 && j !== \"zz\") { console.log(r[j]); }",
        ),
        ("", "if (j === \"zz\") { return; } console.log(r[j]);"),
        (
            "",
            "switch (j) { case \"a\": break; default: console.log(r[j]); }",
        ),
    ]);
    all_refused(&[
        ("", "if (j === \"y\") { console.log(r[j]); }"),
        ("", "switch (j) { case \"y\": console.log(r[j]); }"),
        ("", "if (j === \"y\" || j === \"q\") { console.log(r[j]); }"),
        ("", "if (j !== \"y\") { return; } console.log(r[j]);"),
        (
            "function isY(s: string): s is \"y\" { return s === \"y\"; }",
            "if (isY(j)) { console.log(r[j]); }",
        ),
    ]);
}

#[test]
fn a_written_type_that_takes_all_that_is_held_may_read_it() {
    all_accepted(&[
        ("", "const w: Wide = r; console.log(w[j], w.y);"),
        (
            "function wide(v: Wide): string { return `${v.y}`; }",
            "console.log(wide(r));",
        ),
        (
            "function back(v: Wide): Wide { return v; }",
            "console.log(back(r).y);",
        ),
    ]);
    all_refused(&[
        (
            "function thin(v: { readonly [k: string]: number }): number { return v.y ?? 0; }",
            "console.log(thin(r));",
        ),
        // (A cast is checked at run time, by its own type.)
        (
            "",
            "const w = r as { z: string | number }; console.log(w.z);",
        ),
    ]);
}

#[test]
fn a_member_that_is_this_is_no_circle_of_a_read() {
    const DECLARE: &str =
        "const m: Record<string, number> = { y: 1 };\nconst no = (): boolean => false;\n";
    // I-2698: the class whose getter is inferred, by itself or by one below it.
    for made in ["this", "{ s: this }", "new S()"] {
        for given in [
            "r[k]",
            "[r[k]][0]",
            "(no() ? r[k] : r[k])",
            "[r[k]].map((e) => e)[0]",
        ] {
            accepted(&format!(
                "{DECLARE}class S {{ n = 1; read(k: string) {{ const r = Object.assign({{ z: {made}, y: 1 }}, m); return {given}; }} get go() {{ return no() ? new S().read(\"z\") : 1; }} }}\nclass D extends S {{ get went() {{ return no() ? this.read(\"z\") : 1; }} }}\nconsole.log(typeof new D().go, typeof new D().went);\n"
            ));
        }
    }
    // What a callback gives back, through each generic that infers of it.
    for given in [
        "[r[k]].map((e) => e)[0]",
        "[r[k]].map((e) => e)[0] ?? 1",
        "[r[k]].filter((e) => typeof e === \"number\")[0]",
        "[r[k]].find((e) => typeof e === \"number\")",
        "[r[k]].flatMap((e) => [e])[0]",
        "[r[k]].slice(0)[0]",
    ] {
        accepted(&format!(
            "{DECLARE}const inner = {{ f: () => read(\"y\") }};\nfunction read(k: string) {{ const r = Object.assign({{ z: inner, y: 1 }}, m); return {given}; }}\nconsole.log(read(\"y\"), no());\n"
        ));
    }
    // A circle of TypeScript's own stays one.
    for given in [
        "[r[k]].map(() => read(\"y\"))[0]",
        "no() ? r[k] : read(\"y\").valueOf()",
    ] {
        let source = format!(
            "{DECLARE}const inner = {{ f: () => read(\"y\") }};\nfunction read(k: string) {{ const r = Object.assign({{ z: inner, y: 1 }}, m); return {given}; }}\nconsole.log(read(\"y\"), no());\n"
        );
        assert!(!found(&source).is_empty(), "{source}");
        assert!(!in_pin_mode(&source).is_empty(), "{source}");
    }
}

#[test]
fn a_type_parameter_is_inferred_from_a_type_that_a_read_adds() {
    const DECLARE: &str = "const m: Record<string, number> = { y: 6 };\n";
    // Within a generic class or function the argument is of the very type of
    // the parameter, and names the type parameter.
    for source in [
        "class List<T> { next: List<T> | undefined; readonly vs: T[] = []; find(k: string) { const r = Object.assign({ z: this, y: 1 }, m); return r[k]; } }\nfunction wrap<T>(l: List<T>, n: number): List<T> { if (n === 0) { return l; } const q = wrap(l, n - 1); const o: List<T> = q; return o; }\nconsole.log(wrap(new List<number>(), 2).vs.length);\n",
        "class Tree<T> { left: Tree<T> | number = 0; constructor(public v: T) {} me() { return this.v; } }\nfunction vals<T>(t: Tree<T>, n: number): T[] { const k: string = \"z\"; const r = Object.assign({ z: t.left }, m); console.log(typeof r[k]); const out = [t.v]; if (n > 0) { const more = vals(t, n - 1); for (const x of more) { out.push(x); } } return out; }\nconsole.log(vals(new Tree(1), 1));\n",
        "function h<T>(x: { v: T; f(): number } | number, k: string, n: number): T | undefined { const r = Object.assign({ z: x }, m); const g = r[k]; if (n === 0 || typeof g === \"number\" || g === undefined) { return undefined; } const inner: T | undefined = h(g, k, n - 1); return inner; }\nconsole.log(h({ v: \"a\", f: () => 1 }, \"z\", 1));\n",
    ] {
        accepted(&format!("{DECLARE}{source}"));
    }
}

#[test]
fn a_write_asks_for_the_type_of_no_other_name_of_the_value() {
    // `d`'s type is asked for by the write, whose function it calls.
    let program = |operator: &str| {
        format!(
            "const m: Record<string, number> = {{ q: 4, y: 6 }};\ntype V = string | number;\nfunction mk(o: V) {{ console.log(o); return Object.assign({{ z: \"a\" as V, h: 1 as V }}, m); }}\nfunction f(j: string) {{ const g = () => (c[j] {operator} 1); let c = mk(1); const d = {{ ...mk(g()) }}; console.log(c.z); c = d; return typeof c.z; }}\nconsole.log(f(\"z\"));\n"
        )
    };
    for operator in ["=", "||=", "&&=", "??="] {
        accepted(&program(operator));
    }
}

#[test]
fn what_is_around_the_call_that_makes_the_value_is_followed() {
    const KEEP: &str = "let kept: Rec = m; const last = () => kept.y;";
    const MADE: &str = "Object.assign({ z: \"a\" as string | number }, m)";
    let write = |declared: &str, made: &str, rest: &str| {
        format!(
            "{DECLARED}{KEEP}\n{declared}\nfunction f(j: string, k: string): void {{ {}; r[j] = r[k]; {rest} console.log(last(), list(m), read(m), id(yes())); }}\nconsole.log(f);\n",
            made.replace("MADE", MADE)
        )
    };
    accepted(&write("", "const r = MADE", ""));
    for (declared, made, rest) in [
        ("", "const r = (kept = MADE)", ""),
        (
            "",
            "const r = yes() ? (kept = MADE) : undefined; if (!r) { return; }",
            "",
        ),
        (
            "const o = { v: m };",
            "const r = (o.v = MADE)",
            "console.log(o.v.y);",
        ),
        (
            "",
            "let r = MADE; const d = (r = MADE)",
            "console.log(d.y);",
        ),
        ("", "let r = MADE; read(r = MADE)", ""),
        (
            "function keep<T extends Rec>(v: T): T { kept = v; return v; }",
            "const r = keep(MADE)",
            "",
        ),
        (
            "class C { v: Rec = m; keep<T extends Rec>(v: T): T { this.v = v; return v; } }",
            "const c = new C(); const r = c.keep(MADE)",
            "console.log(c.v.y);",
        ),
        (
            "const made = () => (kept = MADE);"
                .replace("MADE", MADE)
                .as_str(),
            "const r = made()",
            "",
        ),
        (
            "",
            "let i = 0; const other = MADE; let r = MADE; for (r = other; i < 1; i++) {}",
            "console.log(other.y);",
        ),
        (
            "",
            "let i = 0; const other = MADE; let r = MADE; for (; i < 1; i++, r = other) {}",
            "console.log(other.y);",
        ),
    ] {
        refused(&write(declared, made, rest));
    }
}

#[test]
fn a_reader_by_another_signature_than_a_functions_own_is_found() {
    all_refused(&[
        // A rest parameter before the argument.
        (
            "const sum = (...xs: Rec[]): number => xs[1]?.y ?? 0;",
            "console.log(sum(m, r));",
        ),
        // An interface, or a parameter's type, that says less of a generic one.
        (
            "interface Back { back(v: Rec): Rec } const o: Back = { back<T>(v: T): T { return v; } };",
            "const c = o.back(r); console.log(c[j]);",
        ),
        (
            "function run(g: (v: Rec) => Rec, v: Rec, p: string): number { const c = g(v); return c[p] ?? 0; }",
            "console.log(run(id, r, j));",
        ),
        // A type of more signatures, or of a type parameter that is given on.
        (
            "interface W { readonly [k: string]: string | number; readonly [n: number]: number }",
            "const w: W = r; console.log(w[0]);",
        ),
        (
            "interface W { readonly [k: string]: string | number; readonly [n: `y${string}`]: number }",
            "const w: W = r; console.log(w[\"y\"]);",
        ),
        (
            "function g<T extends Wide>(v: T): T { return v; }",
            "console.log(g(r).y);",
        ),
        (
            "function g<T extends Wide>(v: T): { v: T } { return { v }; }",
            "console.log(g(r).v.y);",
        ),
    ]);
    // A text of a key that a test leaves a literal reads what a key wrote
    // (`texts_of_keys.rs`).
    all_accepted(&[
        ("", "if (j === \"y\") { console.log(r[`${j}`]); }"),
        (
            "",
            "const at = (n: number) => { if (n === 1) { console.log(r[`${n}`]); } }; at(1);",
        ),
    ]);
    accepted(
        &program(
            "function g<T extends Wide>(v: T): string { return `${v.y}`; }",
            "console.log(r[`${j}`]);",
        )
        .replace("console.log(r[`", "console.log(g, r[`"),
    );
}

#[test]
fn a_text_of_a_key_reads_what_a_key_wrote_past_any_test() {
    all_accepted(&[
        (
            "",
            "for (let n: number = 0; n < 3; n++) { console.log(typeof r[`k${n}`]); }",
        ),
        (
            "",
            "let n: number = 1; n = 2; if (n > 0) { console.log(typeof r[`k${n}`]); }",
        ),
        (
            "",
            "const at = (n: number) => { if (n === 1) { return; } console.log(typeof r[`k${n}`]); }; at(2);",
        ),
        (
            "",
            "const at = (n: number) => { switch (n) { case 1: break; default: console.log(typeof r[`k${n}`]); } }; at(2);",
        ),
        (
            "",
            "const at = (i: string, o: string) => { if (i === o) { console.log(i); } console.log(typeof r[`k${i}`]); }; at(\"a\", \"b\");",
        ),
        (
            "",
            "const at = (n: number) => { switch (n) { case 1: console.log(r[`${n}`]); } }; at(1);",
        ),
        (
            "",
            "const at = (i: string) => { if (i === \"y\") { console.log(r[`${i}`]); } }; at(\"y\");",
        ),
    ]);
}

#[test]
fn a_function_of_a_type_parameter_makes_a_value_for_each_call() {
    const MAKE: &str = "function make<T>(x: T) { const s = Object.assign({ z: \"a\" as string | number }, m); console.log(typeof x); return s; }";
    const ONTO: &str = "function make<T>(x: T) { const b = { z: \"a\" as string | number }; const s = Object.assign(b, m); console.log(typeof x); return s; }";
    all_accepted(&[
        (
            MAKE,
            "const c = make(1); c[j] = c[k]; console.log(c[j], c.z);",
        ),
        (
            "const make = <T>(x: T) => { console.log(x); return Object.assign({ z: \"a\" as string | number }, m); };",
            "const c = make(1); c[j] = c[k]; console.log(c[j], c.z);",
        ),
    ]);
    // Onto a literal of a name, whose own use in the call is no other reader.
    all_accepted(&[
        (
            ONTO,
            "const c = make(1); c[j] = c[k]; console.log(c[j], c.z);",
        ),
        (
            "const b = { z: \"a\" as string | number }; const s = Object.assign(b, m); const make = <T>(x: T) => { console.log(x); return s; };",
            "const c = make(1); c[j] = c[k]; console.log(c[j], c.z);",
        ),
    ]);
    for (declared, body) in [
        (
            ONTO,
            "const c = make(1); c[j] = c[k]; console.log(c.y + 1);",
        ),
        // (A second call onto the literal reads it by another type.)
        (
            "let kept: () => number = () => 0; function make<T>(x: T) { const b = { z: \"a\" as string | number }; const s = Object.assign(b, m); const o = Object.assign(b, m); console.log(x); kept = () => o.y; return s; }",
            "const c = make(1); c[j] = c[k]; console.log(kept() + 1);",
        ),
    ] {
        let source = program(declared, body);
        let refused = "Type 'string | number' is not assignable to type 'number'.";
        assert_eq!(
            found(&source),
            [("c[j]".to_string(), refused.to_string())],
            "{source}"
        );
        assert!(in_pin_mode(&source).is_empty(), "{source}");
    }
    // (Two calls may give two types: neither is read by the other's.)
    let source = program(
        MAKE,
        "const c = make(1); const d = make(2); const e = yes() ? c : d; e[j] = e[k];",
    );
    assert!(found(&source).iter().any(|one| one.0 == "e[j]"), "{source}");
}

#[test]
fn a_function_that_a_key_makes_a_member_is_no_known_one() {
    const TOOL: &str = "type F = (v: Rec) => string; const reads: F = (v) => `${v.y}`; const at: string = \"show\";";
    let shown = "console.log(tool.show(r));";
    for declared in [
        "const t: Record<string, F> = {}; t[at] = reads; const tool = { show: (v: Rec): string => list(v), ...t };",
        "const t: Record<string, F> = {}; t[at] = reads; const tool = { show: (v: Rec): string => list(v) }; Object.assign(tool, t);",
        "const tool = { show: (v: Rec): string => list(v), ...Object.fromEntries([[\"show\", reads]]) };",
    ] {
        refused(&program(&format!("{TOOL} {declared}"), shown));
    }
    // A key that writes no function.
    accepted(&program(
        "const tool = { show: (v: Rec): string => list(v) }; const counts: Rec = {}; counts[\"a\" as string] = 1; const xs: string[] = []; xs[0] = \"b\";",
        shown,
    ));
    // A function expression that calls itself by its own name.
    refused(&program(
        "type G = (v: Rec) => number; const run = function again(g: G, v: Rec, n: number): number { return n > 0 ? again(read, v, 0) : g(v); };",
        "console.log(run((v) => Object.keys(v).length, r, 1));",
    ));
}

#[test]
fn what_is_known_of_a_name_does_not_depend_on_the_order() {
    // The first asks for the members of the name while the type of `q` is
    // being inferred.
    let first = "function f1(j: string, k: string) { const a = Object.assign({ z: \"a\" as string | number }, m); const g = () => (a[j] ||= 1); const q = idx({ ...m }, g()); q[k] = 1; new C().show(a); }";
    let second = "function f2(j: string, k: string) { const b = Object.assign({ z: \"a\" as string | number }, m); b[j] = b[k]!; new C().show(b); }";
    for (one, other) in [(first, second), (second, first)] {
        accepted(&format!(
            "const m: Record<string, number> = {{ q: 4 }};\nfunction idx<T>(v: T, o: number | string): T {{ console.log(o); return v; }}\nclass C {{ show(v: Record<string, number>): number {{ return Object.keys(v).length; }} }}\n{one}\n{other}\nconsole.log(f1, f2);\n"
        ));
    }
}

#[test]
fn what_one_value_costs_is_no_part_of_another() {
    // `pass` is read for both; the steps of the first value end in it, or near.
    let small = "function f2(j: string, k: string): void { const b = Object.assign({ z: \"a\" as string | number }, m); b[j] = b[k]; console.log(pass(b).z); }";
    for count in [2_600, 5_000, 7_300, 7_500, 7_700] {
        let steps = "t = t + 1; ".repeat(count);
        let large = format!(
            "function f1(j: string, k: string): void {{ const a = Object.assign({{ z: \"a\" as string | number }}, m); let t = 0; {steps} console.log(t, typeof pass(a)); a[j] = a[k]; }}"
        );
        let errors = |one: &str, other: &str| {
            let source = format!(
                "const m: Record<string, number> = {{ q: 4 }};\nfunction pass<T>(v: T) {{ let t = 0; {} console.log(t); return v; }}\n{one}\n{other}\nconsole.log(f1, f2);\n",
                "t = t + 1; ".repeat(400)
            );
            let mut errors = found(&source);
            errors.sort();
            errors
        };
        let first = errors(&large, small);
        assert_eq!(first, errors(small, &large), "{count}");
        assert!(
            first.iter().all(|one| one.0 == "a[j]"),
            "{count}: {first:?}"
        );
    }
}

#[test]
fn a_target_in_parentheses_is_typescripts() {
    const UNION: &str = "Type 'string | number' is not assignable to type 'number'.";
    let program = |body: &str| {
        format!(
            "function f(xs: number[], i: number, j: number, u: string | number): void {{ const r = Object.assign({{ 5: true as string | boolean | number }}, xs); {body} console.log(r, i, j, u); }}\nconsole.log(f);\n"
        )
    };
    // I-2699.
    for target in ["(r[j])", "((r[j]))"] {
        for operator in ["=", "&&=", "||=", "??="] {
            let source = program(&format!("{target} {operator} [r[i]!, u][1]!;"));
            let found = found(&source);
            assert!(
                matches!(found.as_slice(), [one] if one.1 == UNION && one.0.contains("r[j]")),
                "{source}\n{found:?}"
            );
            assert_eq!(in_pin_mode(&source), ["TS2322"], "{source}");
        }
        accepted(&program(&format!("{target} = r[i]!; {target} = 1;")));
    }
}

#[test]
fn a_value_is_followed_in_bounded_time() {
    // Names, lets, choices, calls and methods, each of the one before it.
    let time = |count: usize| {
        let mut body = String::from("let c0 = r; ");
        for at in 0..count {
            let next = at + 1;
            write!(
                body,
                "let c{next} = yes() ? id(c{at}) : c{at}; c{next} = c{at}; c{at}[j] = c{at}[k]; const {{ v: p{at} }} = {{ v: c{at} }}; if (j > \"{at}\") {{ console.log(o.show(p{at}), new C().show(c{next}), list(c{at})); }} "
            )
            .unwrap();
        }
        let source = program(
            "class C { show(v: Rec): string { return this.again(v); } again(v: Rec): string { return list(v); } } const o = { show: (v: Rec): string => list(v) };",
            &body,
        );
        let start = Instant::now();
        // (Past the steps of one value the write is refused, as before.)
        let errors = found(&source);
        assert!(
            errors
                .iter()
                .all(|one| one.1.starts_with("Type 'string | number'"))
        );
        start.elapsed()
    };
    time(5);
    let (small, large) = (time(30), time(120));
    assert!(
        large < small * 20 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
    // Many classes that have the method that many calls run.
    let time = |count: usize| {
        let mut declared = String::from("interface Shows { show(v: Rec): string }\n");
        for at in 0..count {
            writeln!(
                declared,
                "class C{at} implements Shows {{ show(v: Rec): string {{ return list(v); }} }}"
            )
            .unwrap();
        }
        let calls = "console.log(o.show(r)); ".repeat(count);
        let source = program(&declared, &format!("const o: Shows = new C0(); {calls}"));
        let start = Instant::now();
        found(&source);
        start.elapsed()
    };
    let (small, large) = (time(100), time(400));
    assert!(
        large < small * 20 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
    // Many reads by one key that many tests name.
    let time = |count: usize| {
        let mut body = String::new();
        for at in 0..count {
            write!(
                body,
                "if (j === \"{at}x\") {{ console.log({at}); }} console.log(r[j]); "
            )
            .unwrap();
        }
        let source = program("", &body);
        let start = Instant::now();
        found(&source);
        start.elapsed()
    };
    let (small, large) = (time(100), time(400));
    assert!(
        large < small * 20 + Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
    // Many functions that are given the value, and give it to the next.
    let mut declared = String::from("function g0(v: Rec): string { return list(v); }\n");
    for at in 0..300 {
        writeln!(
            declared,
            "function g{}(v: Rec): string {{ return g{at}(v) + g{at}(v); }}",
            at + 1
        )
        .unwrap();
    }
    let start = Instant::now();
    accepted(&program(&declared, "console.log(g300(r));"));
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_parameter_of_the_values_own_type_is_followed_as_one_of_none_written() {
    all_accepted(&[
        // I-2818.
        (
            "",
            "const get = (v: typeof r, p: string) => v[p]; console.log(get(r, j));",
        ),
        (
            "",
            "const size = (v: typeof r) => Object.keys(v).length; console.log(size(r), size);",
        ),
        (
            "",
            "const get = (v: typeof r, p: string): string => `${v.z}${v[\"z\"]}${String(v[`x${p}`])}`; console.log(get(r, j));",
        ),
        // It may be missing, and may have a default.
        (
            "",
            "const get = (v?: typeof r) => (v ? String(v[j]) : \"-\"); console.log(get(r), get());",
        ),
        (
            "",
            "const get = (v: typeof r | null) => v?.[j]; console.log(get(r), get(null));",
        ),
        (
            "",
            "const get = (v: typeof r = Object.assign({ z: 1 as string | number }, m)) => v[j]; console.log(get(r), get());",
        ),
        // By a name, and by a function that makes one.
        (
            "",
            "type R = typeof r; const get = (v: R, p: string) => v[p]; console.log(get(r, j));",
        ),
        (
            "const make = () => Object.assign({ z: \"a\" as string | number }, m); const get = (v: ReturnType<typeof make>, p: string) => v[p];",
            "const s = make(); s[j] = s[k]; console.log(get(s, j));",
        ),
        // A member of a value of such a type, and that member's own type.
        (
            "",
            "const o = { r, n: 1 }; const get = (v: typeof o) => v.r[j]; console.log(get(o));",
        ),
        (
            "",
            "const o = { r }; const get = (v: typeof o.r) => v[j]; console.log(get(o.r));",
        ),
        // On to another function, a variable, and what a function returns.
        (
            "",
            "const last = (w: typeof r) => w[j]; const get = (v: typeof r) => last(v); console.log(get(r));",
        ),
        ("", "const c: typeof r = r; console.log(c[j], c.z);"),
        (
            "",
            "let c: typeof r | undefined; c = r; console.log(c[j], c.z);",
        ),
        (
            "",
            "const get = (v: typeof r): typeof r => v; const own = (): typeof r => r; console.log(get(r)[j], own()[j]);",
        ),
        // A type that names it holds no value.
        ("", "type R = typeof r; const a = m as R; console.log(a);"),
        ("", "const at: keyof typeof r = \"z\"; console.log(at);"),
    ]);
    all_refused(&[
        // By the signature.
        ("", "const get = (v: typeof r) => v.y; console.log(get(r));"),
        (
            "",
            "const get = (v: typeof r) => v[\"y\"]; console.log(get(r));",
        ),
        (
            "",
            "const get = (v: typeof r) => { const w: Rec = v; return w.y; }; console.log(get(r));",
        ),
        (
            "",
            "const get = ({ y }: typeof r) => y; console.log(get(r));",
        ),
        ("", "const c: typeof r = r; console.log(c.y);"),
        (
            "",
            "const get = (v: typeof r): Rec => v; console.log(get(r).y);",
        ),
        (
            "",
            "const o = { r }; const get = (v: typeof o) => v.r.y; console.log(get(o));",
        ),
        // The type of another value, or of what is made of this one's.
        (
            "const other = Object.assign({ z: 1 as string | number, y: 1 }, m);",
            "const get = (v: Pick<typeof r, string>) => v[j]; console.log(get(r), other);",
        ),
        (
            "",
            "const get = (v: Readonly<typeof r>) => v.y; console.log(get(r));",
        ),
    ]);
}

#[test]
fn a_function_is_read_by_the_type_of_its_name() {
    all_accepted(&[
        // A function of a written result whose name has a type of the members alone.
        (
            "type Z = { z: string | number };",
            "const own: () => Z = (): Z => r; console.log(own().z);",
        ),
        (
            "",
            "const own: () => { z: string | number } = function (): { z: string | number } { return r; }; const e = own(); console.log(e.z);",
        ),
        (
            "type Z = { z: string | number };",
            "const own: () => { r: Z } = (): { r: Z } => ({ r }); console.log(own().r.z);",
        ),
    ]);
    all_refused(&[
        // A function whose name has another written type is called by that.
        (
            "",
            "const own: () => Rec = (): typeof r => r; console.log(own()[\"\" + j]);",
        ),
        (
            "",
            "const own: () => Rec = function (): typeof r { return r; }; console.log(own().y);",
        ),
        (
            "type Own = () => Rec;",
            "const own: Own = (): typeof r => r; const o = { c: own() }; console.log(o.c.y);",
        ),
        (
            "",
            "const get = (v: typeof r) => { const own: () => Rec = (): typeof r => v; return own().y; }; console.log(get(r));",
        ),
        (
            "",
            "const get: (v: typeof r) => Rec = (v): typeof r => v; console.log(get(r).y);",
        ),
    ]);
}

#[test]
fn a_written_type_that_may_not_be_asked_for_yet_is_told_by_the_next_check() {
    // `v` is of what `made` returns, which is being inferred where the write is
    // checked.
    let source = |read: &str| {
        format!(
            "{DECLARED}function made(j: string, k: string) {{ const r = Object.assign({{ z: \"a\" as string | number }}, m); const later = (): string => show(r, k); return (r[j] = r[k], later(), r); }}
function show(v: ReturnType<typeof made>, p: string): string {{ return String({read}); }}
console.log(show(made(\"q\", \"z\"), \"q\"), list(m), read(m), id(yes()));
"
        )
    };
    accepted(&source("v[p]"));
    refused(&source("v.y"));
}

#[test]
fn a_typeof_of_what_a_call_being_resolved_gives_is_not_asked_for_yet() {
    // The write is checked where the call infers `U`; `typeof u` is of `U`.
    let calls = [
        (
            "function two<T, U>(t: T, a: (e: T) => U, b: (u: U) => string): string { return b(a(t)); }",
            "two(o1, (e) => (r[j] = r[k], e), (u) => { BODY })",
        ),
        (
            "function one<T, U>(o: { t: T; a: (e: T) => U; b: (u: U) => string }): string { return o.b(o.a(o.t)); }",
            "one({ t: o1, a: (e) => (r[j] = r[k], e), b: (u) => { BODY } })",
        ),
    ];
    for (declared, call) in calls {
        let of = |body: &str| {
            let call = call.replace("BODY", body);
            format!("const o1: object = {{ n: 1 }}; console.log({call});")
        };
        let given = "const g = (v: typeof u) => 1; return String(g(r)) + String(g(u));";
        accepted(&program(declared, &of(given)));
        let held = "const s: typeof u = r; return String(s === u);";
        accepted(&program(declared, &of(held)));
        // A member's type is asked for no sooner.
        for member in [
            "interface Q { p: typeof u } const g = (v: Q) => 1; return String(g({ p: r })) + String(g({ p: u }));",
            "interface P { p: typeof u } interface Q extends P { n: number } const g = (v: Q) => 1; return String(g({ p: r, n: 1 }));",
            "interface A { p: object } interface B { p: typeof u } const g = (v: A | B) => 1; return String(g({ p: r })) + String(g({ p: u }));",
            "const g = (v: { p: object } | { p: typeof u } | null) => 1; return String(g({ p: r })) + String(g({ p: u }));",
            "interface Q { p: { q: typeof u } } const s: Q = { p: { q: r } }; return String(s.p.q === u);",
        ] {
            accepted(&program(declared, &of(member)));
        }
        // By the signature: the write of the call is an error, as the first is.
        let source = program(
            declared,
            &of("const g = (v: typeof r) => v.y; return String(g(r)) + String(u);"),
        );
        let found = found(&source);
        assert_eq!(found.len(), 2, "{source}\n{found:?}");
        assert!(found.iter().all(|(at, _)| at == "r[j]"), "{found:?}");
    }
}

#[test]
fn written_types_that_name_the_next_function_are_told_one_by_one() {
    // Each `h` is given a value whose own type asks for the next function's, itself
    // or by a member.
    for (written, given) in [
        ("NEXT", "t"),
        ("{ p: NEXT }", "{ p: t }"),
        ("{ p: object; z?: number } | { p: NEXT }", "{ p: t }"),
    ] {
        let mut source = String::from(DECLARED);
        for at in 0..150 {
            let next = at + 1;
            let written = written.replace("NEXT", &format!("ReturnType<typeof g{next}>"));
            writeln!(
                source,
                "function g{at}(j: string, k: string) {{ const t = Object.assign({{ z: \"a\" as string | number }}, m); const later = () => h{at}({given}); return (t[j] = t[k], {{}} as object); }}
interface Q{at} {{ v: {written} }}
function h{at}(v: Q{at}[\"v\"]): number {{ return Object.keys(v).length; }}"
            )
            .unwrap();
        }
        source.push_str("function g150() { return {} as object; }\nconsole.log(g0(\"q\", \"z\"), list(m), read(m), id(yes()));\n");
        let start = Instant::now();
        accepted(&source);
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
