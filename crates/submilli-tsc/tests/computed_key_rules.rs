//! The rule after the check of a computed name that may write a member of an
//! object literal which its value is not of (rows `computed-key-over-member`,
//! O-993, PRF-397, D-2040, and `computed-key-of-a-union`, O-1137, PRF-472,
//! D-2134; STC0677, `computed_key_rules`), through the API. The rule of a
//! record's spread has `record_spread_rules`.
//! TypeScript accepts each rejected program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const FILE: FileId = FileId(4);

/// The types that the programs of the tables write.
const TYPES: &str =
    "type S = { name?: string; age?: number };\ntype R = Record<string, unknown>;\n";

/// What `submilli` mode's check reports of `source`, over the runtime's
/// declarations.
fn checked(source: &str) -> Vec<Diagnostic> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error")
}

/// Each diagnostic of `source`: its code, the text it is at and its message.
fn found(source: &str) -> Vec<(String, String, String)> {
    checked(source)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.code.to_string(),
                source[start..end].to_string(),
                diagnostic.message.clone(),
            )
        })
        .collect()
}

fn accepted(programs: &[&str]) {
    for program in programs {
        let source = format!("{TYPES}{program}\n");
        assert_eq!(found(&source), [], "{source}");
    }
}

/// The message of the key `at`, of a value of the type `value`, over the
/// member `member` of the type `ty`.
fn over(at: &str, member: &str, ty: &str, value: &str) -> String {
    format!(
        "`{at}` may be `{member}`, whose type stays `{ty}`, and the value it writes is of type `{value}`"
    )
}

/// That each program has the rule's error alone: at the key, over the member
/// of the type, of a value of the type.
fn rejected(programs: &[(&str, [&str; 4])]) {
    for (program, [at, member, ty, value]) in programs {
        let source = format!("{TYPES}{program}\n");
        let expected = (
            "STC0677".to_string(),
            (*at).to_string(),
            over(at, member, ty, value),
        );
        assert_eq!(found(&source), [expected], "{source}");
    }
}

#[test]
fn a_computed_name_over_a_member_of_another_type_is_rejected_with_its_repair() {
    let source = "type S = { name?: string; age?: number };\nfunction upd(s: S, field: string, value: string | number): S { return { ...s, [field]: value }; }\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("one error: {diagnostics:?}");
    };
    assert_eq!(
        diagnostic.message,
        over("[field]", "name", "string | undefined", "string | number")
    );
    assert_eq!(
        common::rule_help(diagnostic),
        [
            "give the key the type of the members' names and the value its member's (`<K extends keyof S>(field: K, value: S[K])`), or test the key (`if (field === \"name\")`) and write that member by its name"
        ]
    );
    // The declaration of the member.
    let related = &checked(source)[0].related[0];
    let start = usize::try_from(related.span.start).unwrap();
    let end = usize::try_from(related.span.end).unwrap();
    assert_eq!(&source[start..end], "name?: string;");
    assert_eq!(related.message, "`name` is declared here");
    // Each repair.
    accepted(&[
        "function upd<K extends keyof S>(s: S, field: K, value: S[K]): S { return { ...s, [field]: value }; }",
        "function upd(s: S, field: string, value: string): S { if (field === \"name\") { return { ...s, name: value }; } return s; }",
        "function upd(s: S, field: string, value: string): S { if (field === \"name\") { return { ...s, [field]: value }; } return s; }",
    ]);
}

#[test]
fn a_computed_name_over_a_literals_own_member_says_to_give_the_object_a_type() {
    let source = "export const f = (k: string): number => { const o = { id: 1, [k]: \"x\" }; return o.id; };\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].message, over("[k]", "id", "number", "\"x\""));
    assert_eq!(
        common::rule_help(&diagnostics[0]),
        [
            "give the object a type that takes every value in it (`const o: Record<string, unknown> = { … }`), or test the key (`if (k === \"id\")`) and write that member by its name"
        ]
    );
    accepted(&[
        "const f = (k: string) => { const o: Record<string, unknown> = { id: 1, [k]: \"x\" }; return o[\"id\"]; };",
    ]);
}

#[test]
fn a_value_that_each_member_takes_is_accepted() {
    accepted(&[
        // An index signature alone.
        "const f = (r: Record<string, number>, k: string, v: number) => ({ ...r, [k]: v });",
        "const f = (r: Record<string, number>, k: string, v: string) => ({ ...r, [k]: v });",
        // Each member takes the value.
        "const f = (s: { a: number; b: number }, k: string, v: number) => ({ ...s, [k]: v });",
        "const f = (s: { a?: number }, k: string) => ({ ...s, [k]: undefined });",
        "const f = (s: { kind: \"a\" | \"b\" }, k: string) => ({ ...s, [k]: \"a\" });",
        "const f = (s: { a: number }, k: string, n: never) => ({ ...s, [k]: n });",
        // A value made here is of the member's type.
        "const f = (s: { tags: (string | number)[] }, k: string) => ({ ...s, [k]: [\"x\"] });",
        "const f = (s: { o: { x: number | string } }, k: string) => ({ ...s, [k]: { x: 1 } });",
        "const f = (s: { o: { x: number } }, k: string) => ({ ...s, [k]: { x: 1, y: 2 } });",
        "const f = (s: { xs: number[] }, k: string, c: boolean) => ({ ...s, [k]: c ? [] : [1] });",
        "const f = (s: { m: Map<string, number> }, k: string) => ({ ...s, [k]: new Map() });",
        // A method is no member of an instance's copy.
        "class C { a = \"x\"; m(): number { return 1; } }\nconst f = (s: C, k: string, v: string) => ({ ...s, [k]: v });",
        // A generic value's member, and the literal's own over it.
        "const f = <T extends { name: string }>(s: T, k: string, v: string) => ({ ...s, [k]: v });",
        "const f = <T extends { a: string }>(s: T, k: string, v: number) => ({ ...s, a: 1, [k]: v });",
    ]);
}

#[test]
fn a_member_that_does_not_take_the_value_is_rejected() {
    rejected(&[
        (
            "const f = (s: { a: number; b: string }, k: string, v: number) => ({ ...s, [k]: v });",
            ["[k]", "b", "string", "number"],
        ),
        (
            "const f = (s: { a: string }, k: string, v: string | undefined) => ({ ...s, [k]: v });",
            ["[k]", "a", "string", "string | undefined"],
        ),
        (
            "const f = (s: { kind: \"a\" | \"b\" }, k: string) => ({ ...s, [k]: \"c\" });",
            ["[k]", "kind", "\"a\" | \"b\"", "\"c\""],
        ),
        // An array that another name holds.
        (
            "const f = (s: { tags: (string | number)[] }, k: string, t: string[]) => ({ ...s, [k]: t });",
            ["[k]", "tags", "(string | number)[]", "string[]"],
        ),
        // A method of a computed name, and one that a spread copies.
        (
            "const f = (k: string) => { const o = { a: 1, [k]() { return 1; } }; return o; };",
            ["[k]", "a", "number", "() => number"],
        ),
        (
            "const f = (s: { m(): number }, k: string, v: string) => ({ ...s, [k]: v });",
            ["[k]", "m", "() => number", "string"],
        ),
        // A field of an instance's copy.
        (
            "class C { a = 1; }\nconst f = (s: C, k: string, v: string) => ({ ...s, [k]: v });",
            ["[k]", "a", "number", "string"],
        ),
        // A generic value's member, by its bound.
        (
            "const f = <T extends { name: string }>(s: T, k: string, v: number) => ({ ...s, [k]: v });",
            ["[k]", "name", "string", "number"],
        ),
        // Of a union, an intersection and a value that may be missing.
        (
            "const f = (s: { a: number } | { z: string }, k: string, v: number) => ({ ...s, [k]: v });",
            ["[k]", "z", "string", "number"],
        ),
        (
            "const f = (s: { a: number } & { z: string }, k: string, v: number) => ({ ...s, [k]: v });",
            ["[k]", "z", "string", "number"],
        ),
        (
            "const f = (s: { z: string } | undefined, k: string, v: number) => ({ ...s, [k]: v });",
            ["[k]", "z", "string | undefined", "number"],
        ),
    ]);
}

