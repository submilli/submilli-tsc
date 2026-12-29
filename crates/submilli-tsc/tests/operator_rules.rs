//! The operator rows of PRF-003 (`operator_rules`, D-887), each an error
//! after the check in `submilli` mode, at the operator's expression, with
//! its repair: `eq-null` (O-11, STC0066), `relational-same-type` (O-13,
//! STC0067), `unary-numeric` (O-14, STC0068), `update-write-soundness`
//! (O-09, STC0069), `generic-update-kind` (O-144, STC0070) and
//! `generic-arithmetic-kind` (O-175, STC0071). None where an operand is of
//! the error type, nor where the pin reports an error within the
//! expression; one finding per expression, the most specific.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const PRIMITIVE_REPAIR: &str = "read the value at its primitive type first (`const v: number | bigint = x`, or `const v: bigint = x` of a bound of bigints), then test `typeof v === \"bigint\"`, which narrows `v` where it does not narrow a type parameter's value, and apply the operator to `v`";
const RELATIONAL_REPAIR: &str = "convert an operand to the other's kind first (`Number(x)`, `BigInt(n)`, `String(x)`), or compare a number or a string that each value holds";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::ALL, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// A diagnostic: the text it spans, its message and its help.
type Found = (String, String, Vec<String>);

fn found(source: &str) -> Vec<Found> {
    diagnostics(source)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// Whether `message` is one of the rules'.
fn is_rules(message: &str) -> bool {
    message.contains("compares like '")
        || message.contains("compares two numbers, two bigints or two strings")
        || message.starts_with("Unary '")
        || message.starts_with("The result of '")
        || message.starts_with("TypeScript types '")
}

/// The rules' findings of `source`: the text each spans and its message.
fn rules(source: &str) -> Vec<(String, String)> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| is_rules(message))
        .map(|(text, message, _)| (text, message))
        .collect()
}

/// The rules' findings of `source` with their repairs.
fn rules_with_repairs(source: &str) -> Vec<Found> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| is_rules(message))
        .collect()
}

fn finding(text: &str, message: &str) -> (String, String) {
    (text.to_string(), message.to_string())
}

fn eq_null(text: &str, operator: &str, nullish: &str) -> (String, String) {
    let strict = if operator == "!=" { "!==" } else { "===" };
    let other = if nullish == "null" {
        "undefined"
    } else {
        "null"
    };
    finding(
        text,
        &format!(
            "'{operator}' against '{nullish}' compares like '{strict}' in this language profile, so it does not also match '{other}'."
        ),
    )
}

fn relational(text: &str, operator: &str, left: &str, right: &str) -> (String, String) {
    finding(
        text,
        &format!(
            "'{operator}' compares two numbers, two bigints or two strings in this language profile, not '{left}' and '{right}'."
        ),
    )
}

fn write(text: &str, operator: &str, result: &str, target: &str) -> (String, String) {
    finding(
        text,
        &format!(
            "The result of '{operator}', of type '{result}', is not assignable to the target's type '{target}' in this language profile."
        ),
    )
}

fn kind(text: &str, operator: &str, operands: &str, result: &str, may: &str) -> (String, String) {
    finding(
        text,
        &format!(
            "TypeScript types '{operator}' of {operands} as '{result}', though a value may be a {may}; this is excluded from this language profile."
        ),
    )
}

// Row `eq-null` (O-11).

#[test]
fn an_equality_with_a_nullish_value_is_rejected() {
    let source = "export function f(x: string | null | undefined, n: null, v: null | undefined): boolean[] {\n  return [x == null, x != undefined, null == x, x == n, x == void 0, x != v];\n}\n";
    assert_eq!(
        rules_with_repairs(source),
        [
            (
                "x == null".to_string(),
                eq_null("", "==", "null").1,
                vec!["test for either value with `(x === null || x === undefined)`, or for one with `x === null` or `x === undefined`".to_string()],
            ),
            (
                "x != undefined".to_string(),
                eq_null("", "!=", "undefined").1,
                vec!["test for neither value with `(x !== null && x !== undefined)`, or for one with `x !== null` or `x !== undefined`".to_string()],
            ),
            (
                "null == x".to_string(),
                eq_null("", "==", "null").1,
                vec!["test for either value with `(x === null || x === undefined)`, or for one with `x === null` or `x === undefined`".to_string()],
            ),
            (
                "x == n".to_string(),
                eq_null("", "==", "null").1,
                vec!["test for either value with `(x === null || x === undefined)`, or for one with `x === null` or `x === undefined`".to_string()],
            ),
            (
                "x == void 0".to_string(),
                eq_null("", "==", "undefined").1,
                vec!["test for either value with `(x === null || x === undefined)`, or for one with `x === null` or `x === undefined`".to_string()],
            ),
            (
                "x != v".to_string(),
                "'!=' against a value of type 'null | undefined' compares like '!==' in this language profile, so 'null' and 'undefined' do not match each other.".to_string(),
                vec!["test for neither value with `(x !== null && x !== undefined)`, or for one with `x !== null` or `x !== undefined`".to_string()],
            ),
        ]
    );
}

