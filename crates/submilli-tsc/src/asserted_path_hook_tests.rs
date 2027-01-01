//! Row `asserted-path-narrowing` (O-1087, D-2061) in both modes: an
//! assignment of what a path goes through ends the path's narrowing past a
//! `!` and parentheses, as it does without them. In `pin` mode the walk of
//! the path (`containsMatchingReference`) ends at either, and the narrowing
//! stays.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use crate::profile_hook_tests::{pin, submilli};

/// The types of `a`, and of what is further in, whose parts are always there,
/// so that a `!` changes nothing but the path's text.
const TYPES: &str = "type Q = { q: string | number };\ntype B = { b: Q; p: [Q, Q] };\ntype T = { a: B };\ndeclare function isText(v: Q): v is { q: string };\ndeclare function sure(v: unknown): asserts v;\ndeclare function go(): boolean;\n";

/// `body` in a function of two `T`s and what makes each part of one.
fn within(body: &str) -> String {
    format!(
        "{TYPES}export function f(t: T, u: T, a: B, b: Q, p: [Q, Q], ts: T[]): void {{\n{body}\n}}\n"
    )
}

/// Asserts that no mode reports an error of `body`, and that the type of its
/// `probe` is `pinned` in `pin` mode and `ours` in `submilli` mode.
fn probed(body: &str, pinned: &str, ours: &str) {
    let source = within(body);
    let of = |checked: crate::profile_hook_tests::Checked| {
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
        checked.probes
    };
    assert_eq!(of(pin(&source)), [pinned], "pin: {source}");
    assert_eq!(of(submilli(&source)), [ours], "submilli: {source}");
}

/// The narrowing of `body` is TypeScript's, and ends in `submilli` mode.
fn ended(body: &str) {
    probed(body, "number", "string | number");
}

/// The narrowing of `body` is TypeScript's in both modes.
fn kept(body: &str) {
    probed(body, "number", "number");
}

/// The codes of the errors of `source` in each mode.
fn codes(source: &str) -> (Vec<String>, Vec<String>) {
    let of = |checked: crate::profile_hook_tests::Checked| {
        checked
            .diagnostics
            .iter()
            .filter_map(|text| text.split(':').next().map(str::to_string))
            .collect()
    };
    (of(pin(source)), of(submilli(source)))
}

#[test]
fn the_rows_programs_are_refused_as_without_the_assertion() {
    for (asserted, plain) in [
        (
            "let t: [{ q: string | number }] = [{ q: 1 }];\nt[0]!.q = 5;\nt = [{ q: \"a\" }];\nexport const o: number = t[0]!.q;\n",
            "let t: [{ q: string | number }] = [{ q: 1 }];\nt[0].q = 5;\nt = [{ q: \"a\" }];\nexport const o: number = t[0].q;\n",
        ),
        (
            "type T = { a: { q: string | number } };\nexport function f(t: T): number {\n  if (typeof t.a!.q === \"number\") {\n    t = { a: { q: \"a\" } };\n    return t.a!.q;\n  }\n  return 0;\n}\n",
            "type T = { a: { q: string | number } };\nexport function f(t: T): number {\n  if (typeof t.a.q === \"number\") {\n    t = { a: { q: \"a\" } };\n    return t.a.q;\n  }\n  return 0;\n}\n",
        ),
        (
            "let t: { a: { q: string | number } } = { a: { q: 1 } };\n(t.a).q = 5;\nt = { a: { q: \"a\" } };\nexport const o: number = (t.a).q;\n",
            "let t: { a: { q: string | number } } = { a: { q: 1 } };\nt.a.q = 5;\nt = { a: { q: \"a\" } };\nexport const o: number = t.a.q;\n",
        ),
    ] {
        let (pinned, ours) = codes(asserted);
        assert_eq!(pinned, Vec::<String>::new(), "{asserted}");
        assert_eq!(ours.len(), 1, "{asserted}\n{ours:?}");
        let (pinned, plain) = codes(plain);
        assert_eq!(pinned, ours, "{asserted}");
        assert_eq!(plain, ours, "{asserted}");
    }
}

#[test]
fn an_assertion_of_an_optional_part_is_one() {
    // The row's second program: what the `!` leaves out is in the type.
    let source = "type T = { a?: { q: string | null } };\nexport function f(t: T): number {\n  if (t.a!.q !== null) {\n    t = { a: { q: null } };\n    return t.a!.q.length;\n  }\n  return 0;\n}\n";
    let (pinned, ours) = codes(source);
    assert_eq!(pinned, Vec::<String>::new());
    assert_eq!(ours.len(), 1, "{ours:?}");
    // The repair: a test after the assignment.
    let repaired = source.replace(
        "return t.a!.q.length;",
        "return t.a!.q === null ? 0 : t.a!.q.length;",
    );
    let (pinned, ours) = codes(&repaired);
    assert_eq!((pinned, ours), (Vec::new(), Vec::new()));
}