#[test]
fn a_key_is_asked_of_the_members_that_it_may_name() {
    accepted(&[
        // Of literal types, whose value is the named member's.
        "const f = <K extends keyof S>(s: S, k: K, v: S[K]): S => ({ ...s, [k]: v });",
        "const f = <T extends { a: string }, K extends Extract<keyof T, string>>(s: T, k: K, v: T[K]): T => ({ ...s, [k]: v });",
        // A number, where no member's name is one.
        "const f = (s: { a: string }, k: number, v: number) => ({ ...s, [k]: v });",
        "enum E { A, B }\nconst f = (s: { a: string }, k: E) => ({ ...s, [k]: 1 });",
        // A template type, and what is written of a string.
        "const f = (s: { a: string }, k: `x_${string}`, v: number) => ({ ...s, [k]: v });",
        "const f = (s: { a: string }, i: string, v: number) => ({ ...s, [`item_${i}`]: v });",
        "const f = (s: { item_a: string }, i: string, v: number) => ({ ...s, [`item_${i}_y`]: v });",
        "const f = (s: { a: string }, i: string, v: number) => { const key = \"digest:\" + i; return { ...s, [key]: v }; };",
        "const k: string = \"other\"; const o = { id: 1, [k]: \"x\" }; console.log(o.id);",
        "function f(k: string) { const pre = \"x_\"; return { id: 1, [`${pre}${k}`]: \"x\" }; }",
        "function f(i: number) { return { id: 1, [`${i}`]: \"x\" }; }",
    ]);
    rejected(&[
        (
            "const f = <K extends string>(s: S, k: K, v: number): S => ({ ...s, [k]: v });",
            ["[k]", "name", "string | undefined", "number"],
        ),
        (
            "const f = <T extends { id: string }>(s: { a: number }, t: T, v: string) => ({ ...s, [t[\"id\"]]: v });",
            ["[t[\"id\"]]", "a", "number", "string"],
        ),
        (
            "const f = (s: { a: number }, k: string & { brand: 1 }, v: string) => ({ ...s, [k]: v });",
            ["[k]", "a", "number", "string"],
        ),
        (
            "const f = (s: { a: string; 1: string }, k: number, v: number) => ({ ...s, [k]: v });",
            ["[k]", "1", "string", "number"],
        ),
        (
            "const f = (s: { x_1: string }, k: `x_${string}`, v: number) => ({ ...s, [k]: v });",
            ["[k]", "x_1", "string", "number"],
        ),
        (
            "const f = (s: { item_a: string }, i: string, v: number) => ({ ...s, [`item_${i}`]: v });",
            ["[`item_${i}`]", "item_a", "string", "number"],
        ),
        (
            "const f = (s: { a_y: string }, i: string, v: number) => ({ ...s, [i + \"_y\"]: v });",
            ["[i + \"_y\"]", "a_y", "string", "number"],
        ),
        (
            "function f(k: string) { const pre = \"id\"; return { id: 1, [`${pre}${k}`]: \"x\" }; }",
            ["[`${pre}${k}`]", "id", "number", "\"x\""],
        ),
        (
            "function f(k: string) { return { id: 1, [`${k}`]: \"x\" }; }",
            ["[`${k}`]", "id", "number", "\"x\""],
        ),
        (
            "const pre = \"id\"; const f = (c: boolean) => ({ id: 1, [`${pre as string}`]: \"x\" });",
            ["[`${pre as string}`]", "id", "number", "\"x\""],
        ),
        (
            "const k: string = \"id\"; const o = { id: 1, [k]: \"x\" }; console.log(o.id);",
            ["[k]", "id", "number", "\"x\""],
        ),
    ]);
}

#[test]
fn a_member_that_a_test_of_the_key_leaves_out_is_accepted() {
    accepted(&[
        // Each repair that tests the key, where the program still writes the others.
        "function f(k: string) { if (k === \"id\") { return { id: \"x\" }; } return { id: 1, [k]: \"x\" }; }",
        "function f(s: S, k: string, v: string): S { if (k === \"name\") { return { ...s, name: v }; } if (k === \"age\") { return s; } return { ...s, [k]: v }; }",
        "function f(k: string) { if (k === \"id\") throw new Error(\"no\"); return { id: 1, [k]: \"x\" }; }",
        "function f(k: string) { if (k !== \"id\") { return { id: 1, [k]: \"x\" }; } return {}; }",
        "function f(k: string) { return k === \"id\" ? { id: 1 } : { id: 1, [k]: \"x\" }; }",
        "function f(k: string) { switch (k) { case \"id\": return {}; default: return { id: 1, [k]: \"x\" }; } }",
        "function f(o: { k: string }) { const k = o.k; if (k === \"id\") { return {}; } return { id: 1, [k]: \"x\" }; }",
        "function f(k: string, xs: number[]) { if (k === \"id\") { return []; } return xs.map(() => ({ id: 1, [k]: \"x\" })); }",
        "function f(i: number) { if (i === 1) { return {}; } return { 1: 1, [i]: \"x\" }; }",
        "function f(ks: string[]) { let o: { id: number } = { id: 1 }; for (const k of ks) { if (k === \"id\") continue; o = { ...o, [k]: \"x\" }; } return o; }",
    ]);
    rejected(&[
        (
            "function f(k: string) { if (k === \"other\") { return {}; } return { id: 1, [k]: \"x\" }; }",
            ["[k]", "id", "number", "\"x\""],
        ),
        // It is another string after the test.
        (
            "function f(k: string) { if (k === \"id\") { return {}; } k = \"i\" + k; return { id: 1, [k]: \"x\" }; }",
            ["[k]", "id", "number", "\"x\""],
        ),
        // What a call may have changed since the test.
        (
            "function f(o: { k: string }, go: () => void) { if (o.k === \"id\") { return {}; } go(); return { id: 1, [o.k]: \"x\" }; }",
            ["[o.k]", "id", "number", "\"x\""],
        ),
        (
            "function f(k: string) { const go = () => { k = \"id\"; }; if (k === \"id\") { return {}; } go(); return { id: 1, [k]: \"x\" }; }",
            ["[k]", "id", "number", "\"x\""],
        ),
        // Another member, and another key.
        (
            "function f(s: S, k: string, v: string): S { if (k === \"name\") { return { ...s, name: v }; } return { ...s, [k]: v }; }",
            ["[k]", "age", "number | undefined", "string"],
        ),
        (
            "function f(k: string, j: string) { if (k !== \"id\") { return { id: 1, [k]: \"x\", [j]: \"x\" }; } return {}; }",
            ["[j]", "id", "number", "\"x\""],
        ),
        // The string of the number.
        (
            "function f(i: number, k: string) { if (i === 1) { return {}; } return { 1: 1, [`${i}`]: \"x\" }; }",
            ["[`${i}`]", "1", "number", "\"x\""],
        ),
    ]);
}

#[test]
fn a_key_of_a_generic_value_may_name_a_member_that_its_bound_does_not_list() {
    accepted(&[
        "function f<T extends { id: string }, K extends keyof T>(s: T, k: K, v: T[K]): T { return { ...s, [k]: v }; }",
        "function f<T>(s: { a: number }, t: T, k: keyof T, v: number) { return { ...s, [k]: v }; }",
    ]);
    rejected(&[
        (
            "function f<T>(s: { a: number }, t: T, k: keyof T, v: string) { return { ...s, [k]: v }; }",
            ["[k]", "a", "number", "string"],
        ),
        (
            "function f<T, K extends keyof T>(s: { a: number }, t: T, k: K, v: T[K]) { return { ...s, [k]: v }; }",
            ["[k]", "a", "number", "T[K]"],
        ),
        (
            "function f<T extends Record<string, unknown>>(s: { a: number }, t: T, k: keyof T, v: string) { return { ...s, [k]: v }; }",
            ["[k]", "a", "number", "string"],
        ),
        (
            "function f<T extends Record<string, string>>(t: T) { let o: { a: number } = { a: 1 }; for (const k in t) { o = { ...o, [k]: t[k] }; } return o; }",
            ["[k]", "a", "number", "T[Extract<keyof T, string>]"],
        ),
    ]);
}

