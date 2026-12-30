//! What a text of a key, `` r[`x${i}`] ``, reads of the value of an
//! `Object.assign` with a `Record` (PRF-281, row `object-assign-record-source`,
//! O-596; I-2757, I-2758, D-1666): what a `string` key reads where a write by a
//! key may have put that there, and TypeScript's type elsewhere. TypeScript
//! accepts each program here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};

const FILE: FileId = FileId(4);

/// The text that each error of `source` is at, with its message.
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

/// That TypeScript accepts `source`.
fn accepted_by_typescript(source: &str) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let found = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    assert!(found.is_empty(), "{source}\n{found:?}");
}

/// A program of `declared` and a function of `body`, with an `r` that holds a
/// `string` at `z` and is a `Record<string, number>`.
fn program(declared: &str, body: &str) -> String {
    format!(
        "type Rec = Record<string, number>;
const m: Rec = {{ q: 4, y: 6 }};
const yes = (): boolean => true;
const make = () => Object.assign({{ z: \"a\" as string | number }}, m);
function id<T>(v: T): T {{ return v; }}
{declared}
function f(j: string, k: string, i: string, h: string, n: number): void {{ const r = Object.assign({{ z: \"a\" as string | number }}, m); {body} }}
console.log(f, id(make()), yes());
"
    )
}

/// That the text's read in each of `bodies`, `` r[`x${i}`] `` or the one that `NUM`
/// marks as `const v: number = …`, is a `number`.
fn all_numbers(bodies: &[&str]) {
    for body in bodies {
        let source = program("", body);
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
    }
}

/// That each `const v: number = …;` of `bodies` is an error, and nothing else.
fn all_wider(bodies: &[&str]) {
    for body in bodies {
        let source = program("", body);
        assert_eq!(
            found(&source),
            [(
                "v".to_string(),
                "Type 'string | number' is not assignable to type 'number'.".to_string()
            )],
            "{source}"
        );
        accepted_by_typescript(&source);
        // As a value of the type that it is, it is accepted.
        let source = source.replace("const v: number =", "const v: string | number =");
        assert_eq!(found(&source), [], "{source}");
    }
}

#[test]
fn a_text_of_a_key_reads_what_another_key_may_have_written() {
    all_wider(&[
        // I-2757.
        "r[j] = r[k]; const v: number = r[`x${i}`]; console.log(v);",
        "r[j] = r[k]; const v: number = r[`x${n}`]; console.log(v);",
        "r[j] = r[k]; const v: number = r[(`${n}x${i}`)]; console.log(v);",
        // I-2758: what a test of a constant, a guard or a literal leaves.
        "r[j] = r[k]; const c = \"y\"; if (i === c) { const v: number = r[`${i}`]; console.log(v); }",
        "r[j] = r[k]; const isY = (s: string): s is \"y\" => s === \"y\"; if (isY(i)) { const v: number = r[`${i}`]; console.log(v); }",
        "r[j] = r[k]; if (i === \"y\") { const v: number = r[`${i}`]; console.log(v); }",
        "r[j] = r[k]; const c = \"y\"; const v: number = r[`${c}`]; console.log(v);",
        "r[j] = r[k]; const v: number = r[`${id(\"y\")}`]; console.log(v);",
        // Each form of a write.
        "r[j] ||= r[k]; const v: number = r[`x${i}`]; console.log(v);",
        "[r[j], r[k]] = [r[k], r[j]]; const v: number = r[`x${i}`]; console.log(v);",
        "for (r[j] of [r[k]]) { console.log(1); } const v: number = r[`x${i}`]; console.log(v);",
        "const t = r[k]; r[j] = t; const v: number = r[`x${i}`]; console.log(v);",
        // By another text, and by a text of a text.
        "r[`${h}1`] = r[k]; const v: number = r[`x${i}`]; console.log(v);",
        "r[`w${h}`] = r[k]; r[`x${i}`] = r[`w${i}`]; const v: number = r[`x${h}`]; console.log(v);",
        "r[\"x\" + j] = r[k]; const v: number = r[`x${i}`]; console.log(v);",
    ]);
}

#[test]
fn a_numbers_text_may_be_another_keys_by_each_of_its_ends() {
    all_wider(&[
        // `NaN`, `Infinity` and `-1` are numbers' too.
        "r[\"N\" + j] = r[k]; const v: number = r[`${n}`]; console.log(v);",
        "r[\"I\" + j] = r[k]; const v: number = r[`${n}`]; console.log(v);",
        "r[\"-\" + j] = r[k]; const v: number = r[`${n}`]; console.log(v);",
        "r[\"1\" + j] = r[k]; const v: number = r[`${n}`]; console.log(v);",
        "r[`${j}N`] = r[k]; const v: number = r[`${n}`]; console.log(v);",
        "r[`${j}y`] = r[k]; const v: number = r[`${n}`]; console.log(v);",
        // `undefined` is what a variable of no value gives.
        "const g = (u?: number): void => { r[`${u}`] = r[k]; }; g(); const v: number = r[`undef${i}`]; console.log(v);",
        "let u: number; const g = (): void => { r[`${u}`] = r[k]; }; g(); u = 1; const v: number = r[`undef${i}`]; console.log(v, u);",
    ]);
    all_numbers(&[
        "r[`${j}z`] = r[k]; const v: number = r[`${n}`]; console.log(v);",
        "const g = (u: number): void => { r[`${u}`] = r[k]; }; g(1); const v: number = r[`undef${i}`]; console.log(v);",
        "let u = 1; const g = (): void => { r[`${u}`] = r[k]; }; g(); u = 2; const v: number = r[`undef${i}`]; console.log(v, u);",
        "let u: number; u = 1; r[`${u}`] = r[k]; const v: number = r[`undef${i}`]; console.log(v);",
        "for (const u of [1, 2]) { r[`${u}`] = r[k]; } const v: number = r[`undef${i}`]; console.log(v);",
    ]);
}

#[test]
fn the_default_of_a_place_in_a_pattern_is_written_too() {
    all_wider(&[
        "({ a: r[j] = r[k] } = {} as { a?: number }); const v: number = r[`x${i}`]; console.log(v);",
        "[r[j] = r[k]] = [] as number[]; const v: number = r[`x${i}`]; console.log(v);",
        "[[r[j] = r[k]]] = [[] as number[]]; const v: number = r[`x${i}`]; console.log(v);",
        "for ([r[j] = r[k]] of [[] as number[]]) { console.log(1); } const v: number = r[`x${i}`]; console.log(v);",
        "const t = r[k]; [r[j] = t] = [] as number[]; const v: number = r[`x${i}`]; console.log(v);",
    ]);
    all_numbers(&[
        "[r[j] = 1] = [2]; const v: number = r[`x${i}`]; console.log(v);",
        "[r[`x${j}`] = r[`x${h}`]] = [2]; const v: number = r[`x${i}`]; console.log(v);",
    ]);
}

#[test]
fn a_write_that_runs_before_a_read_that_the_text_has_first_is_found() {
    for body in [
        "const { a = r[`x${i}`] * 2 } = ((): { a?: number } => { r[j] = r[k]; return {}; })(); console.log(a);",
        "const [a = r[`x${i}`] * 2] = [(r[j] = r[k], undefined)] as [number | undefined]; console.log(a);",
        "const { b: { a = r[`x${i}`] * 2 } = (r[j] = r[k], {} as { a?: number }) } = {} as { b?: { a?: number } }; console.log(a);",
        "let a: number; [a = r[`x${i}`] * 2] = [1, 2].filter((e) => { r[j] = r[k]; return e > 5; }); console.log(a);",
        "switch (n) { default: console.log(r[`x${i}`] * 2); break; case (r[j] = r[k], 5): console.log(1); }",
    ] {
        let source = program("", body);
        assert!(
            matches!(found(&source).as_slice(), [one] if one.0 == "r[`x${i}`]" && one.1.starts_with("The left-hand side of an arithmetic")),
            "{source}\n{:?}",
            found(&source)
        );
        accepted_by_typescript(&source);
    }
    all_numbers(&[
        // What the value of a pattern reads is before its defaults.
        "const [a = (r[j] = r[k], 1)] = [r[`x${i}`]]; const v: number = 1; console.log(a, v);",
        "switch (n) { case r[`x${i}`] * 2: break; default: r[j] = r[k]; } const v: number = 1; console.log(v);",
        // A `let` that nothing assigns again holds one value.
        "let p = make(); const v: number = p[`x${i}`]; p[j] = p[k]; console.log(v);",
    ]);
    all_wider(&[
        "let p = make(); const g = () => { p[j] = p[k]; }; g(); const v: number = p[`x${i}`]; p = make(); console.log(v);",
    ]);
}

#[test]
fn what_a_call_tells_of_a_key_is_asked_again_once_it_is_checked() {
    // The read of `q` asks who reads `r`, before the check of the call that is
    // given the key of its write.
    let size = "const size = (s: string) => s.length;";
    let two = "const r = Object.assign({ z: \"a\" as string | number }, m); const q = make();";
    let reads = "function f0(a: string): number { return q[`x${a}`] * 2; }";
    let writes = "const f2 = (a: string) => r[a]; function f1(a: string, n: number) { const c = f2(a); r[a] = c; return n; }";
    for (declared, body) in [
        (
            size.to_string(),
            "const q = make(); for (const e of [1]) { console.log(q[`x${i}`] * 2); const l = size(j); r[j] = r[k]; console.log(l, e); }",
        ),
        (
            format!("{two} {reads} {writes} console.log(f0(\"1\"), f1(\"z\", 1));"),
            "",
        ),
        (
            format!("{two} {writes} {reads} console.log(f0(\"1\"), f1(\"z\", 1));"),
            "",
        ),
        // (One that is called after the write and has two `return`s tests nothing.)
        (
            "function size(s: string, n: number) { if (n > 0) { return 1; } return s.length; }"
                .to_string(),
            "for (const e of [1]) { r[j] = r[k]; console.log(size(j, n), e); }",
        ),
        (
            "const text = (s: string) => `${s}`;".to_string(),
            "for (const e of [1]) { r[j] = r[k]; console.log(text(j), e); }",
        ),
        // One of a `boolean` is asked what it tells, where nothing hangs on it.
        (
            size.to_string(),
            "for (const e of [1]) { r[j] = r[k]; console.log(size(j), e); }",
        ),
        (
            "const r = make(); const is = (s: string) => s.startsWith(\"x\");
function lab(s: string): string { r[`w${s}`] = r[`x${s}`]; return String(r[`w${s}`]); }
function put(j: string, k: string): void { if (is(j)) { r[j] = r[k]; } } console.log(lab(\"1\"), put(\"x1\", \"z\"));"
                .to_string(),
            "",
        ),
    ] {
        let source = program(&declared, body);
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
    }
}

#[test]
fn a_write_is_found_through_each_name_of_the_value() {
    all_wider(&[
        "r[j] = r[k]; const c = r; const v: number = c[`x${i}`]; console.log(v);",
        "const c = r; c[j] = c[k]; const v: number = r[`x${i}`]; console.log(v);",
        "r[j] = r[k]; const c = { ...r }; const v: number = c[`x${i}`]; console.log(v);",
        "r[j] = r[k]; const v: number = id(r)[`x${i}`]; console.log(v);",
        "let q = make(); const c = q; q = make(); q[j] = q[k]; const v: number = c[`x${i}`]; console.log(v, r);",
        "const all = () => r; const q = { ...r }; const c = q; q[j] = q[k]; const v: number = c[`x${i}`]; console.log(v, all().z);",
        "r[j] = r[k]; const v: number = (yes() ? r : { ...r })[`x${i}`]; console.log(v);",
        "r[j] = r[k]; const o = { r }; const v: number = o.r[`x${i}`]; console.log(v);",
        // Before the write by the text, and after it as the program runs.
        "const g = () => { const v: number = r[`x${i}`]; console.log(v); }; r[j] = r[k]; g();",
        "for (const e of [1, 2]) { const v: number = r[`x${i}`]; r[j] = r[k]; console.log(v, e); }",
        "const c = { m(): void { const v: number = r[`x${i}`]; console.log(v); } }; r[j] = r[k]; c.m();",
    ]);
}

#[test]
fn a_text_of_a_key_is_typescripts_where_no_write_has_put_more_there() {
    all_numbers(&[
        "const v: number = r[`x${i}`]; console.log(v, j, k);",
        "r[j] = 1; const v: number = r[`x${i}`]; console.log(v);",
        // What TypeScript has no error of.
        "r[j] = m[k]; const v: number = r[`x${i}`]; console.log(v);",
        "const q = Object.assign({ w: 1 }, m); r[j] = q[k]; const v: number = r[`x${i}`]; console.log(v);",
        // A value that a test tells, before its place in the text too.
        "if (typeof r[k] === \"number\") { r[j] = r[k]; } const v: number = r[`x${i}`]; console.log(v);",
        "const t = r[k]; if (typeof t === \"number\") { r[j] = t; } const v: number = r[`x${i}`]; console.log(v);",
        "for (const e of [1, 2]) { const v: number = r[`x${i}`]; const t = r[k]; if (typeof t === \"number\") { r[j] = t; } console.log(v, e); }",
        // A read by a text alone.
        "r[`x${i}`] = r[`x${h}`]; const v: number = r[`x${i}`]; console.log(v);",
        "r[`x${i}`] = r[`y${h}`]; r[`y${i}`] = r[`x${h}`]; const v: number = r[`x${i}`]; console.log(v);",
        "const t = r[`x${i}`]; r[`x${i}`] = r[`x${h}`]; r[`x${h}`] = t; const v: number = r[`x${i}`]; console.log(v);",
        // A key that is another.
        "r[\"y\" + j] = r[k]; const v: number = r[`x${i}`]; console.log(v);",
        "r[`y${j}`] = r[k]; const v: number = r[`x${i}`]; console.log(v);",
        "r[j + \"1\"] = r[k]; const v: number = r[`${i}2`]; console.log(v);",
        // A write that is done after it.
        "const v: number = r[`x${i}`]; r[j] = r[k]; console.log(v);",
        "const v: number = id(yes() ? r : { ...r })[`x${i}`]; r[j] = r[k]; console.log(v);",
        "const v: number = r[`x${i}`]; const g = (s: string) => { r[s] = r[k]; }; g(j); console.log(v);",
        // A number's text.
        "r[\"x\" + j] = r[k]; const v: number = r[`${n}1`]; console.log(v);",
        // A function that gives its argument back.
        "r[`x${i}`] = id(r[`x${h}`]); const v: number = r[`x${i}`]; console.log(v);",
        "for (const e of [1, 2]) { const q = make(); const v: number = q[`x${i}`]; q[j] = q[k]; console.log(v, e); }",
        // Onto another value.
        "const c = { ...r }; c[j] = c[k]; const v: number = r[`x${i}`]; console.log(v);",
        "const q = make(); q[j] = q[k]; const v: number = r[`x${i}`]; console.log(v);",
        "const p = make(); const q = make(); q[j] = q[k]; const v: number = p[`x${i}`]; console.log(v, r);",
        "const q = Object.assign({ w: 1 }, m); r[j] = q[`x${i}`]; const v: number = r[`x${i}`]; console.log(v);",
        // An operator that makes what it writes of what is there.
        "r[`x${i}`] += 1; r[`x${i}`]++; const v: number = r[`x${i}`]; console.log(v);",
    ]);
}

#[test]
fn a_text_of_a_key_is_written_what_a_key_reads() {
    for body in [
        "r[`x${i}`] = r[k]; console.log(r[`x${h}`]);",
        "r[j] = r[k]; r[`x${i}`] = r[`x${h}`]; console.log(r[`x${i}`]);",
        "r[j] = r[k]; [r[`x${i}`], r[`x${h}`]] = [r[`x${h}`], r[`x${i}`]];",
        "r[j] = r[k]; r[`x${i}`] ||= r[k]; r[`x${i}`] += 1; r[`x${i}`]++;",
    ] {
        let source = program("", body);
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
    }
    // What TypeScript rejects is no such value.
    for body in [
        "r[j] = r[k]; r[`x${i}`] = \"s\";",
        "r[j] = r[k]; const u = \"s\" as string | number; r[`x${i}`] = u;",
    ] {
        let source = program("", body);
        assert!(
            matches!(found(&source).as_slice(), [one] if one.0 == "r[`x${i}`]"),
            "{source}\n{:?}",
            found(&source)
        );
    }
    // Where someone reads the value by its signature, nothing is written so.
    for body in [
        "r[`x${i}`] = r[k]; console.log(r.y);",
        "const c: Rec = r; r[`x${i}`] = r[k]; console.log(c.x1);",
    ] {
        let source = program("", body);
        assert_eq!(
            found(&source),
            [(
                "r[`x${i}`]".to_string(),
                "Type 'string | number' is not assignable to type 'number'.".to_string()
            )],
            "{source}"
        );
        accepted_by_typescript(&source);
    }
}

#[test]
fn a_read_by_a_text_that_a_type_is_inferred_from_is_no_circle() {
    for (declared, body) in [
        // What is written has the type of what is read.
        (
            "",
            "const v = r[`x${i}`]; r[j] = v; r[h] = r[k]; console.log(v);",
        ),
        (
            "",
            "const v = r[`x${i}`]; const o = { v, m: (w: Rec): string => Object.keys(w).join() }; r[j] = r[k]; console.log(o.m(r), v);",
        ),
        (
            "",
            "const g = () => r[`x${i}`]; const w = { g }; r[j] = yes() ? r[k] : w.g(); console.log(g());",
        ),
        (
            "function take<A, B>(a: (s: string) => A, b: (s: string) => B): B { a(\"1\"); return b(\"2\"); }",
            "console.log(take((s) => r[`x${s}`], (s) => { r[j] = r[k]; return r[`w${s}`]; }), i);",
        ),
        // Every write is of a read by a text, whose object's type is known.
        (
            "",
            "const t = (() => r[`x${i}`])(); r[`x${n}`] = t; for (const e of [1]) { console.log(r[`x${i}`] * e); } const c = r; const g = () => { c[i + \"\"] = r[`x${n}`]; }; g();",
        ),
        // A generic method gives back what it is given, and not its object.
        (
            "const r = make(); const q = make(); const o = { m<T>(v: T): T { return v; }, n: 1 };
function f1(a: string, b: string, n: number) { if (n < 0) { return 5; } r[b] = o.m(r[`x${a}`]) ?? 1; return r[`w${a}`]; }
function f3(a: string, b: string, n: number): string | number | undefined { if (n < 0) { return 5; } r[b] = f1(a, b, n - 1) ?? 1; console.log((r[`x${a}`] ?? 0) * 2); return q[`${a}`]; }
console.log(f3(\"1\", \"1\", 1));",
            "",
        ),
    ] {
        let source = program(declared, body);
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
    }
}

#[test]
fn a_method_that_is_given_a_key_is_asked_what_it_tells() {
    let of = |declared: &str, test: &str| {
        program(
            &format!(
                "const r = make(); {declared}
function lab(s: string): string {{ r[`w${{s}}`] = r[`x${{s}}`]; return String(r[`w${{s}}`]); }}
function put(j: string, k: string): string {{ if ({test}) {{ r[j] = r[k]; return String(r[j]); }} return \"\"; }}
console.log(lab(\"1\"), put(\"x1\", \"z\"));"
            ),
            "",
        )
    };
    for (declared, test) in [
        ("const xs = [\"x1\", \"q\"];", "xs.includes(j)"),
        ("const seen = new Set<string>([\"x1\"]);", "seen.has(j)"),
        ("", "\"x1\".startsWith(j)"),
        ("", "[\"x1\"].includes(j)"),
        (
            "class C { ok(s: string) { return s.length > 1; } } const c = new C();",
            "c.ok(j)",
        ),
    ] {
        let source = of(declared, test);
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
    }
    // One that is a guard leaves the key a literal, whose read is by the
    // signature.
    for declared in [
        "class C { ok(s: string): s is \"y1\" { return s === \"y1\"; } } const c = new C();",
        "class C { ok(s: string) { return s === \"y1\"; } } const c = new C();",
    ] {
        let source = of(declared, "c.ok(j)");
        assert!(
            found(&source).iter().any(|one| one.0 == "r[j]"),
            "{source}\n{:?}",
            found(&source)
        );
        accepted_by_typescript(&source);
    }
}

#[test]
fn a_guard_that_is_being_inferred_is_not_taken_for_none() {
    // The guard writes onto the value that a read past it is of, which asks for
    // the guard while it is inferred. The read is `r["y1"]`, by the signature.
    let make = "const r = make();";
    let put = "function put(j: string): string { if (is(j)) { return String(r[j] * 2); } return \"no\"; }";
    let twice = "function put2(h: string): string { if (is(h)) { return String(r[h] * 3); } return \"no\"; }";
    let write = "function wr(j: string, k: string): void { r[j] = r[k]; }";
    let end = "console.log(put(\"y1\"), put2(\"y1\"), wr(\"y1\", \"z\"));";
    for is in [
        "const is = (s: string) => (r[\"x\" + s] = 1, s === \"y1\");",
        "const is = (s: string) => (r[`x${s}`] = 1, s === \"y1\");",
        "function is(s: string) { r[\"x\" + s] = 1; return s === \"y1\"; }",
    ] {
        for parts in [
            [make, put, twice, is, write],
            [make, put, is, twice, write],
            [make, is, put, twice, write],
            [make, is, write, put, twice],
            [make, write, put, twice, is],
        ] {
            let source = program(&format!("{} {end}", parts.join(" ")), "");
            assert_eq!(
                found(&source),
                [(
                    "r[j]".to_string(),
                    "Type 'string | number' is not assignable to type 'number'.".to_string()
                )],
                "{source}"
            );
            accepted_by_typescript(&source);
        }
    }
}

#[test]
fn a_write_goes_by_the_type_that_its_source_was_given() {
    // The type of `f0` is inferred before what `f4` writes is told.
    let of = |after: &str| {
        program(
            &format!(
                "const r = make(); const o = {{ m<T>(v: T): T {{ return v; }}, n: 1 }};
function f0(a: string, n: number) {{ if (n < 0) {{ return 5; }} return r[`x${{a}}`]; }}
const f1 = (a: string, b: string): void => {{ r[`x${{b}}`] = f0(a, 1); }};
function f4(a: string): void {{ r[`x${{a}}`] = o.m(r[`x${{a}}`]) ?? 1; }} f1(\"1\", \"1\"); f4(\"1\"); {after}"
            ),
            "",
        )
    };
    let source = of("");
    assert_eq!(found(&source), [], "{source}");
    accepted_by_typescript(&source);
    // Where someone reads the value by its signature, it is an error still.
    let source =
        of("function f5(k: string): void { r[k + \"1\"] = r[k]; } f5(\"z\"); console.log(r.y);");
    assert!(!found(&source).is_empty(), "{source}");
    accepted_by_typescript(&source);
}

/// Module functions of inferred types that read and write an `r` and a `q`.
const OF_INFERRED: &str = "const m: Record<string, number> = { q: 4, y: 6, x1: 3 };
let out = \"\";
const r = Object.assign({ z: \"a\" as string | number }, m);
const q = Object.assign({ z: \"b\" as string | number }, m);
";

/// Each order of `functions`.
fn orders(functions: &[&str]) -> Vec<String> {
    let mut found = vec![Vec::new()];
    for &function in functions {
        found = found
            .into_iter()
            .flat_map(|order: Vec<&str>| {
                (0..=order.len()).map(move |at| {
                    let mut order = order.clone();
                    order.insert(at, function);
                    order
                })
            })
            .collect();
    }
    let shown = "console.log(f0, f1, f2, out);";
    found
        .into_iter()
        .map(|order| format!("{OF_INFERRED}{}\n{shown}\n", order.join("\n")))
        .collect()
}

#[test]
fn a_read_is_of_the_same_type_in_every_order_of_the_functions() {
    // I-2817: what `f0` writes is told by its type alone, which may not be asked
    // for where `f0` is inferred.
    let issue = [
        "function f0(a: string, b: string, n: number) { if (n < 0) { return 5; } r[a] = [q[`x${a}`]].map((e) => e)[0] ?? 1; return r[`x${a}`]; }",
        "function f1(a: string, b: string, n: number): string | number | undefined { if (n < 0) { return 5; } const c0 = f0(a, b, n - 1); r[a] = c0 ?? 3; out += `,${(q[`x${b}`] ?? 0) * 2}`; return r[a]; }",
        "function f2(a: string, b: string, n: number): string | number | undefined { if (n < 0) { return 5; } out += `,${(r[`x${a}`] ?? 0) * 2}`; return r[`x${a}`]; }",
    ];
    // Two values that are each written what the other's text reads.
    let mutual = [
        "function f0(a: string, n: number) { if (n < 0) { return 5; } r[a] = [q[`x${a}`]].map((e) => e)[0] ?? 1; return r[`x${a}`]; }",
        "function f1(a: string, n: number) { if (n < 0) { return 5; } q[a] = [r[`x${a}`]].map((e) => e)[0] ?? 1; return q[`x${a}`]; }",
        "function f2(a: string): number { return (r[`x${a}`] ?? 0) * 2 + (q[`x${a}`] ?? 0) * 2 + f0(a, 1) + f1(a, 1); }",
    ];
    for source in orders(&issue).into_iter().chain(orders(&mutual)) {
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
    }
    // One of them may hold a text, and the other is told apart from it.
    let one = [
        "function f0(a: string, n: number) { if (n < 0) { return 5; } r[a] = [q[a]].map((e) => e)[0] ?? 1; return r[`x${a}`]; }",
        "function f1(a: string, n: number) { if (n < 0) { return 5; } q[a] = [q[`x${a}`]].map((e) => e)[0] ?? 1; return q[`x${a}`]; }",
        "function f2(a: string): number { const v: number = r[`x${a}`]; return v + (q[`x${a}`] ?? 0) * 2; }",
    ];
    for source in orders(&one) {
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [(at, message)] if at == "v"
                && message == "Type 'string | number' is not assignable to type 'number'."),
            "{source}\n{found:?}"
        );
        accepted_by_typescript(&source);
    }
}

#[test]
fn a_keys_read_that_an_assignment_narrows_is_of_what_was_guessed() {
    // `s[j]` is of the type of `c`, which is a guess where the write is checked.
    let of = |declared: &str, written: &str| {
        program(
            declared,
            &format!(
                "const s = make(); const c = (() => r[`x${{i}}`])(); s[j] = c; r[j] = {written}; const v: number = r[`x${{i}}`]; console.log(v);"
            ),
        )
    };
    for declared in [
        "",
        "type Made = ReturnType<typeof make>;",
        "const z1 = (v: ReturnType<typeof make>) => String(v.z); console.log(z1);",
    ] {
        let source = of(declared, "s[j]");
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
        // What another key reads is a text's too.
        let source = of(declared, "s[k]");
        let found = found(&source);
        assert!(
            matches!(found.as_slice(), [(at, message)] if at == "v"
                && message == "Type 'string | number' is not assignable to type 'number'."),
            "{source}\n{found:?}"
        );
        accepted_by_typescript(&source);
    }
    // What it writes may be an error by the guess, and so an `any`.
    for body in [
        "const g = () => r[`x${i}`]; const s = make(); s[j] = g() + 1; r[j] = s[j]; const v: number = g() * 2;",
        "const g = () => r[`x${i}`]; const s = make(); const c = g() + 1; s[j] = c; r[j] = s[j]; const v: number = g() * 2;",
        "r[j] = [1].map((e) => r[`x${i}`] + e)[0]; r[k + \"1\"] = r[j]; const v: number = r[`x${i}`] * 2;",
        "const g = () => r[`x${i}`]; const s = make(); s[j] = g(); if (yes()) { s[j] = g() + 1; } r[j] = s[j]; const v: number = g() * 2;",
        "const g = () => r[`x${i}`]; const s = make(); s![j] = g(); r[j] = s[j]; const v: number = g() * 2;",
        "const g = () => r[`x${i}`]; const s = make(); if (s![j] === g()) { r[j] = s[j]; } const v: number = g() * 2;",
        // By a loop, whose target is of what it goes over.
        "const g = () => r[`x${i}`]; const s = make(); for (s[j] of [g()]) { r[j] = s[j]; } const v: number = g() * 2;",
        "const g = () => r[`x${i}`]; const s = make(); const xs = [g()]; for (s[j] of xs) { r[j] = s[j]; } const v: number = g() * 2;",
        "const g = () => r[`x${i}`]; let w: number | string = 1; for (w of [g(), 2]) { r[j] = w; } const v: number = g() * 2;",
        "const g = () => r[`x${i}`]; const s = make(); switch (s[j]) { case g(): r[j] = s[j]; break; default: } const v: number = g() * 2;",
        "const s = make(); for (s[j] of [r[`x${i}`]]) { r[j] = s[j]; } const v: number = r[`x${i}`] * 2;",
        "const g = () => r[`x${i}`]; const s = make(); if (s[j] === g() + 1) { r[j] = s[j]; } const v: number = g() * 2;",
    ] {
        for declared in ["", "type Made = ReturnType<typeof make>;"] {
            let source = program(declared, &format!("{body} console.log(v);"));
            assert_eq!(found(&source), [], "{source}");
            accepted_by_typescript(&source);
        }
    }
    let functions = [
        "function f0(b: string) { out += `,${(r[`x${b}`] ?? 0) * 2}`; return 3; }",
        "function f1(a: string, b: string): string | number | undefined { const c0 = q[`w${a}`]; r[a] = c0 ?? 3; q[b] = r[a] ?? 1; return r[`w${b}`]; }",
        "function f2(v: typeof q, p: string) { return String(v[p]); }",
    ];
    for source in orders(&functions) {
        assert_eq!(found(&source), [], "{source}");
        accepted_by_typescript(&source);
    }
}

/// `const v: number` of what a callback gives, which writes `written` and reads
/// `read`: the type of what it writes is not known where that of the call is
/// inferred.
fn from_a_callback(written: &str, read: &str) -> String {
    format!(
        "const v: number = [1].map((e) => {{ r[j] = {written}; return {read}; }})[0]; console.log(v);"
    )
}

#[test]
fn what_a_callback_writes_is_told_once_its_call_is_checked() {
    let written = |all: &[&str]| -> Vec<String> {
        let bodies = all.iter();
        bodies
            .map(|one| from_a_callback(one, "r[`x${i}`]"))
            .collect()
    };
    let numbers = written(&[
        "e",
        "id(e)",
        "Math.max(e, 2)",
        "[e].map((d) => d + 1)[0]",
        // Of the text's own read: a number where it is taken for one.
        "[r[`x${i}`]].map((d) => d)[0]",
        "[r[`w${i}`]].map((d) => d)[0]",
    ]);
    all_numbers(&numbers.iter().map(String::as_str).collect::<Vec<_>>());
    // What an operator reads, and gives.
    let updated = ["(r[`x${i}`] += 1)", "(r[`x${i}`] ||= e)", "r[`x${i}`]++"];
    let updated = updated.map(|read| from_a_callback("e", read));
    all_numbers(&updated.each_ref().map(String::as_str));
    all_numbers(&[
        "const v: number = [1].reduce((a, e) => { r[j] = [a].map((d) => d + e)[0]; return a + r[`x${i}`] * 2; }, 0); console.log(v);",
    ]);
    let held = written(&[
        "r[k]",
        "[r[k]].map((d) => d)[0]",
        "id(r[k])",
        "(e > 1 ? e : r[k])",
        "[r[`${h}`]].map((d) => d)[0]",
    ]);
    all_wider(&held.iter().map(String::as_str).collect::<Vec<_>>());
}

#[test]
fn what_was_taken_for_typescripts_is_not_where_the_next_check_tells_more() {
    // Each value is told by a type alone to hold what the one before may, and the
    // first holds `first`: where that is a text, the assumption that none does fails
    // value by value.
    let chain = |count: usize, first: &str| {
        let mut body = format!("const s0 = make(); s0[j] = {first}; ");
        for at in 1..=count {
            let before = at - 1;
            write!(
                body,
                "const s{at} = make(); console.log([1].map((e) => {{ s{at}[j] = [s{before}[`x${{h}}`]].map((d) => d)[0] ?? e; return s{at}[`x${{i}}`]; }})); "
            )
            .unwrap();
        }
        body
    };
    for count in 1..8 {
        let read = format!(
            "const v: number = [1].map((e) => (e > 1 ? 1 : s{count}[`x${{i}}`]))[0]; console.log(v);"
        );
        all_wider(&[&(chain(count, "s0[k]") + &read)]);
        all_numbers(&[&(chain(count, "1") + &read)]);
    }
    // A value apart from them is told by the same checks. Past the bound on those
    // every guess stands (I-2876).
    let apart = from_a_callback("e", "r[`x${i}`]");
    all_numbers(&[&(chain(3, "s0[k]") + &apart)]);
    all_wider(&[&(chain(6, "s0[k]") + &apart)]);
}

#[test]
fn a_write_beside_a_call_in_a_callback_is_told_once_the_call_is_checked() {
    let of = |call: &str| {
        program(
            "const xs = [\"a\"]; const isY = (s: string) => s === \"y\";",
            &format!("[1].forEach((e) => {{ r[j] = r[k]; console.log({call}, e); }});"),
        )
    };
    let source = of("xs.includes(j)");
    assert_eq!(found(&source), [], "{source}");
    accepted_by_typescript(&source);
    // A guard may leave the key a literal, by which the signature is read.
    let source = of("isY(j) ? r[j] : 1");
    assert_eq!(
        found(&source),
        [(
            "r[j]".to_string(),
            "Type 'string | number' is not assignable to type 'number'.".to_string()
        )],
        "{source}"
    );
    accepted_by_typescript(&source);
}

#[test]
fn a_program_that_is_told_again_keeps_its_other_errors_once() {
    let source = program(
        "",
        "const n1: number = \"s\"; const w: string = [1].map((e) => { r[j] = e; return r[`x${i}`]; })[0]; console.log(n1, w);",
    );
    let text = |at: &str, from: &str, to: &str| {
        let message = format!("Type '{from}' is not assignable to type '{to}'.");
        (at.to_string(), message)
    };
    assert_eq!(
        found(&source),
        [
            text("n1", "string", "number"),
            text("w", "number", "string")
        ],
        "{source}"
    );
}

#[test]
fn texts_of_keys_are_told_in_bounded_time() {
    let seconds = |source: &str| {
        let start = Instant::now();
        let errors = found(source);
        assert!(
            errors
                .iter()
                .all(|one| one.1.starts_with("Type 'string | number'")),
            "{errors:?}"
        );
        start.elapsed()
    };
    let grows = |of: &dyn Fn(usize) -> String| {
        seconds(&of(5));
        let (small, large) = (seconds(&of(75)), seconds(&of(300)));
        assert!(
            large < small * 20 + Duration::from_millis(500),
            "{small:?} -> {large:?}"
        );
    };
    // Reads and writes of one value, each of the read before it.
    grows(&|count| {
        let mut body = String::new();
        for at in 0..count {
            let next = at + 1;
            write!(
                body,
                "r[`a{next}-${{i}}`] = r[`a{at}-${{h}}`]; console.log(r[`a{at}-${{i}}`]); "
            )
            .unwrap();
        }
        program("", &format!("{body} r[`a0-${{j}}`] = r[k];"))
    });
    // Of many values.
    grows(&|count| {
        let mut body = String::from("const c0 = r; ");
        for at in 0..count {
            let next = at + 1;
            write!(
                body,
                "const c{next} = make(); c{next}[j] = c{at}[`x${{i}}`]; console.log(c{next}[`x${{i}}`]); "
            )
            .unwrap();
        }
        program("", &format!("{body} r[j] = r[k];"))
    });
    // A name of one value by two ways, each of the name before it.
    grows(&|count| {
        let mut body = String::from("const a0 = make(); ");
        for at in 0..14 {
            let next = at + 1;
            write!(body, "const a{next} = yes() ? a{at} : a{at}; ").unwrap();
        }
        for at in 0..count {
            write!(
                body,
                "console.log(a14[`x{at}${{i}}`]); a14[`x${{i}}`] = 1; "
            )
            .unwrap();
        }
        program("", &body)
    });
    // Many reads that each come to the same reads, and to a key's.
    grows(&|count| {
        let mut body = String::new();
        for at in 0..count {
            write!(
                body,
                "console.log(r[`b{at}-${{i}}`]); r[`b{at}-${{i}}`] = yes() ? r[`c0-${{h}}`] : r[`t-${{h}}`]; r[`c{at}-${{i}}`] = r[`c{}-${{h}}`]; ",
                at + 1
            )
            .unwrap();
        }
        program("", &format!("{body} r[`t-${{i}}`] = r[k];"))
    });
    // What each of many callbacks writes is told by the next check.
    grows(&|count| {
        let mut body = String::new();
        for at in 0..count {
            write!(
                body,
                "const v{at}: number = [1].map((e) => {{ r[j] = [r[`a{at}${{i}}`]].map((d) => d)[0] ?? e; return r[`x{at}${{i}}`]; }})[0]; console.log(v{at}); "
            )
            .unwrap();
        }
        program("", &body)
    });
    // What is written has a type that is asked for before its place.
    grows(&|count| {
        let mut body = String::new();
        for at in 0..count {
            write!(
                body,
                "for (const e of [1]) {{ console.log(r[`x${{i}}`] * e); const t{at} = r[k]; if (typeof t{at} === \"number\") {{ r[j] = t{at}; }} }} "
            )
            .unwrap();
        }
        program("", &body)
    });
}
