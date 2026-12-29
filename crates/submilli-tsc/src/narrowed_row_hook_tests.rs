//! The narrowing hooks of PRF-159 in both modes: the same script gives the
//! pin's types in `pin` mode, and in `submilli` mode those of rows
//! `boolean-comparison-truthiness` (O-587: a comparison with `true` or `false`
//! that does not hold of a value of another type), `later-operand-write`
//! (O-588: an operand's test past a later operand that writes what it tested),
//! `negated-chain-condition-narrowing` (O-589: a member read of the `false` of
//! a `!(a || b)`), `switch-equality-overlap` (O-585: a `case` of an object that
//! the other side may be) and `void-object-test` (O-586: a test for an object
//! leaves `void`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::Duration;

use crate::loop_condition_hook_tests::{changed, kept, timed};

/// Each program of `cases` with the pin's type of its probe and ours, `head`
/// before it.
fn all_changed(head: &str, cases: &[(&str, &str, &str)]) {
    for (source, pinned, ours) in cases {
        changed(&format!("{head}{source}"), pinned, ours);
    }
}

fn all_kept(head: &str, cases: &[(&str, &str)]) {
    for (source, pinned) in cases {
        kept(&format!("{head}{source}"), pinned);
    }
}

// ---------------------------------------------------------------------
// boolean-comparison-truthiness (O-587)

const G: &str = "interface G { is(v: unknown): v is string } ";

#[test]
fn a_value_that_is_not_true_may_be_another_truthy_one() {
    all_changed(
        G,
        &[
            (
                "function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; if (c === true) { return; } const probe = q; }",
                "undefined",
                "\"x\" | undefined",
            ),
            (
                "function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; if (c !== true) { const probe = q; } }",
                "undefined",
                "\"x\" | undefined",
            ),
            (
                "function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; if (true !== c) { const probe = q; } }",
                "undefined",
                "\"x\" | undefined",
            ),
            (
                "function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; if (c != true) { const probe = q; } }",
                "undefined",
                "\"x\" | undefined",
            ),
            // In another condition, and past a `!`.
            (
                "function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; if (!(c === true) && !b) { const probe = q; } }",
                "undefined",
                "\"x\" | undefined",
            ),
        ],
    );
}

#[test]
fn a_value_that_is_not_false_may_be_another_falsy_one() {
    all_changed(
        G,
        &[
            (
                "function f(b: boolean | null, x: string | number): void { const c = b && typeof x === \"string\"; if (c === false) { return; } const probe = x; }",
                "string",
                "string | number",
            ),
            (
                "function f(b: boolean | null, q: \"x\" | undefined): void { const c = b && q; if (c !== false) { const probe = b; } }",
                "true",
                "boolean | null",
            ),
            // The call of a chain that read nothing is `undefined`.
            (
                "function f(o: G | undefined, x: string | number): void { if (o?.is(x) !== false) { const probe = x; } }",
                "string",
                "string | number",
            ),
        ],
    );
}

#[test]
fn a_comparison_with_a_boolean_of_a_boolean_is_typescripts() {
    all_kept(
        G,
        &[
            (
                "function f(x: string | number): void { const c = typeof x === \"string\"; if (c === false) { return; } const probe = x; }",
                "string",
            ),
            (
                "function f(x: string | number): void { const c = typeof x === \"string\"; if (c !== true) { const probe = x; } }",
                "number",
            ),
            // Where it is the very `true` or `false`, it is truthy or falsy.
            (
                "function f(b: boolean, q: \"x\" | undefined, x: string | number): void { const c = b || q; const d = b && q; if ((typeof x === \"string\") === true) { const probe = x; } }",
                "string",
            ),
            (
                "function f(o: G | undefined, x: string | number): void { if (o?.is(x) === true) { const probe = x; } }",
                "string",
            ),
            (
                "function f(o: G, x: string | number): void { if (o.is(x) !== false) { const probe = x; } }",
                "string",
            ),
            (
                "function f(b: boolean | null, x: string | number): void { const c = b && typeof x === \"string\"; if (c === true) { const probe = x; } }",
                "string",
            ),
            // By its truth.
            (
                "function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; if (!c) { const probe = q; } }",
                "undefined",
            ),
        ],
    );
}