#[test]
fn a_literal_at_a_place_of_no_written_type_is_read_at_its_own() {
    rejected(&[
        (
            "function f(k: string): number { const xs = []; xs.push({ id: 1, [k]: \"x\" }); return xs[0]!.id; }",
            ["[k]", "id", "number", "\"x\""],
        ),
        (
            "function f(s: { a: number }, k: string): number { const xs = []; xs.unshift({ ...s, [k]: \"x\" }); return xs[0]!.a; }",
            ["[k]", "a", "number", "\"x\""],
        ),
        (
            "function f(k: string): number { const xs = []; xs.push({ o: { id: 1, [k]: \"x\" } }); return xs[0]!.o.id; }",
            ["[k]", "id", "number", "\"x\""],
        ),
        (
            "function f(k: string): number { let x; x = { o: { id: 1, [k]: \"x\" } }; return x.o.id; }",
            ["[k]", "id", "number", "\"x\""],
        ),
        (
            "function f(k: string): number { let x = null; x = { o: { id: 1, [k]: \"x\" } }; return x.o.id; }",
            ["[k]", "id", "number", "\"x\""],
        ),
        (
            "function f(k: string): number { let cb; cb = () => ({ id: 1, [k]: \"x\" }); return cb().id; }",
            ["[k]", "id", "number", "\"x\""],
        ),
    ]);
    accepted(&[
        "const f = (k: string) => { console.log({ id: 1, [k]: \"x\" }); console.log(JSON.stringify({ id: 1, [k]: \"x\" })); };",
    ]);
}

#[test]
fn a_key_in_one_way_of_a_conditional_is_asked_of_no_other_way() {
    accepted(&[
        "function f(c: boolean, k: string) { return { ...(c ? { b: \"z\", [k]: \"x\" } : { b: null }) }; }",
        "function f(c: boolean, k: string) { return { ...(c ? { b: \"z\", [k]: \"x\" } : { b: 1 }) }; }",
        "function f(s: { b: string }, c: boolean, k: string) { return { ...s, ...(c ? { [k]: \"x\" } : { b: 1 }) }; }",
        "function f(s: { b: string }, c: boolean, k: string) { return { ...s, ...{ [k]: \"x\" }, ...(c ? { b: 1 } : {}) }; }",
    ]);
    rejected(&[
        (
            "const f = (s: { b: number }, c: boolean, k: string) => ({ ...s, ...(c ? { [k]: \"x\" } : { b: null }) });",
            ["[k]", "b", "number", "\"x\""],
        ),
        (
            "const f = (c: boolean, k: string) => ({ ...(c ? { b: 1, [k]: \"x\" } : { b: \"z\" }) });",
            ["[k]", "b", "number", "\"x\""],
        ),
        // TypeScript leaves out the type of the way that has the key.
        (
            "const f = (c: boolean, n: number, k: string) => ({ ...(c ? { b: 1, [k]: \"x\" } : { b: n }) });",
            ["[k]", "b", "number", "\"x\""],
        ),
    ]);
}

#[test]
fn a_value_is_asked_by_itself_where_not_each_of_its_type_is_taken() {
    accepted(&[
        // An array that no other place holds.
        "const f = (s: { xs: (string | number)[] }, k: string, t: string) => ({ ...s, [k]: t.split(\",\") });",
        "const f = (s: { xs: (string | number)[] }, k: string, t: string[]) => ({ ...s, [k]: t.map((x) => x + \"a\") });",
        "const f = (s: { xs: (string | number)[] }, k: string, t: string[]) => ({ ...s, [k]: t.filter((x) => x !== \"\") });",
        // A template at a member of a template type.
        "const f = (s: { id: `x_${string}` }, k: string, i: string) => ({ ...s, [k]: `x_${i}` });",
    ]);
    // Each way of a conditional by itself: one that another name holds is no array made here.
    accepted(&[
        "const f = (s: { m: (string | number)[] }, k: string, t: string, c: boolean) => ({ ...s, [k]: c ? t.split(\",\") : [\"a\"] });",
    ]);
    rejected(&[(
        "const make = <T = string>(): T[] => [];\nconst f = (s: { m: (string | number)[] }, k: string, t: string[], c: boolean) => ({ ...s, [k]: c ? make() : t });",
        ["[k]", "m", "(string | number)[]", "string[]"],
    )]);
    // Two values of one type, in each order: one that another name holds, and one made here.
    let held =
        "const a = (s: { m: (string | number)[] }, k: string, t: string[]) => ({ ...s, [k]: t });";
    let made = "const b = (s: { m: (string | number)[] }, k: string) => ({ ...s, [k]: make() });";
    let error = ["[k]", "m", "(string | number)[]", "string[]"];
    for (first, second) in [(held, made), (made, held)] {
        let program = format!("const make = <T = string>(): T[] => [];\n{first}\n{second}");
        rejected(&[(program.as_str(), error)]);
    }
    for (first, second) in [("t", "make()"), ("make()", "t")] {
        let program = format!(
            "const make = <T = string>(): T[] => [];\nconst a = (s: {{ m: (string | number)[] }}, k: string, j: string, t: string[]) => ({{ ...s, [{}]: {first}, [{}]: {second} }});",
            if first == "t" { "k" } else { "j" },
            if first == "t" { "j" } else { "k" }
        );
        rejected(&[(program.as_str(), error)]);
    }
}

#[test]
fn a_repair_names_the_member_and_the_type_as_the_program_may_write_them() {
    let help = |program: &str| {
        let (_, diagnostics) = typecheck_to_typed_ast(&format!("{program}\n"), FILE);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("one error: {diagnostics:?}");
        };
        common::rule_help(diagnostic).join("\n")
    };
    let quoted =
        help("export const f = (s: { 'a\"b': number }, k: string) => ({ ...s, [k]: \"x\" });");
    assert_eq!(
        quoted,
        "give the key the type of the members' names and the value its member's (`<K extends keyof S>(k: K, value: S[K])`, `S` the type of the value it spreads), or test the key (`if (k === \"a\\\"b\")`) and write that member by its name"
    );
    let number = help("export const f = (i: number) => ({ 1: 1, [i]: \"x\" });");
    assert!(number.contains("(`if (i === 1)`)"), "{number}");
}

