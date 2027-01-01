//! What `Object.values` and `Object.entries` list of a member that may be left
//! out (row `optional-member-values`, O-1136; PRF-471, the checker's
//! `option_values`), in both modes: the same script gives the values without
//! the member's `undefined` in `pin` mode, and with it in `submilli` mode.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::Duration;

use crate::loop_condition_hook_tests::timed;
use crate::profile_hook_tests::{pin, submilli};
use crate::time_limits::time_limit;

const OPTIONS: &str = "type O = { a?: number; b: number };\n";

/// Asserts that the type of `value`, in a function of the parameters
/// `parameters`, is `pinned` in `pin` mode and `ours` in `submilli` mode, with
/// no error in either.
fn typed(parameters: &str, value: &str, pinned: &str, ours: &str) {
    let source = format!(
        "{OPTIONS}function f{parameters}: void {{\n  const probe = {value};\n}}\nconsole.log(f);\n"
    );
    for (checked, expected) in [(pin(&source), pinned), (submilli(&source), ours)] {
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(checked.probes, [expected], "{source}");
    }
}

/// The codes of the errors of `source` in `submilli` mode, where `pin` mode has
/// none.
fn codes_of_the_row(source: &str) -> Vec<String> {
    assert_eq!(pin(source).diagnostics, Vec::<String>::new(), "{source}");
    submilli(source)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.split(':').next().unwrap().to_string())
        .collect()
}

#[test]
fn the_values_of_an_optional_member_have_its_undefined_in_submilli_mode() {
    for (parameters, value, pinned, ours) in [
        (
            "(o: O)",
            "Object.values(o)",
            "number[]",
            "(number | undefined)[]",
        ),
        (
            "(o: O)",
            "Object.entries(o)",
            "[string, number][]",
            "[string, number | undefined][]",
        ),
        // A generic object, by its member's type and by its bound.
        (
            "<T>(o: { a?: T; b: T })",
            "Object.values(o)",
            "T[]",
            "(T | undefined)[]",
        ),
        (
            "<T extends O>(o: T)",
            "Object.entries(o)",
            "[string, number][]",
            "[string, number | undefined][]",
        ),
        // A union, of whose members one may leave it out.
        (
            "(o: O | { c: number })",
            "Object.values(o)",
            "number[]",
            "(number | undefined)[]",
        ),
        (
            "(o: O | Record<string, number>)",
            "Object.values(o)",
            "number[]",
            "(number | undefined)[]",
        ),
        // An intersection, a mapped type, a rest and a spread.
        (
            "(o: O & { c?: string })",
            "Object.values(o)",
            "(string | number)[]",
            "(string | number | undefined)[]",
        ),
        (
            "(o: Partial<Record<\"x\" | \"y\", number>>)",
            "Object.values(o)",
            "number[]",
            "(number | undefined)[]",
        ),
        (
            "({ b, ...rest }: O)",
            "Object.values(rest)",
            "number[]",
            "(number | undefined)[]",
        ),
        (
            "(o: O)",
            "Object.values({ ...o })",
            "number[]",
            "(number | undefined)[]",
        ),
        // A spread that is made under a condition: the type of the whole has an
        // optional member, which a later write may give `undefined` (D-2123).
        (
            "(c: boolean)",
            "Object.values({ b: 1, ...(c && { a: 2 }) })",
            "number[]",
            "(number | undefined)[]",
        ),
        // By another name of the function, and of what is listed by number.
        (
            "(o: O, list = Object.values)",
            "list(o)",
            "number[]",
            "(number | undefined)[]",
        ),
        (
            "(o: { 0?: string; length: number })",
            "Object.values(o)",
            "(string | number)[]",
            "(string | number | undefined)[]",
        ),
        // A member that is `null` too, and one of `undefined` alone.
        (
            "(o: { a?: string | null })",
            "Object.values(o)",
            "(string | null)[]",
            "(string | null | undefined)[]",
        ),
    ] {
        typed(parameters, value, pinned, ours);
    }
}