#[test]
fn each_form_of_the_path_is_ended_by_an_assignment_of_any_part_of_it() {
    for path in [
        "t.a!.b.q",
        "t.a.b!.q",
        "t!.a!.b!.q",
        "(t.a).b.q",
        "(t.a.b).q",
        "((t.a)!.b!)!.q",
        "(((t).a)).b.q",
        "t[\"a\"]!.b.q",
        "t.a!.p[0].q",
        "(t.a.p)[0]!.q",
    ] {
        ended(&format!("  {path} = 5;\n  t = u;\n  const probe = {path};"));
    }
    // A part further in than the last `!`, and one around it.
    ended("  t.a!.b!.q = 5;\n  t.a = a;\n  const probe = t.a!.b!.q;");
    probed(
        "  t.a!.b!.q = 5;\n  t.a!.b = b;\n  const probe = t.a!.b!.q;",
        "string | number",
        "string | number",
    );
    // The assignment may be written with them, and the read without.
    ended("  t.a!.b!.q = 5;\n  (t.a)! = a;\n  const probe = (t.a!).b!.q;");
}

#[test]
fn each_form_of_an_assignment_and_of_a_test_ends_it() {
    for write in [
        "t = u;",
        "[t] = [u];",
        "({ x: t } = { x: u });",
        "if (go()) { t = u; }",
        "for (t of ts) { break; }",
        "while (go()) { t = u; }",
        "try { t = u; } finally { go(); }",
    ] {
        ended(&format!(
            "  t.a!.b.q = 5;\n  {write}\n  const probe = t.a!.b.q;"
        ));
    }
    for (before, after) in [
        ("if (typeof t.a!.b.q === \"number\") {", "}"),
        ("switch (typeof t.a!.b.q) { case \"number\": {", "} }"),
        ("if (!isText(t.a!.b)) { t.a!.b.q = 5;", "}"),
        ("sure(typeof t.a!.b.q === \"number\" && go()); {", "}"),
    ] {
        ended(&format!(
            "  {before}\n  t = u;\n  const probe = t.a!.b.q;\n  {after}"
        ));
    }
    // A later turn of the loop reads what the turn before assigned.
    ended("  t.a!.b.q = 5;\n  for (const x of ts) {\n    const probe = t.a!.b.q;\n    t = x;\n  }");
}

#[test]
fn a_narrowing_that_no_assignment_meets_is_kept() {
    for between in [
        "",
        // Another variable, another part, and the other element.
        "u = { a };",
        "t.a!.p = p;",
        "u.a!.b = b;",
        "t.a!.p[1]!.q = \"x\";",
        "go();",
        // An assignment of the path after that of a part.
        "t = u; t.a!.b!.q = 5;",
        "t = u; if (typeof t.a!.b!.q !== \"number\") { return; }",
        // One on a way that does not come to the read.
        "if (go()) { t = u; return; }",
    ] {
        kept(&format!(
            "  t.a!.b!.q = 5;\n  {between}\n  const probe = (t.a)!.b!.q;"
        ));
    }
}

#[test]
fn a_test_of_what_was_before_the_assignment_rules_out_nothing_after_it() {
    // By the value before the assignment TypeScript takes the comparison for
    // one that is never true; without the `!` it does not.
    let program = |path: &str| {
        within(&format!(
            "  {path} = 5;\n  t = u;\n  if ({path} === \"x\") {{ go(); }}"
        ))
    };
    let (pinned, ours) = codes(&program("t.a!.b.q"));
    assert_eq!(pinned.len(), 1, "{pinned:?}");
    assert_eq!(ours, Vec::<String>::new());
    let (pinned, ours) = codes(&program("t.a.b.q"));
    assert_eq!((pinned, ours), (Vec::new(), Vec::new()));
}

#[test]
fn a_comma_in_a_path_keeps_typescripts_narrowing() {
    // Row `comma-path-narrowing` is the operator's to decide.
    kept("  let n = 0;\n  t.a.b.q = 5;\n  t = u;\n  const probe = (n++, t.a.b).q;");
}

#[test]
fn a_long_path_of_assertions_is_walked_in_bounded_time() {
    // A path of 1,000 steps, each with a `!` and in parentheses (the syntax
    // nests 4,096 deep at most), past 200 assignments of another variable and
    // one of its own.
    let depth = 1_000;
    let path = format!("{}t{}.v", "(".repeat(depth), ".n!)".repeat(depth));
    let writes = "    u = { n: u, v: 1 };\n".repeat(200);
    let program = |last: &str| {
        format!(
            "type N = {{ n: N; v: number | null }};\nexport function f(t: N, u: N): number {{\n  if ({path} !== null) {{\n{writes}{last}    return {path};\n  }}\n  return 0;\n}}\n"
        )
    };
    let start = Instant::now();
    assert_eq!(codes(&program("")), (Vec::new(), Vec::new()));
    let (pinned, ours) = codes(&program("    t = u;\n"));
    assert_eq!(pinned, Vec::<String>::new());
    assert_eq!(ours.len(), 1, "{ours:?}");
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}
