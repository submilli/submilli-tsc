//! Row `asserted-write-narrowing` (O-203, PRF-031) in both modes: a write
//! of a bare variable through a type assertion or a `satisfies`, which the
//! pin's flow walk does not see, is in `submilli` mode an assignment of the
//! variable, as one of the name itself is.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::profile_hook_tests::{pin, submilli};

/// The types of `probe` in each mode, in a program with no error but, in
/// `submilli` mode, those its probe shows.
fn probes(source: &str) -> (Vec<String>, Vec<String>) {
    let pinned = pin(source);
    assert_eq!(pinned.diagnostics, Vec::<String>::new(), "pin: {source}");
    (pinned.probes, submilli(source).probes)
}

/// Asserts that the read after `write`, in `body` where `WRITE` is, has the
/// type `before` for TypeScript and `after` in `submilli` mode, `after` being
/// what TypeScript gives it after the bare write `bare`.
fn seen(body: &str, write: &str, bare: &str, before: &str, after: &str) {
    let source = body.replace("WRITE", write);
    assert_eq!(
        probes(&source),
        (vec![before.to_string()], vec![after.to_string()]),
        "{source}"
    );
    let source = body.replace("WRITE", bare);
    assert_eq!(
        probes(&source),
        (vec![after.to_string()], vec![after.to_string()]),
        "{source}"
    );
}

const NARROWED: &str = "export function f(x: string | number | null): void {\n  if (typeof x === \"string\") {\n    WRITE;\n    const probe = x;\n  }\n}\n";

#[test]
fn a_name_written_through_an_assertion_holds_the_assigned_values_type() {
    for (write, bare, after) in [
        ("(x as string | null) = null", "x = null", "null"),
        ("(<string | null>x) = null", "x = null", "null"),
        ("(x satisfies string) = \"b\"", "x = \"b\"", "string"),
        ("((x as string | number)) = 1", "x = 1", "number"),
        ("(x as string)! = \"b\"", "x = \"b\"", "string"),
        ("(x! as string | number) = 1", "x = 1", "number"),
        ("[(x as string | number)] = [1]", "[x] = [1]", "number"),
        (
            "({ a: (x as string | number) } = { a: 1 })",
            "({ a: x } = { a: 1 })",
            "number",
        ),
        (
            "[(x as string | number) = 2] = [1]",
            "[x = 2] = [1]",
            "number",
        ),
        (
            "for ((x as string | number) of [1]) { break; }",
            "for (x of [1]) { break; }",
            "string | number",
        ),
    ] {
        seen(NARROWED, write, bare, "string", after);
    }
    // A value the declared type does not take leaves the declared type.
    let source = NARROWED.replace("WRITE", "(x as unknown) = true");
    assert_eq!(
        probes(&source),
        (
            vec!["string".to_string()],
            vec!["string | number | null".to_string()]
        )
    );
}

#[test]
fn an_update_and_a_compound_write_through_an_assertion_give_the_base_type() {
    let body = "export function f(x: 1 | 2 | 3 | string): void {\n  if (x === 1) {\n    WRITE;\n    const probe = x;\n  }\n}\n";
    for write in [
        "(x as number)++",
        "--(x as number)",
        "(x as number) += 1",
        "(x satisfies 1)++",
    ] {
        let source = body.replace("WRITE", write);
        assert_eq!(
            probes(&source),
            (vec!["1".to_string()], vec!["number".to_string()]),
            "{source}"
        );
    }
}

#[test]
fn a_path_rooted_in_the_name_or_read_by_it_ends_its_narrowing() {
    let rooted = "interface X { v: string | null }\nexport function f(x: X, y: X): void {\n  if (x.v !== null) {\n    WRITE;\n    const probe = x.v;\n  }\n}\n";
    seen(rooted, "(x as X) = y", "x = y", "string", "string | null");
    // Another variable's write leaves it.
    let other = rooted.replace("WRITE", "(y as X) = x");
    assert_eq!(
        probes(&other),
        (vec!["string".to_string()], vec!["string".to_string()])
    );
    // A key some write changes names no property (`o[k]` is no reference).
    let keyed = "interface O { v: string | null; z: string | null }\nexport function f(o: O, k: keyof O): void {\n  if (o[k] !== null) {\n    WRITE;\n    const probe = o[k];\n  }\n}\n";
    seen(
        keyed,
        "(k as string) = \"z\"",
        "k = \"z\"",
        "string",
        "string | null",
    );
}