#[test]
fn a_value_of_a_type_parameter_or_of_void_is_no_nullish_operand() {
    // TypeScript's nullish test of a comparison (its narrowing's nullish
    // branch, `nullish_values`), the rule's and the hook's: a value of a
    // type parameter, even one bounded by `null | undefined`, or of `void`
    // is none.
    let source = "export function f<T extends null | undefined, U extends null>(x: string | null, t: T, u: U, v: void): boolean[] {\n  return [x == t, x != u, x == v, t == u];\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn two_nullish_operands_are_one_finding_that_tests_the_left() {
    let source = "export function f(n: null, u: undefined): boolean {\n  return n == u;\n}\n";
    let found = rules_with_repairs(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "n == u");
    assert_eq!(found[0].1, eq_null("", "==", "undefined").1);
    assert!(found[0].2[0].contains("`(n === null || n === undefined)`"));
}

#[test]
fn the_repair_parenthesizes_its_test_and_binds_an_operand_that_runs_code() {
    // Under `&&` the two tests stay one operand; a call or an assignment
    // would run twice: it is bound to a `const` first. A member chain and a
    // literal-keyed element are references, as are `this` and a literal;
    // an element of a computed key is not.
    let source = "declare function g(): string | null;\nexport function f(c: boolean, x: string | null, o: { a: { b: string | null } }, xs: (string | null)[], i: number): boolean[] {\n  let y: string | null = null;\n  return [c && x == null, g() == null, (y = x) != null, o.a.b == null, xs[0] == null, xs[i] == null, null == undefined];\n}\nclass C {\n  m(): boolean {\n    return this == null;\n  }\n}\n";
    let repairs: Vec<String> = rules_with_repairs(source)
        .into_iter()
        .map(|(_, _, help)| help[0].clone())
        .collect();
    assert_eq!(
        repairs,
        [
            "test for either value with `(x === null || x === undefined)`, or for one with `x === null` or `x === undefined`",
            "bind the operand to a `const v` first, then test for either value with `(v === null || v === undefined)`, or for one with `v === null` or `v === undefined`",
            "bind the operand to a `const v` first, then test for neither value with `(v !== null && v !== undefined)`, or for one with `v !== null` or `v !== undefined`",
            "test for either value with `(o.a.b === null || o.a.b === undefined)`, or for one with `o.a.b === null` or `o.a.b === undefined`",
            "test for either value with `(xs[0] === null || xs[0] === undefined)`, or for one with `xs[0] === null` or `xs[0] === undefined`",
            "bind the operand to a `const v` first, then test for either value with `(v === null || v === undefined)`, or for one with `v === null` or `v === undefined`",
            "test for either value with `(null === null || null === undefined)`, or for one with `null === null` or `null === undefined`",
            "test for either value with `(this === null || this === undefined)`, or for one with `this === null` or `this === undefined`",
        ]
    );
}

#[test]
fn the_repair_quotes_a_short_operand_of_one_line_only() {
    let long = format!("o.{}", "a".repeat(45));
    let source = format!(
        "export function f(o: {{ {}: string | null; b: string | null }}): boolean[] {{\n  return [{long} == null, (o\n.b) == null, o.b == null, /* {} */ o.b == null];\n}}\n",
        "a".repeat(45),
        "c".repeat(300)
    );
    let repairs: Vec<String> = rules_with_repairs(&source)
        .into_iter()
        .map(|(_, _, help)| help[0].clone())
        .collect();
    assert_eq!(repairs.len(), 4, "{repairs:?}");
    // A short operand behind a long comment: its text is not read (the
    // copy each finding makes is bounded).
    assert!(
        repairs[3].contains("`(x === null || x === undefined)`"),
        "{repairs:?}"
    );
    assert!(
        repairs[0].contains("`(x === null || x === undefined)`"),
        "{repairs:?}"
    );
    assert!(
        repairs[1].contains("`(x === null || x === undefined)`"),
        "{repairs:?}"
    );
    assert!(
        repairs[2].contains("`(o.b === null || o.b === undefined)`"),
        "{repairs:?}"
    );
}

