//! The narrowing hooks of PRF-159 in both modes: the same script gives the
//! pin's types in `pin` mode, and in `submilli` mode those of rows
//! `boolean-comparison-truthiness` (O-587: a comparison with `true` or `false`
//! that does not hold of a value of another type), `later-operand-write`
//! (O-588: an operand's test past a later operand that writes what it tested),
//! `negated-chain-condition-narrowing` (O-589: a member read of the `false` of
//! a `!(a || b)`), `switch-equality-overlap` (O-585: a `case` of an object that
//! the other side may be) and `void-object-test` (O-586: a test for an object
//! leaves `void`); and PRF-229's `void-value-test` (O-661: a test for a primitive
//! leaves the primitive in the place of its literal types beside `void`).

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
// void-value-test (O-661)

const VOIDS: &str = "enum E { A = 1 } type Id = string & { readonly __id: true }; type P = { a: number }; function isStr(v: unknown): v is string { return typeof v === \"string\"; } function sure(v: unknown): asserts v { if (!v) { throw new Error(\"no\"); } } ";

/// A function whose `o` is a `{member} | void`, and whose body is `body`.
fn voided(member: &str, body: &str) -> String {
    format!(
        "{VOIDS}function f(g: () => {member} | void, d: string, c: boolean): void {{ const o = g(); {body} }}"
    )
}

#[test]
fn a_test_for_a_primitive_beside_void_leaves_the_primitive() {
    for (member, test, pinned, ours) in [
        ("\"ok\"", "typeof o === \"string\"", "\"ok\"", "string"),
        ("\"ok\"", "\"string\" == typeof o", "\"ok\"", "string"),
        ("\"ok\"", "!(typeof o !== \"string\")", "\"ok\"", "string"),
        (
            "(\"ok\" | \"no\")",
            "typeof o === \"string\"",
            "\"no\" | \"ok\"",
            "string",
        ),
        ("0", "typeof o === \"number\"", "0", "number"),
        ("true", "typeof o === \"boolean\"", "true", "boolean"),
        ("1n", "typeof o === \"bigint\"", "1n", "bigint"),
        // Of the types that the test finds alone.
        (
            "(\"ok\" | 0 | P | Id)",
            "typeof o === \"number\"",
            "0",
            "number",
        ),
        (
            "(\"ok\" | 0)",
            "typeof o === \"string\" || typeof o === \"number\"",
            "\"ok\" | 0",
            "string | number",
        ),
        (
            "(\"ok\" | 0)",
            "typeof o === \"string\" && c",
            "\"ok\"",
            "string",
        ),
    ] {
        changed(
            &voided(member, &format!("if ({test}) {{ const probe = o; }}")),
            pinned,
            ours,
        );
    }
    for (body, pinned, ours) in [
        (
            "switch (typeof o) { case \"string\": { const probe = o; } }",
            "\"ok\"",
            "string",
        ),
        (
            "switch (typeof o) { case \"number\": case \"string\": { const probe = o; } }",
            "\"ok\" | 0",
            "string | number",
        ),
        (
            "switch (true) { case typeof o === \"string\": { const probe = o; } }",
            "\"ok\"",
            "string",
        ),
        (
            "const s = typeof o === \"string\"; if (s) { const probe = o; }",
            "\"ok\"",
            "string",
        ),
        (
            "sure(typeof o === \"string\"); const probe = o;",
            "\"ok\"",
            "string",
        ),
        (
            "if (typeof o !== \"string\") { return; } while (c) { d; } const probe = o;",
            "\"ok\"",
            "string",
        ),
        (
            "const h = { o }; if (typeof h.o === \"string\") { const probe = h.o; }",
            "\"ok\"",
            "string",
        ),
    ] {
        changed(&voided("(\"ok\" | 0)", body), pinned, ours);
    }
}