#[test]
fn a_recursive_type_of_a_key_ends() {
    let started = Instant::now();
    accepted(&[
        "type F<T, D extends string> = T extends D ? \"q\" : F<T, `a${D}`>;\nconst f = <T, D extends string>(k: F<T, D>) => ({ a: 1, [k]: \"x\" });",
        "type F<T, D> = T extends D ? \"q\" : F<T, [D]>;\nconst f = <T, D>(k: F<T, D>) => ({ a: 1, [k]: \"x\" });",
        "type F<T, D> = T extends { a: D } ? string : F<T, D | { b: D }>;\nconst f = <T, D>(k: F<T, D>) => ({ a: 1, [k]: \"x\" });",
    ]);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_text_that_is_written_of_itself_is_any() {
    let source = "const c1: string = c2 + \"x\";\nconst c2: string = c1 + \"y\";\nconst o = { ax: 1, id: 1, [c1]: \"x\" };\n";
    let found = found(source);
    let rule: Vec<&str> = found
        .iter()
        .filter(|(code, ..)| code == "STC0677")
        .map(|(_, _, message)| message.as_str())
        .collect();
    assert_eq!(rule, [over("[c1]", "ax", "number", "\"x\"")]);
}

#[test]
fn a_name_read_in_a_default_of_its_own_pattern_is_asked_by_its_type() {
    rejected(&[
        (
            "function f(q: string): number { const { s, t = { a: 1, [s]: \"x\" } } = { s: q }; return t.a; }",
            ["[s]", "a", "number", "\"x\""],
        ),
        (
            "function f(q: string): number { const [s, t = { a: 1, [s]: \"x\" }] = [q]; return t.a; }",
            ["[s]", "a", "number", "\"x\""],
        ),
    ]);
    accepted(&[
        "function f(q: string): number { const { s, t = { a: 1, [s]: 2 } } = { s: q }; return t.a; }",
    ]);
}

#[test]
fn a_long_text_of_a_key_is_told_by_its_ends() {
    let long = "x\u{e9}".repeat(200);
    accepted(&[
        &format!("const k: string = \"{long}\"; const o = {{ m: 1, [k]: \"s\" }};"),
        &format!("const f = (i: string) => ({{ m: 1, [`{long}${{i}}`]: \"s\" }});"),
        &format!("const f = (i: string) => ({{ m: 1, [`${{i}}{long}`]: \"s\" }});"),
    ]);
    for name in [long, "x".repeat(256), "x".repeat(257), "x".repeat(511)] {
        let source =
            format!("const k: string = \"{name}\"; const o = {{ {name}: 1, [k]: \"s\" }};\n");
        assert_eq!(found(&source).len(), 1, "{source}");
    }
}

/// A literal whose work is past what the rule does for one keeps TypeScript's
/// answer, and those beside it are still asked.
#[test]
fn a_literal_past_the_rules_work_keeps_typescripts_answer_alone() {
    let mut big = String::from("export const big = (k: string) => ({\n");
    for member in 0..700 {
        writeln!(big, "m{member}: {{ a: {member} as number | string }},").unwrap();
    }
    for key in 0..700 {
        writeln!(big, "[k]: {{ a: {key} }},").unwrap();
    }
    big.push_str("last: 1, [k]: true });\n");
    let beside = "export const f = (p: { name: string }, k: string) => ({ ...p, [k]: 7 });\n";
    for source in [format!("{big}{beside}"), format!("{beside}{big}")] {
        let started = Instant::now();
        let found = found(&source);
        assert!(started.elapsed() < Duration::from_secs(20));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].2, over("[k]", "name", "string", "7"));
    }
}

#[test]
fn a_member_that_is_surely_written_again_after_the_key_is_accepted() {
    accepted(&[
        "const f = (k: string) => { const o = { [k]: \"x\", id: 1 }; return o.id; };",
        "const f = (s: { a: number; b: string }, k: string, v: number) => ({ ...s, [k]: v, b: \"z\" });",
        "const f = (s: { a: number; b: string }, t: { b: string }, k: string, v: number) => ({ ...s, [k]: v, ...t });",
    ]);
    rejected(&[
        (
            "const f = (s: { a: number; b: string }, k: string, v: number) => ({ ...s, [k]: v, a: 2 });",
            ["[k]", "b", "string", "number"],
        ),
        (
            "const f = (s: { a: number; b: string }, t: { b?: string }, k: string, v: number) => ({ ...s, [k]: v, ...t });",
            ["[k]", "b", "string", "number"],
        ),
        // The first key is written over, and the second is not.
        (
            "const f = (s: { b: string }, k: string, j: string, v: number) => ({ ...s, [k]: v, b: \"z\", [j]: v });",
            ["[j]", "b", "string", "number"],
        ),
    ]);
}

#[test]
fn a_literal_that_a_spread_copies_is_a_part_of_the_one_around_it() {
    accepted(&[
        "const f = (k: string): R => ({ ...(k ? { a: 1 } : { [k]: \"x\" }) });",
        // Each in a way of its own.
        "const f = (k: string) => ({ ...(k ? { a: 1 } : { [k]: \"x\" }) });",
        "const f = (s: { b: string }, k: string, v: number) => ({ ...s, ...{ [k]: v, b: \"z\" } });",
        "const f = (s: { b: string }, k: string, v: number) => ({ ...s, ...{ [k]: v }, b: \"z\" });",
        // A cast's type is what the copy is read by, and the run tests it.
        "const f = (s: { b: string }, k: string, v: number) => ({ ...s, ...({ [k]: v } as { c?: number }) });",
    ]);
    rejected(&[
        (
            "const f = (s: S, k: string, v: number): S => ({ ...s, ...{ [k]: v } });",
            ["[k]", "name", "string | undefined", "number"],
        ),
        (
            "const f = (s: S, k: string, v: number): S => ({ ...s, ...(k ? { [k]: v } : {}) });",
            ["[k]", "name", "string | undefined", "number"],
        ),
        (
            "const f = (s: { b: string }, c: boolean, k: string, v: number) => ({ ...s, ...(c ? { c: \"z\" } : { [k]: v }) });",
            ["[k]", "b", "string", "number"],
        ),
        // What the spread copies is written by then within it.
        (
            "const f = (k: string, v: number) => { const o = { ...{ b: \"z\", [k]: v } }; return o.b; };",
            ["[k]", "b", "string", "number"],
        ),
        // A way that writes it again is no other's.
        (
            "const f = (s: { b: string }, c: boolean, k: string, v: number) => ({ ...s, ...(c ? { [k]: v, b: \"z\" } : {}), ...{ [k]: v } });",
            ["[k]", "b", "string", "number"],
        ),
    ]);
}

#[test]
fn a_literal_at_a_place_of_a_type_is_read_at_it() {
    accepted(&[
        "const f = (k: string): R => ({ id: 1, [k]: \"x\" });",
        "const f = (k: string) => { const r: Record<string, string | number> = { id: 1, [k]: \"x\" }; return r; };",
        "const f = (k: string): { id: unknown } => ({ id: 1, [k]: \"x\" });",
        "const f = (k: string): unknown => ({ id: 1, [k]: \"x\" });",
        "const f = (k: string) => ({ id: 1, [k]: \"x\" }) as R;",
        "const f = (k: string) => JSON.stringify({ id: 1, list: [{ c: 1, [k]: \"x\" }] });",
        "const f = (k: string) => { let r: R; r = { id: 1, [k]: \"x\" }; return r; };",
        "const f = (k: string, d?: R): R => d ?? { id: 1, [k]: \"x\" };",
        "const f = (k: string): { o: R } => ({ o: { id: 1, [k]: \"x\" } });",
        "const f = (k: string): R[] => [{ id: 1, [k]: \"x\" }];",
        "const f = (ks: string[]) => ks.map((k): R => ({ id: 1, [k]: \"x\" }));",
        "const f = (k: string) => { const g: { h(): R } = { h() { return { id: 1, [k]: \"x\" }; } }; return g; };",
        "const f = (k: string) => { const g = (x: R = { id: 1, [k]: \"x\" }) => x; return g(); };",
        "const f = (k: string) => { const x: R = { id: 1, [k]: \"x\" } satisfies R; return x; };",
        "class C { o: R; constructor(k: string) { this.o = { id: 1, [k]: \"x\" }; } }",
    ]);
    let id = ["[k]", "id", "number", "\"x\""];
    rejected(&[
        // The literal's own type is read.
        ("const f = (k: string) => [{ id: 1, [k]: \"x\" }];", id),
        (
            "const f = (k: string) => { const x = { id: 1, [k]: \"x\" } satisfies R; return x.id; };",
            id,
        ),
        (
            "const f = (k: string) => { let x; x = { id: 1, [k]: \"x\" }; return x.id; };",
            id,
        ),
        (
            "const g = <T>(x: T): T => x; const f = (k: string) => g({ id: 1, [k]: \"x\" });",
            id,
        ),
        (
            "const f = (k: string, d: R | undefined) => d ?? { id: 1, [k]: \"x\" };",
            id,
        ),
        // (TypeScript infers the callback's own type: I-3867.)
        (
            "const f = (ks: string[]): R[] => ks.map((k) => ({ id: 1, [k]: \"x\" }));",
            id,
        ),
        // The place's type has the member too.
        (
            "const f = (k: string): { id: number } | null => ({ id: 1, [k]: \"x\" });",
            id,
        ),
        (
            "const f = (k: string): { id: number } | R => ({ id: 1, [k]: \"x\" });",
            id,
        ),
        (
            "const f = (k: string) => ({ id: 1, [k]: \"x\" }) as { id: number };",
            id,
        ),
        (
            "const f = (k: string): { o: S } => ({ o: { name: \"a\", [k]: 1 } });",
            ["[k]", "name", "string | undefined", "1"],
        ),
    ]);
}