#[test]
fn an_equality_of_no_nullish_operand_is_typescripts() {
    // `==` of values none of whose types is all nullish compares like
    // `===` (row `loose-eq-as-strict`), as `===` itself.
    let source = "export function f(x: string | null, y: string | null, n: number): boolean[] {\n  return [x == y, n == 1, x === null, x !== undefined, n != 2];\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn an_operand_of_the_error_type_or_a_pin_error_within_is_no_finding() {
    // `v`'s type is the error type (its annotation names nothing, TS2304
    // at the declaration, not in the comparison); `w == null` holds the
    // pin's own TS2304.
    let source =
        "export function f(v: Nope): boolean[] {\n  return [v == null, null == v, w == null];\n}\n";
    assert_eq!(rules(source), []);
    let messages: Vec<String> = found(source).into_iter().map(|(_, m, _)| m).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("Cannot find name 'Nope'")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("Cannot find name 'w'")),
        "{messages:?}"
    );
}

// Row `relational-same-type` (O-13).

#[test]
fn a_relational_comparison_of_two_kinds_is_rejected() {
    let source = "interface P { n: number }\nexport function f<T>(b: bigint, n: number, t: boolean, u: string | number, s: string, p: P, q: P, x: T, y: T): boolean[] {\n  return [b < n, t > t, u <= s, p >= q, x < y, n < b];\n}\n";
    assert_eq!(
        rules(source),
        [
            relational("b < n", "<", "bigint", "number"),
            relational("t > t", ">", "boolean", "boolean"),
            relational("u <= s", "<=", "string | number", "string"),
            relational("p >= q", ">=", "P", "P"),
            relational("x < y", "<", "T", "T"),
            relational("n < b", "<", "number", "bigint"),
        ]
    );
    assert!(
        rules_with_repairs(source)
            .iter()
            .all(|(_, _, help)| help == &[RELATIONAL_REPAIR.to_string()])
    );
}

#[test]
fn a_relational_comparison_of_one_kind_is_typescripts() {
    let source = "enum E { A, B }\nenum S { A = \"a\", B = \"b\" }\nexport function f<T extends number, U extends string>(n: number, m: 1 | 2, b: bigint, c: bigint, s: string, e: E, t: T, l: S, u: U): boolean[] {\n  return [n < m, b <= c, s > \"a\", e >= n, t < n, l < \"b\", u > s, 1n < b];\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn a_relational_comparison_the_pin_rejects_is_the_pins() {
    // TS2365: a string and a number; TS2304 within.
    let source =
        "export function f(s: string, n: number): boolean[] {\n  return [s < n, n < w];\n}\n";
    assert_eq!(rules(source), []);
}

// Row `unary-numeric` (O-14).

#[test]
fn a_unary_minus_or_plus_of_another_kind_is_rejected() {
    let source = "export function f(s: string, b: boolean, o: { n: number }, xs: number[], n: Number): number[] {\n  return [-s, -b, +b, -o, +xs, +n];\n}\n";
    assert_eq!(
        rules_with_repairs(source),
        [
            (
                "-s".to_string(),
                "Unary '-' takes a number or a bigint in this language profile, not 'string'.".to_string(),
                vec!["convert the value to a number first: `-Number(s)`".to_string()],
            ),
            (
                "-b".to_string(),
                "Unary '-' takes a number or a bigint in this language profile, not 'boolean'.".to_string(),
                vec!["convert the value to a number first: `-Number(b)`".to_string()],
            ),
            (
                "+b".to_string(),
                "Unary '+' takes a number or a string in this language profile, not 'boolean'.".to_string(),
                vec!["convert the value with `Number(b)`".to_string()],
            ),
            (
                "-o".to_string(),
                "Unary '-' takes a number or a bigint in this language profile, not '{ n: number; }'.".to_string(),
                vec!["read the number the value holds (a field, a `length`), and apply `-` to that".to_string()],
            ),
            // `Number(value)` takes no array or object (nor a `Number`
            // box): the repair reads a number from the value.
            (
                "+xs".to_string(),
                "Unary '+' takes a number or a string in this language profile, not 'number[]'.".to_string(),
                vec!["read the number the value holds (a field, a `length`), and apply `+` to that".to_string()],
            ),
            (
                "+n".to_string(),
                "Unary '+' takes a number or a string in this language profile, not 'Number'.".to_string(),
                vec!["read the number the value holds (a field, a `length`), and apply `+` to that".to_string()],
            ),
        ]
    );
}

