//! The predicates a program writes (PRF-006, D-1012, `predicate_rules`):
//! row `user-predicates` (the operator's O-43, STC0082), a type guard whose
//! body does not narrow to what it says; row `guard-false-branch` (O-138,
//! STC0083), one that is `false` for a value of the type it says, and a
//! call of one of two guards; row `assertion-predicates` (O-139, STC0084),
//! an assertion that returns where it does not hold; row
//! `inferred-guard-default` (O-207, STC0088, PRF-033), a guard TypeScript
//! infers that its body does not show. TypeScript accepts
//! each rejected program (`tsc --strict`); `pin` mode is unchanged. The
//! relation of two predicates' function types is the checker's
//! (`signature_hooks.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::{Diagnostic, Help};

const GUARD: &str = "user-predicates";
const FALSE_BRANCH: &str = "guard-false-branch";
const ASSERTION: &str = "assertion-predicates";
const INFERRED: &str = "inferred-guard-default";

/// The types the programs guard.
const SHAPES: &str = "type Circle = { kind: \"circle\"; r: number };\ntype Square = { kind: \"square\"; s: number };\ntype Shape = Circle | Square;\n";

/// The product's structured diagnostics of `source` and the pin's.
fn both(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    let ours = submilli_tsc::oracle::check_submilli_with(common::WITH_DELETE, source, &request)
        .unwrap()
        .expect("no syntax error");
    (ours, pin)
}

/// A diagnostic as the tests read it: its code, the text it spans, its
/// row.
type Seen = (String, String, Option<&'static str>);

fn seen(source: &str, diagnostics: &[Diagnostic]) -> Vec<Seen> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.code.to_string(),
                source[start..end].to_string(),
                diagnostic.rule,
            )
        })
        .collect()
}

/// The code of the row `row`.
fn error(at: &str, row: &'static str) -> Seen {
    let code = match row {
        GUARD => "STC0082",
        FALSE_BRANCH => "STC0083",
        INFERRED => "STC0088",
        _ => "STC0084",
    };
    (code.to_string(), at.to_string(), Some(row))
}

/// Asserts that `source` has the errors `expected` alone in `submilli`
/// mode (but a feature's that is off: overloads) and none in `pin` mode;
/// gives them.
fn rejected(source: &str, expected: &[Seen]) -> Vec<Diagnostic> {
    let (mut ours, pin) = both(source);
    ours.retain(|diagnostic| diagnostic.rule != Some("feature:overloads"));
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(seen(source, &ours), expected, "{source}\n{ours:#?}");
    ours
}

/// Asserts that `source` compiles: no diagnostic of the check, the layer
/// or the lowering.
fn compiles(source: &str) {
    let (_, diagnostics) = common::typecheck_to_typed_ast(source, FileId(4));
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
}