#[test]
fn each_key_has_its_error_and_none_where_typescript_has_one() {
    let source = "export const f = (s: { a: number }, k: string) => ({ ...s, [k]: \"x\", b: { ...s, [k]: \"y\" }, [k + k]: \"z\" });\n";
    let at: Vec<String> = found(source).into_iter().map(|(_, at, _)| at).collect();
    assert_eq!(at, ["[k]", "[k]", "[k + k]"]);
    let source = "export const f = (s: { a: number }, k: string) => ({ ...s, [k]: missing });\n";
    let codes: Vec<String> = found(source).into_iter().map(|(code, ..)| code).collect();
    assert_eq!(codes, ["TS2304"]);
    // A pattern's computed name reads.
    accepted(&[
        "const f = (r: Record<string, number>, k: string) => { let b = 0; ({ [k]: b } = r); return b; };",
    ]);
}

#[test]
fn many_keys_over_many_members_are_checked_in_bounded_time() {
    let members: String = (0..4_000).fold(String::new(), |mut text, at| {
        write!(text, "m{at}: {{ a: number }}; ").unwrap();
        text
    });
    for (key, value) in [("k", "v"), ("k", "{ a: 1 }"), ("`x${k}_1`", "1")] {
        let keys = vec![format!("[{key}]: {value}"); 4_000].join(", ");
        let source = format!(
            "type Many = {{ {members} }};\nexport const f = (s: Many, k: string, v: {{ a: number }}) => ({{ ...s, {keys} }});\n"
        );
        let started = Instant::now();
        assert_eq!(found(&source).len(), 0);
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{key} {value}: {:?}",
            started.elapsed()
        );
    }
}

#[test]
fn literals_within_literals_are_checked_in_bounded_time() {
    for (open, close) in [
        ("{ a: 1, [k]: ", " }"),
        ("{ [k]: 2, ...", " }"),
        ("{ a: 1, [k]: () => (", ") }"),
    ] {
        let inner = if open.contains("...") { "{}" } else { "\"x\"" };
        let source = format!(
            "export const f = (k: string): unknown => ({}{inner}{});\n",
            open.repeat(100),
            close.repeat(100)
        );
        let started = Instant::now();
        let codes: Vec<String> = found(&source).into_iter().map(|(code, ..)| code).collect();
        assert!(codes.is_empty(), "{open}: {codes:?}");
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{open}: {:?}",
            started.elapsed()
        );
    }
}

/// The rows of the errors of `source`.
fn rows(source: &str) -> Vec<Option<&'static str>> {
    checked(source).iter().map(|found| found.rule).collect()
}

#[test]
fn a_key_of_a_union_over_a_member_of_another_type_is_rejected_with_its_repair() {
    let source = "type S = { name?: string; age?: number };\nfunction upd(s: S, field: \"name\" | \"age\", value: string | number): S { return { ...s, [field]: value }; }\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("one error: {diagnostics:?}");
    };
    assert_eq!(
        diagnostic.message,
        over("[field]", "name", "string | undefined", "string | number")
    );
    assert_eq!(
        common::rule_help(diagnostic),
        [
            "give the value the type of the member that the key names (`<K extends keyof S>(field: K, value: S[K])`), or test the key (`if (field === \"name\")`) and write that member by its name"
        ]
    );
    assert_eq!(rows(source), [Some("computed-key-of-a-union")]);
    assert_eq!(
        rows("const f = (k: string) => ({ id: 1, [k]: \"x\" });\n"),
        [Some("computed-key-over-member")]
    );
    // Each repair.
    accepted(&[
        "function upd<K extends keyof S>(s: S, field: K, value: S[K]): S { return { ...s, [field]: value }; }",
        "function upd(s: S, field: \"name\" | \"age\", value: string): S { if (field === \"name\") { return { ...s, name: value }; } return s; }",
    ]);
}

#[test]
fn a_key_of_a_union_is_asked_of_the_members_that_it_names() {
    accepted(&[
        "const f = (s: { a: number; b: number; c: string }, k: \"a\" | \"b\", v: number) => ({ ...s, [k]: v });",
        "const f = (s: { a: string }, k: \"b\" | \"c\", v: number) => ({ ...s, [k]: v });",
        "const f = (k: \"a\" | \"b\") => ({ a: 1, b: 2, [k]: 3 });",
        "const f = (k: \"a\" | \"b\") => { const o = { a: 0, b: 0 }; return { ...o, [k]: o[k] + 1 }; };",
        "const f = (s: { a: string[]; b: string[]; n: string }, k: \"a\" | \"b\", v: string) => ({ ...s, [k]: [...s[k], v] });",
        "const f = (s: S, k: \"name\" | \"age\"): Record<string, unknown> => ({ ...s, [k]: true });",
        "const f = (s: S, k: \"name\" | \"age\", v: boolean) => ({ ...s, [k]: v, name: \"a\", age: 1 });",
        // A test of the key leaves one name, and a test of a type parameter too.
        "const f = (s: S, k: \"name\" | \"age\", v: number) => { if (k === \"name\") { return s; } return { ...s, [k]: v }; };",
        "const f = <K extends keyof S>(s: S, k: K, v: number) => { if (k === \"name\") { return s; } return { ...s, [k]: v }; };",
        "const f = <K extends keyof S>(s: S, k: K, v: number) => { if (k === \"age\") { return { ...s, [k]: v }; } return s; };",
        "enum E { A = \"name\", B = \"age\" }\nconst f = <K extends E>(s: S, k: K, v: number) => { if (k === E.A) { return s; } return { ...s, [k]: v }; };",
    ]);
    let age = ["[k]", "age", "number | undefined", "string"];
    rejected(&[
        (
            "const f = (s: S, k: \"name\" | \"age\", v: string): S => ({ ...s, [k]: v });",
            age,
        ),
        (
            "const f = (s: S, k: keyof S, v: string): S => ({ ...s, [k]: v });",
            age,
        ),
        (
            "enum E { A = \"name\", B = \"age\" }\nconst f = (s: S, k: E, v: string) => ({ ...s, [k]: v });",
            age,
        ),
        (
            "const f = (s: S, k: string, v: string) => ({ ...s, [k as keyof S]: v });",
            ["[k as keyof S]", "age", "number | undefined", "string"],
        ),
        (
            "const f = (s: { 1: string; 2: number }, k: 1 | 2, v: number) => ({ ...s, [k]: v });",
            ["[k]", "1", "string", "number"],
        ),
        (
            "const f = (k: \"a\" | \"b\") => { const o = { a: 1, b: \"x\", [k]: 2 }; return o; };",
            ["[k]", "b", "string", "2"],
        ),
        // A member that the union names beside a template type's.
        (
            "const f = (s: { a: string }, k: \"a\" | `x_${string}`, v: number) => ({ ...s, [k]: v });",
            ["[k]", "a", "string", "number"],
        ),
        // One name, of a type parameter.
        (
            "const f = <K extends \"name\">(s: S, k: K, v: number): S => ({ ...s, [k]: v });",
            ["[k]", "name", "string | undefined", "number"],
        ),
        (
            "const f = <K extends keyof S>(s: S, k: K, v: number): S => ({ ...s, [k]: v });",
            ["[k]", "name", "string | undefined", "number"],
        ),
        // A `keyof T`, of the members of its bound.
        (
            "function f<T extends { id: string }>(s: T, k: keyof T, v: T[keyof T]) { return { ...s, [k]: v }; }",
            ["[k]", "id", "string", "T[keyof T]"],
        ),
        (
            "const f = <T extends { a: string }>(s: T, k: keyof T & string, v: number) => ({ ...s, [k]: v });",
            ["[k]", "a", "string", "number"],
        ),
    ]);
}