// ---------------------------------------------------------------------
// later-operand-write (O-588)

const SURE: &str = "function sure(v: unknown): asserts v { if (!v) { throw new Error(\"no\"); } } ";

#[test]
fn an_operand_tells_nothing_of_what_a_later_one_wrote() {
    all_changed(
        SURE,
        &[
            (
                "function f(s0: string | null, d: string): void { let s = s0; let k = false; if (k = (s === null && (s = d) !== \"\")) { const probe = s; } }",
                "never",
                "string",
            ),
            (
                "function f(s0: string | null, d: string): void { let s = s0; sure(s === null && (s = d) !== \"\"); const probe = s; }",
                "never",
                "string",
            ),
            // Where an `||` is false, both sides ran.
            (
                "function f(s0: string | null, d: string | null): void { let s = s0; let k = true; if (k = (s !== null || (s = d) !== null)) { return; } const probe = s; }",
                "null",
                "null",
            ),
            // A closure called where it is written, a step up, a target of a
            // pattern, a prefix of the path.
            (
                "function f(s0: string | null): void { let s = s0; sure(s !== null && (() => { s = null; return true; })()); const probe = s; }",
                "never",
                "null",
            ),
            (
                "function f(s0: string | null, d: [string | null]): void { let s = s0; sure(s !== null && ([s] = d).length > 0); const probe = s; }",
                "string",
                "string | null",
            ),
            (
                "interface O { v: string | null } function f(o: O, p: O): void { let q = o; sure(q.v !== null && (q = p) !== o); const probe = q.v; }",
                "string",
                "string | null",
            ),
        ],
    );
}

#[test]
fn an_operand_tells_of_what_no_later_one_writes() {
    all_kept(
        SURE,
        &[
            (
                "function f(s0: string | null, d: string): void { let s = s0; let k = false; if (k = (s !== null && s !== \"\" && d !== \"\")) { const probe = s; } }",
                "string",
            ),
            // Another variable, a write before the test, a closure that is kept.
            (
                "function f(s0: string | null, d: string): void { let s = s0; let t = d; sure(s !== null && (t = d) !== \"\"); const probe = s; }",
                "string",
            ),
            (
                "function f(s0: string | null, d: string | null): void { let s = s0; sure((s = d) !== \"a\" && s !== null); const probe = s; }",
                "string",
            ),
            // One side alone ran.
            (
                "function f(s0: string | null, d: string | null): void { let s = s0; if (s !== null || (s = d) !== null) { const probe = s; } }",
                "string",
            ),
            // As a branch's condition, the flow has the write.
            (
                "function f(s0: string | null, d: string): void { let s = s0; if (s === null && (s = d) !== \"\") { const probe = s; } }",
                "string",
            ),
        ],
    );
}

// ---------------------------------------------------------------------
// negated-chain-condition-narrowing (O-589)

#[test]
fn a_member_read_of_a_false_tells_nothing_of_what_was_negated() {
    all_changed(
        "",
        &[
            (
                "function f(q: \"x\" | \"\", z: string): void { if ((!(q || z))?.toString()) { const probe = q; } }",
                "\"\"",
                "\"\" | \"x\"",
            ),
            (
                "function f(q: \"x\" | \"\", z: string): void { if ((!!(q && z))?.toString()) { const probe = q; } }",
                "\"x\"",
                "\"\" | \"x\"",
            ),
            (
                "function f(q: \"x\" | \"\", z: string): void { if ((!!!(q || z))?.toString()) { const probe = q; } }",
                "\"\"",
                "\"\" | \"x\"",
            ),
            (
                "function f(q: \"x\" | \"\", z: string): void { if (!((!(q || z)))?.toString()) { return; } const probe = q; }",
                "\"\"",
                "\"\" | \"x\"",
            ),
            // An argument of the chain's call runs of a `false` too.
            (
                "function f(q: \"x\" | \"\", z: string): void { (!(q || z))?.toString().concat((() => { const probe = q; return \"\"; })()); }",
                "\"\"",
                "\"\" | \"x\"",
            ),
        ],
    );
}