#[test]
fn what_has_no_optional_member_keeps_typescripts_type() {
    for (parameters, value, ty) in [
        (
            "(o: { a: number; b: string })",
            "Object.values(o)",
            "(string | number)[]",
        ),
        (
            "(o: Record<string, number>)",
            "Object.values(o)",
            "number[]",
        ),
        (
            "(o: Record<string, number>)",
            "Object.entries(o)",
            "[string, number][]",
        ),
        ("(o: number[])", "Object.values(o)", "number[]"),
        (
            "(o: { a: number | undefined })",
            "Object.values(o)",
            "(number | undefined)[]",
        ),
        ("(o: O)", "Object.keys(o)", "string[]"),
        // The member is given a value over the option.
        ("(o: O)", "Object.values({ ...o, a: o.a ?? 0 })", "number[]"),
        // The record of an object is TypeScript's: of the two calls alone.
        (
            "(o: O, r: Record<string, number> = o)",
            "Object.values(r)",
            "number[]",
        ),
    ] {
        typed(parameters, value, ty, ty);
    }
}

#[test]
fn a_signature_of_a_programs_own_leaves_the_undefined_out_in_both_modes() {
    // Of the same shape as the prelude's, of its method's name, and of its owner's too.
    for source in [
        "function list<T>(o: { readonly [key: string]: T }): T[] { return Object.values(o); }\nfunction f(o: { a?: number; b: number }): void { const probe = list(o); }\nconsole.log(f);\n",
        "interface ObjectLike { values<T>(o: { readonly [key in string]: T } | { readonly length: number; readonly [key: number]: T }): T[] }\nfunction f(l: ObjectLike, o: { a?: number; b: number }): void { const probe = l.values(o); }\nconsole.log(f);\n",
        "interface ObjectConstructor { values<T>(o: { readonly [key in string]: T } | { readonly length: number; readonly [key: number]: T }): T[] }\nfunction f(l: ObjectConstructor, o: { a?: number; b: number }): void { const probe = l.values(o); }\nconsole.log(f);\n",
    ] {
        for checked in [pin(source), submilli(source)] {
            assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
            assert_eq!(checked.probes, ["number[]"], "{source}");
        }
    }
}

#[test]
fn a_use_that_takes_no_undefined_is_rejected_in_submilli_mode() {
    for (body, codes) in [
        (
            "number { return Object.values(o).reduce((t, n) => t + n, 0); }",
            &["TS18048"][..],
        ),
        ("number[] { return Object.values(o); }", &["TS2322"]),
        (
            "[string, number][] { return Object.entries(o); }",
            &["TS2322"],
        ),
        (
            "number { return Math.max(...Object.values(o)); }",
            &["TS2345"],
        ),
        (
            "Record<string, number> { return Object.fromEntries(Object.entries(o)); }",
            &["TS2322"],
        ),
        (
            "number { let t = 0; for (const [, v] of Object.entries(o)) { t += v; } return t; }",
            &["TS18048"],
        ),
        // The type argument is written: the object is no record of it there.
        (
            "number { return Object.values<number>(o).length; }",
            &["TS2345"],
        ),
        (
            "number { return Object.entries<number>(o).length; }",
            &["TS2345"],
        ),
    ] {
        let source = format!(
            "{OPTIONS}function f(o: O): {body}\nconsole.log(f({{ a: undefined, b: 1 }}));\n"
        );
        assert_eq!(codes_of_the_row(&source), codes, "{source}");
    }
}