/// A name that the key's own type leaves out, which its bound lists.
#[test]
fn a_member_that_the_type_of_the_key_leaves_out_is_accepted() {
    accepted(&[
        "const f = <T extends { id: string }>(s: T, k: Exclude<keyof T, \"id\">, v: number) => ({ ...s, [k]: v });",
        "const f = <T extends { id: string }>(s: T, k: Exclude<keyof T, \"id\">, v: T[Exclude<keyof T, \"id\">]) => ({ ...s, [k]: v });",
        "const f = <T extends { id: string }>(s: T, k: keyof Omit<T, \"id\">, v: number) => ({ ...s, [k]: v });",
        "const f = <T extends { id: string }, K extends Exclude<keyof T, \"id\">>(s: T, k: K, v: number) => ({ ...s, [k]: v });",
        "const f = <K extends keyof S>(s: S, k: Exclude<K, \"name\">, v: number) => ({ ...s, [k]: v });",
        "const f = <T extends { a: string; b: string }>(s: T, k: Exclude<Exclude<keyof T, \"a\">, \"b\">, v: number) => ({ ...s, [k]: v });",
        "const f = <T extends { a: string; b: number }>(s: T, k: Extract<keyof T, \"b\">, v: number) => ({ ...s, [k]: v });",
        "const f = <K extends string>(s: { id: string }, k: Extract<K, \"a\" | \"b\">, v: number) => ({ ...s, [k]: v });",
        // A part of a union.
        "const f = <T extends { id: string }>(s: T, k: Exclude<keyof T, \"id\"> | \"zz\", v: number) => ({ ...s, [k]: v });",
        "const f = <T extends { id: string }, K extends \"zz\" | Exclude<keyof T, \"id\">>(s: T, k: K, v: number) => ({ ...s, [k]: v });",
    ]);
    let at = |name| ["[k]", name, "string", "number"];
    rejected(&[
        (
            "const f = <T extends { id: string; a: string }>(s: T, k: Exclude<keyof T, \"id\">, v: number) => ({ ...s, [k]: v });",
            at("a"),
        ),
        (
            "const f = <K extends keyof S>(s: Required<S>, k: Exclude<K, \"age\">, v: number) => ({ ...s, [k]: v });",
            at("name"),
        ),
        (
            "const f = <T extends { a: string; b: number }>(s: T, k: Extract<keyof T, \"a\">, v: number) => ({ ...s, [k]: v });",
            at("a"),
        ),
        (
            "const f = <T extends { id: string }>(s: T, k: Exclude<keyof T, \"id\"> | keyof T, v: number) => ({ ...s, [k]: v });",
            at("id"),
        ),
        // A type parameter may be of a type of more names, which has the one
        // that is left out: `Exclude<string, \"id\">` is a `string`.
        (
            "const f = <K extends string>(s: { id: string }, k: Exclude<K, \"id\">, v: number) => ({ ...s, [k]: v });",
            at("id"),
        ),
        (
            "const f = <K extends string, J extends Exclude<K, \"id\">>(s: { id: string }, k: J, v: number) => ({ ...s, [k]: v });",
            at("id"),
        ),
        (
            "const f = <K extends `i${string}`>(s: { id: string }, k: Exclude<K, \"id\">, v: number) => ({ ...s, [k]: v });",
            at("id"),
        ),
        (
            "const f = <K extends number>(s: { 1: string }, k: Exclude<K, 1>, v: number) => ({ ...s, [k]: v });",
            at("1"),
        ),
        // One that gives other names than it asks of.
        (
            "type Of<K> = K extends \"a\" ? \"id\" : never;\nconst f = <K extends \"a\" | \"b\">(s: { id: string }, k: Of<K>, v: number) => ({ ...s, [k]: v });",
            at("id"),
        ),
    ]);
}

#[test]
fn a_repair_tests_a_key_of_a_union_by_its_own_type() {
    let help = |source: &str| {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("one error: {diagnostics:?}");
        };
        common::rule_help(diagnostic).join("\n")
    };
    let of_an_enum = help(
        "enum E { A = \"name\", B = \"age\" }\nexport const f = (s: { name: string; age: number }, k: E, v: string) => ({ ...s, [k]: v });\n",
    );
    assert!(of_an_enum.contains("(`if (k === E.B)`)"), "{of_an_enum}");
    let of_one_member = help(
        "enum E { A = \"name\" }\nexport const f = <K extends E>(s: { name: string }, k: K, v: number) => ({ ...s, [k]: v });\n",
    );
    assert!(
        of_one_member.contains("(`if (k === E.A)`)"),
        "{of_one_member}"
    );
    let of_no_name = help(
        "enum E { \"a-b\" = \"name\", C = \"age\" }\nexport const f = (s: { name: string; age: number }, k: E, v: number) => ({ ...s, [k]: v });\n",
    );
    assert!(
        of_no_name.contains("(`if (k === E[\"a-b\"])`)"),
        "{of_no_name}"
    );
    let long = "n".repeat(3_000);
    let of_a_long_name = help(&format!(
        "export const f = (s: {{ {long}: string }}, k: \"{long}\", v: number) => ({{ ...s, [k as \"{long}\" | \"b\"]: v }});\n"
    ));
    assert!(of_a_long_name.len() < 600, "{of_a_long_name}");
    // No one type of a union's members is that of each.
    let of_a_union = help(
        "type D = { t: \"a\"; v: string } | { t: \"b\"; v: number };\nexport const f = <K extends keyof D>(d: D, k: K, v: D[K]) => ({ ...d, [k]: v });\n",
    );
    assert!(
        of_a_union.contains("(`<K extends keyof S>(k: K, value: S[K])`, `S` the one type of its union that a test leaves of the value it spreads)"),
        "{of_a_union}"
    );
    let of_numbers = help(
        "export const f = (s: { 1: string; 2: number }, k: 1 | 2, v: number) => ({ ...s, [k]: v });\n",
    );
    assert!(of_numbers.contains("(`if (k === 1)`)"), "{of_numbers}");
    let of_a_generic = help(
        "export const f = <T extends { a: string }>(s: T, k: keyof T, v: number) => ({ ...s, [k]: v });\n",
    );
    assert!(
        of_a_generic.contains("(`<K extends keyof T>(k: K, value: T[K])`)")
            && of_a_generic.contains("(`if (k === \"a\")`)"),
        "{of_a_generic}"
    );
}