#[test]
fn a_negated_operand_of_no_chain_is_typescripts() {
    all_kept(
        "",
        &[
            (
                "function f(q: \"x\" | \"\", z: string): void { if (!(q || z)) { const probe = q; } }",
                "\"\"",
            ),
            (
                "function f(q: \"x\" | \"\", z: string): void { if ((!(q || z)).toString()) { const probe = q; } }",
                "\"\" | \"x\"",
            ),
            (
                "function f(q: \"x\" | \"\", z: string): void { if ((!(q || z)) === true) { const probe = q; } }",
                "\"\" | \"x\"",
            ),
            // What is negated is no operator of two operands.
            (
                "function f(q: { a: string } | null): void { if ((q)?.a) { const probe = q; } }",
                "{ a: string; }",
            ),
        ],
    );
}

// ---------------------------------------------------------------------
// switch-equality-overlap (O-585)

const TYPES: &str = "type P = { a: number }; type Q = { b: number }; type C = { kind: \"c\"; r: number }; type S = { kind: \"s\"; s: number }; interface Sized { readonly length: number } ";

#[test]
fn a_case_of_an_object_keeps_the_types_one_object_may_share() {
    all_changed(
        TYPES,
        &[
            (
                "function f(x: P | null, y: Q | null): void { switch (x) { case y: { const probe = x; } } }",
                "null",
                "P | null",
            ),
            // Beside another case, before the default, the discriminant's own
            // type.
            (
                "function f(x: P | null, y: Q | null, z: null): void { switch (x) { case z: case y: { const probe = x; } } }",
                "null",
                "P | null",
            ),
            (
                "function f(x: { p: P } | { p: null }, y: Q | null): void { switch (x.p) { case y: { const probe = x; } } }",
                "{ p: null; }",
                "{ p: P; } | { p: null; }",
            ),
            // A primitive has the member too.
            (
                "function f(x: unknown, y: Sized): void { switch (x) { case y: { const probe = x; } } }",
                "object",
                "unknown",
            ),
        ],
    );
}

#[test]
fn a_case_leaves_out_the_types_no_object_shares() {
    all_kept(
        TYPES,
        &[
            (
                "function f(x: C | null, y: S | null): void { switch (x) { case y: { const probe = x; } } }",
                "null",
            ),
            (
                "function f(x: C | S): void { switch (x.kind) { case \"c\": { const probe = x; } } }",
                "C",
            ),
            (
                "function f(x: C | S): void { switch (x.kind) { case \"c\": break; default: { const probe = x; } } }",
                "S",
            ),
            (
                "function f(x: string | number, y: 1 | 2): void { switch (x) { case y: { const probe = x; } } }",
                "1 | 2",
            ),
            (
                "function f(x: P | null, y: Q | null): void { switch (x) { case y: break; default: { const probe = x; } } }",
                "P | null",
            ),
        ],
    );
}

/// `===` and a `case` leave of the same two types what differs: neither tells the
/// other's.
#[test]
fn an_equality_and_a_case_of_the_same_types_are_each_their_own() {
    let equality = "if (x === v) { const PROBE = x; } ";
    let case = "switch (x) { case v: { const PROBE = x; } } ";
    for (first, probed) in [("", equality), (case, equality)] {
        let body = format!(
            "{}{}",
            first.replace("PROBE", "other"),
            probed.replace("PROBE", "probe")
        );
        kept(
            &format!("function f(x: {{}} | null, v: object): void {{ {body}}}"),
            "object",
        );
    }
    for (first, probed) in [("", case), (equality, case)] {
        let body = format!(
            "{}{}",
            first.replace("PROBE", "other"),
            probed.replace("PROBE", "probe")
        );
        kept(
            &format!("function f(x: {{}} | null, v: object): void {{ {body}}}"),
            "{}",
        );
    }
}