#[test]
fn a_test_for_a_primitive_leaves_what_the_value_is_of_beside_void() {
    for (member, test, left) in [
        // The row's repair, past the test too.
        ("\"ok\"", "o === \"ok\"", "\"ok\""),
        (
            "\"ok\"",
            "typeof o === \"string\" && o === \"ok\"",
            "\"ok\"",
        ),
        // Any value the test finds is of these.
        ("string", "typeof o === \"string\"", "string"),
        ("boolean", "typeof o === \"boolean\"", "boolean"),
        ("(\"ok\" | string)", "typeof o === \"string\"", "string"),
        // `void` is left where the test finds none of the others.
        ("\"ok\"", "typeof o === \"number\"", "void"),
        ("\"ok\"", "typeof o !== \"string\"", "void"),
        ("\"ok\"", "typeof o !== \"undefined\"", "void | \"ok\""),
        // `Proposed` rows void-narrower-value-test (O-685) and void-equal-value
        // (O-686): TypeScript's behavior, until the operator decides.
        ("`a${string}`", "typeof o === \"string\"", "`a${string}`"),
        ("E", "typeof o === \"number\"", "E"),
        ("Id", "typeof o === \"string\"", "Id"),
        ("(\"ok\" | Id)", "typeof o === \"string\"", "\"ok\" | Id"),
        ("\"ok\"", "o === d", "\"ok\""),
        ("\"ok\"", "isStr(o)", "\"ok\""),
    ] {
        let source = voided(member, &format!("if ({test}) {{ const probe = o; }}"));
        let pinned = match test {
            "typeof o === \"number\"" if left == "void" => "never",
            "typeof o !== \"undefined\"" => "\"ok\"",
            _ => left,
        };
        if pinned == left {
            kept(&source, left);
        } else {
            changed(&source, pinned, left);
        }
    }
    kept(
        &voided("\"ok\"", "switch (o) { case d: { const probe = o; } }"),
        "\"ok\"",
    );
    kept(
        &voided("P", "if (o === null) { const probe = o; }"),
        "never",
    );
    kept(
        "function f<T extends string>(g: () => T | void): void { const o = g(); if (typeof o === \"string\") { const probe = o; } }",
        "T",
    );
    // No `void`: the value is of the type stated.
    kept(
        "function f(o: \"ok\" | undefined): void { if (typeof o === \"string\") { const probe = o; } }",
        "\"ok\"",
    );
}

