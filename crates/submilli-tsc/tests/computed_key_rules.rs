//! The rule after the check of a computed name that may write a member of an
//! object literal which its value is not of (row `computed-key-over-member`,
//! O-993, STC0677; PRF-397, D-2040, `computed_key_rules`), through the API.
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
        // Of literal types (row `computed-key-of-a-union` is `Proposed`).
        "const f = <K extends keyof S>(s: S, k: K, v: S[K]): S => ({ ...s, [k]: v });",
        "const f = (s: S, k: \"name\" | \"age\", v: string): S => ({ ...s, [k]: v });",
        "const f = <T extends { a: string }>(s: T, k: keyof T, v: T[keyof T]) => ({ ...s, [k]: v });",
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
        "function f<T extends { id: string }>(s: T, k: keyof T, v: T[keyof T]) { return { ...s, [k]: v }; }",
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