#[test]
fn a_unary_minus_or_plus_of_its_kinds_and_a_tilde_are_typescripts() {
    let source = "enum E { A }\nexport function f<T extends number>(n: number, b: bigint, nb: number | bigint, s: string, ns: number | string, t: T, e: E): (number | bigint)[] {\n  return [-n, -b, -nb, +n, +s, +ns, -t, +t, -e, ~s, ~n, -1n, +\"3\"];\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn a_unary_operator_the_pin_rejects_is_the_pins() {
    // TS2736 (`+` of a bigint, or of a value whose bound holds one),
    // TS2304 within.
    let source = "export function f<T extends bigint>(b: bigint, t: T): number[] {\n  return [+b, +t, -w];\n}\n";
    assert_eq!(rules(source), []);
}

// Row `update-write-soundness` (O-09).

#[test]
fn an_update_the_target_cannot_hold_is_rejected() {
    let source = "export function f(o: { n: 1 | 2 }, xs: (1 | 2)[], s: \"a\" | \"b\"): void {\n  let y: 1 | 2 = 1;\n  y++;\n  ++y;\n  y--;\n  --y;\n  y += 1;\n  y *= 2;\n  y |= 1;\n  o.n++;\n  o.n += 1;\n  xs[0]--;\n  s += \"c\";\n}\n";
    assert_eq!(
        rules(source),
        [
            write("y++", "++", "number", "1 | 2"),
            write("++y", "++", "number", "1 | 2"),
            write("y--", "--", "number", "1 | 2"),
            write("--y", "--", "number", "1 | 2"),
            write("y += 1", "+=", "number", "1 | 2"),
            write("y *= 2", "*=", "number", "1 | 2"),
            write("y |= 1", "|=", "number", "1 | 2"),
            write("o.n++", "++", "number", "1 | 2"),
            write("o.n += 1", "+=", "number", "1 | 2"),
            write("xs[0]--", "--", "number", "1 | 2"),
            write("s += \"c\"", "+=", "string", "\"a\" | \"b\""),
        ]
    );
    let repairs: Vec<Vec<String>> = rules_with_repairs(source)
        .into_iter()
        .map(|(_, _, help)| help)
        .collect();
    assert_eq!(
        repairs[0],
        [
            "declare the target with a type that holds the result (`number`), or compute the new value into a variable of its own"
        ]
    );
}