#[test]
fn past_a_test_for_a_primitive_a_value_that_may_be_void_is_of_the_type_it_had() {
    for (member, body, left) in [
        (
            "\"ok\"",
            "if (typeof o === \"string\") { d; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            "\"ok\"",
            "if (typeof o !== \"string\") { d; } const probe = o;",
            "void | \"ok\"",
        ),
        // Without the literal type that another test took away.
        (
            "(\"ok\" | \"no\")",
            "if (o === \"no\") { return; } if (typeof o === \"string\") { d; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            "(true | 0)",
            "if (typeof o === \"boolean\") { d; } else if (typeof o === \"number\") { d; } const probe = o;",
            "void | 0 | true",
        ),
        (
            "(\"ok\" | P)",
            "if (typeof o === \"string\") { d; } const probe = o;",
            "void | \"ok\" | P",
        ),
        (
            "\"ok\"",
            "switch (typeof o) { case \"string\": d; break; default: c; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            "\"ok\"",
            "for (const x of [1, 2]) { if (typeof o !== \"string\") { continue; } x; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            "(\"ok\" | \"no\")",
            "if (o === \"no\") { return; } if (typeof o === \"string\") { while (c) { o; } o; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            "\"ok\"",
            "const s = typeof o === \"string\" || c; if (s) { const probe = o; }",
            "void | \"ok\"",
        ),
        // Each join has the literal types left at its own test.
        (
            "(\"ok\" | \"no\" | \"may\")",
            "if (o === \"no\") { return; } if (typeof o === \"string\") { d; } if (o === \"may\") { return; } if (typeof o === \"string\") { d; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            "(\"ok\" | \"no\")",
            "if (c) { if (o === \"no\") { return; } if (typeof o !== \"string\") { return; } } else if (typeof o === \"string\") { d; } const probe = o;",
            "void | \"no\" | \"ok\"",
        ),
        // One that the primitive type took in on the way.
        (
            "(\"ok\" | \"no\")",
            "if (o === \"no\" || typeof o === \"string\") { d; } const probe = o;",
            "void | \"no\" | \"ok\"",
        ),
        (
            "(\"ok\" | \"no\")",
            "const s = o === \"no\" || typeof o === \"string\"; if (s) { d; } const probe = o;",
            "void | \"no\" | \"ok\"",
        ),
        (
            "\"ok\"",
            "if (typeof o === \"string\") { if (c) { if (o) { d; } } } const probe = o;",
            "void | \"ok\"",
        ),
        // Past a further test of the primitive that the first one left.
        (
            "true",
            "if (typeof o === \"boolean\" && o) { d; } const probe = o;",
            "void | true",
        ),
        (
            "true",
            "const s = typeof o === \"boolean\" && !o || c; if (s) { const probe = o; }",
            "void | true",
        ),
        (
            "\"ok\"",
            "if (typeof o === \"string\" || c) { const probe = o; }",
            "void | \"ok\"",
        ),
        (
            "\"ok\"",
            "sure(typeof o === \"string\" || c); const probe = o;",
            "void | \"ok\"",
        ),
        (
            "\"ok\"",
            "switch (true) { case typeof o === \"string\": case c: { const probe = o; } }",
            "void | \"ok\"",
        ),
        (
            "\"ok\"",
            "let k; k = g(); if (typeof k === \"string\") { d; } const probe = k;",
            "void | \"ok\"",
        ),
        // Without what a further test within the branch took away.
        (
            "(\"ok\" | \"no\")",
            "if (typeof o === \"string\" && o === \"no\") { return; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            "(\"ok\" | \"no\")",
            "if (typeof o === \"string\") { if (o !== \"ok\") { return; } } const probe = o;",
            "void | \"ok\"",
        ),
    ] {
        kept(&voided(member, body), left);
    }
}

/// Each way into a join has the type of its own tests and writes, whichever
/// the walk went first.
#[test]
fn a_way_past_a_test_for_a_primitive_has_the_literal_types_of_its_own() {
    let words = "(\"ok\" | \"no\")";
    for (member, body, left) in [
        // An earlier test of more literal types, before a nested join.
        (
            words,
            "if (typeof o === \"string\") { d; } if (o === \"no\") { return; } if (typeof o === \"string\" && c) { d; } const probe = o;",
            "void | \"ok\"",
        ),
        (
            words,
            "if (typeof o === \"string\") { d; } if (o === \"no\") { return; } if (typeof o === \"string\") { d; } else if (c) { d; } const probe = o;",
            "void | \"ok\"",
        ),
        // The two branches, in either order.
        (
            words,
            "if (c) { if (typeof o !== \"string\") { return; } if (o !== \"ok\") { return; } } else { if (o === \"no\") { return; } if (typeof o === \"string\") { d; } } const probe = o;",
            "void | \"ok\"",
        ),
        (
            words,
            "if (c) { if (o === \"no\") { return; } if (typeof o === \"string\") { d; } } else { if (typeof o !== \"string\") { return; } if (o !== \"ok\") { return; } } const probe = o;",
            "void | \"ok\"",
        ),
        // A join that a way of the declared type ends early.
        (
            words,
            "if (c && typeof o === \"string\") { d; } if (o === \"no\") { return; } if (typeof o === \"string\") { d; } const probe = o;",
            "void | \"ok\"",
        ),
        // A way around a later test of fewer literal types.
        (
            words,
            "x: { if (typeof o === \"string\") { if (c) { break x; } } if (o === \"no\") { return; } if (d) { break x; } if (typeof o !== \"string\") { return; } } const probe = o;",
            "void | \"no\" | \"ok\"",
        ),
        (
            words,
            "for (;;) { if (typeof o === \"string\") { if (c) { break; } } if (o === \"no\") { return; } if (d) { break; } if (typeof o !== \"string\") { return; } } const probe = o;",
            "void | \"no\" | \"ok\"",
        ),
        // A literal type that is written on the way.
        (
            words,
            "let k: \"no\" | \"ok\" | void = o; k = \"ok\"; for (const x of [1, 2]) { if (typeof k !== \"string\") { k = \"no\"; } x; } const probe = k;",
            "\"no\" | \"ok\"",
        ),
        (
            words,
            "let k: \"no\" | \"ok\" | void = o; if (typeof k !== \"string\") { k = g(); } if (typeof k === \"string\") { d; } else if (c) { d; } const probe = k;",
            "void | \"no\" | \"ok\"",
        ),
        // A variable of no written type: a primitive type that a write gave.
        (
            "\"ok\"",
            "let k; k = g(); if (typeof k === \"string\") { if (c) { k = d; } } const probe = k;",
            "void | string",
        ),
        (
            "\"ok\"",
            "let k; k = g(); if (typeof k === \"string\") { if (c) { k = \"late\"; } } const probe = k;",
            "void | string",
        ),
        (
            "0",
            "let k; if (c) { k = 5; } else { k = g(); if (typeof k === \"number\") { d; } } const probe = k;",
            "void | number",
        ),
        (
            "0",
            "let k; k = g(); if (typeof k === \"number\") { k++; } const probe = k;",
            "void | number",
        ),
        // Loops: one in the branch, one that `void` comes to by a later turn,
        // one that a walk of another variable asks about, one within another.
        (
            "\"ok\"",
            "if (typeof o === \"string\") { while (c) { d; } } const probe = o;",
            "void | \"ok\"",
        ),
        (
            words,
            "let k: \"no\" | \"ok\" | void = o; if (typeof k !== \"string\") { return; } while (c) { const probe = k; k = g(); }",
            "void | \"no\" | \"ok\"",
        ),
        (
            words,
            "let k; k = g(); let x; for (const e of [c]) { x = k; if (typeof k === \"string\" && e) { continue; } k = x; } const probe = k;",
            "void | \"no\" | \"ok\"",
        ),
        (
            "(\"ok\" | \"no\" | 5)",
            "while (c) { if (typeof o === \"string\") { while (c) { d; } } switch (typeof o) { case \"string\": } } const probe = o;",
            "void | \"no\" | \"ok\" | 5",
        ),
        // A write in an inner loop: by its own type, a `string`, the loop has it
        // already, and by TypeScript's tests it is one more.
        (
            words,
            "let k: \"no\" | \"ok\" | void = o; if (k === \"no\") { return; } while (c) { if (typeof k === \"string\") { while (c) { if (c) { continue; } k = \"no\"; } if (k === \"ok\") { d; } } } const probe = k;",
            "void | \"no\" | \"ok\"",
        ),
        (
            "(0 | 1)",
            "let k: 0 | 1 | void = o; if (k === 1) { return; } while (c) { if (typeof k === \"number\") { while (c) { if (c) { continue; } k = 1; } if (k === 0) { d; } } } const probe = k;",
            "void | 0 | 1",
        ),
        (
            words,
            "try { if (typeof o === \"string\") { sure(c); } } finally { d; } const probe = o;",
            "void | \"no\" | \"ok\"",
        ),
    ] {
        kept(&voided(member, body), left);
    }
    // (TypeScript's own analysis of this loop is not finished: O-130.)
    changed(
        &voided(
            words,
            "let k: \"no\" | \"ok\" | void = o; if (k === \"no\") { return; } while (c) { if (typeof k === \"string\") { for (const x of [1, 2]) { if (x === 1) { k = \"no\"; } } if (k === \"ok\") { d; } } } const probe = k;",
        ),
        "void | \"ok\"",
        "void | \"no\" | \"ok\"",
    );
    // Within the branch, past a join that no `void` comes to.
    for (body, pinned) in [
        (
            "if (typeof o === \"string\") { if (o === \"no\") { d; } const probe = o; }",
            "\"no\" | \"ok\"",
        ),
        (
            "if (typeof o === \"string\") { while (c) { d; } const probe = o; }",
            "\"no\" | \"ok\"",
        ),
        (
            "if (typeof o !== \"string\") { return; } for (const x of [1]) { const probe = o; x; }",
            "\"no\" | \"ok\"",
        ),
    ] {
        changed(&voided(words, body), pinned, "string");
    }
}

// ---------------------------------------------------------------------
// guard-argument-write (O-662), dropped: TypeScript's behavior

#[test]
fn a_guard_tells_of_an_argument_that_a_later_one_writes() {
    all_kept(
        "function isStr(v: unknown, w: unknown): v is string { return typeof v === \"string\"; } function sureStr(v: unknown, w: unknown): asserts v is string { if (typeof v !== \"string\") { throw new Error(\"no\"); } } function sure(v: unknown, w: unknown): asserts v { if (!v) { throw new Error(\"no\"); } } interface O { v: string | number } class A { isB(w: unknown): this is B { return this instanceof B; } } class B extends A { b(): string { return \"b\"; } } ",
        &[
            (
                "function f(s0: string | number, d: string | number): void { let s = s0; if (isStr(s, s = d)) { const probe = s; } }",
                "string",
            ),
            (
                "function f(s0: string | number, d: string | number): void { let s = s0; sureStr(s, s = d); const probe = s; }",
                "string",
            ),
            (
                "function f(s0: string | null, d: string | null): void { let s = s0; sure(s !== null, s = d); const probe = s; }",
                "string",
            ),
            (
                "function f(o: O, p: O): void { let q = o; if (isStr(q.v, q = p)) { const probe = q.v; } }",
                "string",
            ),
            (
                "function f(s0: string | number, d: string | number): void { let s = s0; if (isStr(s, (() => { s = d; return 0; })())) { const probe = s; } }",
                "string",
            ),
            (
                "function f(o: A, p: A): void { let q = o; if (q.isB(q = p)) { const probe = q; } }",
                "B",
            ),
            // An equality whose right side writes what its left side read.
            (
                "function f(s0: string | null, d: string | null): void { let s = s0; if (s !== (s = d, null)) { const probe = s; } }",
                "string",
            ),
            // Right by any value: the write is before the test, or of another
            // variable.
            (
                "function isLast(w: unknown, v: unknown): v is string { return typeof v === \"string\"; } function f(s0: string | number, d: string | number): void { let s = s0; if (isLast(s = d, s)) { const probe = s; } }",
                "string",
            ),
            (
                "function f(s0: string | number, d: string | number): void { let s = s0; let t = d; if (isStr(s, t = s0)) { const probe = s; } }",
                "string",
            ),
        ],
    );
    // A `typeof` in such an equality tells nothing already.
    kept(
        "function f(s0: string | number, d: string | number): void { let s = s0; if (typeof s === (s = d, \"string\")) { const probe = s; } }",
        "string | number",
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
        // Tests of a `void`, one after the other and of a wide union.
        (
            format!(
                "function f(g: () => \"ok\" | 0 | void): void {{ const o = g(); {} const probe = o; }}",
                "if (typeof o === \"string\") { o; } ".repeat(300)
            ),
            "void | \"ok\" | 0",
        ),
        (
            format!(
                "function f(g: () => {} | void): void {{ const o = g(); {} if (typeof o === \"string\") {{ const probe = o; }} }}",
                (0..300)
                    .map(|index| format!("\"w{index}\""))
                    .collect::<Vec<_>>()
                    .join(" | "),
                (0..300)
                    .map(|index| format!("if (o === \"w{index}\") {{ return; }} if (typeof o === \"string\") {{ o; }} "))
                    .collect::<String>()
            ),
            "void",
        ),
        // Loops within loops, whose variables take their values from one another.
        (
            format!(
                "function f(g: () => \"a\" | \"b\" | 0 | void, c: boolean): void {{ let o; o = g(); let p; p = g(); let q; q = g(); {}{} const probe = c; }}",
                "while (c) { if (typeof o === \"string\" && c) { p = o; continue; } ".repeat(6),
                "o = p; p = q; q = o; } ".repeat(6)
            ),
            "false",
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