#[test]
fn a_written_type_argument_takes_each_option_with_its_undefined() {
    // By a part of an intersection, by a bound, and by an array's `length`.
    for (object, value) in [
        (
            "{ a?: number; b: number } & Record<string, number>",
            "{ b: 1 }",
        ),
        ("{ b: number } & { a?: number }", "{ b: 1 }"),
        ("{ a?: number; length: number }", "{ length: 1 }"),
        ("{ a?: number } | { b: number }", "{ b: 1 }"),
        ("Partial<Record<\"a\" | \"b\", number>>", "{}"),
    ] {
        for call in ["Object.values<number>(o)", "Object.entries<number>(o)"] {
            for function in [
                format!("function f(o: {object}): number {{ return {call}.length; }}"),
                format!("function f<T extends {object}>(o: T): number {{ return {call}.length; }}"),
            ] {
                let source = format!("{function}\nconsole.log(f({value}));\n");
                assert_eq!(codes_of_the_row(&source), ["TS2345"], "{source}");
                let taken = source.replacen("<number>(o)", "<number | undefined>(o)", 1);
                assert_eq!(codes_of_the_row(&taken), Vec::<String>::new(), "{taken}");
            }
        }
    }
    // A type that takes the `undefined` takes the object where TypeScript does, which
    // asks no more of a member than it did (row `array-like-object-values`).
    for object in [
        "{ a?: string; length: number }",
        "{ length: number } & { a?: string }",
        "{ a?: string } & Record<string, number>",
        "{ a?: string; length: number } | { b: number }",
    ] {
        for call in ["Object.values<number", "Object.entries<number"] {
            let source = format!(
                "function f(o: {object}): number {{ return {call} | undefined>(o).length; }}\nconsole.log(f);\n"
            );
            assert_eq!(codes_of_the_row(&source), Vec::<String>::new(), "{source}");
            let refused = source.replacen(" | undefined>(o)", ">(o)", 1);
            assert_eq!(codes_of_the_row(&refused), ["TS2345"], "{refused}");
        }
    }
    // An array has its elements, and no option; nor has a record.
    for object in ["number[]", "Record<string, number>", "[number, number]"] {
        let source = format!(
            "function f(o: {object}): number {{ return Object.values<number>(o).length; }}\nconsole.log(f);\n"
        );
        assert_eq!(codes_of_the_row(&source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_use_that_takes_an_undefined_is_accepted() {
    for body in [
        "number { return Object.values(o).filter((v) => v !== undefined).reduce((t, n) => t + n, 0); }",
        "[string, number][] { return Object.entries(o).filter((e): e is [string, number] => e[1] !== undefined); }",
        "string { return Object.entries(o).map(([k, v]) => `${k}=${v}`).join(\"&\"); }",
        "number { let t = 0; for (const v of Object.values(o)) { if (v !== undefined) { t += v; } } return t; }",
        "number { return Object.values(o).reduce((t: number, n) => t + (n ?? 0), 0); }",
        "(number | undefined)[] { return Object.values(o); }",
        "number { return Object.values<number | undefined>(o).length; }",
        "string { return JSON.stringify(Object.values(o)); }",
        // A record takes the object, as in TypeScript.
        "Record<string, number> { return o; }",
        "Record<string, number> { const r: Record<string, number> = { ...o }; return r; }",
    ] {
        let source =
            format!("{OPTIONS}function f(o: O): {body}\nconsole.log(f({{ a: 2, b: 1 }}));\n");
        assert_eq!(codes_of_the_row(&source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_call_of_an_object_of_many_optional_members_is_bounded() {
    // One relation for each member, and one union of them all.
    let mut source = String::from("type O = {");
    for member in 0..4_000 {
        write!(source, " m{member}?: {{ v{member}: number }};").unwrap();
    }
    source.push_str(" };\n");
    for call in 0..200 {
        writeln!(
            source,
            "function f{call}(o: O): number {{ return Object.values(o).length; }}"
        )
        .unwrap();
    }
    source.push_str("function g(o: O): number { return Object.values<{ v0?: number } | undefined>(o).length; }\nconsole.log(f0, g);\n");
    let (checked, took) = timed(source);
    let codes: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|text| text.get(..7))
        .collect();
    assert!(codes.len() <= 1, "{codes:?}");
    assert!(took < time_limit(Duration::from_secs(10)), "{took:?}");
}