#[test]
fn a_write_through_an_assertion_counts_for_a_closures_read() {
    // The pin's `isSymbolAssigned`: a closure reads the narrowing of a
    // parameter or a `let` that no later write changes.
    let body = "export function f(x: string | null): () => void {\n  if (x !== null) {\n    const g = (): void => { const probe = x; };\n    WRITE;\n    return g;\n  }\n  return () => {};\n}\n";
    seen(
        body,
        "(x as string | null) = null",
        "x = null",
        "string",
        "string | null",
    );
    // One before the closure is made leaves its narrowing.
    let before = "export function f(x: string | null): () => void {\n  (x as string | null) = \"a\";\n  if (x !== null) {\n    return () => { const probe = x; };\n  }\n  return () => {};\n}\n";
    assert_eq!(
        probes(before),
        (vec!["string".to_string()], vec!["string".to_string()])
    );
}

#[test]
fn a_condition_kept_in_a_constant_tests_no_name_written_through_an_assertion() {
    let body = "export function f(x: string | null): void {\n  const has = x !== null;\n  WRITE;\n  if (has) {\n    const probe = x;\n  }\n}\n";
    seen(
        body,
        "(x as string | null) = null as string | null",
        "x = null as string | null",
        "string",
        "string | null",
    );
}

#[test]
fn a_write_in_a_loop_a_case_or_a_try_reaches_the_reads_a_bare_one_does() {
    for body in [
        "export function f(x: string | null, n: number): void {\n  x = \"a\";\n  while (n > 0) {\n    const probe = x;\n    WRITE;\n  }\n}\n",
        "export function f(x: string | null, n: number): void {\n  x = \"a\";\n  try {\n    if (n > 1) { WRITE; }\n  } catch { return; }\n  const probe = x;\n}\n",
    ] {
        seen(
            body,
            "(x as string | null) = null",
            "x = null",
            "string",
            "string | null",
        );
    }
}

#[test]
fn a_write_through_an_assertion_in_a_cases_test_is_a_write_there() {
    // TypeScript sees no write of a `case`'s test past the `switch`, bare or
    // not (row `case-test-assignment`, O-187).
    for write in ["x = null", "(x as string | null) = null"] {
        let source = format!(
            "export function f(x: string | null, n: number | null): void {{\n  x = \"a\";\n  switch (n) {{\n    case ({write}): {{ break; }}\n    default: {{ const probe = x; }}\n  }}\n}}\n"
        );
        assert_eq!(
            probes(&source),
            (
                vec!["string".to_string()],
                vec!["string | null".to_string()]
            ),
            "{source}"
        );
    }
}

#[test]
fn a_variable_typed_by_its_assignments_takes_a_write_through_an_assertion() {
    let source = "export function f(): void {\n  let x = null;\n  (x satisfies null) = null;\n  x = \"a\";\n  (x satisfies string) = \"b\";\n  const probe = x;\n}\n";
    assert_eq!(
        probes(source),
        (vec!["string".to_string()], vec!["string".to_string()])
    );
}

#[test]
fn many_writes_through_assertions_are_walked_in_linear_time() {
    let source = |count: usize| {
        let mut source = String::from("export function f(x: string | number | null): void {\n");
        for turn in 0..count {
            let _ = writeln!(source, "  (((x as string | number))) = {turn};\n  g(x);");
        }
        source.push_str("  const probe = x;\n}\nfunction g(n: number): void { void n; }\n");
        source
    };
    let start = Instant::now();
    assert_eq!(submilli(&source(5_000)).probes, ["number"]);
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}