#[test]
fn an_update_through_an_assertion_writes_the_reference_it_names() {
    // `checkReferenceExpression` skips parentheses and assertions: the
    // write stores to the reference, of its declared type.
    let source = "class K {\n  #p: 1 | 2 = 1;\n  m(): void {\n    this.#p! += 1;\n  }\n}\nexport function f(o: { n?: 1 | 2 }, p: { n: 1 | 2 | undefined }, xs: (1 | 2)[], k: number): void {\n  let z: 1 | 2 = 2;\n  let w: 1 | 2 = 2;\n  o.n!++;\n  p.n! += 1;\n  z!++;\n  (z as 1 | 2)++;\n  (w satisfies 1 | 2)++;\n  (<1 | 2>z)++;\n  ((z)!) -= 1;\n  xs[k]! += 1;\n}\n";
    assert_eq!(
        rules(source),
        [
            write("this.#p! += 1", "+=", "number", "1 | 2"),
            write("o.n!++", "++", "number", "1 | 2 | undefined"),
            write("p.n! += 1", "+=", "number", "1 | 2 | undefined"),
            write("z!++", "++", "number", "1 | 2"),
            write("(z as 1 | 2)++", "++", "number", "1 | 2"),
            write("(w satisfies 1 | 2)++", "++", "number", "1 | 2"),
            write("(<1 | 2>z)++", "++", "number", "1 | 2"),
            write("((z)!) -= 1", "-=", "number", "1 | 2"),
            write("xs[k]! += 1", "+=", "number", "1 | 2"),
        ]
    );
    // Storage of a type that holds the result, whatever the assertion
    // says, is TypeScript's.
    let source = "export function f(o: { n?: number }): void {\n  let z: number = 2;\n  o.n!++;\n  (z as number)++;\n  z! *= 2;\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn an_accessors_update_is_written_at_its_setters_type() {
    // A setter of literal-typed storage: the update writes the result
    // there, whatever the getter's type.
    let source = "class C {\n  get v(): number {\n    return 1;\n  }\n  set v(x: 1 | 2) {}\n}\nexport function f(c: C): void {\n  c.v++;\n  c.v += 1;\n}\n";
    assert_eq!(
        rules(source),
        [
            write("c.v++", "++", "number", "1 | 2"),
            write("c.v += 1", "+=", "number", "1 | 2"),
        ]
    );
}

#[test]
fn a_suppression_directive_hides_no_rules_error() {
    // `// @ts-nocheck` and `// @ts-ignore` skip no check in `submilli`
    // mode (row `suppression-directives`, PRF-002).
    let body = "export function f(x: string | null, b: bigint, n: number): boolean {\n  return x == null || b < n;\n}\n";
    let expected = rules(body);
    assert_eq!(expected.len(), 2, "{expected:?}");
    assert_eq!(rules(&format!("// @ts-nocheck\n{body}")), expected);
    assert_eq!(
        rules(&body.replace("  return", "  // @ts-ignore\n  return")),
        expected
    );
}

#[test]
fn a_contextual_parameter_is_written_at_its_declared_type() {
    // A context-sensitive function's parameter: its type comes from the
    // context, which its write must hold too.
    let source = "export const f: (x: 1 | 2) => void = (x) => {\n  x++;\n};\n";
    assert_eq!(rules(source), [write("x++", "++", "number", "1 | 2")]);
}

#[test]
fn an_update_the_target_holds_is_typescripts() {
    // An update of a numeric enum (`e++`) is row `nominal-enums`'s (O-31,
    // D-907): `relation_hooks.rs`.
    let source = "class C {\n  get v(): 1 {\n    return 1;\n  }\n  set v(x: number) {}\n}\nexport function f(c: C, xs: number[], o: { n: number }, nb: number | bigint): void {\n  let n = 1;\n  n++;\n  let m: number = 1;\n  if (m === 1) {\n    m++;\n    m += 1;\n  }\n  let u: number | string = \"a\";\n  u += \"b\";\n  xs[0]++;\n  o.n -= 1;\n  c.v++;\n  nb++;\n  let b = 1n;\n  b++;\n  b **= 2n;\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn an_update_of_storage_whose_type_does_not_hold_the_result_is_rejected() {
    // Row `generic-update-write` (O-188): a type parameter's (`T extends
    // number`, `T extends 1 | 2`), an indexed access's (`R[K]`), a branded
    // number's and a `never` target do not hold the update's `number`,
    // nor a template literal's and a string mapping's the `string` of `+=`.
    let source = "type Cents = number & { readonly brand: unique symbol };\ntype R = { a: 1 | 2; b: 3 | 4 };\nexport function f<T extends number, L extends 1 | 2, K extends keyof R>(t: T, l: L, c: Cents, o: { n: never }, s: `${number}`, u: Uppercase<string>, r: R, k: K): void {\n  t++;\n  l++;\n  c++;\n  o.n--;\n  r[k]++;\n  s += \"x\";\n  u += \"a\";\n}\n";
    assert_eq!(
        rules(source),
        [
            write("t++", "++", "number", "T"),
            write("l++", "++", "number", "L"),
            write("c++", "++", "number", "Cents"),
            write("o.n--", "--", "number", "never"),
            write("r[k]++", "++", "number", "R[K]"),
            write("s += \"x\"", "+=", "string", "`${number}`"),
            write("u += \"a\"", "+=", "string", "Uppercase<string>"),
        ]
    );
    // A member of an intersection of conflicting classes is a `never`, where
    // no value is.
    let source = "class A {\n  a = 1;\n}\nclass B {\n  a = \"\";\n}\nexport function f(x: A | B): void {\n  if (x instanceof A && x instanceof B) {\n    x.a++;\n  }\n}\n";
    assert_eq!(rules(source), [write("x.a++", "++", "number", "never")]);
    // A class's field of its type parameter, and a map's value by a key of
    // the map's own type.
    let source = "export class C<T extends number> {\n  constructor(public v: T) {}\n  up(): void {\n    this.v++;\n  }\n}\nexport function f<T extends Record<string, number>>(m: T, k: keyof T): void {\n  m[k]++;\n}\n";
    assert_eq!(
        rules(source),
        [
            write("this.v++", "++", "number", "T"),
            write("m[k]++", "++", "number", "T[keyof T]"),
        ]
    );
}