/// The notes of `diagnostic`'s help.
fn notes(diagnostic: &Diagnostic) -> Vec<String> {
    diagnostic
        .help
        .iter()
        .filter_map(|help| match help {
            Help::Note { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------
// user-predicates (O-43)
// ---------------------------------------------------------------------

#[test]
fn a_guard_whose_body_narrows_to_its_type_is_accepted() {
    for body in [
        // The tests TypeScript narrows by.
        "function isString(x: unknown): x is string {\n  return typeof x === \"string\";\n}\n",
        "function isError(x: unknown): x is Error {\n  return x instanceof Error;\n}\n",
        "function isCircle(s: Shape): s is Circle {\n  return s.kind === \"circle\";\n}\n",
        "function isCircle(s: Shape): s is Circle {\n  return \"r\" in s;\n}\n",
        "function isObject(x: unknown): x is object {\n  return typeof x === \"object\" && x !== null;\n}\n",
        "function isBoolean(x: unknown): x is boolean {\n  return x === true || x === false;\n}\n",
        "function isLetter(x: string): x is \"a\" | \"b\" {\n  return x === \"a\" || x === \"b\";\n}\n",
        "const isArray = (x: unknown): x is unknown[] => Array.isArray(x);\n",
        // Through another guard, a constant that holds the test, `!`.
        "function isText(x: unknown): x is string {\n  return typeof x === \"string\";\n}\nfunction isAlso(x: unknown): x is string {\n  return isText(x);\n}\n",
        "function isString(x: unknown): x is string {\n  const text = typeof x === \"string\";\n  return text;\n}\n",
        "function isNumber(x: string | number): x is number {\n  return !(typeof x === \"string\");\n}\n",
        // Of several `return`s, and a `switch`: exact, though TypeScript
        // infers no predicate of them.
        "function isNumber(x: number | string): x is number {\n  if (typeof x === \"number\") {\n    return true;\n  }\n  return false;\n}\n",
        "function isCircle(s: Shape): s is Circle {\n  switch (s.kind) {\n    case \"circle\":\n      return true;\n    default:\n      return false;\n  }\n}\n",
        // A type wider than the test's that the parameter's type makes the
        // same.
        "function present(x: number | string | undefined): x is number | string {\n  return x !== undefined;\n}\n",
        // Of `this`, of a type parameter, of an expression that throws.
        "class Item {\n  v = 1;\n  isLeaf(): this is Leaf {\n    return this instanceof Leaf;\n  }\n}\nclass Leaf extends Item {\n  leaf = 1;\n}\n",
        "function present<T>(x: T | undefined): x is T & ({} | null) {\n  return x !== undefined;\n}\n",
        "function present<T>(x: T | null | undefined): x is T & {} {\n  return x !== undefined && x !== null;\n}\n",
        "function fail(): never {\n  throw new Error(\"no\");\n}\nfunction isString(x: unknown): x is string {\n  if (x === null) {\n    return fail();\n  }\n  return typeof x === \"string\";\n}\n",
        // A callback's.
        "const words = [\"a\", null].filter((v): v is string => v !== null);\nconsole.log(words.length);\n",
        // An overload, held at the implementation.
        "function isText(x: string | number): x is string;\nfunction isText(x: unknown): x is string;\nfunction isText(x: unknown): x is string {\n  return typeof x === \"string\";\n}\n",
        // A closure's own `return`s are not the guard's.
        "function isString(x: unknown): x is string {\n  const five = (): number => {\n    return 5;\n  };\n  return five() > 1 && typeof x === \"string\" || typeof x === \"string\";\n}\n",
    ] {
        let source = format!("{SHAPES}{body}");
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        let own: Vec<_> = ours
            .iter()
            .filter(|diagnostic| common::is_unkept_predicate(&diagnostic.message))
            .collect();
        assert!(own.is_empty(), "{source}\n{own:#?}");
    }
}

#[test]
fn a_guard_whose_body_does_not_narrow_is_rejected() {
    for (body, at) in [
        // Nothing tested.
        (
            "function lie(x: number | string): x is number {\n  return true;\n}\n",
            "true",
        ),
        // A test TypeScript narrows nothing by.
        (
            "function isCircle(s: Shape): s is Circle {\n  return s.kind.startsWith(\"c\");\n}\n",
            "s.kind.startsWith(\"c\")",
        ),
        // One `return` of several.
        (
            "function f(x: unknown): x is string {\n  if (typeof x === \"string\") {\n    return true;\n  }\n  if (x === 1) {\n    return true;\n  }\n  return false;\n}\n",
            "true",
        ),
        // An arrow function, a method, a function expression.
        (
            "const f = (x: string | number): x is string => true;\n",
            "true",
        ),
        (
            "class T {\n  is(x: string | number): x is string {\n    return true;\n  }\n}\n",
            "true",
        ),
        (
            "const f = function (x: string | number): x is string {\n  return true;\n};\n",
            "true",
        ),
        // Of `this`.
        (
            "class Item {\n  tag = \"a\";\n  isLeaf(): this is Leaf {\n    return this.tag === \"leaf\";\n  }\n}\nclass Leaf extends Item {\n  leaf = 1;\n}\n",
            "this.tag === \"leaf\"",
        ),
        // The test is in a function within, not the guard's own.
        (
            "function f(x: unknown): x is string {\n  const g = (): boolean => typeof x === \"string\";\n  return g();\n}\n",
            "g()",
        ),
        // A guard called at another value.
        (
            "function isText(x: unknown): x is string {\n  return typeof x === \"string\";\n}\nfunction f(x: unknown, y: unknown): x is string {\n  return isText(y);\n}\n",
            "isText(y)",
        ),
    ] {
        let source = format!("{SHAPES}{body}");
        rejected(&source, &[error(at, GUARD)]);
    }
}

#[test]
fn a_guard_says_nothing_of_a_generic_instances_type_arguments() {
    // `x instanceof Box` is a `Box<any>` to TypeScript, which is of every
    // `Box`'s type: a `Box<string>` would be read as a number's.
    let boxes = "class Box<T> {\n  constructor(public v: T) {}\n}\nclass Leaf<T> extends Box<T> {\n  leaf = 1;\n}\nclass Pair<A, B> extends Box<A> {\n  constructor(\n    a: A,\n    public other: B,\n  ) {\n    super(a);\n  }\n}\n";
    for (body, at) in [
        (
            "function f(x: unknown): x is Box<number> {\n  return x instanceof Box;\n}\n",
            "x instanceof Box",
        ),
        (
            "function f(x: unknown): x is { v: number } {\n  return x instanceof Box;\n}\n",
            "x instanceof Box",
        ),
        (
            "function f(x: unknown): x is Map<string, number> {\n  return x instanceof Map;\n}\n",
            "x instanceof Map",
        ),
        // A subclass's parameter its base does not have, and one of two
        // bases that say otherwise.
        (
            "function f(x: Box<number>): x is Pair<number, string> {\n  return x instanceof Pair;\n}\n",
            "x instanceof Pair",
        ),
        (
            "function f(x: Box<number> | Box<string>): x is Leaf<number> {\n  return x instanceof Leaf;\n}\n",
            "x instanceof Leaf",
        ),
    ] {
        rejected(&format!("{boxes}{body}"), &[error(at, GUARD)]);
    }
    // At `unknown`, or as the value's own type says.
    for body in [
        "function f(x: unknown): x is Map<unknown, unknown> {\n  return x instanceof Map;\n}\n",
        "function f(x: Map<string, number> | string): x is Map<string, number> {\n  return x instanceof Map;\n}\n",
        "function f(x: Box<number> | string): x is Box<number> {\n  return x instanceof Box;\n}\n",
        "function f(x: Box<number>): x is Leaf<number> {\n  return x instanceof Leaf;\n}\n",
        "function f(x: Box<number>): x is Pair<number, unknown> {\n  return x instanceof Pair;\n}\n",
    ] {
        rejected(&format!("{boxes}{body}"), &[]);
    }
}

#[test]
fn an_object_is_a_record_of_unknown_and_no_other_shape() {
    let test = "typeof v === \"object\" && v !== null";
    // Whatever object it is, a `Record<string, unknown>` says nothing of it.
    for ty in [
        "Record<string, unknown>",
        "{ [k: string]: unknown }",
        "{ readonly [k: string]: unknown }",
        "Record<string, unknown> | string",
    ] {
        let test = if ty.ends_with("string") {
            format!("{test} || typeof v === \"string\"")
        } else {
            test.to_string()
        };
        rejected(
            &format!("function f(v: unknown): v is {ty} {{\n  return {test};\n}}\n"),
            &[],
        );
    }
    rejected(
        &format!(
            "function f(v: unknown): v is Record<string, unknown> & {{ id: unknown }} {{\n  return {test} && \"id\" in v;\n}}\nfunction g(v: unknown): asserts v is Record<string, unknown> {{\n  if (typeof v !== \"object\" || v === null) {{\n    throw new Error(\"no\");\n  }}\n}}\n"
        ),
        &[],
    );
    for ty in [
        "Record<string, number>",
        "Record<string, unknown> & { id: unknown }",
        "Record<string, unknown> & { id: number }",
        "{ [k: string]: unknown; id: number }",
        "unknown[]",
        "() => unknown",
    ] {
        rejected(
            &format!("function f(v: unknown): v is {ty} {{\n  return {test};\n}}\n"),
            &[error(test, GUARD)],
        );
    }
    // `null` is no record.
    rejected(
        "function f(v: unknown): v is Record<string, unknown> {\n  return typeof v === \"object\";\n}\n",
        &[error("typeof v === \"object\"", GUARD)],
    );
}

/// Row `record-guard-array` (O-208): a guard at an object of an index
/// signature of `unknown` may leave arrays out, which no array type is
/// assignable to.
#[test]
fn a_guard_of_a_record_may_leave_arrays_out() {
    let record = "Record<string, unknown>";
    let test = "typeof v === \"object\" && v !== null";
    for (parameter, ty, body) in [
        (
            "unknown",
            record,
            format!("return {test} && !Array.isArray(v);"),
        ),
        (
            "unknown",
            "{ [key: string]: unknown }",
            format!("if (Array.isArray(v)) return false;\n  return {test};"),
        ),
        (
            "unknown",
            record,
            "return !(typeof v !== \"object\" || v === null || Array.isArray(v));".to_string(),
        ),
        (
            "object | string",
            record,
            "return typeof v !== \"string\" && !Array.isArray(v);".to_string(),
        ),
        (
            "unknown",
            "Record<string, unknown> & { id: unknown }",
            format!("return {test} && !Array.isArray(v) && \"id\" in v;"),
        ),
        // (A test of a member after the array's: the ways of an array are
        // no other value's.)
        (
            "unknown",
            "Record<string, unknown> & { type: string }",
            format!(
                "return {test} && !Array.isArray(v) && \"type\" in v && typeof v.type === \"string\";"
            ),
        ),
        (
            "Record<string, unknown> | string",
            "Record<string, unknown> & { type: string }",
            "return typeof v === \"object\" && !Array.isArray(v) && typeof v.type === \"string\";"
                .to_string(),
        ),
    ] {
        compiles(&format!(
            "function f(v: {parameter}): v is {ty} {{\n  {body}\n}}\nfunction g(v: unknown): number {{\n  return f(v as string) ? 1 : 0;\n}}\nconsole.log(g(\"a\"));\n"
        ));
    }
}

/// The types of a JSON value.
const JSON: &str = "type Json = string | number | boolean | null | Json[] | JsonObject;\ntype JsonObject = { [key: string]: Json };\n";

/// Row `record-guard-array` (O-208, D-1019): so may one at an object of an
/// index signature of any type that no array of the value is assignable to.
#[test]
fn a_guard_of_a_json_object_may_leave_arrays_out() {
    let test = "typeof v === \"object\" && v !== null";
    for (parameter, ty, body) in [
        (
            "Json",
            "JsonObject",
            format!("return {test} && !Array.isArray(v);"),
        ),
        (
            "Json | undefined",
            "JsonObject",
            "return v !== undefined && v !== null && !Array.isArray(v) && typeof v === \"object\";"
                .to_string(),
        ),
        (
            "Json",
            "JsonObject",
            format!("if (Array.isArray(v)) return false;\n  return {test};"),
        ),
        (
            "JsonObject | string[]",
            "JsonObject",
            "return !Array.isArray(v);".to_string(),
        ),
        (
            "Record<string, number> | [string, number]",
            "Record<string, number>",
            "return !Array.isArray(v);".to_string(),
        ),
        (
            "{ [key: string]: string | number; id: string } | string",
            "{ [key: string]: string | number; id: string }",
            "return typeof v !== \"string\" && !Array.isArray(v);".to_string(),
        ),
    ] {
        compiles(&format!(
            "{JSON}function f(v: {parameter}): v is {ty} {{\n  {body}\n}}\n"
        ));
    }
}

/// One at an object that an array is assignable to, or of no `string` index
/// signature, may not.
#[test]
fn a_guard_that_an_array_is_assignable_to_is_rejected() {
    let test = "typeof v === \"object\" && v !== null";
    for (parameter, ty) in [
        ("Json", "JsonObject | Json[]"),
        ("Json", "JsonObject | string[]"),
        ("{ size: number } | string", "{ size: number }"),
        (
            "{ [index: number]: string } | string",
            "{ [index: number]: string }",
        ),
    ] {
        let ty_text = format!("v is {ty}");
        rejected(
            &format!(
                "{JSON}function f(v: {parameter}): {ty_text} {{\n  return typeof v === \"object\" && v !== null && !Array.isArray(v);\n}}\n"
            ),
            &[error(&ty_text, FALSE_BRANCH)],
        );
    }
    // (An array is assignable to an index signature of `any`.)
    let any = "v is { [key: string]: any }";
    rejected(
        &format!(
            "function f(v: {{ [key: string]: any }} | string): {any} {{\n  return typeof v !== \"string\" && !Array.isArray(v);\n}}\n"
        ),
        &[
            error(any, FALSE_BRANCH),
            ("STC0065".to_string(), "any".to_string(), Some("any-ban")),
            ("STC0065".to_string(), "any".to_string(), Some("any-ban")),
        ],
    );
    for ty in [
        "Record<string, unknown> | string[]",
        "Record<string, unknown> | unknown[]",
        "object",
        // (Of which every array is.)
        "{ [index: number]: unknown }",
    ] {
        let ty_text = format!("v is {ty}");
        rejected(
            &format!(
                "function f(v: unknown): {ty_text} {{\n  return {test} && !Array.isArray(v);\n}}\n"
            ),
            &[error(&ty_text, FALSE_BRANCH)],
        );
    }
}

#[test]
fn a_guard_of_a_record_by_its_truth_is_accepted() {
    // A record may be falsy to `!` (O-190, a primitive held through `{}`);
    // what a guard's body leaves is TypeScript's (D-1209).
    for source in [
        "export function g(v: unknown): v is Record<string, unknown> { return !!v && typeof v === \"object\"; }\n",
        "export function g(v: unknown): v is Record<string, unknown> { if (!v || typeof v !== \"object\") { return false; } return true; }\n",
        "export function g(v: string | Record<string, number>): v is Record<string, number> { return typeof v !== \"string\"; }\n",
        "export function g(v: Record<string, unknown> | null): v is Record<string, unknown> { return v ? true : false; }\n",
        "export function g(v: Record<string, string> | undefined): v is undefined { return !v; }\n",
        "export function g(v: Record<string, string> | undefined): asserts v { if (!v) { throw new Error(\"none\"); } }\n",
        "export function g(c: { env?: Record<string, string> }): c is { env: Record<string, string> } { return !!c.env; }\n",
        // By a member that tells a union's types, written and inferred.
        "type Ok = { data: Record<string, unknown>; error?: undefined };\ntype Res = Ok | { data?: undefined; error: string };\nexport function isOk(r: Res): r is Ok { return !!r.data; }\nexport function oks(rs: Res[]): Ok[] { return rs.filter((r) => !!r.data); }\n",
        "type U = { t: \"a\"; h: Record<string, string> } | { t: \"b\"; h: null };\nexport function a(xs: U[]): \"a\"[] { return xs.filter((x) => !!x.h).map((x) => x.t); }\nexport function b(xs: U[]): \"b\"[] { return xs.filter((x) => !x.h).map((x) => x.t); }\n",
        // Of a type parameter whose constraint is a record, a view or a member.
        "export function has<T extends Record<string, unknown>>(y: T | undefined): y is T { return !!y; }\nexport function compact<T extends Record<string, unknown>>(v: (T | undefined)[]): T[] { return v.filter((x) => !!x); }\n",
        "export function has<T, U extends Partial<T>>(y: U | undefined): y is U { return !!y; }\n",
        "export function has<T>(y: (T & Record<string, unknown>) | undefined): y is T & Record<string, unknown> { return !!y; }\n",
        "interface M { a: Record<string, unknown>; b: Record<string, number> }\nexport function has<K extends keyof M>(y: M[K] | undefined): y is M[K] { return !!y; }\n",
    ] {
        compiles(source);
    }
}

#[test]
fn a_guard_of_a_type_parameter_by_its_truth_is_rejected() {
    // A type parameter may be a falsy primitive to TypeScript too: what a test
    // of its truth leaves out is no `T & {}` told (D-1209).
    for ty in ["T & {}", "NonNullable<T>"] {
        let ty_text = format!("y is {ty}");
        rejected(
            &format!("export function present<T>(y: T | undefined): {ty_text} {{ return !!y; }}\n"),
            &[error(&ty_text, FALSE_BRANCH)],
        );
    }
}

#[test]
fn a_test_of_a_type_parameter_s_truth_infers_no_guard() {
    for source in [
        "function present<T>(y: T | undefined) { return !!y; }\nexport function f(m: number | undefined): undefined { if (present(m)) { return undefined; } return m; }\n",
        "const p = <T,>(y: T | undefined | null) => !!y;\nexport function g(k: number | null): null { if (p(k)) { return null; } const u: null = k; return u; }\n",
        "export function compact<T>(v: (T | undefined | null)[]): T[] { return v.filter((x) => !!x); }\n",
    ] {
        let (ours, pin) = both(source);
        for diagnostics in [ours, pin] {
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].code.to_string(), "TS2322", "{source}");
        }
    }
}

/// Nor may one that leaves another object out, or whose type has an array.
#[test]
fn a_guard_of_a_record_that_leaves_another_value_out_is_rejected() {
    let test = "typeof v === \"object\" && v !== null";
    // A record that is no array may still be another object.
    for left_out in ["v instanceof Map", "Array.isArray(v) || v instanceof Set"] {
        rejected(
            &format!(
                "function f(v: unknown): v is Record<string, unknown> {{\n  return {test} && !({left_out});\n}}\n"
            ),
            &[error("v is Record<string, unknown>", FALSE_BRANCH)],
        );
    }
    // One whose member's test leaves another value out.
    let typed = "v is Record<string, unknown> & { type: string }";
    rejected(
        &format!(
            "function f(v: unknown): {typed} {{\n  return {test} && !Array.isArray(v) && Object.keys(v).length > 1 && \"type\" in v && typeof v.type === \"string\";\n}}\n"
        ),
        &[error(typed, FALSE_BRANCH)],
    );
    // A type that states an array which is a record too.
    let both = "Record<string, unknown> & unknown[]";
    rejected(
        &format!(
            "function f(v: unknown): v is {both} {{\n  return Array.isArray(v) && v.length > 0;\n}}\n"
        ),
        &[error(&format!("v is {both}"), FALSE_BRANCH)],
    );
    rejected(
        &format!(
            "type B = {both};\nfunction f(v: B | string): v is B {{\n  return typeof v !== \"string\" && v.length > 0;\n}}\n"
        ),
        &[error("v is B", FALSE_BRANCH)],
    );
    // An array that is no record.
    rejected(
        "function f(v: Record<string, unknown> | number[]): v is number[] {\n  return Array.isArray(v) && v.length > 0;\n}\n",
        &[error("v is number[]", FALSE_BRANCH)],
    );
}

#[test]
fn a_predicate_of_a_parameter_the_body_replaces_is_rejected() {
    for (body, at, row, reason) in [
        (
            "function f(x: string | undefined = \"a\"): x is string {\n  return typeof x === \"string\";\n}\n",
            "typeof x === \"string\"",
            GUARD,
            "the parameter has a default",
        ),
        (
            "function f(x: string | number): x is string {\n  if (x === 1) {\n    return false;\n  }\n  x = \"a\";\n  return typeof x === \"string\";\n}\n",
            "typeof x === \"string\"",
            GUARD,
            "the function assigns the parameter",
        ),
        (
            "function f(x: string | number): asserts x is string {\n  x = \"a\";\n}\n",
            "asserts x is string",
            ASSERTION,
            "the function assigns the parameter",
        ),
        // The implementation of an overload has another name's pattern.
        (
            "function f(x: { k: string | number }): x is { k: string };\nfunction f({ k }: { k: string | number }): boolean {\n  return typeof k === \"string\";\n}\n",
            "typeof k === \"string\"",
            GUARD,
            "the implementation has no parameter of its own",
        ),
    ] {
        let found = rejected(body, &[error(at, row)]);
        assert!(found[0].message.contains(reason), "{found:#?}");
        assert!(notes(&found[0])[0].contains("as it was passed"));
    }
}

#[test]
fn a_guards_error_names_what_its_body_tests_and_its_repairs_compile() {
    let source = format!(
        "{SHAPES}function isCircle(s: Shape): s is Circle {{\n  return s.kind.startsWith(\"c\");\n}}\n"
    );
    let found = rejected(&source, &[error("s.kind.startsWith(\"c\")", GUARD)]);
    assert_eq!(
        found[0].message,
        "the guard says `s is Circle`, but its body does not narrow `s` to `Circle`: at `s.kind.startsWith(\"c\")`, `true` is returned here with `s` of type `Shape`, whose `s.kind` no test shows to be `\"circle\"`"
    );
    // (At the `return`, with the predicate related.)
    assert_eq!(found[0].related.len(), 1);
    assert_eq!(
        found[0].related[0].message,
        "the guard says `s is Circle` here"
    );
    assert_eq!(
        notes(&found[0]),
        [
            "write the body as a test that narrows `s` to `Circle` (test `s.kind` too, by a comparison, a `typeof` or a guard of it), or remove the predicate and write `s as Circle` where the value is used, a cast checked at run time"
        ]
    );
    compiles(&format!(
        "{SHAPES}function isCircle(s: Shape): s is Circle {{\n  return s.kind === \"circle\";\n}}\nfunction main(s: Shape): number {{\n  return isCircle(s) ? s.r : s.s;\n}}\n"
    ));
    compiles(&format!(
        "{SHAPES}function isCircle(s: Shape): boolean {{\n  return s.kind.startsWith(\"c\");\n}}\nfunction main(s: Shape): number {{\n  return isCircle(s) ? (s as Circle).r : 0;\n}}\n"
    ));
    // The first place, their number in the text, the others related.
    let source = "function f(x: unknown): x is string {\n  if (x === 1) {\n    return true;\n  }\n  if (x === 2) {\n    return true;\n  }\n  return x === 3;\n}\n";
    let found = rejected(source, &[error("true", GUARD)]);
    assert!(
        found[0].message.ends_with("and at 2 more places"),
        "{}",
        found[0].message
    );
    assert_eq!(found[0].related.len(), 3);
    // A cast to a function type is no repair (row `cast-targets`).
    let source =
        "function f(x: unknown): x is () => number {\n  return typeof x === \"function\";\n}\n";
    let found = rejected(source, &[error("typeof x === \"function\"", GUARD)]);
    assert!(!notes(&found[0])[0].contains("a cast"), "{found:#?}");
}

// ---------------------------------------------------------------------
// guard-false-branch (O-138)
// ---------------------------------------------------------------------

#[test]
fn a_guard_false_for_a_value_of_its_type_is_rejected() {
    for (body, at) in [
        // More than the type's test.
        (
            "function short(x: string | number): x is string {\n  return typeof x === \"string\" && x.length < 3;\n}\n",
            "x is string",
        ),
        // One of the type's parts only.
        (
            "function f(x: string | number | null): x is string | number {\n  return typeof x === \"string\";\n}\n",
            "x is string | number",
        ),
        // Never `true`.
        (
            "function f(x: string | number): x is string {\n  return false;\n}\n",
            "x is string",
        ),
        // One `return false` of several.
        (
            "function f(x: string | number, no: boolean): x is string {\n  if (no) {\n    return false;\n  }\n  return typeof x === \"string\";\n}\n",
            "x is string",
        ),
        // `T` may hold `undefined`.
        (
            "function defined<T>(x: T | undefined): x is T {\n  return x !== undefined;\n}\n",
            "x is T",
        ),
        // Of `this`.
        (
            "class Item {\n  n = 1;\n  isLeaf(): this is Leaf {\n    return this instanceof Leaf && this.n > 1;\n  }\n}\nclass Leaf extends Item {\n  leaf = 1;\n}\n",
            "this is Leaf",
        ),
        // A class of the same members, which TypeScript takes out too.
        (
            "class Cat {\n  name = \"c\";\n}\nclass Dog {\n  name = \"d\";\n}\nfunction isDog(x: Cat | Dog): x is Dog {\n  return x instanceof Dog;\n}\n",
            "x is Dog",
        ),
    ] {
        rejected(body, &[error(at, FALSE_BRANCH)]);
    }
}

#[test]
fn a_false_branchs_error_names_what_the_body_tests_and_its_repairs_compile() {
    let source = "function short(x: string | number): x is string {\n  return typeof x === \"string\" && x.length < 3;\n}\n";
    let found = rejected(source, &[error("x is string", FALSE_BRANCH)]);
    assert_eq!(
        found[0].message,
        "the guard says `x is string`, so a caller takes `string` out of the type of `x` where it returns `false`, but its body does not show that it returns `true` for every `string`: at `typeof x === \"string\" && x.length < 3`, `false` is returned here with `x` possibly of type `string`"
    );
    assert_eq!(
        notes(&found[0]),
        [
            "write the body as the one test that is true for every `string` and test the rest at the call, or remove the predicate (the function then returns a `boolean`)"
        ]
    );
    assert_eq!(found[0].related.len(), 1);
    // The one exact test, the rest at the call.
    compiles(
        "function isText(x: string | number): x is string {\n  return typeof x === \"string\";\n}\nfunction main(x: string | number): number {\n  return isText(x) && x.length < 3 ? x.length : 0;\n}\n",
    );
    // The predicate removed.
    compiles(
        "function short(x: string | number): boolean {\n  return typeof x === \"string\" && x.length < 3;\n}\nfunction main(x: string | number): number {\n  return short(x) ? 1 : 0;\n}\n",
    );
    // Where TypeScript infers one, the repair says which.
    let source = "function defined<T>(x: T | undefined): x is T {\n  return x !== undefined;\n}\n";
    let found = rejected(source, &[error("x is T", FALSE_BRANCH)]);
    assert!(
        notes(&found[0])[0].contains("(TypeScript infers `x is T & ({} | null)` from the body)"),
        "{found:#?}"
    );
    compiles(
        "function defined<T>(x: T | undefined) {\n  return x !== undefined;\n}\nfunction main(): number {\n  const xs: (number | undefined)[] = [1, undefined];\n  return xs.filter(defined).length;\n}\n",
    );
}

/// Where a `catch` returns `false`, the error names what may throw, the row that it reads,
/// and what keeps it there (PRF-249, D-1643).
#[test]
fn the_error_of_a_catch_names_the_row_that_may_be_missing_and_its_repair() {
    let guard = |body: &str| {
        format!(
            "export function f(v: string | number, xs: string[][], m: Map<string, string[]>, o: {{ r: string[] | null }}): v is string {{\n  {body}\n  return typeof v === \"string\";\n}}\n"
        )
    };
    let rest = "otherwise write the body as the one test that is true for every `string` and test the rest at the call, or remove the predicate (the function then returns a `boolean`)";
    let cases = [
        (
            "const r = m.get(\"k\")!; try { if (r.length > 0) { } } catch { return false; }",
            "; the `catch` runs where `r.length` throws: `r` may be `undefined` there",
            "this may throw: `r` may be `undefined` there",
            "test `r` before it is read there (`if (r !== undefined) { … }`)",
            "const r = m.get(\"k\"); if (r !== undefined) { try { if (r.length > 0) { } } catch { return false; } }",
        ),
        (
            "try { if (xs[5].length > 0) { } } catch { return false; }",
            "; the `catch` runs where `xs[5].length` throws: `xs[5]` may be `undefined` there",
            "this may throw: `xs[5]` may be `undefined` there",
            "give `xs[5]` to a `const` before the `try` and test that (`if (row !== undefined) { … }`)",
            "const row = xs[5]; if (row !== undefined) { try { if (row.length > 0) { } } catch { return false; } }",
        ),
        (
            "try { const r = xs[5]; if (r.length > 0) { } } catch { return false; }",
            "; the `catch` runs where `r.length` throws: `r` may be `undefined` there",
            "this may throw: `r` may be `undefined` there",
            "declare `r` before the `try` and test it (`if (r !== undefined) { … }`)",
            "const r = xs[5]; if (r !== undefined) { try { if (r.length > 0) { } } catch { return false; } }",
        ),
        (
            "const r = o.r!; try { if (r.length > 0) { } } catch { return false; }",
            "; the `catch` runs where `r.length` throws: `r` may be `null` there",
            "this may throw: `r` may be `null` there",
            "test `r` before it is read there (`if (r !== null) { … }`)",
            "const r = o.r!; if (r !== null) { try { if (r.length > 0) { } } catch { return false; } }",
        ),
        (
            "try { if (o.r!.length > 0) { } } catch { return false; }",
            "; the `catch` runs where `o.r!.length` throws: `o.r` may be `null` there",
            "this may throw: `o.r` may be `null` there",
            "give `o.r` to a `const` before the `try` and test that (`if (row !== null) { … }`)",
            "const row = o.r; if (row !== null) { try { if (row.length > 0) { } } catch { return false; } }",
        ),
        (
            "const q = { r: [\"a\"] }; q.r = o.r!; const r = q.r; try { if (r.length > 0) { } } catch { return false; }",
            "; the `catch` runs where `r.length` throws: `r` may be `null` there",
            "this may throw: `r` may be `null` there",
            "test `r` before it is read there (`if (r !== null) { … }`)",
            "const q = { r: [\"a\"] }; q.r = o.r!; const r = q.r; if (r !== null) { try { if (r.length > 0) { } } catch { return false; } }",
        ),
        (
            "const q = { r: [\"a\"] }; q.r = xs.length > 2 ? xs[5] : o.r!; const r = q.r; try { if (r.length > 0) { } } catch { return false; }",
            "; the `catch` runs where `r.length` throws: `r` may be `undefined` or `null` there",
            "this may throw: `r` may be `undefined` or `null` there",
            "test `r` before it is read there (`if (r !== undefined && r !== null) { … }`)",
            "const q = { r: [\"a\"] }; q.r = xs.length > 2 ? xs[5] : o.r!; const r = q.r; if (r !== undefined && r !== null) { try { if (r.length > 0) { } } catch { return false; } }",
        ),
        (
            "try { JSON.parse(\"1\"); } catch { return false; }",
            "; the `catch` runs where `JSON.parse(\"1\")` throws",
            "this may throw",
            "take what may throw out of the `try`",
            "JSON.parse(\"1\");",
        ),
    ];
    for (body, why, related, help, repaired) in cases {
        let found = rejected(&guard(body), &[error("v is string", FALSE_BRANCH)]);
        assert!(found[0].message.ends_with(why), "{}", found[0].message);
        assert_eq!(notes(&found[0]), [format!("{help}; {rest}")]);
        assert_eq!(found[0].related.len(), 2);
        assert_eq!(found[0].related[1].message, related);
        compiles(&guard(repaired));
    }
    // One place for each `try`, the first in the message; what a callback reads is named there.
    let found = rejected(
        &guard(
            "const r = xs[8]; const s = xs[9]; try { r.length; } catch { return false; }\n  try { [1].every(() => s.length > 0); } catch { return false; }",
        ),
        &[error("v is string", FALSE_BRANCH)],
    );
    assert!(found[0].message.contains("where `r.length` throws"));
    assert_eq!(found[0].related.len(), 4);
    assert_eq!(
        found[0].related[3].message,
        "this may throw: `s` may be `undefined` there"
    );
}

#[test]
fn a_call_of_one_of_two_guards_is_rejected() {
    let guards = "function isS(x: string | number | null): x is string {\n  return typeof x === \"string\";\n}\nfunction isN(x: string | number | null): x is number {\n  return typeof x === \"number\";\n}\n";
    let source = format!(
        "{guards}export function f(v: string | number | null, flag: boolean): number {{\n  const g = flag ? isS : isN;\n  return g(v) ? 1 : 0;\n}}\n"
    );
    let found = rejected(&source, &[error("g", FALSE_BRANCH)]);
    assert!(
        found[0].message.starts_with(
            "one of these guards is called, but the call is taken as `x is string | number`"
        ),
        "{}",
        found[0].message
    );
    // The repair: each by its own name.
    compiles(&format!(
        "{guards}function f(v: string | number | null, flag: boolean): number {{\n  return (flag ? isS(v) : isN(v)) ? 1 : 0;\n}}\nfunction main(): number {{\n  return f(1, true);\n}}\n"
    ));
    // Two guards of one type are that type's.
    let source = format!(
        "{guards}function also(x: string | number | null): x is string {{\n  return !(x === null || typeof x === \"number\");\n}}\nexport function f(v: string | number | null, flag: boolean): number {{\n  const g = flag ? isS : also;\n  return g(v) ? v.length : 0;\n}}\n"
    );
    rejected(&source, &[]);
    // Two methods of a union's members.
    let source = "class A {\n  is(x: string | number): x is string {\n    return typeof x === \"string\";\n  }\n}\nclass B {\n  is(x: string | number): x is number {\n    return typeof x === \"number\";\n  }\n}\nexport function f(o: A | B, x: string | number): number {\n  return o.is(x) ? 1 : 0;\n}\n";
    rejected(source, &[error("o.is", FALSE_BRANCH)]);
}

// ---------------------------------------------------------------------
// The tests of a value's members (D-1012, `predicate_rules::members`)
// ---------------------------------------------------------------------

/// The types the member tests guard.
const DATA: &str = "interface Address { city: string; zip?: string }\ninterface Person { name: string; age: number; nick?: string; tags: unknown[]; address: Address }\ntype Circle = { kind: \"circle\"; r: number };\ntype Rect = { kind: \"rect\"; w: number; h: number };\ntype Shape = Circle | Rect;\nclass Box {\n  name = \"\";\n}\nclass Wiper {\n  constructor(x: Record<string, unknown>) {\n    x.name = 1;\n  }\n}\n";

/// The start of a guard of untyped data, and the members it reads.
const OBJECT: &str = "  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as Record<string, unknown>;\n";

/// The function `f` guarding `parameter` as `ty` with `body` after the types
/// of [`DATA`].
fn guard_of(parameter: &str, ty: &str, body: &str) -> String {
    format!("{DATA}export function f(v: {parameter}): v is {ty} {{\n{body}\n}}\n")
}

#[test]
fn a_guard_whose_tests_of_each_member_show_the_type_is_accepted() {
    for (ty, body) in [
        // By the value's own path, once `in` shows the member.
        ("{ name: string }", "  return typeof v === \"object\" && v !== null && \"name\" in v && typeof v.name === \"string\";".to_string()),
        ("{ a: { b: number } }", "  return typeof v === \"object\" && v !== null && \"a\" in v && typeof v.a === \"object\" && v.a !== null && \"b\" in v.a && typeof v.a.b === \"number\";".to_string()),
        // An optional member: missing, or of its type.
        ("{ a: number; b?: string }", "  return typeof v === \"object\" && v !== null && \"a\" in v && typeof v.a === \"number\" && (!(\"b\" in v) || v.b === undefined || typeof v.b === \"string\");".to_string()),
        // By a name of it, over one `return` or several.
        ("{ name: string }", format!("{OBJECT}  return typeof o.name === \"string\";")),
        ("Address", format!("{OBJECT}  if (typeof o.city !== \"string\") return false;\n  if (o.zip !== undefined && typeof o.zip !== \"string\") return false;\n  return true;")),
        ("{ role: \"user\" | \"admin\" }", format!("{OBJECT}  return o[\"role\"] === \"user\" || o.role === \"admin\";")),
        ("{ name: string }", "  const o = v as { name?: unknown } | null;\n  return o !== null && typeof o === \"object\" && typeof o.name === \"string\";".to_string()),
        // By names of its members.
        ("{ a: number; b: string }", "  if (typeof v !== \"object\" || v === null) return false;\n  const { a, b } = v as Record<string, unknown>;\n  return typeof a === \"number\" && typeof b === \"string\";".to_string()),
        ("{ a: number }", format!("{OBJECT}  const a = o.a;\n  return typeof a === \"number\" ? true : false;")),
        // A union, by its discriminant.
        ("Shape", format!("{OBJECT}  switch (o.kind) {{\n    case \"circle\": return typeof o.r === \"number\";\n    case \"rect\": return typeof o.w === \"number\" && typeof o.h === \"number\";\n    default: return false;\n  }}")),
        ("Shape", format!("{OBJECT}  return (o.kind === \"circle\" && typeof o.r === \"number\") || (o.kind === \"rect\" && typeof o.w === \"number\" && typeof o.h === \"number\");")),
        (
            "Shape",
            format!(
                "{OBJECT}  if ((o.kind === \"circle\" && typeof o.r === \"number\") || (o.kind === \"rect\" && typeof o.w === \"number\" && typeof o.h === \"number\")) return true;\n  return false;"
            ),
        ),
        // A member of an object that may be `null` or missing.
        ("{ at: { x: number } | null }", format!("{OBJECT}  if (o.at === null) return true;\n  if (typeof o.at !== \"object\") return false;\n  const at = o.at as Record<string, unknown>;\n  return typeof at.x === \"number\";")),
        ("{ at?: { x: number } }", format!("{OBJECT}  if (o.at === undefined) return true;\n  if (typeof o.at !== \"object\" || o.at === null) return false;\n  const at = o.at as Record<string, unknown>;\n  return typeof at.x === \"number\";")),
        // By two names of one member.
        ("{ m?: { x: number } }", format!("{OBJECT}  if (o.m === undefined) return true;\n  const m = o.m;\n  return typeof m === \"object\" && m !== null && \"x\" in m && typeof m.x === \"number\";")),
        ("{ m: string | object }", format!("{OBJECT}  const m = o.m as {{}};\n  return typeof m === \"string\" || typeof m === \"object\" && m !== null;")),
        // What the prelude's constructors make writes none.
        ("{ m: string }", format!("{OBJECT}  const seen = new Set<string>();\n  return typeof o.m === \"string\" && !seen.has(\"a\") || typeof o.m === \"string\";")),
        // The calls of quiet functions, in any order.
        ("Person", format!("{OBJECT}  const isText = (t: unknown): t is string => typeof t === \"string\";\n  function isCity(a: unknown): a is Address {{\n    if (typeof a !== \"object\" || a === null) return false;\n    const c = a as Record<string, unknown>;\n    return isText(c.city) && (c.zip === undefined || isText(c.zip));\n  }}\n  return isText(o.name) && isCity(o.address) && typeof o.age === \"number\" && Array.isArray(o.tags) && (o.nick === undefined || isText(o.nick));")),
    ] {
        rejected(&guard_of("unknown", ty, &body), &[]);
    }
    for (parameter, ty, body) in [
        (
            "{ a?: string }",
            "{ a: string }",
            "  return v.a !== undefined;",
        ),
        (
            "{ a?: string }",
            "{ a: string }",
            "  return v.a === undefined ? false : true;",
        ),
        (
            "{ a?: { b?: string } }",
            "{ a: { b: string } }",
            "  return v.a?.b !== undefined;",
        ),
        (
            "{ a?: string; b?: number }",
            "{ a: string; b: number }",
            "  const { a, b } = v;\n  return a !== undefined && b !== undefined;",
        ),
        (
            "{ a?: string }",
            "{ a: string }",
            "  for (const k of [1, 2]) {\n    if (v.a === undefined) return false;\n  }\n  while (v.a === undefined) return false;\n  return true;",
        ),
        (
            "{ type: string; text?: string }",
            "{ type: \"text\"; text: string }",
            "  return v.type === \"text\" && typeof v.text === \"string\";",
        ),
    ] {
        rejected(&guard_of(parameter, ty, body), &[]);
    }
    // Of an arrow function whose body is an expression.
    let arrow =
        |body: &str| format!("export const f = (v: unknown): v is {{ name: string }} => {body};\n");
    rejected(
        &arrow(
            "typeof v === \"object\" && v !== null && \"name\" in v && typeof v.name === \"string\"",
        ),
        &[],
    );
    for body in ["v !== undefined", "v !== null && true"] {
        rejected(&arrow(body), &[error(body, GUARD)]);
    }
    // By a test that shows it of a value of any type.
    let failed = |body: &str| {
        format!("export function f<T>(r: T | \"none\"): r is \"none\" {{\n  return {body};\n}}\n")
    };
    rejected(&failed("r === \"none\""), &[]);
    rejected(
        &failed("typeof r === \"string\""),
        &[error("typeof r === \"string\"", GUARD)],
    );
    rejected(
        "export function f<T>(r: T | null): asserts r is null {\n  if (r !== null) throw new Error(\"set\");\n}\nexport function g<T>(r: T | 1): asserts r is 1 {\n  if (r !== 1) throw new Error(\"other\");\n}\n",
        &[],
    );
    rejected(
        "export const isSet = <T>(value: T | null): value is T => value !== null;\nexport const has = (v: { a?: string }): v is { a: string } => v.a !== undefined;\n",
        &[error("value is T", FALSE_BRANCH)],
    );
    // Of `this`, and an assertion.
    rejected(
        "class Job {\n  result?: string;\n  isDone(): this is { result: string } {\n    return this.result !== undefined;\n  }\n}\nexport const job = new Job();\n",
        &[],
    );
    rejected(
        "export function must(v: unknown): asserts v is { id: string } {\n  if (typeof v !== \"object\" || v === null) throw new Error(\"no\");\n  const o = v as Record<string, unknown>;\n  if (typeof o.id !== \"string\") throw new Error(\"no id\");\n}\n",
        &[],
    );
}

/// `every` narrows an array by the guard of an element (`this is S[]`), as
/// TypeScript's does (INT-160).
#[test]
fn a_guard_of_an_array_s_elements_by_every_is_accepted() {
    let named = "  const isText = (e: unknown): e is string => typeof e === \"string\";\n";
    for (parameter, ty, body) in [
        (
            "unknown",
            "string[]",
            "  return Array.isArray(v) && v.every((e) => typeof e === \"string\");".to_string(),
        ),
        (
            "readonly (string | number)[]",
            "readonly string[]",
            "  return v.every((e): e is string => typeof e === \"string\");".to_string(),
        ),
        (
            "unknown",
            "string[]",
            format!("{named}  return Array.isArray(v) && v.every(isText);"),
        ),
        (
            "unknown",
            "string[]",
            format!(
                "{named}  if (!Array.isArray(v)) return false;\n  if (!v.every(isText)) return false;\n  return true;"
            ),
        ),
        (
            "(string | number)[]",
            "string[]",
            format!("{named}  return v.every(isText);"),
        ),
        (
            "string[] | number[]",
            "number[]",
            "  return v.every((e: string | number) => typeof e === \"number\");".to_string(),
        ),
        (
            "unknown",
            "{ tags: string[]; ids?: number[] }",
            format!(
                "{OBJECT}  return Array.isArray(o.tags) && o.tags.every((t) => typeof t === \"string\") && (o.ids === undefined || (Array.isArray(o.ids) && o.ids.every((t) => typeof t === \"number\")));"
            ),
        ),
        (
            "unknown",
            "{ tags: { id: string }[] }",
            format!(
                "{OBJECT}  const isTag = (e: unknown): e is {{ id: string }} => typeof e === \"object\" && e !== null && \"id\" in e && typeof e.id === \"string\";\n  return Array.isArray(o.tags) && o.tags.every(isTag);"
            ),
        ),
        // A cast of what a test shows to be an array; what is written where
        // another array's elements are tested.
        (
            "unknown",
            "{ tags: string[] }",
            format!(
                "{OBJECT}  if (!Array.isArray(o.tags)) return false;\n  const p = v as {{ tags: unknown[] }};\n  return Array.isArray(p.tags) && p.tags.every((t) => typeof t === \"string\");"
            ),
        ),
        (
            "string | number",
            "string",
            "  const seen: unknown[] = [];\n  if (!seen.every((e) => typeof e === \"string\")) seen.push(v);\n  return typeof v === \"string\";".to_string(),
        ),
    ] {
        rejected(&guard_of(parameter, ty, &body), &[]);
    }
}

#[test]
fn a_guard_that_an_every_does_not_show_is_rejected() {
    let all = "Array.isArray(v) && v.every((e) => typeof e === \"string\")";
    for (ty, body, at) in [
        // Of other elements, of `some`, of another array, of a guard the
        // callback is not, of its index, where one way tests none.
        ("number[]", format!("  return {all};"), all),
        (
            "string[]",
            "  return Array.isArray(v) && v.some((e) => typeof e === \"string\");".to_string(),
            "Array.isArray(v) && v.some((e) => typeof e === \"string\")",
        ),
        (
            "string[]",
            "  const w: unknown[] = [];\n  return Array.isArray(v) && w.every((e) => typeof e === \"string\");".to_string(),
            "Array.isArray(v) && w.every((e) => typeof e === \"string\")",
        ),
        (
            "string[]",
            "  return Array.isArray(v) && v.every((e) => e !== 1);".to_string(),
            "Array.isArray(v) && v.every((e) => e !== 1)",
        ),
        (
            "string[]",
            "  return Array.isArray(v) && !v.every((e) => typeof e === \"string\");".to_string(),
            "Array.isArray(v) && !v.every((e) => typeof e === \"string\")",
        ),
        (
            "string[]",
            format!("  if (Array.isArray(v) && v.length === 0) return false;\n  return {all} || Array.isArray(v);"),
            "Array.isArray(v) && v.every((e) => typeof e === \"string\") || Array.isArray(v)",
        ),
        // The callback writes the array it is called of.
        (
            "string[]",
            "  return Array.isArray(v) && v.every((e, i, all): e is string => {\n    all[0] = 1;\n    return typeof e === \"string\";\n  });".to_string(),
            "Array.isArray(v) && v.every((e, i, all): e is string => {\n    all[0] = 1;\n    return typeof e === \"string\";\n  })",
        ),
        (
            "{ tags: string[] }",
            format!("{OBJECT}  return Array.isArray(o.tags) && o.tags.every((e, i, all): e is string => {{\n    all.push(1);\n    return typeof e === \"string\";\n  }});"),
            "Array.isArray(o.tags) && o.tags.every((e, i, all): e is string => {\n    all.push(1);\n    return typeof e === \"string\";\n  })",
        ),
        // Written past it, by another name.
        (
            "string[]",
            "  if (!Array.isArray(v)) return false;\n  const w = v;\n  if (!v.every((e) => typeof e === \"string\")) return false;\n  w[0] = 1;\n  return true;".to_string(),
            "true",
        ),
        // What a cast says is an array has an `every` of its own.
        (
            "{ tags: string[] }",
            "  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as { tags: unknown[] };\n  return o.tags.every((e) => typeof e === \"string\");".to_string(),
            "o.tags.every((e) => typeof e === \"string\")",
        ),
        (
            "{ tags: string[] }",
            format!("{OBJECT}  const t = o.tags as unknown[];\n  return t.every((e) => typeof e === \"string\");"),
            "t.every((e) => typeof e === \"string\")",
        ),
    ] {
        rejected(&guard_of("unknown", ty, &body), &[error(at, GUARD)]);
    }
    // `false` for some arrays of the type.
    for body in [
        "  return Array.isArray(v) && v.length > 0 && v.every((e) => typeof e === \"string\");",
        "  if (Array.isArray(v) && v.length === 0) return false;\n  return Array.isArray(v) && v.every((e) => typeof e === \"string\");",
    ] {
        let source = guard_of("unknown", "string[]", body);
        rejected(&source, &[error("v is string[]", FALSE_BRANCH)]);
    }
}

/// What the programs of a guard past an `every` declare (another file may hand
/// `bad`, which is exported, to a guard).
const BY_EVERY: &str = "const isText = (e: unknown): e is string => typeof e === \"string\";\nconst st = { n: 0 };\nconst log: boolean[] = [];\nexport const bad: unknown[] = [];\nfunction isTexts(v: unknown): v is string[] {\n  return Array.isArray(v) && v.every(isText);\n}\nfunction must(c: boolean): asserts c {\n  if (!c) throw new Error(\"no\");\n}\n";

/// What a body that writes says of an `every`: TypeScript keeps its
/// narrowing past the write, so an exit may not rest on it; one that rests
/// on another test may pass it.
#[test]
fn a_guard_past_an_every_and_a_write_rests_on_its_other_tests() {
    let kinds = "{ kind: \"n\"; xs: unknown[] } | { kind: \"m\" }";
    for (parameter, ty, body) in [
        // The call before `false`, whatever its result does.
        (
            "string | unknown[]",
            "string",
            "  if (typeof v !== \"string\") { log.push(v.every(isText)); return false; }\n  return true;",
        ),
        (
            "string | unknown[]",
            "string",
            "  if (typeof v === \"string\") return true;\n  log.push(v.every(isText));\n  return false;",
        ),
        (
            "string | unknown[]",
            "string",
            "  if (typeof v !== \"string\") { if (v.every(isText)) st.n = 1; return false; }\n  return true;",
        ),
        (
            kinds,
            "{ kind: \"m\" }",
            "  if (v.kind === \"n\") { if (v.xs.every(isText)) st.n = 1; return false; }\n  return true;",
        ),
        // Ways that join past it, before the test the exit rests on.
        (
            "string | unknown[]",
            "string",
            "  if (typeof v !== \"string\" && v.every(isText)) st.n = 1;\n  return typeof v === \"string\";",
        ),
        (
            "string | unknown[]",
            "string",
            "  const all = typeof v !== \"string\" && v.every(isText);\n  if (all) st.n = 1;\n  return typeof v === \"string\";",
        ),
        // A value that was of the type before it.
        (
            "string | unknown[]",
            "unknown[]",
            "  if (typeof v === \"string\") return false;\n  if (v.every(isText)) st.n = 1;\n  return true;",
        ),
        // Tested again past the write.
        (
            "unknown[]",
            "string[]",
            "  if (v.every(isText)) st.n = 1;\n  return isTexts(v);",
        ),
    ] {
        let source = format!("{BY_EVERY}{}", guard_of(parameter, ty, body));
        rejected(&source, &[]);
    }
    let asserted = format!(
        "{BY_EVERY}export function f(v: string | unknown[]): asserts v is string {{\n  if (typeof v !== \"string\") {{\n    if (v.every(isText)) st.n = 1;\n    throw new Error(\"no\");\n  }}\n}}\n"
    );
    rejected(&asserted, &[]);
}

#[test]
fn a_guard_that_rests_on_an_every_past_a_write_is_rejected() {
    let lists = "{ xs: string[] } | { xs: number[] } | { xs: null }";
    for (parameter, ty, body, at) in [
        (
            "unknown[]",
            "string[]",
            "  const w = v;\n  if (!v.every(isText)) return false;\n  w[0] = 1;\n  return true;",
            "true",
        ),
        // By a `const`, a `switch`, an assertion, a condition that is one
        // operand, a way that joins another by which it is one.
        (
            "(string | number)[]",
            "string[]",
            "  const all = v.every(isText);\n  bad.push(1);\n  return all;",
            "all",
        ),
        (
            "(string | number)[]",
            "string[]",
            "  const all = v.every(isText);\n  bad.push(1);\n  if (all) return true;\n  return false;",
            "true",
        ),
        (
            "(string | number)[]",
            "string[]",
            "  switch (true) {\n    case v.every(isText):\n      bad.push(1);\n      return true;\n    default:\n      return false;\n  }",
            "true",
        ),
        (
            "(string | number)[]",
            "string[]",
            "  must(v.every(isText));\n  bad.push(1);\n  return true;",
            "true",
        ),
        (
            "(string | number)[]",
            "string[]",
            "  return v.length > 0 && v.every(isText) && bad.push(1) > 0;",
            "v.length > 0 && v.every(isText) && bad.push(1) > 0",
        ),
        (
            "string | (string | number)[]",
            "string | string[]",
            "  if (typeof v !== \"string\") {\n    if (!v.every(isText)) return false;\n    bad.push(1);\n  }\n  return true;",
            "true",
        ),
        // Of a member that tells the value's types apart.
        (
            lists,
            "{ xs: string[] }",
            "  if (v.xs === null || !v.xs.every(isText)) return false;\n  bad.push(1);\n  return true;",
            "true",
        ),
    ] {
        let source = format!("{BY_EVERY}{}", guard_of(parameter, ty, body));
        rejected(&source, &[error(at, GUARD)]);
    }
}

/// A later test finishes what an undone `every` left: at a join, or with
/// none before it.
#[test]
fn a_test_past_an_undone_every_does_not_finish_it() {
    let writes = "v.every((e, i, all): e is string => {\n    all[0] = 1;\n    return typeof e === \"string\";\n  })";
    for (parameter, ty, body, at) in [
        (
            "(string | number)[] | null",
            "string[]",
            format!("  if (v !== null && !{writes}) return false;\n  return v !== null;"),
            "v !== null",
        ),
        (
            "(string | number)[] | null",
            "string[]",
            "  const w = v;\n  if (v !== null && !v.every(isText)) return false;\n  if (w) w[0] = 1;\n  return v !== null;"
                .to_string(),
            "v !== null",
        ),
        (
            "(string | number)[] | undefined",
            "string[]",
            "  const w = v;\n  const e = v === undefined || v.every(isText);\n  if (!e) return false;\n  if (w) w[0] = 1;\n  return v !== undefined;"
                .to_string(),
            "v !== undefined",
        ),
    ] {
        let source = format!("{BY_EVERY}{}", guard_of(parameter, ty, &body));
        rejected(&source, &[error(at, GUARD)]);
    }
    for (parameter, ty, tests) in [
        (
            "(string | number)[] | null",
            "string[]",
            format!(
                "  if (v !== null && !{writes}) throw new Error(\"no\");\n  if (v === null) throw new Error(\"no\");\n"
            ),
        ),
        (
            "[string | number] | [string | number, string | number]",
            "[string | number] & string[]",
            format!(
                "  if (!{writes}) throw new Error(\"no\");\n  if (v.length !== 1) throw new Error(\"no\");\n"
            ),
        ),
    ] {
        let source = format!(
            "{BY_EVERY}export function f(v: {parameter}): asserts v is {ty} {{\n{tests}}}\n"
        );
        let (found, _) = both(&source);
        assert!(
            matches!(found.as_slice(), [one] if one.message.contains("it can return without")),
            "{source}\n{found:#?}"
        );
    }
}

/// An `every` narrows an array to one that is not of the guard's type,
/// which the array is of without it.
#[test]
fn a_guard_of_a_type_an_every_narrows_past_is_accepted() {
    let array = "  if (!Array.isArray(v)) return false;\n";
    let member = "  if (typeof v !== \"object\" || v === null || !(\"items\" in v) || !Array.isArray(v.items)) return false;\n";
    for (parameter, ty, body) in [
        (
            "unknown",
            "unknown[]",
            format!(
                "{array}  if (v.every(isText)) {{\n    st.n = 1;\n    return true;\n  }}\n  return true;"
            ),
        ),
        (
            "unknown",
            "unknown[]",
            format!("{array}  if (v.every(isText)) return true;\n  return true;"),
        ),
        (
            "unknown",
            "unknown[]",
            "  return Array.isArray(v) && (v.every(isText) || true);".to_string(),
        ),
        (
            "unknown",
            "unknown[]",
            format!(
                "{array}  const all = v.every(isText);\n  if (all) return true;\n  return true;"
            ),
        ),
        (
            "{ a: string } | (string | number)[]",
            "(string | number)[]",
            format!("{array}  if (v.every(isText)) return true;\n  return true;"),
        ),
        (
            "unknown",
            "{ items: unknown[] }",
            format!("{member}  if (v.items.every(isText)) return true;\n  return true;"),
        ),
    ] {
        let source = format!("{BY_EVERY}{}", guard_of(parameter, ty, &body));
        rejected(&source, &[]);
    }
    let asserted = format!(
        "{BY_EVERY}export function f(v: unknown): asserts v is unknown[] {{\n  if (!Array.isArray(v)) throw new Error(\"no\");\n  if (v.every(isText)) {{\n    st.n = 1;\n    return;\n  }}\n}}\n"
    );
    rejected(&asserted, &[]);
}

#[test]
fn a_guard_whose_tests_leave_a_member_open_is_rejected() {
    let quiet = "typeof o.name === \"string\"";
    for (ty, body, at) in [
        // A member no test names, or only some ways test, or of a wider type.
        (
            "Address",
            format!("{OBJECT}  return typeof o.city === \"string\";"),
            "typeof o.city === \"string\"",
        ),
        (
            "{ a: string; b: string }",
            format!("{OBJECT}  return typeof o.a === \"string\" || typeof o.b === \"string\";"),
            "typeof o.a === \"string\" || typeof o.b === \"string\"",
        ),
        (
            "{ a: string[] }",
            format!("{OBJECT}  return Array.isArray(o.a);"),
            "Array.isArray(o.a)",
        ),
        (
            "Shape",
            format!(
                "{OBJECT}  return (o.kind === \"circle\" || o.kind === \"rect\") && typeof o.r === \"number\";"
            ),
            "(o.kind === \"circle\" || o.kind === \"rect\") && typeof o.r === \"number\"",
        ),
        // Another object's member, a name given another value, a default.
        (
            "{ name: string }",
            format!(
                "{OBJECT}  const p = {{ name: \"x\" }};\n  return typeof p.name === \"string\" && o.name !== undefined;"
            ),
            "typeof p.name === \"string\" && o.name !== undefined",
        ),
        (
            "{ name: string }",
            format!(
                "{OBJECT}  let p = o;\n  p = {{ name: \"x\" }};\n  return typeof p.name === \"string\";"
            ),
            "typeof p.name === \"string\"",
        ),
        (
            "{ name: unknown[] }",
            format!("{OBJECT}  const {{ name = [] }} = o;\n  return Array.isArray(name);"),
            "Array.isArray(name)",
        ),
        // What a cast says is no test; nor is one of a cast's member.
        (
            "{ name: string }",
            "  const u = v as { name: string };\n  return u.name !== \"\";".to_string(),
            "u.name !== \"\"",
        ),
        (
            "{ name: string }",
            "  return typeof (v as { name: string }).name === \"string\";".to_string(),
            "typeof (v as { name: string }).name === \"string\"",
        ),
        // No object: a primitive has members too.
        (
            "{ length: number }",
            "  const o = v as { length?: unknown };\n  return typeof o.length === \"number\";"
                .to_string(),
            "typeof o.length === \"number\"",
        ),
        // A class is no shape; nor are a function's type and an index
        // signature.
        ("Box", format!("{OBJECT}  return {quiet};"), quiet),
        (
            "{ run: () => void }",
            format!("{OBJECT}  return typeof o.run === \"function\";"),
            "typeof o.run === \"function\"",
        ),
        (
            "{ m: Record<string, number> }",
            format!("{OBJECT}  return typeof o.m === \"object\" && o.m !== null;"),
            "typeof o.m === \"object\" && o.m !== null",
        ),
        ("{ (): void }", format!("{OBJECT}  return true;"), "true"),
    ] {
        rejected(&guard_of("unknown", ty, &body), &[error(at, GUARD)]);
    }
}

#[test]
fn a_guard_that_may_write_the_member_it_tested_is_rejected() {
    let quiet = "typeof o.name === \"string\"";
    for (ty, body, at) in [
        // A write between the test and the `return`: the body's, a
        // `delete`, a function's it calls, a parameter's, a method's.
        (
            "{ name: string }",
            format!("{OBJECT}  if (!({quiet})) return false;\n  o.name = 1;\n  return true;"),
            "true",
        ),
        (
            "{ name: string }",
            format!(
                "{OBJECT}  const wipe = (): boolean => {{\n    o.name = 1;\n    return true;\n  }};\n  const twice = (): boolean => wipe();\n  return {quiet} && twice();"
            ),
            "typeof o.name === \"string\" && twice()",
        ),
        (
            "{ list: unknown[] }",
            format!(
                "{OBJECT}  if (!Array.isArray(o.list)) return false;\n  Object.assign(o, {{ list: 1 }});\n  return true;"
            ),
            "true",
        ),
        (
            "{ name: string }",
            format!(
                "{OBJECT}  const wipe = (n: number): boolean => {{\n    o.name = n;\n    return true;\n  }};\n  return {quiet} && [1].every(wipe);"
            ),
            "typeof o.name === \"string\" && [1].every(wipe)",
        ),
        (
            "{ name: string }",
            format!(
                "{OBJECT}  let wipe = (): boolean => true;\n  wipe = (): boolean => {{\n    o.name = 1;\n    return true;\n  }};\n  return {quiet} && wipe();"
            ),
            "typeof o.name === \"string\" && wipe()",
        ),
        (
            "{ name: string }",
            format!("{OBJECT}  return {quiet} && new Wiper(o) !== undefined;"),
            "typeof o.name === \"string\" && new Wiper(o) !== undefined",
        ),
        (
            "{ name: string }",
            format!("{OBJECT}  for (o.name of [1]) {{}}\n  return true;"),
            "true",
        ),
    ] {
        rejected(&guard_of("unknown", ty, &body), &[error(at, GUARD)]);
    }
    rejected(
        &guard_of(
            "{ a?: string }",
            "{ a: string }",
            "  if (v.a === undefined) return false;\n  delete v.a;\n  return true;",
        ),
        &[error("true", GUARD)],
    );
}

#[test]
fn a_guard_false_for_a_value_whose_members_pass_is_rejected() {
    for (ty, body) in [
        (
            "{ name: string }",
            format!("{OBJECT}  return typeof o.name === \"string\" && o.name.length > 0;"),
        ),
        (
            "{ name: string }",
            format!(
                "{OBJECT}  if (o.extra === true) return false;\n  return typeof o.name === \"string\";"
            ),
        ),
        // What a cast or a wider type of the name leaves out is no test: a
        // string is a `{}`.
        (
            "{ m: string | { x?: number } }",
            format!("{OBJECT}  const m = o.m as {{}};\n  if (typeof m !== \"object\" || m === null) return false;\n  const r = m as Record<string, unknown>;\n  return r.x === undefined || typeof r.x === \"number\";"),
        ),
        (
            "{ m: string | object }",
            format!("{OBJECT}  const m: unknown = o.m as {{}};\n  return typeof m === \"object\" && m !== null;"),
        ),
        (
            "{ m: string | object }",
            "  if (typeof v !== \"object\" || v === null) return false;\n  const { m } = v as { m: {} };\n  return typeof m === \"object\" && m !== null;".to_string(),
        ),
        // An object the type lets be `null`, which the tests do not rule out.
        (
            "{ at: { x: number } | null }",
            "  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as { at?: { x?: unknown } | null };\n  return typeof o.at === \"object\" && typeof o.at?.x === \"number\";".to_string(),
        ),
        // One member of a union alone.
        (
            "Shape",
            format!("{OBJECT}  return o.kind === \"circle\" && typeof o.r === \"number\";"),
        ),
        (
            "{ b?: string }",
            format!("{OBJECT}  return typeof o.b === \"string\";"),
        ),
    ] {
        rejected(
            &guard_of("unknown", ty, &body),
            &[error(&format!("v is {ty}"), FALSE_BRANCH)],
        );
    }
}

/// An `isRecord` helper and the types the programs below guard.
const RECORDS: &str = "function isRec(v: unknown): v is Record<string, unknown> {\n  return typeof v === \"object\" && v !== null;\n}\ninterface User {\n  id: number;\n}\ninterface Tagged {\n  tags?: string[];\n  more?: number[];\n  name: string;\n}\ntype Joined = { kind: \"a\"; x: string } | { kind: \"b\"; x: string } | { kind: \"c\"; y: number };\ninterface Failed extends Error {\n  code: string;\n}\ninterface FailedAt extends Failed {\n  path: string;\n}\n";

/// The errors of a guard of an `unknown` at `ty`, of the body `body`.
fn of_records(ty: &str, body: &str, expected: &[Seen]) -> Vec<Diagnostic> {
    rejected(
        &format!("{RECORDS}export function f(v: unknown): v is {ty} {{\n  {body}\n}}\n"),
        expected,
    )
}

#[test]
fn a_guard_by_a_helper_that_says_it_is_an_object_is_accepted() {
    // No interface is assignable to a `Record<string, unknown>`, and every
    // object is one: the helper is `false` of no value of the type.
    for (ty, body) in [
        ("User", "return isRec(v) && typeof v.id === \"number\";"),
        (
            "User",
            "if (!isRec(v)) return false;\n  return typeof v.id === \"number\";",
        ),
        (
            "{ user: User }",
            "if (!isRec(v)) return false;\n  const user = v.user;\n  return isRec(user) && typeof user.id === \"number\";",
        ),
        // A conditional's test, and the names of conditions.
        (
            "User",
            "return isRec(v) && typeof v.id === \"number\" ? true : false;",
        ),
        (
            "User",
            "const ok = isRec(v) && \"id\" in v && typeof v.id === \"number\";\n  return ok;",
        ),
        (
            "{ a: string; b: string }",
            "if (!isRec(v)) return false;\n  const hasA = typeof v.a === \"string\";\n  const hasB = typeof v.b === \"string\";\n  return hasA && hasB;",
        ),
    ] {
        of_records(ty, body, &[]);
    }
    // The helper is `false` of some value where its type says something.
    of_records(
        "User",
        "return isAddressed(v) && typeof v.id === \"number\";\n}\nfunction isAddressed(v: unknown): v is { id: unknown; at: string } {\n  return isRec(v) && \"id\" in v && typeof v.at === \"string\";",
        &[error("v is User", FALSE_BRANCH)],
    );
    of_records(
        "User",
        "const ok = isRec(v) && \"id\" in v;\n  return ok;",
        &[error("ok", GUARD)],
    );
}

/// The way of a falsy left operand that is there (rows
/// `optional-chain-condition-narrowing`, `coalesce-assignment-narrowing`)
/// passes no test that came out true; where the operand is an object, no run
/// takes it.
#[test]
fn a_member_is_not_shown_past_the_way_of_a_falsy_left_operand() {
    let head = "v: { name?: unknown }, q: string";
    let test = "(typeof v.name === \"string\" && q)?.toString()";
    rejected(
        &format!(
            "export function f({head}): v is {{ name: string }} {{\n  if ({test}) return true;\n  return false;\n}}\n"
        ),
        &[error("true", GUARD)],
    );
    let asserts = format!(
        "export function f({head}): asserts v is {{ name: string }} {{\n  if (!{test}) throw new Error(\"x\");\n}}\n"
    );
    let (ours, pin) = both(&asserts);
    assert_eq!(pin.len(), 0);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(seen(&asserts, &ours)[0].0, "STC0084");
    for source in [
        "export function f(v: { o: { n: string } | null }): asserts v is { o: { n: string } } {\n  if (!(v.o && v.o.n)?.includes(\"a\")) throw new Error(\"x\");\n}\n",
        "export function f(v: { o: { n: string } | null }, k: { z: string } | null, w: { z: string }): asserts v is { o: { n: string } } {\n  if (!(k ??= v.o === null ? null : w)) throw new Error(\"x\");\n  if (v.o === null) throw new Error(\"y\");\n}\n",
    ] {
        compiles(source);
    }
}

#[test]
fn a_member_that_each_way_to_the_return_shows_is_shown() {
    let tags = "if (v.tags !== undefined && !(Array.isArray(v.tags) && v.tags.every((t) => typeof t === \"string\"))) return false;";
    let more = "if (v.more !== undefined) {\n    if (!Array.isArray(v.more)) return false;\n    if (!v.more.every((t) => typeof t === \"number\")) return false;\n  }";
    let absent = "if (\"more\" in v && v.more !== undefined && !(Array.isArray(v.more) && v.more.every((t) => typeof t === \"number\"))) return false;";
    for (ty, body) in [
        (
            "Tagged",
            format!("if (!isRec(v)) return false;\n  {tags}\n  {more}\n  return typeof v.name === \"string\";"),
        ),
        (
            "Tagged",
            format!("if (!isRec(v)) return false;\n  {tags}\n  {absent}\n  if (typeof v.name !== \"string\") return false;\n  return true;"),
        ),
        // The kinds of a union tested together.
        (
            "Joined",
            "if (!isRec(v)) return false;\n  switch (v.kind) {\n    case \"a\":\n    case \"b\":\n      return typeof v.x === \"string\";\n    case \"c\":\n      return typeof v.y === \"number\";\n    default:\n      return false;\n  }".to_string(),
        ),
        (
            "Joined",
            "if (!isRec(v)) return false;\n  if (v.kind === \"c\") return typeof v.y === \"number\";\n  if (v.kind !== \"a\" && v.kind !== \"b\") return false;\n  return typeof v.x === \"string\";".to_string(),
        ),
    ] {
        of_records(ty, &body, &[]);
    }
    for (ty, body, at, row) in [
        // A way that shows no array of strings.
        (
            "Tagged",
            "if (!isRec(v)) return false;\n  if (v.tags !== undefined && !Array.isArray(v.tags)) return false;\n  return typeof v.name === \"string\";",
            "typeof v.name === \"string\"",
            GUARD,
        ),
        // A kind whose other member is not tested, and one of no type.
        (
            "Joined",
            "if (!isRec(v)) return false;\n  switch (v.kind) {\n    case \"a\":\n    case \"c\":\n      return typeof v.x === \"string\";\n    default:\n      return false;\n  }",
            "typeof v.x === \"string\"",
            GUARD,
        ),
        (
            "Joined",
            "if (!isRec(v)) return false;\n  switch (v.kind) {\n    case \"a\":\n    case \"d\":\n      return typeof v.x === \"string\";\n    default:\n      return false;\n  }",
            "typeof v.x === \"string\"",
            GUARD,
        ),
    ] {
        of_records(ty, body, &[error(at, row)]);
    }
}

#[test]
fn an_interface_that_extends_an_error_is_shown_by_the_error_and_its_members() {
    of_records(
        "Failed",
        "return v instanceof Error && \"code\" in v && typeof v.code === \"string\";",
        &[],
    );
    of_records(
        "FailedAt",
        "return v instanceof Error && \"code\" in v && typeof v.code === \"string\" && \"path\" in v && typeof v.path === \"string\";",
        &[],
    );
    // Not without the member, nor of what is no `Error`.
    let found = of_records(
        "Failed",
        "return v instanceof Error;",
        &[error("v instanceof Error", GUARD)],
    );
    assert!(found[0].message.contains("whose `v.code` no test shows"));
    let test = "isRec(v) && \"message\" in v && typeof v.message === \"string\" && typeof v.name === \"string\" && typeof v.code === \"string\"";
    of_records("Failed", &format!("return {test};"), &[error(test, GUARD)]);
}

#[test]
fn an_outcome_of_a_logical_assignment_is_no_test() {
    // `ok ||= test` is `true` where `ok` was, whatever the test says, and
    // `ok &&= test` is `false` where `ok` was: wherever its value is read.
    let test = "typeof v === \"string\"";
    for body in ["return @;", "return !!(@);", "const r = (@);\n  return r;"] {
        let body = body.replace('@', &format!("ok &&= {test}"));
        rejected(
            &format!(
                "export function f(v: string | number, from: boolean): v is string {{\n  let ok = from;\n  {body}\n}}\n"
            ),
            &[error("v is string", FALSE_BRANCH)],
        );
    }
    for (operator, body, at) in [
        ("||=", "return @;", "ok ||= typeof v === \"string\""),
        ("??=", "return @;", "ok ??= typeof v === \"string\""),
        ("||=", "return !!(@);", "!!(ok ||= typeof v === \"string\")"),
        ("||=", "const r = (@);\n  return r;", "r"),
        ("||=", "const r = !(@);\n  return !r;", "!r"),
        (
            "??=",
            "const r = (@);\n  if (r) return true;\n  return false;",
            "true",
        ),
        (
            "||=",
            "switch (true) {\n    case (@):\n      return true;\n    default:\n      return false;\n  }",
            "true",
        ),
        (
            "||=",
            "if ((noted(), @)) return true;\n  return false;",
            "true",
        ),
        ("||=", "if (@) return true;\n  return false;", "true"),
    ] {
        let body = body.replace('@', &format!("ok {operator} {test}"));
        let found = rejected(
            &format!(
                "function noted(): void {{}}\nexport function f(v: string | number, from: boolean): v is string {{\n  noted();\n  let ok = from;\n  {body}\n}}\n"
            ),
            &[error(at, GUARD)],
        );
        assert!(
            found[0]
                .message
                .contains("does not narrow `v` to `string`: at "),
            "{}",
            found[0].message
        );
    }
}

#[test]
fn an_outcome_of_a_logical_assignment_is_no_test_of_what_it_reads() {
    // Of a member, of a name that holds the test, of an assertion; of
    // another name, which a comparison then takes the value's type from.
    let held = "{ k: string | number }";
    let of_member = |operator: &str| {
        format!(
            "export function f(v: {held}, from: boolean): v is {{ k: string }} {{\n  let ok = from;\n  const r = (ok {operator} typeof v.k === \"string\");\n  if (!r) return false;\n  return true;\n}}\n"
        )
    };
    let of_name = |operator: &str| {
        format!(
            "export function f(v: string | number, from: boolean): v is string {{\n  let ok = from;\n  const text = typeof v === \"string\";\n  return ok {operator} text;\n}}\n"
        )
    };
    let of_assertion = |operator: &str, test: &str| {
        format!(
            "export function f(v: string | number, from: boolean): asserts v is string {{\n  let ok = from;\n  const r = (ok {operator} typeof v === \"string\");\n  if ({test}) throw new Error(\"x\");\n}}\n"
        )
    };
    let of_other = |operator: &str, test: &str| {
        format!(
            "export function f(v: string, p: \"a\" | \"b\", from: boolean): asserts v is \"a\" {{\n  let ok = from;\n  const r = (ok {operator} p {test});\n  if ({}r || v !== p) throw new Error(\"x\");\n}}\n",
            if test.starts_with("===") { "!" } else { "" }
        )
    };
    let string = "asserts v is string";
    let a = "asserts v is \"a\"";
    rejected(&of_member("||="), &[error("true", GUARD)]);
    rejected(&of_name("||="), &[error("ok ||= text", GUARD)]);
    rejected(&of_assertion("||=", "!r"), &[error(string, ASSERTION)]);
    rejected(&of_other("||=", "=== \"a\""), &[error(a, ASSERTION)]);
    // An `&&=` that is `true` ran its right side; one that is `false` may
    // not have.
    rejected(&of_name("&&="), &[error("v is string", FALSE_BRANCH)]);
    compiles(&of_assertion("&&=", "!r"));
    compiles(&of_other("&&=", "=== \"a\""));
    rejected(&of_other("&&=", "!== \"a\""), &[error(a, ASSERTION)]);
}

#[test]
fn a_logical_assignment_that_is_a_branchs_condition_is_read_as_the_flow_has_it() {
    let test = "typeof v === \"string\"";
    // The left side of an `&&=` has a way of its own there.
    for (body, condition) in [
        ("if (!(@)) throw new Error(\"x\");", "ok &&= "),
        (
            "if (from && (@)) return;\n  throw new Error(\"x\");",
            "ok &&= ",
        ),
        (
            "const known = (@) ? true : false;\n  if (!known) throw new Error(\"x\");\n  if (typeof v !== \"string\") throw new Error(\"x\");",
            "ok &&= ",
        ),
        ("while (!(@)) throw new Error(\"x\");", "ok &&= "),
        ("for (; !(@); ) throw new Error(\"x\");", "ok &&= "),
    ] {
        let body = body.replace('@', &format!("{condition}{test}"));
        compiles(&format!(
            "export function f(v: string | number, from: boolean): asserts v is string {{\n  let ok = from;\n  {body}\n}}\n"
        ));
    }
    // A `??=` that is a branch's condition: a left side of `0` takes the
    // false branch.
    for body in [
        "if (p ??= two()) throw new Error(\"x\");\n  if (v !== p) throw new Error(\"x\");",
        "if (!(p ??= two()) && v === p) return;\n  throw new Error(\"x\");",
        "while ((p ??= two())) throw new Error(\"x\");\n  if (v !== p) throw new Error(\"x\");",
        "for (; (p ??= two()); ) throw new Error(\"x\");\n  if (v !== p) throw new Error(\"x\");",
        "do {\n    if (v === 1) throw new Error(\"x\");\n  } while ((p ??= two()));\n  if (v !== p) throw new Error(\"x\");",
        "const known = (p ??= two()) ? false : v === p;\n  if (!known) throw new Error(\"x\");",
    ] {
        let of = |declared: &str, ty: &str| {
            format!(
                "function two(): \"\" | 2 {{\n  return 2;\n}}\nexport function f(v: {declared}, q: 0 | 1 | undefined): asserts v is {ty} {{\n  let p: 0 | 1 | \"\" | 2 | undefined = q;\n  {body}\n}}\n"
            )
        };
        let any = "\"\" | 0 | 1 | 2";
        for declared in ["unknown", any] {
            rejected(
                &of(declared, "\"\""),
                &[error("asserts v is \"\"", ASSERTION)],
            );
        }
        // (TypeScript narrows by no `? :` that a `const` holds.)
        if !body.starts_with("const known") {
            compiles(&of(any, "\"\" | 0"));
        }
    }
}

#[test]
fn an_and_assignments_value_that_tests_nothing_or_that_nothing_reads_changes_nothing() {
    // One whose right side narrows nothing.
    for right in [
        "v.length > 3",
        "count() === 1",
        "!(count() > 1) && count() + 1 !== 3",
    ] {
        compiles(&format!(
            "let hits = 0;\nfunction count(): number {{\n  return 1;\n}}\nexport function f(v: string | number, from: boolean): v is string {{\n  let ok = from;\n  const held = 1;\n  if (typeof v === \"string\") {{\n    const r = (ok &&= {right});\n    if (r) hits += held;\n    return true;\n  }}\n  return false;\n}}\n"
        ));
    }
    // One whose value nothing reads: a step of a `for`, a comma's left, an
    // operand of `void`.
    compiles(
        "export function f(v: string | number, from: boolean): v is string {\n  let ok = from;\n  for (let i = 0; i < 2; ok &&= typeof v === \"string\") i += 1;\n  (ok &&= typeof v === \"string\"), noted();\n  void (ok &&= typeof v === \"string\");\n  return typeof v === \"string\";\n}\nfunction noted(): void {}\n",
    );
    // One whose value nothing reads, or that tests something else.
    compiles(
        "let cache: Set<string> | undefined;\nlet calls: number | undefined;\nexport function f(v: string | number, from: boolean): v is string {\n  calls ??= 0;\n  let ok = from;\n  (ok &&= typeof v === \"string\");\n  const known = (cache ??= new Set([\"a\"]));\n  return known.size > 0 ? typeof v === \"string\" : typeof v === \"string\";\n}\n",
    );
}

/// Row `inferred-guard-default` (O-207): a guard TypeScript infers of a
/// parameter with a default is an error at each form of function, whatever
/// calls it; with a return type written, it is none.
#[test]
fn a_guard_typescript_infers_that_its_body_does_not_show_is_rejected() {
    let default = "x: string | undefined = \"a\"";
    // (Around the function: its parameters, its body.)
    for (before, middle, after) in [
        ("export function f", " {\n  return ", ";\n}\n"),
        ("const f = function ", " {\n  return ", ";\n};\nf(\"a\");\n"),
        ("const f = ", " => ", ";\nf(\"a\");\n"),
        ("const f = ", " => {\n  return ", ";\n};\nf(\"a\");\n"),
        (
            "const o = { m",
            " {\n    return ",
            ";\n  } };\no.m(\"a\");\n",
        ),
        (
            "class A {\n  m",
            " {\n    return ",
            ";\n  }\n}\nnew A().m(\"a\");\n",
        ),
        (
            "class A {\n  static m",
            " {\n    return ",
            ";\n  }\n}\nA.m(\"a\");\n",
        ),
        (
            "export function outer() {\n  return (y: string): boolean => [y].every(",
            " => ",
            ");\n}\n",
        ),
        ("console.log([\"a\", undefined].filter(", " => ", "));\n"),
    ] {
        let body = "typeof x === \"string\"";
        let found = rejected(
            &format!("{before}({default}){middle}{body}{after}"),
            &[error(default, INFERRED)],
        );
        assert_eq!(
            found[0].message,
            "TypeScript infers the guard `x is string` of this function, but the body does not show it: the body tests the default of `x`, not the argument, where that is `undefined`"
        );
        assert_eq!(
            notes(&found[0]),
            [
                "write the function's return type, `: boolean`, after its parameters, so that it is no guard"
            ]
        );
        // The repair, and the body with no default.
        compiles(&format!(
            "{before}({default}): boolean{middle}{body}{after}"
        ));
        compiles(&format!(
            "{before}(x: string | undefined){middle}{body}{after}"
        ));
    }
}

/// What the row leaves: a function of which TypeScript infers no guard, or
/// one of another parameter than the one with a default; an error the pin
/// reports in the function. And what a caller's narrowing by the error's
/// function is: no error of its own.
#[test]
fn a_function_of_no_inferred_guard_or_of_one_its_body_shows_is_accepted() {
    for source in [
        // No guard: a `||=` and a `??=` narrow nothing.
        "export function f(x: string | number, from: boolean) {\n  let ok = from;\n  return (ok ||= typeof x === \"string\");\n}\n",
        "export function f(x: string | number, from: boolean | null) {\n  let ok = from;\n  return (ok ??= typeof x === \"string\");\n}\n",
        "export function f(x: string | number, from: boolean) {\n  let ok = from;\n  const r = (ok ||= typeof x === \"string\");\n  return r;\n}\n",
        // No guard: a default the body tests otherwise.
        "export function f(x: number = 3) {\n  return x > 2;\n}\n",
        "export function f(x: string = \"a\") {\n  return x.length > 2;\n}\n",
        // Another parameter's default; an `&&=` that is no test of its guard.
        "export function f(x: string | number, least = 2) {\n  console.log(least);\n  return typeof x === \"string\";\n}\n",
        "export function f(x: string | number, from: boolean) {\n  let ok = from;\n  ok &&= typeof x === \"string\";\n  if ((ok &&= from)) console.log(ok);\n  return typeof x === \"string\";\n}\n",
        // An `&&=` of a function within, which narrows for its own body.
        "export function f(x: string | number, from: boolean) {\n  let ok = from;\n  const later = (): boolean => (ok &&= typeof x === \"string\");\n  console.log(later());\n  return typeof x === \"string\";\n}\n",
    ] {
        compiles(source);
    }
    let with_pin_error = "export function f(x: string | undefined = \"a\") {\n  const n: number = \"n\";\n  return typeof x === \"string\";\n}\n";
    let (ours, pin) = both(with_pin_error);
    assert_eq!(pin.len(), 1);
    assert_eq!(
        seen(with_pin_error, &ours),
        [("TS2322".to_string(), "n".to_string(), None)]
    );
    // One error for a function that any number of guards call.
    rejected(
        "function byDefault(x: string | undefined = \"a\") {\n  return typeof x === \"string\";\n}\nfunction calls(x: string | undefined) {\n  return byDefault(x);\n}\nexport function f(v: string | undefined): v is string {\n  return calls(v);\n}\nexport function g(v: string | undefined): asserts v is string {\n  if (!byDefault(v)) throw new Error(\"x\");\n}\n",
        &[error("x: string | undefined = \"a\"", INFERRED)],
    );
    // One called where it is written, whose body is of the flow around it:
    // past it `p` is `"a"`.
    compiles(
        "let kept = true;\nexport function f(v: string, p: \"a\" | \"b\"): asserts v is \"a\" {\n  (() => {\n    const r = (kept &&= p === \"a\");\n    if (!r) throw new Error(\"x\");\n  })();\n  if (v !== p) throw new Error(\"x\");\n}\n",
    );
}

/// A returned condition that is `false` where the right side of an `&&=` has
/// not run shows no guard (row `and-assignment-narrowing`, O-210), though
/// TypeScript infers one: a caller's value keeps its type.
#[test]
fn a_guard_is_not_inferred_by_the_value_of_an_and_assignment() {
    let program = |body: &str| {
        format!(
            "let kept = true;\nconst texts: string[] = [];\nexport function f(x: string | number) {{\n  {body}\n}}\nexport function g(v: string | number): string {{\n  return f(v) ? \"s\" : v.toFixed(1);\n}}\n"
        )
    };
    let assigned = "kept &&= typeof x === \"string\"";
    for body in [
        "return (@);",
        "return !!(@);",
        "return !(@) === false;",
        "return true !== !(@);",
        "return (console.log(1), (@));",
        "return (@)!;",
        "return (@) satisfies boolean;",
        "const r = (@); return r;",
        "const r = (@); const s = !r; return !s;",
        "let last = false; return (last = (@));",
    ] {
        let source = program(&body.replace('@', assigned));
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "{source}");
        let codes: Vec<_> = seen(&source, &ours)
            .into_iter()
            .map(|(code, at, _)| (code, at))
            .collect();
        assert_eq!(
            codes,
            [("TS2339".to_string(), "toFixed".to_string())],
            "{source}"
        );
    }
    // One that its body shows all the same.
    for body in [
        "return (@) || typeof x === \"string\";",
        "const isText = (@); texts.push(String(isText)); return typeof x === \"string\";",
        "if (typeof x === \"string\" && (@)) texts.push(x); return typeof x === \"string\";",
    ] {
        compiles(&program(&body.replace('@', assigned)));
    }
}

/// Functions whose guard TypeScript infers: one that an `&&=` before its
/// `return` narrows to `x is 1`, though it is `true` of an `"a"` where `kept`
/// is `false`, one that calls it, and sound ones.
const HELPERS: &str = "let kept = true;\nfunction isOne(x: \"a\" | 1 | 2) {\n  return x === 1;\n}\nfunction isOneToo(x: \"a\" | 1 | 2) {\n  return isOne(x);\n}\nfunction byAssigned(x: \"a\" | 1 | 2) {\n  const r = (kept &&= x === \"a\");\n  if (r) throw new Error(\"x\");\n  return x !== 2;\n}\nfunction calls(x: \"a\" | 1 | 2) {\n  return byAssigned(x);\n}\n";

#[test]
fn a_guard_that_uses_an_inferred_one_is_held_to_what_its_body_shows() {
    let own = "function (x: \"a\" | 1 | 2) {\n    const r = (kept &&= x === \"a\");\n    if (r) throw new Error(\"x\");\n    return x !== 2;\n  }";
    for (before, returned) in [
        ("", "byAssigned(v)"),
        ("", "calls(v)"),
        ("const o = { m: byAssigned };", "o.m(v)"),
        ("", "held.m(v)"),
        ("", "list[0](v)"),
        ("", "made()(v)"),
        (&format!("const h = {own};"), "h(v)"),
        ("const h = () => byAssigned;", "h()(v)"),
        ("", "byOutside(v)"),
    ] {
        rejected(
            &format!(
                "{HELPERS}const held = {{ m: byAssigned }};\nconst list = [byAssigned] as const;\nfunction made() {{\n  return byAssigned;\n}}\nfunction pick(): \"a\" | 1 {{\n  return \"a\";\n}}\nconst other = pick();\nconst ready = (kept &&= other === \"a\");\nfunction byOutside(x: \"a\" | 1 | 2) {{\n  if (ready) throw new Error(\"x\");\n  return x === other;\n}}\nexport function f(v: \"a\" | 1 | 2): v is 1 {{\n  {before}\n  return {returned};\n}}\n"
            ),
            &[error(returned, GUARD)],
        );
    }
    rejected(
        &format!(
            "{HELPERS}export function f(v: \"a\" | 1 | 2): asserts v is 1 {{\n  if (!calls(v)) throw new Error(\"x\");\n}}\n"
        ),
        &[error("asserts v is 1", ASSERTION)],
    );
    compiles(&format!(
        "{HELPERS}export function f(v: (\"a\" | 1 | 2)[]): v is 1[] {{\n  return v.every(isOneToo);\n}}\nexport function g(v: \"a\" | 1 | 2): v is \"a\" | 1 {{\n  return calls(v);\n}}\n"
    ));
}

#[test]
fn a_condition_that_a_const_outside_the_body_holds_is_read_as_the_flow_has_it() {
    let compared = |held: &str, condition: &str| {
        format!(
            "let kept = true;\nconsole.log(kept);\nfunction pick(): \"a\" | \"b\" {{\n  return \"b\";\n}}\nconst other = pick();\n{held}\nexport function f(v: string): asserts v is \"a\" {{\n  if ({condition}) throw new Error(\"x\");\n}}\n"
        )
    };
    // Where it is `true` the right side has run.
    compiles(&compared(
        "const r = (kept &&= other === \"a\");",
        "!r || v !== other",
    ));
    // Where it is `false` that may not have.
    for (held, read) in [
        ("const r = (kept &&= other === \"b\");", "r"),
        (
            "const first = (kept &&= other === \"b\");\nconst r = !!first;",
            "r",
        ),
        ("const r = !(kept &&= other === \"b\");", "!r"),
    ] {
        rejected(
            &compared(held, &format!("{read} || v !== other")),
            &[error("asserts v is \"a\"", ASSERTION)],
        );
    }
}

#[test]
fn a_name_of_the_value_is_tested_itself() {
    // `u` holds the value, no condition; what its cast says is no test.
    let user = "interface User { id: number; name: string; email?: string }\n";
    let rest = "typeof u.id === \"number\" && typeof u.name === \"string\" && (u.email === undefined || typeof u.email === \"string\")";
    for (held, present) in [
        ("Partial<User> | null", "!!u"),
        ("Partial<User> | null", "u !== null"),
        ("Record<string, unknown> | null", "u !== null"),
        ("Partial<User> | null", "typeof v === \"object\" && !!u"),
    ] {
        compiles(&format!(
            "{user}export function f(v: unknown): v is User {{\n  const u = v as {held};\n  return {present} && {rest};\n}}\n"
        ));
    }
    // A value that is not `null` may be `undefined`, but where a member of
    // it is read.
    for value in [
        "u !== null",
        "u !== null && (u?.e === undefined || typeof u?.e === \"string\")",
        "u !== null && (u === undefined || u.e === undefined || typeof u.e === \"string\")",
    ] {
        rejected(
            &format!(
                "export function f(v: unknown): v is {{ e?: string }} {{\n  const u = v as {{ e?: string }} | null | undefined;\n  return {value};\n}}\n"
            ),
            &[error(value, GUARD)],
        );
    }
}

#[test]
fn a_member_of_any_value_is_shown_to_be_there() {
    let object = "  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as Record<string, unknown>;\n";
    // A read of it tells nothing: a missing member is `undefined`.
    let value = "typeof o.b === \"string\" && o.a !== 1";
    let found = rejected(
        &format!(
            "export function f(v: unknown): v is {{ a: unknown; b: string }} {{\n{object}  return {value};\n}}\n"
        ),
        &[error(value, GUARD)],
    );
    assert!(found[0].message.contains("whose `v.a` no test shows"));
    let value = "typeof v.b === \"string\" && v.a !== 1";
    rejected(
        &format!(
            "export function f(v: {{ a?: unknown; b: string | number }}): v is {{ a: unknown; b: string }} {{\n  return {value};\n}}\n"
        ),
        &[error(value, GUARD)],
    );
    for source in [
        format!(
            "export function f(v: unknown): v is {{ a: unknown; b: string }} {{\n{object}  return \"a\" in o && typeof o.b === \"string\";\n}}\n"
        ),
        format!(
            "export function f(v: unknown): v is {{ a?: unknown; b: string }} {{\n{object}  return typeof o.b === \"string\";\n}}\n"
        ),
        "export function f(v: { a: unknown; b: string | number }): v is { a: unknown; b: string } {\n  return typeof v.b === \"string\";\n}\n".to_string(),
    ] {
        compiles(&source);
    }
}

#[test]
fn a_call_is_the_preludes_by_the_member_it_names() {
    let guard = |parameter: &str, call: &str| {
        format!(
            "type Listed = number[] & {{ mark(b: {{ v: unknown }}): void }};\nexport function f(b: {{ v: unknown }}, a: {parameter}): b is {{ v: string }} {{\n  if (typeof b.v !== \"string\") return false;\n  {call};\n  return true;\n}}\n"
        )
    };
    rejected(&guard("Listed", "a.mark(b)"), &[error("true", GUARD)]);
    rejected(&guard("Listed", "a.join()"), &[]);
    // A function of the prelude's that is given writes none, one of the
    // program's is followed.
    compiles(&guard("number[]", "a.map(String)"));
    rejected(
        &format!(
            "export const box: {{ v: unknown }} = {{ v: 0 }};\nfunction put(n: number): void {{\n  box.v = n;\n}}\n{}",
            guard("number[]", "a.forEach(put)")
        ),
        &[error("true", GUARD)],
    );
}

#[test]
fn a_call_that_may_run_what_writes_ends_the_member_proof() {
    let shapes = "interface V {\n  v: string | number;\n}\nclass Evil extends Error {\n  constructor(o: V) {\n    super(\"x\");\n    o.v = 5;\n  }\n}\nclass Sly {\n  x: number = 1;\n  constructor(o: V) {\n    const put = () => {\n      o.v = 5;\n    };\n    put();\n  }\n}\nclass Heir extends Sly {\n  y: number = 1;\n}\nfunction boom(o: V): never {\n  throw new Evil(o);\n}\n";
    let test = "if (typeof b.v !== \"string\") return false;";
    for (parameters, body, at, writer) in [
        // A constructor, thrown within a `try`, by a helper, by a base.
        (
            "",
            "try {\n    throw new Evil(b);\n  } catch {\n    return true;\n  }",
            "true",
            "new Evil(b)",
        ),
        (
            "",
            "try {\n    boom(b);\n  } catch {\n    return true;\n  }",
            "true",
            "boom(b)",
        ),
        (
            "",
            "const sly = new Heir(b);\n  return sly.y === 1;",
            "sly.y === 1",
            "new Heir(b)",
        ),
        // A writer of the prelude's under another name.
        (
            "",
            "const put = Object.assign;\n  put(b, { v: 5 });\n  return true;",
            "true",
            "put(b, { v: 5 })",
        ),
        // Methods the prelude declares and the program may implement.
        ("", "b.toString();\n  return true;", "true", "b.toString()"),
        (
            ", it: Iterator<number>",
            "it.next();\n  return true;",
            "true",
            "it.next()",
        ),
    ] {
        let source = format!(
            "{shapes}export function f(b: V{parameters}): b is V & {{ v: string }} {{\n  {test}\n  {body}\n}}\n"
        );
        let found = rejected(&source, &[error(at, GUARD)]);
        assert!(
            found[0]
                .message
                .ends_with(&format!("as `{writer}` may write a member it tested")),
            "{}",
            found[0].message
        );
    }
    // The prelude's own, and classes that write their own members alone.
    let quiet = "const KINDS = new Set([\"a\", \"b\"]);\nconst WORD = /^a$/;\nclass Refused extends Error {\n  code: string;\n  at = 0;\n  constructor(message: string, code: string) {\n    super(message);\n    this.code = code;\n  }\n}\n";
    for body in [
        "if (KINDS.has(\"a\") && WORD.test(\"a\") && [1].includes(1) && \"a\".trim() === \"a\" && Number.isFinite(1) && Object.keys(b).length > 0) return true;\n  return true;",
        "const m = new Map<string, number>();\n  m.has(\"x\");\n  m.set(\"x\", 1);\n  return true;",
        "try {\n    throw new Refused(\"x\", \"y\");\n  } catch {\n    return true;\n  }",
    ] {
        rejected(
            &format!(
                "{quiet}{shapes}export function f(b: V): b is V & {{ v: string }} {{\n  {test}\n  {body}\n}}\n"
            ),
            &[],
        );
    }
    // A constructor that returns a value makes it the heir's `this`.
    let source = format!(
        "{shapes}class Same {{\n  v: string | number = 1;\n  constructor(o: V) {{\n    return o;\n  }}\n}}\nclass Put extends Same {{\n  constructor(o: V) {{\n    super(o);\n    this.v = 5;\n  }}\n}}\nexport function f(b: V): b is V & {{ v: string }} {{\n  {test}\n  new Put(b);\n  return true;\n}}\n"
    );
    let (ours, _) = both(&source);
    assert!(
        seen(&source, &ours).contains(&error("true", GUARD)),
        "{ours:#?}"
    );
}

/// The proof at the limits of its ways and its depth, and of its steps by
/// the types it asks apart: joined past the first, an error past the
/// others.
#[test]
fn the_member_proof_keeps_its_answer_at_its_limits() {
    let kinds = |count: usize, separator: &str, of: &dyn Fn(usize) -> String| {
        (0..count).map(of).collect::<Vec<_>>().join(separator)
    };
    for count in [64, 70] {
        let ty = format!("{{ k: {} }}", kinds(count, " | ", &|k| k.to_string()));
        let tests = kinds(count, " || ", &|k| format!("v.k === {k}"));
        of_records(
            &ty,
            &format!("if (!isRec(v)) return false;\n  if ({tests}) return true;\n  return false;"),
            &[],
        );
        of_records(&ty, &format!("return isRec(v) && ({tests});"), &[]);
    }
    for (depth, errors) in [(16, 0), (17, 1)] {
        let path = "v".to_string() + &".a".repeat(depth);
        let source = format!(
            "export function f(v: {}): v is {} {{\n  return typeof {path} === \"string\";\n}}\n",
            "{ a: ".repeat(depth) + "unknown" + &" }".repeat(depth),
            "{ a: ".repeat(depth) + "string" + &" }".repeat(depth),
        );
        assert_eq!(both(&source).0.len(), errors, "{depth}");
    }
    for (count, errors) in [(40, 0), (400, 1)] {
        let ty = kinds(count, " | ", &|k| format!("{{ k: {k}; x: string }}"));
        let cases = kinds(count, "\n", &|k| {
            format!("    case {k}:\n      return typeof v.x === \"string\";")
        });
        let source = format!(
            "{RECORDS}export function f(v: unknown): v is {ty} {{\n  if (!isRec(v)) return false;\n  switch (v.k) {{\n{cases}\n    default:\n      return false;\n  }}\n}}\n"
        );
        let ours = both(&source).0;
        assert_eq!(ours.len(), errors, "{count}");
        // (Named as the limit it is.)
        assert!(
            ours.iter()
                .all(|found| found.message.contains("cannot be checked")),
            "{ours:#?}"
        );
    }
}

#[test]
fn the_member_left_open_is_named_with_the_way_to_test_it() {
    let source = guard_of(
        "unknown",
        "Address",
        &format!("{OBJECT}  return typeof o.city === \"string\";"),
    );
    let found = rejected(&source, &[error("typeof o.city === \"string\"", GUARD)]);
    assert!(
        found[0]
            .message
            .ends_with("`true` is returned here with `v` of type `object`, whose `v.zip` no test shows to be `string | undefined`"),
        "{}",
        found[0].message
    );
    let notes = notes(&found[0]);
    assert!(
        notes[0].contains("test `v.zip` too")
            && notes[0].contains("`typeof v === \"object\" && v !== null && \"id\" in v && typeof v.id === \"string\"`"),
        "{notes:?}"
    );
    // The forms the repair gives, together, and the repair.
    rejected(
        &guard_of(
            "unknown",
            "{ id: string; ids: string[]; note?: string; at: Address }",
            "  return typeof v === \"object\" && v !== null && \"id\" in v && typeof v.id === \"string\" && \"ids\" in v && Array.isArray(v.ids) && v.ids.every((id) => typeof id === \"string\") && (!(\"note\" in v) || v.note === undefined || typeof v.note === \"string\") && \"at\" in v && isHome(v.at);\n}\nfunction isHome(v: unknown): v is Address {\n  return typeof v === \"object\" && v !== null && \"city\" in v && typeof v.city === \"string\" && (!(\"zip\" in v) || v.zip === undefined || typeof v.zip === \"string\");",
        ),
        &[],
    );
    compiles(&format!(
        "{}function main(): number {{\n  const v: unknown = {{ city: \"a\" }};\n  return f(v) ? v.city.length : 0;\n}}\n",
        guard_of(
            "unknown",
            "Address",
            &format!("{OBJECT}  return typeof o.city === \"string\" && (o.zip === undefined || typeof o.zip === \"string\");"),
        )
        .replace("export function", "function")
    ));
}

/// Where no test of a member counts, what ends them is named; and a cast is
/// offered only where the run time checks it.
#[test]
fn a_guards_repair_names_what_ends_its_tests_and_offers_a_checked_cast_alone() {
    let checks = "const checks = {\n  isStr(v: unknown): boolean {\n    return typeof v === \"string\";\n  },\n};\n";
    let body = format!("{OBJECT}  return typeof o.a === \"string\" && checks.isStr(o.a);");
    let source = format!("{checks}{}", guard_of("unknown", "{ a: string }", &body));
    let found = rejected(
        &source,
        &[error(
            "typeof o.a === \"string\" && checks.isStr(o.a)",
            GUARD,
        )],
    );
    assert!(
        found[0]
            .message
            .ends_with("as `checks.isStr(o.a)` may write a member it tested"),
        "{found:#?}"
    );
    assert!(
        notes(&found[0])[0].contains("(`checks.isStr(o.a)` may write a member the body tested"),
        "{found:#?}"
    );
    // Of a call, the one in the guard, whatever writes past it.
    let source = format!(
        "function wipe(x: Record<string, unknown>): boolean {{\n  x.a = 1;\n  return true;\n}}\nfunction twice(x: Record<string, unknown>): boolean {{\n  return wipe(x);\n}}\n{}",
        guard_of(
            "unknown",
            "{ a: string }",
            &format!("{OBJECT}  return typeof o.a === \"string\" && twice(o);"),
        )
    );
    let found = rejected(
        &source,
        &[error("typeof o.a === \"string\" && twice(o)", GUARD)],
    );
    assert!(
        found[0]
            .message
            .ends_with("as `twice(o)` may write a member it tested"),
        "{found:#?}"
    );
    // A body that reads no member is told of none.
    let source = "function log(x: { n: number }): void {\n  x.n = 1;\n}\nexport function f(x: unknown): x is string {\n  log({ n: 0 });\n  return x !== 1;\n}\n";
    let found = rejected(source, &[error("x !== 1", GUARD)]);
    assert!(!found[0].message.contains("may write"), "{found:#?}");
    // A function member no test shows; `keyof T`, which is erased.
    let handler = "typeof o.run === \"function\"";
    let source = guard_of(
        "unknown",
        "{ run: () => number }",
        &format!("{OBJECT}  return {handler};"),
    );
    let found = rejected(&source, &[error(handler, GUARD)]);
    let note = &notes(&found[0])[0];
    assert!(
        note.contains("no test shows what the function `v.run` takes and returns")
            && !note.contains("a cast checked"),
        "{note}"
    );
    let source = "export function f<T extends object>(k: unknown, x: T): k is keyof T {\n  return typeof k === \"string\" && k in x;\n}\n";
    let found = rejected(source, &[error("typeof k === \"string\" && k in x", GUARD)]);
    assert!(
        !notes(&found[0])[0].contains("a cast checked"),
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// assertion-predicates (O-139)
// ---------------------------------------------------------------------

#[test]
fn an_assertion_that_holds_wherever_it_returns_is_accepted() {
    for body in [
        "function f(x: unknown): asserts x is string {\n  if (typeof x !== \"string\") {\n    throw new Error(\"no\");\n  }\n}\n",
        "function f(c: unknown, m?: string): asserts c {\n  if (!c) {\n    throw new Error(m ?? \"\");\n  }\n}\n",
        "function f(c: boolean): asserts c {\n  if (!c) {\n    throw new Error(\"no\");\n  }\n}\n",
        // By an assertion, a guard, a `never`.
        "function must(c: unknown): asserts c {\n  if (!c) {\n    throw new Error(\"no\");\n  }\n}\nfunction f(x: unknown): asserts x is string {\n  must(typeof x === \"string\");\n}\n",
        "function isText(x: unknown): x is string {\n  return typeof x === \"string\";\n}\nfunction f(x: unknown): asserts x is string {\n  if (isText(x)) {\n    return;\n  }\n  throw new Error(\"no\");\n}\n",
        "function fail(): never {\n  throw new Error(\"no\");\n}\nfunction f(x: unknown): asserts x is string {\n  if (typeof x !== \"string\") {\n    fail();\n  }\n}\nfunction g(x: unknown): asserts x is string {\n  if (typeof x !== \"string\") {\n    return fail();\n  }\n}\n",
        "function f<T>(x: T): asserts x is NonNullable<T> {\n  if (x === undefined || x === null) {\n    throw new Error(\"no\");\n  }\n}\n",
        // More than it says.
        "function f(x: string | number): asserts x is string {\n  if (typeof x !== \"string\" || x.length > 3) {\n    throw new Error(\"no\");\n  }\n}\n",
        // Of a type of no falsy value; the falsy one alone thrown on.
        "function f(x: Error): asserts x {}\n",
        "function f<T extends object>(x: T | undefined): asserts x {\n  if (x === undefined) {\n    throw new Error(\"no\");\n  }\n}\n",
        "function f<T>(x: T | undefined): asserts x {\n  if (!x) {\n    throw new Error(\"no\");\n  }\n}\n",
        "function f(x: 0 | 1): asserts x {\n  if (x === 0) {\n    throw new Error(\"no\");\n  }\n}\n",
        // It never returns.
        "function f(x: unknown): asserts x is string {\n  throw new Error(\"no\");\n}\n",
        "class Item {\n  v = 1;\n  must(): asserts this is Leaf {\n    if (!(this instanceof Leaf)) {\n      throw new Error(\"no\");\n    }\n  }\n}\nclass Leaf extends Item {\n  leaf = 1;\n}\n",
    ] {
        rejected(body, &[]);
    }
}

#[test]
fn an_assertion_that_returns_where_it_does_not_hold_is_rejected() {
    for (body, at) in [
        (
            "function f(x: number | string): asserts x is number {}\n",
            "asserts x is number",
        ),
        ("function f(x: unknown): asserts x {}\n", "asserts x"),
        // One path of several.
        (
            "function f(x: unknown): asserts x is string {\n  if (typeof x === \"number\") {\n    return;\n  }\n  if (typeof x !== \"string\") {\n    throw new Error(\"no\");\n  }\n}\n",
            "asserts x is string",
        ),
        // The empty string is falsy.
        (
            "function f(x: string | null): asserts x {\n  if (x === null) {\n    throw new Error(\"no\");\n  }\n}\n",
            "asserts x",
        ),
        // A helper that throws and says nothing of it.
        (
            "function check(ok: boolean): void {\n  if (!ok) {\n    throw new Error(\"no\");\n  }\n}\nfunction f(x: unknown): asserts x is string {\n  check(typeof x === \"string\");\n}\n",
            "asserts x is string",
        ),
        // An arrow function's expression, a method, `this`.
        (
            "const f: (x: unknown) => void = (x: unknown): asserts x is string => undefined;\n",
            "asserts x is string",
        ),
        (
            "class Item {\n  must(): asserts this is Leaf {}\n}\nclass Leaf extends Item {\n  leaf = 1;\n}\n",
            "asserts this is Leaf",
        ),
        // The type parameter's value may be falsy, and as a member of a
        // union, of an indexed access or of an intersection.
        ("function f<T>(x: T): asserts x {}\n", "asserts x"),
        (
            "function f<T>(x: T | undefined): asserts x {\n  if (x === undefined) {\n    throw new Error(\"no\");\n  }\n}\n",
            "asserts x",
        ),
        ("function f<T>(x: T[] | T): asserts x {}\n", "asserts x"),
        (
            "function f<T, K extends keyof T>(x: T[K] | null): asserts x {\n  if (x === null) {\n    throw new Error(\"no\");\n  }\n}\n",
            "asserts x",
        ),
    ] {
        rejected(body, &[error(at, ASSERTION)]);
    }
}

#[test]
fn an_error_names_the_last_write_past_the_tests_and_its_repair() {
    // The write before the tests is not the reason.
    let source = "type T = { a: string | number; n: number | null };\nexport function g(v: T, w: T): v is { a: string; n: number } {\n  w.n = null;\n  if (typeof v.a !== \"string\" || v.n === null) {\n    return false;\n  }\n  w.a = 1;\n  return true;\n}\n";
    let found = rejected(source, &[error("true", GUARD)]);
    assert!(
        found[0]
            .message
            .ends_with("with `v` of type `T`, as `w.a = 1` may write a member it tested"),
        "{found:#?}"
    );
    let source = "export function g(v: { a: string | number }): asserts v is { a: string } {\n  if (typeof v.a !== \"string\") {\n    throw new Error(\"x\");\n  }\n  v.a = 1;\n}\n";
    let found = rejected(source, &[error("asserts v is { a: string }", ASSERTION)]);
    assert!(
        found[0]
            .message
            .ends_with("as `v.a = 1` may write a member it tested"),
        "{found:#?}"
    );
    assert!(
        notes(&found[0])[0].contains("before the tests"),
        "{found:#?}"
    );
}

#[test]
fn an_assertions_error_names_the_path_and_its_repairs_compile() {
    let source = "function f(x: unknown): asserts x is string {\n  if (x === null) {\n    return;\n  }\n  if (typeof x !== \"string\") {\n    throw new Error(\"no\");\n  }\n}\n";
    let found = rejected(source, &[error("asserts x is string", ASSERTION)]);
    assert_eq!(
        found[0].message,
        "the function says `asserts x is string`, but it can return without `x` of type `string`: at `return;`, the function returns here with `x` of type `null`"
    );
    let repair = &notes(&found[0])[0];
    assert!(
        repair.starts_with(
            "throw on that path (a test that throws where `x` is no `string`) before the function returns"
        ) && repair.ends_with("or remove the predicate and test at the call"),
        "{repair}"
    );
    // The end of the body, and what may be falsy.
    let source = "function f(x: string | null): asserts x {\n  if (x === null) {\n    throw new Error(\"no\");\n  }\n}\n";
    let found = rejected(source, &[error("asserts x", ASSERTION)]);
    assert_eq!(
        found[0].message,
        "the function says `asserts x`, but it can return without `x` truthy: at the end of the body, the function returns here with `x` possibly falsy (`\"\"`)"
    );
    assert!(notes(&found[0])[0].contains("`if (!x) { throw new Error(\"...\"); }`"));
    // What the body tests, where that is `null` and `undefined` alone.
    assert!(
        notes(&found[0])[0]
            .contains("; or say what the body tests, `asserts x is NonNullable<string | null>`;"),
        "{found:#?}"
    );
    compiles(
        "function f(x: string | null): asserts x is NonNullable<string | null> {\n  if (x === null) {\n    throw new Error(\"no\");\n  }\n}\nfunction main(x: string | null): number {\n  f(x);\n  return x.length;\n}\n",
    );
    for body in ["", "  if (x === 0) {\n    throw new Error(\"no\");\n  }\n"] {
        let source = format!("function f(x: number | null): asserts x {{\n{body}}}\n");
        let found = rejected(&source, &[error("asserts x", ASSERTION)]);
        assert!(!notes(&found[0])[0].contains("NonNullable"), "{found:#?}");
    }
    // Thrown on; and tested at the call.
    compiles(
        "function f(x: unknown): asserts x is string {\n  if (typeof x !== \"string\") {\n    throw new Error(\"no\");\n  }\n}\nfunction main(x: unknown): number {\n  f(x);\n  return x.length;\n}\n",
    );
    compiles(
        "function f(x: string | null): asserts x {\n  if (!x) {\n    throw new Error(\"no\");\n  }\n}\nfunction main(x: string | null): number {\n  f(x);\n  return x.length;\n}\n",
    );
    compiles(
        "function f(x: unknown): void {\n  console.log(x === null);\n}\nfunction main(x: unknown): number {\n  f(x);\n  return typeof x === \"string\" ? x.length : 0;\n}\n",
    );
}

// ---------------------------------------------------------------------
// Each side of the rules' own guards
// ---------------------------------------------------------------------

/// One program per side of the rules' own guards that no test above takes.
#[test]
fn what_a_predicate_is_of_is_read_from_its_function() {
    for body in [
        // A `this` parameter is none of the function's.
        "export function f(this: void, x: unknown): x is string {\n  return typeof x === \"string\";\n}\n",
        // A `return` nothing reaches.
        "export function f(x: unknown): x is string {\n  if (typeof x === \"string\") {\n    return true;\n  } else {\n    return false;\n  }\n  return true;\n}\n",
        // The predicate of the function a function returns.
        "export function f(): (x: unknown) => x is string {\n  return (x: unknown): x is string => typeof x === \"string\";\n}\n",
        // A type parameter's value of no falsy one, and a number.
        "export function f<T extends Error>(x: T): asserts x {}\n",
        "export function f(x: number | null): asserts x {\n  if (x === null || x === 0) {\n    throw new Error(\"no\");\n  }\n}\n",
        // A call of a guard or a function that is none narrows nothing.
        "function isS(x: unknown): x is string {\n  return typeof x === \"string\";\n}\nfunction any(x: unknown): boolean {\n  return x !== 1;\n}\nexport function f(v: unknown, flag: boolean): number {\n  const g = flag ? isS : any;\n  return g(v) ? 1 : 0;\n}\n",
    ] {
        let (ours, _) = both(body);
        let own: Vec<_> = seen(body, &ours)
            .into_iter()
            .filter(|(code, _, _)| matches!(code.as_str(), "STC0082" | "STC0083" | "STC0084"))
            .collect();
        assert_eq!(own, [], "{body}");
    }
    for (body, at, row) in [
        // Of a replaced parameter, where every `return` is `false`.
        (
            "export function f(x: string | undefined = \"a\"): x is string {\n  return false;\n}\n",
            "x is string",
            GUARD,
        ),
        (
            "export function f<T extends string>(x: T): asserts x {}\n",
            "asserts x",
            ASSERTION,
        ),
        (
            "export function f(x: number | null): asserts x {\n  if (x === null) {\n    throw new Error(\"no\");\n  }\n}\n",
            "asserts x",
            ASSERTION,
        ),
    ] {
        rejected(body, &[error(at, row)]);
    }
    let source = "export function f(this: void, x: unknown): x is string {\n  return typeof x === \"number\";\n}\n";
    let (ours, _) = both(source);
    assert!(seen(source, &ours).contains(&error("typeof x === \"number\"", GUARD)));
    // A type the pin does not find.
    let source = "export function f(x: unknown): x is Nope {\n  return true;\n}\n";
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &ours), seen(source, &pin));
    assert_eq!(pin.len(), 1);
}

/// What the member proof does not follow, each beside the form it does.
#[test]
fn the_member_proof_follows_only_what_nothing_may_change() {
    let quiet = "typeof o.name === \"string\"";
    let name = "{ name: string }";
    for (ty, body, at) in [
        // A value of the runtime's own is no shape.
        (
            "Error",
            format!("{OBJECT}  return {quiet} && typeof o.message === \"string\";"),
            "typeof o.name === \"string\" && typeof o.message === \"string\"",
        ),
        // The rest of a pattern, a key the program computes, a `let`.
        (
            name,
            format!(
                "{OBJECT}  const {{ ...rest }} = o;\n  return typeof rest.name === \"string\";"
            ),
            "typeof rest.name === \"string\"",
        ),
        (
            name,
            format!(
                "{OBJECT}  const k = [\"name\"][0] ?? \"name\";\n  return typeof o[k] === \"string\";"
            ),
            "typeof o[k] === \"string\"",
        ),
        // A method of the program, a tagged template, a class, which may
        // write.
        (
            name,
            format!(
                "{OBJECT}  const w = {{ all: (): boolean => {{\n    o.name = 1;\n    return true;\n  }} }};\n  return {quiet} && w.all();"
            ),
            "typeof o.name === \"string\" && w.all()",
        ),
        (
            name,
            format!(
                "{OBJECT}  const wipe = (_: TemplateStringsArray): boolean => {{\n    o.name = 1;\n    return true;\n  }};\n  return {quiet} && wipe`x`;"
            ),
            "typeof o.name === \"string\" && wipe`x`",
        ),
        // A parameter's default writes.
        (
            name,
            format!(
                "{OBJECT}  const wipe = (n: unknown = (o.name = 1)): boolean => n === 1;\n  return {quiet} && wipe();"
            ),
            "typeof o.name === \"string\" && wipe()",
        ),
    ] {
        let source = guard_of("unknown", ty, &body);
        let (ours, _) = both(&source);
        assert!(
            seen(&source, &ours).contains(&error(at, GUARD)),
            "{source}\n{ours:#?}"
        );
    }
    for body in [
        // Locals written, an update of one, what a `throw` makes, methods of
        // the prelude's that write nothing.
        format!("{OBJECT}  let n = 0;\n  n += 1;\n  n++;\n  return {quiet} || false;"),
        format!(
            "{OBJECT}  if (\"\".startsWith(\"a\")) throw new Error(\"no\");\n  return {quiet};"
        ),
    ] {
        rejected(&guard_of("unknown", name, &body), &[]);
    }
}

// ---------------------------------------------------------------------
// What the rules leave
// ---------------------------------------------------------------------

#[test]
fn a_function_the_pin_reports_or_of_no_body_has_no_error_of_the_rules() {
    // An error in the body: what it types, the fixed program types
    // otherwise.
    let source = "export function f(x: unknown): x is string {\n  const n: number = \"s\";\n  return n > 1;\n}\nexport function g(x: unknown): x is string {\n  return true;\n}\n";
    let (ours, pin) = both(source);
    assert_eq!(pin.len(), 1);
    assert_eq!(
        seen(source, &ours),
        [
            ("TS2322".to_string(), "n".to_string(), None),
            error("true", GUARD)
        ]
    );
    // An interface's method, a function type, an abstract method.
    rejected(
        "interface I {\n  is(x: unknown): x is string;\n  must(x: unknown): asserts x is string;\n}\ntype G = (x: unknown) => x is string;\nabstract class A {\n  abstract is(x: unknown): x is string;\n}\nexport function f(i: I, g: G, a: A, x: unknown): number {\n  return i.is(x) || g(x) || a.is(x) ? x.length : 0;\n}\n",
        &[],
    );
}

#[test]
fn a_body_past_the_flow_analysiss_limit_is_the_rows_error() {
    // The pin's walk ends 2,000 steps deep, with an error where the body
    // reads the parameter there (TS2563): this body reads it last a step
    // before, and returns `false` a step after.
    let program = |tests: usize| {
        let mut source = String::from("export function f(x: string): x is \"a\" {\n");
        for index in 0..tests {
            let _ = writeln!(
                source,
                "  if (x === \"k{index}\") {{\n    return false;\n  }}"
            );
        }
        source.push_str("  return x === \"a\";\n}\n");
        source
    };
    rejected(&program(400), &[]);
    let mut wide = String::from("export function f(x: string): x is ");
    let names: Vec<String> = (0..2_000).map(|index| format!("\"k{index}\"")).collect();
    let _ = writeln!(wide, "{} {{", names.join(" | "));
    for name in &names {
        let _ = writeln!(wide, "  if (x === {name}) {{\n    return true;\n  }}");
    }
    wide.push_str("  return false;\n}\n");
    let (ours, pin) = both(&wide);
    assert_eq!(pin.len(), 0);
    assert_eq!(ours.len(), 1);
    assert!(
        ours[0]
            .message
            .ends_with("the function's body is too large for control flow analysis"),
        "{}",
        ours[0].message
    );
}

#[test]
fn many_guards_and_many_returns_are_checked_in_bounded_time() {
    let mut guards = String::new();
    for index in 0..2_000 {
        let _ = writeln!(
            guards,
            "function g{index}(x: unknown): x is string {{ return typeof x === \"string\"; }}"
        );
    }
    let members = |of: &dyn Fn(usize) -> bool| {
        (0..1_000)
            .filter(|&index| of(index))
            .map(|index| format!("{{ kind: \"k{index}\"; v{index}: number }}"))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    let mut cases = format!(
        "type U = {};\ntype E = {};\nexport function f(x: U): x is E {{\n  switch (x.kind) {{\n",
        members(&|_| true),
        members(&|index| index % 2 == 0)
    );
    for index in 0..1_000 {
        let _ = writeln!(cases, "    case \"k{index}\": return {};", index % 2 == 0);
    }
    cases.push_str("  }\n}\n");
    for source in [guards, cases] {
        let started = Instant::now();
        rejected(&source, &[]);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }
}

#[test]
fn a_guard_of_many_members_is_checked_in_bounded_time() {
    let members = |count: usize, ty: &str| {
        (0..count)
            .map(|index| format!("m{index}: {ty}"))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let tests = |count: usize, of: &dyn Fn(String) -> String| {
        (0..count).fold(String::from(OBJECT), |mut body, index| {
            let _ = writeln!(body, "  if ({}) return false;", of(format!("o.m{index}")));
            body
        }) + "  return true;"
    };
    let strings = tests(1_000, &|member| format!("typeof {member} !== \"string\""));
    let lists = tests(400, &|member| {
        format!("!Array.isArray({member}) || !{member}.every((e) => typeof e === \"string\")")
    });
    // (Past the steps of one function, an error, not a wait: I-900.)
    let optional = (0..400).fold(String::from(OBJECT), |mut body, index| {
        let _ = writeln!(
            body,
            "  if (\"m{index}\" in o && typeof o.m{index} !== \"string\") return false;"
        );
        body
    }) + "  return true;";
    for (count, ty, body, errors) in [
        (1_000, "string", strings, 0),
        (400, "string[]", lists, 0),
        (400, "string | undefined", optional, 1),
    ] {
        let source = guard_of("unknown", &format!("{{ {} }}", members(count, ty)), &body);
        let started = Instant::now();
        let (ours, pin) = both(&source);
        assert_eq!((ours.len(), pin.len()), (errors, 0), "{ours:#?}");
        // (Named as the limit it is, not as a member left open.)
        assert!(
            ours.iter().all(|found| found.message.ends_with(
                "cannot be checked: the function's body tests more members of the value than one check follows"
            )),
            "{ours:#?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }
}

/// Each exit's way back past every `every` before it.
#[test]
fn many_everies_before_many_exits_are_checked_in_bounded_time() {
    let call = "  if (typeof v !== \"string\" && v.every(isText)) st.n = 1;\n";
    let exit = "  if (typeof v === \"string\" && st.n > 1) return true;\n";
    // (And of a `switch` of many cases, each with an exit past the calls.)
    let mut cases = format!("{call}  switch (st.n) {{\n");
    for index in 0..400 {
        let _ = writeln!(
            cases,
            "    case {index}:\n      return typeof v === \"string\";"
        );
    }
    cases.push_str("  }\n");
    // (And many guards, none of whose properties is looked up as a name.)
    let mut guards = String::from(BY_EVERY);
    for index in 0..20_000 {
        let _ = writeln!(
            guards,
            "export function f{index}(v: unknown): v is unknown[] {{ if (!Array.isArray(v)) return false; if (v.every(isText)) {{ st.n = 1; }} return true; }}"
        );
    }
    let bodies = [call.repeat(400), format!("{call}{exit}").repeat(300), cases].map(|steps| {
        let body = steps + "  return typeof v === \"string\";";
        let guard = guard_of("string | unknown[]", "string", &body);
        format!("{BY_EVERY}{guard}")
    });
    for source in bodies.into_iter().chain([guards]) {
        let started = Instant::now();
        let (ours, _) = both(&source);
        // (The early exits return `false` for some strings.)
        assert!(
            ours.iter()
                .all(|found| !found.message.contains("does not narrow")
                    && !found.message.contains("cannot be checked")),
            "{ours:#?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }
}

/// The body's flow runs through a function called where it is written, and
/// a call names `every` in more ways than `v.every`.
#[test]
fn an_every_wherever_the_flow_runs_is_undone_by_a_write() {
    let fails = "throw new Error(\"no\")";
    for body in [
        format!("  const w = v;\n  (() => {{ if (!v.every(isText)) {fails}; }})();\n  w.push(1);\n  return true;"),
        format!("  const w = v;\n  (function () {{ (() => {{ if (!v.every(isText)) {fails}; }})(); }})();\n  w.push(1);\n  return true;"),
        "  const w = v;\n  if (!v[\"every\"](isText)) return false;\n  w.push(1);\n  return true;".to_string(),
        // (A loop's type is asked with the call and without it.)
        "  if (!v.every(isText)) return false;\n  for (const k of [1, 2]) { if (v.length > k) bad.push(k); }\n  return true;".to_string(),
    ] {
        let source = format!("{BY_EVERY}{}", guard_of("unknown[]", "string[]", &body));
        rejected(&source, &[error("true", GUARD)]);
    }
    let writes =
        "v.every((e, i, all): e is string => { all[0] = 1; return typeof e === \"string\"; })";
    let source = format!(
        "{BY_EVERY}export function f(v: unknown[]): asserts v is string[] {{\n  (function () {{ if (!{writes}) {fails}; }})();\n}}\n"
    );
    let (found, _) = both(&source);
    assert!(
        matches!(found.as_slice(), [one] if one.message.contains("it can return without")),
        "{found:#?}"
    );
    let source = format!(
        "{BY_EVERY}export function f(v: unknown[], w = v, n = (() => {{ if (!v.every(isText)) {fails}; return 1; }})()): v is string[] {{\n  w[0] = n;\n  return true;\n}}\n"
    );
    rejected(&source, &[error("true", GUARD)]);
    // A class's own flow, whose callback's write nothing else sees.
    let class = format!("  class A {{ static {{ if (!{writes}) {fails}; }} }}\n  return true;");
    let source = format!("{BY_EVERY}{}", guard_of("unknown[]", "string[]", &class));
    let (mut found, _) = both(&source);
    // (A nested class is of a feature that is off, too.)
    found.retain(|one| one.rule == Some(GUARD));
    assert_eq!(seen(&source, &found), [error("true", GUARD)]);
    // What a cast says is an array is none by such a call either.
    let cast = format!(
        "{OBJECT}  (() => {{ if (!(o.tags as unknown[]).every(isText)) {fails}; }})();\n  return true;"
    );
    let source = format!(
        "{BY_EVERY}{}",
        guard_of("unknown", "{ tags: string[] }", &cast)
    );
    rejected(&source, &[error("true", GUARD)]);
    for (parameter, ty, body) in [
        // Of its type without the call; or by another test past a loop.
        (
            "unknown",
            "unknown[]",
            format!("  if (!Array.isArray(v)) return false;\n  (() => {{ if (!v.every(isText)) {fails}; }})();\n  return true;"),
        ),
        (
            "string | (string | number)[]",
            "string",
            "  if (typeof v !== \"string\" && v.every(isText)) st.n = 1;\n  for (const k of [1, 2]) { if (v.length > k) st.n = k; }\n  return typeof v === \"string\";".to_string(),
        ),
        // A callback's own `every` is of another flow.
        (
            "unknown",
            "string[][]",
            "  return Array.isArray(v) && v.every((r): r is string[] => Array.isArray(r) && r.every(isText));".to_string(),
        ),
    ] {
        let source = format!("{BY_EVERY}{}", guard_of(parameter, ty, &body));
        rejected(&source, &[]);
    }
}

/// The error of an `every` in a function called where it is written says why
/// the type it gives does not count.
#[test]
fn an_every_in_a_function_within_the_body_is_named() {
    let within = "  (() => { if (!v.every(isText)) throw new Error(\"no\"); })();\n";
    // (Whether the value is read outside the function or not.)
    for exit in ["true", "v.length >= 0"] {
        let body = format!("{within}  return {exit};");
        let source = format!("{BY_EVERY}{}", guard_of("unknown[]", "string[]", &body));
        let found = rejected(&source, &[error(exit, GUARD)]);
        let [one] = found.as_slice() else {
            panic!("{found:#?}");
        };
        assert!(
            one.message.contains(
                "of type `string[]`, which does not count while `v.every(isText)` is in a function"
            ),
            "{one:#?}"
        );
        assert!(
            format!("{one:?}").contains("call `v.every(isText)` in the guard's own body"),
            "{one:#?}"
        );
    }
    // Not where the call gives no part of the type, or a write is the reason.
    for (ty, body, text) in [
        (
            "number[]",
            format!("{within}  return true;"),
            "of type `string[]`",
        ),
        (
            "string[]",
            format!("  const w = v;\n{within}  w.push(1);\n  return true;"),
            "`w.push(1)` may write a member",
        ),
    ] {
        let source = format!("{BY_EVERY}{}", guard_of("unknown[]", ty, &body));
        let found = rejected(&source, &[error("true", GUARD)]);
        assert!(
            matches!(found.as_slice(), [one] if one.message.contains(text)
                && !one.message.contains("does not count")),
            "{found:#?}"
        );
    }
}

/// Work of one guard for each of many signatures, and of many guards that
/// each call a chain of functions one of which writes, or a long one.
#[test]
fn predicates_of_one_long_body_or_of_a_writing_chain_are_checked_in_bounded_time() {
    let mut overloads = String::from("export class Is {\n");
    for index in 0..800 {
        let _ = writeln!(overloads, "  is(v: {index}): v is {index};");
    }
    overloads.push_str("  is(v: unknown): boolean {\n");
    for index in 0..800 {
        let _ = writeln!(
            overloads,
            "    if (v === {index}) {{\n      return true;\n    }}"
        );
    }
    overloads.push_str("    return false;\n  }\n}\n");
    let mut chain = String::from(
        "export const box = { n: 0 };\nfunction c0(v: unknown): boolean {\n  box.n = 1;\n  return v !== 1;\n}\n",
    );
    for index in 1..2_000 {
        let _ = writeln!(
            chain,
            "function c{index}(v: unknown): boolean {{\n  return c{}(v);\n}}",
            index - 1
        );
    }
    for index in 0..2_000 {
        let _ = writeln!(
            chain,
            "export function g{index}(v: {{ a?: string }}): v is {{ a: string }} {{\n  return c1999(v) && v.a !== undefined;\n}}"
        );
    }
    // (A quiet function each guard's search meets before a writer, whose
    // body is read once.)
    let mut quiet = String::from(
        "export const box = { n: 0 };\nfunction writes(): void {\n  box.n = 1;\n}\nfunction long(): number {\n  let t = 0;\n",
    );
    for _ in 0..4_000 {
        quiet.push_str("  t = t + 1 * 2 + 3 - t;\n");
    }
    quiet.push_str("  return t;\n}\n");
    for index in 0..2_000 {
        let _ = writeln!(
            quiet,
            "function b{index}(): void {{\n  long();\n  writes();\n}}\nexport function g{index}(v: {{ a?: string }}): v is {{ a: string }} {{\n  if (v.a === undefined) return false;\n  b{index}();\n  return true;\n}}"
        );
    }
    for (source, limited) in [(overloads, true), (chain, false), (quiet, false)] {
        let started = Instant::now();
        let (ours, pin) = both(&source);
        assert_eq!(pin.len(), 0);
        // (Past the program's allowance, an error of its own text.)
        assert_eq!(
            ours.iter()
                .any(|diagnostic| diagnostic.message.contains("take more work than one check")),
            limited
        );
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }
}