// ---------------------------------------------------------------------
// void-object-test (O-586)

#[test]
fn a_test_for_an_object_leaves_void() {
    all_changed(
        TYPES,
        &[
            (
                "function f(g: () => P | void): void { const o = g(); if (typeof o === \"object\") { const probe = o; } }",
                "P",
                "void | P",
            ),
            (
                "function f(g: () => (() => number) | void): void { const o = g(); if (typeof o === \"function\") { const probe = o; } }",
                "() => number",
                "void | (() => number)",
            ),
            (
                "function f(g: () => P | void): void { const o = g(); switch (typeof o) { case \"object\": { const probe = o; } } }",
                "P",
                "void | P",
            ),
        ],
    );
}

#[test]
fn a_test_for_another_kind_than_an_object_leaves_no_void() {
    all_kept(
        TYPES,
        &[
            (
                "function f(g: () => string | void): void { const o = g(); if (typeof o === \"string\") { const probe = o; } }",
                "string",
            ),
            (
                "function f(g: () => P | undefined): void { const o = g(); if (typeof o === \"object\") { const probe = o; } }",
                "P",
            ),
            (
                "function f(g: () => P | undefined): void { const o = g(); if (typeof o === \"object\" && \"a\" in o) { const probe = o; } }",
                "P",
            ),
            (
                "function f(g: () => P | void): void { const o = g(); if (o === undefined) { const probe = o; } }",
                "void",
            ),
        ],
    );
}

// ---------------------------------------------------------------------
// Bounds

#[test]
fn the_narrowings_cost_what_the_program_does() {
    let head = "function sure(v: unknown): asserts v { if (!v) { throw new Error(\"no\"); } } interface G { is(v: unknown): v is string } function f(b: boolean, q: \"\" | \"x\", x: string | number, s0: string | null, d: string | null, u: () => { a: number } | void): void { let s = s0;";
    let mut objects = String::from("");
    let mut cases = String::from("switch (y) { ");
    for index in 0..200 {
        let _ = write!(objects, "type T{index} = {{ m{index}: number }}; ");
        let _ = write!(cases, "case o{index}: {{ y; break; }} ");
    }
    cases.push_str("} const probe = b;");
    let union: Vec<String> = (0..200).map(|index| format!("T{index}")).collect();
    let given: Vec<String> = (0..200)
        .map(|index| format!("o{index}: T{index}"))
        .collect();
    let switched = format!(
        "{objects}function f(b: boolean, y: {} | null, {}): void {{ {cases} }}",
        union.join(" | "),
        given.join(", ")
    );
    for (source, probed) in [
        (
            format!(
                "{head} {} const probe = q; }}",
                "{ const c = b || q; if (c === true) { q; } } ".repeat(300)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "{head} const c = {}q; if (c !== true) {{ const probe = q; }} }}",
                "b || ".repeat(300)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "{head} sure({}(s = d) !== \"a\"); const probe = q; }}",
                "s !== null && ".repeat(300)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "{head} {} const probe = q; }}",
                "sure(s !== null && (s = d) !== \"\"); s; ".repeat(300)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "{head} if ((!({}q))?.toString()) {{ const probe = q; }} }}",
                "q || ".repeat(300)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "{head} if ({}(!(q || b)){}) {{ const probe = q; }} }}",
                "(!(q || ".repeat(60),
                "?.toString()))".repeat(60)
            ),
            "\"\"",
        ),
        (switched, "boolean"),
        (
            format!(
                "{head} const o = u(); {} const probe = q; }}",
                "if (typeof o === \"object\") { o; } ".repeat(300)
            ),
            "\"\" | \"x\"",
        ),
    ] {
        let end: String = source.chars().rev().take(90).collect();
        let (checked, elapsed) = timed(source);
        assert_eq!(checked.probes, vec![probed.to_string()], "{end}");
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}: {end}");
    }
}