#[test]
fn an_update_of_generic_storage_that_holds_the_result_is_typescripts() {
    // A key's type parameter over members that all hold a `number`, and a
    // generic container's own `number`: the value's type is no type
    // parameter's.
    let source = "type N = { a: number; b: number };\nexport function f<K extends keyof N, S extends string>(n: N, k: K, r: Record<S, number>, s: S, m: { [P in K]: number }): void {\n  n[k]++;\n  n[k] += 2;\n  r[s]++;\n  m[k] -= 1;\n}\nexport class Counter<T> {\n  seen: T[] = [];\n  count = 0;\n  add(t: T): void {\n    this.seen.push(t);\n    this.count++;\n  }\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn a_write_the_pin_rejects_is_the_pins() {
    // TS2322 (`=` of a wider value), TS2588 (a `const`), TS2356 (an
    // update of a string), TS2322 (a compound assignment of a name of a
    // type parameter's or a branded type, checked against that type itself,
    // the base literal type of its narrowed type).
    let source = "type Cents = number & { readonly brand: unique symbol };\nexport function f<T extends number | bigint, L extends 1 | 2>(o: { n: 1 | 2 }, s: string, t: T, l: L, c: Cents): void {\n  o.n = o.n + 1;\n  const k = 1;\n  k++;\n  s++;\n  t *= t;\n  l += 1;\n  c *= 2;\n}\n";
    assert_eq!(rules(source), []);
}

// Rows `generic-update-kind` (O-144) and `generic-arithmetic-kind` (O-175).

#[test]
fn an_update_typescript_types_without_its_operands_kind_is_rejected() {
    let source = "export function f<T extends number | bigint, B extends bigint, N extends number>(t: T, b: B, o: { n: T }, x: bigint | N): void {\n  t++;\n  --t;\n  b++;\n  o.n--;\n  x++;\n}\n";
    assert_eq!(
        rules(source),
        [
            kind("t++", "++", "'T'", "number", "bigint"),
            kind("--t", "--", "'T'", "number", "bigint"),
            kind("b++", "++", "'B'", "number", "bigint"),
            kind("o.n--", "--", "'T'", "number", "bigint"),
            kind("x++", "++", "'bigint | N'", "bigint", "number"),
        ]
    );
    assert!(
        rules_with_repairs(source)
            .iter()
            .all(|(_, _, help)| help == &[PRIMITIVE_REPAIR.to_string()])
    );
}

#[test]
fn an_operator_typescript_types_without_its_operands_kind_is_rejected() {
    let source = "export function f<T extends number | bigint, B extends bigint, N extends number>(t: T, u: T, b: B, x: bigint | N): void {\n  const p = t * u;\n  const q = t - 2;\n  const r = -b;\n  const s = ~b;\n  const v = -x;\n  let n = 1;\n  n *= t;\n}\n";
    assert_eq!(
        rules(source),
        [
            kind("t * u", "*", "'T' and 'T'", "number", "bigint"),
            kind("t - 2", "-", "'T' and '2'", "number", "bigint"),
            kind("-b", "-", "'B'", "number", "bigint"),
            kind("~b", "~", "'B'", "number", "bigint"),
            kind("-x", "-", "'bigint | N'", "bigint", "number"),
            kind("n *= t", "*=", "'number' and 'T'", "number", "bigint"),
        ]
    );
}