#[test]
fn a_value_that_the_type_of_its_key_ties_to_it_is_accepted() {
    accepted(&[
        "const f = <K extends keyof S>(s: S, k: K, v: S[K] | undefined): S => ({ ...s, [k]: v });",
        "const f = <K extends keyof S>(s: S, k: K, v: Required<S>[K]): S => ({ ...s, [k]: v });",
        "const f = <K extends keyof S>(s: S, k: K, g: (x: S[K]) => S[K]): S => ({ ...s, [k]: g(s[k]) });",
        "const f = <K extends keyof S>(s: S, k: K, v: S[K]): S => ({ ...s, ...{ [k]: v } });",
        "type O = { [P in keyof S]: { now: S[P] } };\nconst f = <K extends keyof S>(o: Required<O>, k: K, v: S[K]) => ({ ...o, [k]: { now: v } });",
        "const f = <T extends { a: string }, K extends keyof T>(s: T, k: K, v: T[K]) => ({ ...s, [k]: v });",
        // By its bound.
        "const f = <K extends keyof S, V extends S[K]>(s: S, k: K, v: V): S => ({ ...s, [k]: v });",
        "const f = <K extends keyof S, V extends S[K], W extends V>(s: S, k: K, v: W): S => ({ ...s, [k]: v });",
    ]);
    rejected(&[
        // Of another object's member, and of the key of another.
        (
            "type O = { name: string; age: string };\nconst f = <K extends keyof S>(s: S, k: K, v: O[K]): S => ({ ...s, [k]: v });",
            ["[k]", "age", "number | undefined", "O[K]"],
        ),
        (
            "const f = <K extends keyof S, J extends keyof S>(s: S, k: K, v: S[J]): S => ({ ...s, [k]: v });",
            ["[k]", "name", "string | undefined", "S[J]"],
        ),
        (
            "const f = <K extends keyof S, J extends keyof S>(s: S, k: K | J, v: S[J]): S => ({ ...s, [k]: v });",
            ["[k]", "name", "string | undefined", "S[J]"],
        ),
        (
            "const f = <K extends keyof S, V extends S[keyof S]>(s: S, k: K, v: V): S => ({ ...s, [k]: v });",
            ["[k]", "name", "string | undefined", "V"],
        ),
    ]);
}

/// A test of what the key read tells of the value, and not of the member: it
/// may be of both types.
#[test]
fn a_read_by_the_same_key_that_a_test_narrows_is_asked_by_each_type_it_may_be_of() {
    accepted(&[
        "const f = (s: { a: string; b: number }, o: { a: string; b: number }, k: \"a\" | \"b\") => { const v = o[k]; return typeof v === \"string\" ? { ...s, [k]: v } : s; };",
        "type P = { t: \"p\"; x: number };\ntype Q = { t: \"q\"; y: string };\nconst f = (s: { a: P; b: Q }, o: { a: P | Q; b: P | Q }, k: \"b\") => { const v = o[k]; return v.t === \"q\" ? { ...s, [k]: v } : s; };",
        "type P = { t: \"p\"; x: number };\ntype Q = { t: \"q\"; y: string };\nconst f = (s: { a: P; b: Q }, o: { a: P; b: Q }, k: \"a\" | \"b\") => { const v = o[k]; return v.t === \"q\" ? { ...s, [k]: v } : s; };",
        "const f = (s: { a: { t: string }; b: string }, o: { a: { t: string } | number[]; b: string }, k: \"a\" | \"b\") => { const v = o[k]; return Array.isArray(v) ? s : { ...s, [k]: v }; };",
        // (TypeScript's test leaves out `null` too: row
        // `generic-null-after-undefined-test`, `Proposed`.)
        "const f = <K extends \"a\" | \"b\">(s: { a?: string; b: number }, o: { a?: string; b: number | null }, k: K) => { const v = o[k]; return v !== undefined ? { ...s, [k]: v } : s; };",
        "const f = (s: Required<S>, o: S, k: keyof S) => { if (o[k] === undefined) { return s; } return { ...s, [k]: o[k] }; };",
        "const f = <K extends \"a\" | \"b\">(s: { a: { t: string }; b: string }, o: { a: { t: string } | number[]; b: string }, k: K) => { const v = o[k]; return Array.isArray(v) ? s : { ...s, [k]: v }; };",
        "const f = (s: Required<S>, o: S, k: keyof S) => { const v = o[k]; const w = v; if (w === undefined) { return s; } const x = w; return [1].map(() => ({ ...s, [k]: x })); };",
    ]);
    let classes = "class An { n = \"a\"; }\nclass Dog extends An { d = 1; }\nclass Cat extends An { c = 2; }\n";
    rejected(&[
        (
            &format!(
                "{classes}const f = (s: {{ p: Cat; q: Dog }}, o: {{ p: An; q: An }}, k: \"p\" | \"q\") => {{ const v = o[k]; return v instanceof Dog ? {{ ...s, [k]: v }} : s; }};"
            ),
            ["[k]", "p", "Cat", "Dog"],
        ),
        (
            "const f = (s: { name: string; age: number }, o: Record<string, {} | null>, k: \"name\" | \"age\") => { const v = o[k]; return typeof v === \"string\" ? { ...s, [k]: v } : s; };",
            ["[k]", "age", "number", "string"],
        ),
        (
            "const f = (s: { p: { a: string }; q: { b: string } }, o: { p: { a: number }; q: { b: string } }, k: \"p\" | \"q\") => { const v = o[k]; return \"b\" in v ? { ...s, [k]: v } : s; };",
            ["[k]", "p", "{ a: string; }", "{ b: string; }"],
        ),
        (
            "const f = (s: { p: number[]; q: string[] }, o: { p: readonly (string | number)[] | string; q: string[] }, k: \"p\" | \"q\") => { const v = o[k]; return Array.isArray(v) ? { ...s, [k]: v } : s; };",
            ["[k]", "p", "number[]", "string[]"],
        ),
    ]);
}

/// A `const` of a conditional or of a `??` is each of its ways, and one that
/// it holds may be held elsewhere at a wider type.
#[test]
fn a_const_of_the_ways_of_reads_by_the_key_is_accepted() {
    accepted(&[
        "const f = (s: Required<S>, o: S, k: keyof S) => { const v = o[k] ?? s[k]; return { ...s, [k]: v }; };",
        "const f = (s: S, p: S, c: boolean, k: keyof S) => { const v = c ? s[k] : p[k]; const w = v; return { ...s, [k]: w }; };",
        "const f = (s: { a: string[]; b: number[] }, c: boolean, k: \"a\" | \"b\") => ({ ...s, [k]: c ? s[k] : [] });",
    ]);
    rejected(&[
        (
            "const f = (s: Required<S>, c: boolean, k: keyof S) => { const v = c ? s[k] : 7; return { ...s, [k]: v }; };",
            ["[k]", "name", "string", "string | number"],
        ),
        (
            "const f = (s: { a: string[]; b: number[] }, c: boolean, k: \"a\" | \"b\") => { const v = c ? s[k] : []; return { ...s, [k]: v }; };",
            ["[k]", "a", "string[]", "string[] | number[]"],
        ),
        // Two keys of one `const`: of the one it is read by alone.
        (
            "const f = (s: Required<S>, o: S, k: keyof S, j: keyof S) => { const v = o[k] ?? s[k]; return { ...s, [k]: v, [j]: v }; };",
            ["[j]", "name", "string", "string | number"],
        ),
    ]);
}

/// Past the limits of what a value is followed through it is asked by its type.
#[test]
fn a_value_of_many_ways_or_of_many_consts_is_asked_by_its_type() {
    let of_reads = |reads: usize| {
        let value = vec!["o[k]"; reads].join(" ?? ");
        format!(
            "const f = (s: Required<S>, o: S, k: keyof S) => ({{ ...s, [k]: {value} ?? s[k] }});"
        )
    };
    let of_consts = |consts: usize| {
        let mut body = "const v0 = s[k]; ".to_string();
        for at in 1..consts {
            write!(body, "const v{at} = v{}; ", at - 1).unwrap();
        }
        let last = consts - 1;
        format!(
            "const f = (s: Required<S>, k: keyof S) => {{ {body}return {{ ...s, [k]: v{last} }}; }};"
        )
    };
    let present = format!(
        "const f = (s: Required<S>, o: S, k: keyof S) => {{ const v = o[k]; return {{ ...s, [k]: v{} }}; }};",
        "!".repeat(20)
    );
    accepted(&[&of_reads(50), &of_consts(10), &present]);
    let name = ["[k]", "name", "string", "string | number"];
    rejected(&[(&of_reads(51), name), (&of_consts(11), name)]);
}

#[test]
fn a_value_that_the_same_key_reads_is_accepted() {
    accepted(&[
        "const f = (s: S, o: S, k: keyof S): S => ({ ...s, [k]: o[k] });",
        "const f = (s: S, o: S): S => { let a = s; for (const k of [\"name\", \"age\"] as const) { a = { ...a, [k]: o[k] }; } return a; };",
        "const f = (s: S, o: S, k: keyof S): S => { const v = o[k]; if (v === undefined) { return s; } return { ...s, [k]: v }; };",
        // What the tests leave of it, with and without a `!`.
        "const f = (s: Required<S>, o: S, k: keyof S) => { const v = o[k]; if (v === undefined) { return s; } return { ...s, [k]: v }; };",
        "const f = (s: Required<S>, o: S, k: keyof S) => ({ ...s, [k]: o[k]! });",
        "const f = (s: Required<S>, o: S, k: keyof S) => { const v = o[k]!; return { ...s, [k]: v }; };",
        "const f = (s: Required<S>, o: S, k: keyof S) => ({ ...s, [k]: o[k] ?? s[k] });",
        "const f = (s: S, o: S, p: S, c: boolean, k: keyof S) => ({ ...s, [k]: c ? o[k] : p[k] });",
        "const f = (s: S, k: keyof S, o?: S) => ({ ...s, [k]: o?.[k] });",
        "const f = <T extends { a: string }>(s: T, o: T): T => { let a: T = s; for (const k in o) { a = { ...a, [k]: o[k] }; } return a; };",
    ]);
    let both = |ty| ["[k]", "name", "string", ty];
    rejected(&[
        (
            "const f = (s: Required<S>, o: S, k: keyof S) => ({ ...s, [k]: o[k] });",
            both("string | number | undefined"),
        ),
        (
            "const f = (s: Required<S>, o: Required<S>, k: keyof S, j: keyof S) => ({ ...s, [k]: o[j] });",
            both("string | number"),
        ),
        (
            "const f = (s: Required<S>, o: S, k: keyof S) => ({ ...s, [k]: o[k] ?? 0 });",
            both("string | number"),
        ),
        (
            "const f = (s: Required<S>, k: keyof S, o?: Required<S>) => ({ ...s, [k]: o?.[k] });",
            both("string | number | undefined"),
        ),
        // The key is another by then.
        (
            "const f = (s: Required<S>, o: Required<S>) => { let k: keyof S = \"name\" as keyof S; const v = o[k]; k = \"age\" as keyof S; return { ...s, [k]: v }; };",
            both("string | number"),
        ),
        // A member that another object types wider, by a key of a type parameter too.
        (
            "const f = <K extends \"a\" | \"b\">(s: { a: string }, k: K, o: { a: number | string; b: string }) => ({ ...s, [k]: o[k] });",
            [
                "[k]",
                "a",
                "string",
                "{ a: string | number; b: string; }[K]",
            ],
        ),
    ]);
}

#[test]
fn many_keys_of_unions_are_checked_in_bounded_time() {
    let mut names = String::new();
    let mut members = String::new();
    for at in 0..300 {
        write!(names, "| \"m{at}\" ").unwrap();
        write!(members, "m{at}: {{ a{at}: number }}; ").unwrap();
    }
    // (Each use writes its type of 300 members out: 500 of the second form take
    // more than a program's memory, I-4079.)
    for (parameter, key, value, count) in [
        ("", "N", "s[k]", 500),
        ("", "N", "s[k] ?? s[k]", 300),
        ("<K extends N>", "K", "v", 500),
    ] {
        let keys = vec![format!("[k]: {value}"); count].join(", ");
        let source = format!(
            "type N = {names};\ntype Many = {{ {members} }};\nexport const f = {parameter}(s: Many, k: {key}, v: Many[{key}]) => ({{ ...s, {keys} }});\n"
        );
        let started = Instant::now();
        assert_eq!(found(&source).len(), 0, "{value}");
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{value}: {:?}",
            started.elapsed()
        );
    }
}

/// A type that is long to make for one name is made for as many as the rule's
/// work allows, and a value that is long to type is typed once of each type.
#[test]
fn a_value_that_costs_much_for_each_name_is_checked_in_bounded_time() {
    let mut members = String::new();
    for at in 0..300 {
        write!(members, "m{at}: {{ t: \"m{at}\"; q: number }}; ").unwrap();
    }
    let zeros = vec!["0"; 14].join(", ");
    let of_types = format!(
        "type Many = {{ {members} }};\ntype N = [{zeros}];\ntype E<K, L extends unknown[], P extends unknown[]> = K extends string ? L extends [unknown, ...infer More] ? E<K, More, [...P, 0]> | E<K, More, [...P, 1]> : number : never;\nexport function f<K extends keyof Many>(s: Many, k: K, v: {{ t: K; q: E<K, N, []> }}): Many {{ return {{ ...s, [k]: v }}; }}\n"
    );
    let mut items = String::new();
    for at in 0..1_000 {
        write!(items, "m{at}: I; ").unwrap();
    }
    let spans = "${a}".repeat(3_000);
    let of_text = format!(
        "type I = {{ readonly n: `x_${{string}}` }};\ntype Many = {{ {items} }};\nexport const f = (s: Many, o: Many, k: keyof Many, c: boolean, a: string) => ({{ ...s, [k]: c ? o[k] : {{ n: `x_y{spans}` }} }});\n"
    );
    // A test narrows a read within a function, which is asked from the start of
    // the one around it.
    let mut wide = String::new();
    for at in 0..3_000 {
        write!(wide, "m{at}: {{ a{at}: number }}; ").unwrap();
    }
    let long = "q = 1; ".repeat(10_000);
    let within = ["() => ({ ...s, [k]: v })"; 10].join(", ");
    let of_walks = format!(
        "type Many = {{ {wide} }};\nexport const f = (s: Many, o: Partial<Many>, k: keyof Many) => {{ let q = 0; const v = o[k]; if (v === undefined) {{ return []; }} {long}return [{within}]; }};\n"
    );
    for source in [of_types, of_text, of_walks] {
        let started = Instant::now();
        assert_eq!(found(&source), [], "{}", source.len());
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{:?}",
            started.elapsed()
        );
    }
}

/// What the rule asks of a key of many parts, one of which leaves names out,
/// takes no work that another key, or another literal, needs.
#[test]
fn a_key_of_many_parts_leaves_the_work_of_the_others() {
    let mut members = String::new();
    let mut names = String::new();
    for at in 0..600 {
        write!(members, "m{at}: number; ").unwrap();
        write!(names, "| \"m{at}\" ").unwrap();
    }
    let wide = format!(
        "type Many = {{ {members}x_a: string }};\nexport const f = <K extends \"q\" | \"r\">(s: Many, k: Exclude<K, \"q\"> {names}| `x_${{string}}`, v: number) => ({{ ...s, [k]: v }});\n"
    );
    let literals = ["{ ...s, [k]: v }"; 12].join(", ");
    let beside = format!(
        "type Many = {{ {members} }};\nexport const f = <K extends \"q\" | \"r\">(s: Many, k: Exclude<K, \"q\"> {names}, v: number) => [{literals}];\nexport const g = (s: {{ id: number }}, j: string) => ({{ ...s, [j]: \"x\" }});\n"
    );
    // Each bounded by the one before, by two ways.
    let mut bounds = "K0 extends \"a\" | \"b\" | Exclude<keyof T, \"id\">".to_string();
    for at in 1..15 {
        let before = at - 1;
        write!(
            bounds,
            ", K{at} extends K{before} | Exclude<K{before}, \"z{at}\">"
        )
        .unwrap();
    }
    let shared = format!(
        "export const f = <T extends {{ id: string }}, {bounds}>(s: T, k: K14, j: string, v: number) => ({{ ...s, [k]: v, [j]: v }});\n"
    );
    for (source, key) in [(wide, "[k]"), (beside, "[j]"), (shared, "[j]")] {
        let keys: Vec<String> = found(&source).into_iter().map(|(_, at, _)| at).collect();
        assert_eq!(keys, [key], "{}", source.len());
    }
}