#[test]
fn an_operator_of_its_operands_kind_is_typescripts() {
    let source = "export function f<N extends number, B extends bigint>(a: N, b: N, c: B, nb: number | bigint): void {\n  const p = a * b;\n  const q = c * 2n;\n  const r = -a;\n  const s = -nb;\n  let x = nb;\n  x++;\n  let y = 1n;\n  y <<= 2n;\n}\n";
    assert_eq!(rules(source), []);
}

#[test]
fn one_finding_per_expression_the_most_specific() {
    // An update of a `T extends number | bigint`: the kind's error, not
    // the write's (the result `number` is no `T` either); a compound
    // assignment of a literal-typed target by such a value so too; a
    // unary `-` of a string-or-bigint bound: the operand's kind, not the
    // result's.
    let source = "export function f<T extends number | bigint, S extends string | bigint>(t: T, s: S): void {\n  t++;\n  let y: 1 | 2 = 1;\n  y *= t;\n  const m = -s;\n}\n";
    assert_eq!(
        rules(source),
        [
            kind("t++", "++", "'T'", "number", "bigint"),
            kind("y *= t", "*=", "'number' and 'T'", "number", "bigint"),
            finding(
                "-s",
                "Unary '-' takes a number or a bigint in this language profile, not 'S'."
            ),
        ]
    );
}

#[test]
fn an_operator_of_no_value_is_no_finding() {
    // The pin reads a target in a loop as its silent `never` (an
    // unfinished flow walk): `x %= 3` is of `never`, of no kind to leave
    // out, though `3` is a number.
    let source = "export function f(c: boolean): number {\n  let x: number | string | null = \"a\";\n  let n = 0;\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x! === \"number\") {\n      x %= 3;\n    }\n    if (c) {\n      x = 5;\n    }\n  }\n  return n;\n}\n";
    assert_eq!(rules(source), []);
}

// The walk.

#[test]
fn the_findings_are_in_source_order_across_nesting() {
    let source = "export function f(x: string | null, b: bigint, n: number): boolean {\n  return ((x == null) == null) || b < n;\n}\n";
    assert_eq!(
        rules(source),
        [
            eq_null("(x == null) == null", "==", "null"),
            eq_null("x == null", "==", "null"),
            relational("b < n", "<", "bigint", "number"),
        ]
    );
}

#[test]
fn a_chain_of_findings_behind_one_long_comment_is_checked_in_linear_time() {
    // Each level of `x == null == null …` is a finding of one full start:
    // the comment before the chain is scanned once, not once per level.
    let program = |count: usize| {
        let mut source = format!(
            "export function f(x: string | null): boolean {{\n  return /*{}*/ x == null",
            "c".repeat(count * 8)
        );
        for _ in 1..count {
            source.push_str(" == null");
        }
        source.push_str(";\n}\n");
        source
    };
    let time = |count: usize| {
        let source = program(count);
        let started = Instant::now();
        let found = rules(&source).len();
        (started.elapsed(), found)
    };
    let (small, found) = time(1_000);
    assert_eq!(found, 1_000);
    let (large, found) = time(8_000);
    assert_eq!(found, 8_000);
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "1,000 levels in {small:?}, 8,000 in {large:?}"
    );
}

#[test]
fn many_and_deep_operators_are_checked_in_linear_time() {
    // `n` functions of a finding each, and `n / 10` comparisons with
    // `null` nested on the left: each is a finding whose repair would
    // quote its left operand, as long as the nesting; a repair reads only
    // a bounded operand. (Each function's own: the pin's check of one
    // function of many statements is not the rule's.)
    let program = |n: usize| {
        let mut source = String::new();
        for i in 0..n {
            writeln!(
                source,
                "export function f{i}(b: bigint, k: number): boolean {{ return b < k; }}"
            )
            .unwrap();
        }
        let depth = n / 10;
        writeln!(
            source,
            "export function deep(x: string | null): boolean {{ return {}x == null{}; }}",
            "(".repeat(depth),
            ") == null".repeat(depth)
        )
        .unwrap();
        source
    };
    let time = |n: usize| {
        let source = program(n);
        let start = Instant::now();
        let found = rules(&source);
        assert_eq!(found.len(), n + n / 10 + 1);
        start.elapsed()
    };
    let small = time(1_000);
    let large = time(8_000);
    // 8x the program: a copy of each nested operand would take 64x.
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}
