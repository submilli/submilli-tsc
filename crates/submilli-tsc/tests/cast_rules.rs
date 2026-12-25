//! The casts Submilli rejects (PRF-006): row `cast-write-target` (the
//! operator's O-150, D-409, STC0087, `cast_rules`), a write through a cast,
//! and rows `cast-erased` and `cast-targets` (O-40, STC0085 and STC0086), a
//! cast to a type the run time has no test for, which the lowering
//! reports (D-1013; the targets are `lowering_casts.rs`'s). TypeScript
//! accepts each program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::{Diagnostic, Help};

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
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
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

fn write(at: &str) -> Seen {
    (
        "STC0087".to_string(),
        at.to_string(),
        Some("cast-write-target"),
    )
}

/// Asserts that `source` has the errors `expected` alone in `submilli`
/// mode and none in `pin` mode; gives them.
fn rejected(source: &str, expected: &[Seen]) -> Vec<Diagnostic> {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(seen(source, &ours), expected, "{source}\n{ours:#?}");
    ours
}

/// Asserts that `source` compiles.
fn compiles(source: &str) {
    let (_, diagnostics) = common::typecheck_to_typed_ast(source, FileId(4));
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
}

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

/// `statement` in a function of an `a: number`, an `o` and an `xs`.
fn of(statement: &str) -> String {
    format!(
        "function f(o: {{ p: number }}, xs: number[]): number {{\n  let a = 0;\n  {statement}\n  return a;\n}}\nfunction main(): number {{\n  return f({{ p: 1 }}, [1]);\n}}\n"
    )
}

#[test]
fn every_write_through_a_cast_is_rejected() {
    for (statement, at) in [
        ("(a as number) = 4;", "a as number"),
        ("(<number>a) = 4;", "<number>a"),
        ("(a as unknown) = \"s\";", "a as unknown"),
        ("(o.p as number) = 4;", "o.p as number"),
        ("(xs[0] as number) = 4;", "xs[0] as number"),
        ("(a as number) += 4;", "a as number"),
        ("(a as number) ||= 4;", "a as number"),
        ("(a as number)++;", "a as number"),
        ("--(a as number);", "a as number"),
        ("[(a as number)] = [4];", "a as number"),
        ("[(a as number) = 3] = [4];", "a as number"),
        ("[...(xs as number[])] = [4];", "xs as number[]"),
        ("({ p: (a as number) } = { p: 4 });", "a as number"),
        ("({ p: (a as number) = 3 } = { p: 4 });", "a as number"),
        ("for ((a as number) of [1]) {}", "a as number"),
        // Under `!`, `satisfies` and parentheses; the outermost of two.
        ("(a as number)! = 4;", "a as number"),
        ("((a as number) satisfies number) = 4;", "a as number"),
        ("(((a as number))) = 4;", "a as number"),
        (
            "((a as unknown) as number) = 4;",
            "(a as unknown) as number",
        ),
    ] {
        rejected(&of(statement), &[write(at)]);
    }
    let source = "export function f(o: { [k: string]: number }): string {\n  let k: string = \"\";\n  for ((k as string) in o) {}\n  return k;\n}\n";
    rejected(source, &[write("k as string")]);
    // Two targets of one statement, in order.
    rejected(
        &of("[(a as number), (o.p as number)] = [1, 2];"),
        &[write("a as number"), write("o.p as number")],
    );
}

#[test]
fn an_update_through_satisfies_is_rejected_and_a_write_is_not() {
    for (statement, at) in [
        ("(a satisfies number)++;", "a satisfies number"),
        ("--(a satisfies number);", "a satisfies number"),
        ("(a satisfies number)!++;", "a satisfies number"),
        // Around a cast, the cast is the row's, which covers the lowering's
        // refusal of it.
        ("((a as number) satisfies number)++;", "a as number"),
        (
            "((a satisfies number) as number)++;",
            "(a satisfies number) as number",
        ),
    ] {
        rejected(&of(statement), &[write(at)]);
    }
    for statement in [
        "(a satisfies number) = 4;",
        "(a satisfies number) += 4;",
        "[(a satisfies number)] = [4];",
        "a! = 4;",
        "a!++;",
        "(o.p) = 4;",
    ] {
        compiles(&of(statement));
    }
}

#[test]
fn a_cast_that_is_no_target_is_not_the_rows() {
    for statement in [
        // The receiver of the target, its key, the value, a default.
        "(o as { p: number }).p = 4;",
        "xs[0 as number] = 4;",
        "a = 4 as number;",
        "[a = 3 as number] = [4];",
        // The operand of another unary operator.
        "a = -(a as number);",
        "a = (a as number) + 1;",
    ] {
        compiles(&of(statement));
    }
}

#[test]
fn a_write_the_pin_reports_has_no_error_of_the_row() {
    let source = "export function f(): void {\n  (missing as number) = 4;\n}\n";
    let (ours, pin) = both(source);
    assert_eq!(pin.len(), 1, "{pin:#?}");
    assert_eq!(seen(source, &ours), seen(source, &pin));
}

#[test]
fn a_writes_error_names_the_reference_and_its_repairs_compile() {
    let found = rejected(&of("(o.p as unknown) = 4;"), &[write("o.p as unknown")]);
    assert_eq!(
        found[0].message,
        "`o.p as unknown` writes `o.p` through a cast: the value is checked against the cast's type, not against what `o.p` holds"
    );
    assert_eq!(
        notes(&found[0]),
        [
            "write the reference itself, `o.p`; cast the value written where it needs a cast (`o.p = value as T`, checked at run time)"
        ]
    );
    compiles(&of("o.p = 4;"));
    compiles(&of("const value: unknown = 4;\n  o.p = value as number;"));
    let found = rejected(
        &of("(a satisfies number)++;"),
        &[write("a satisfies number")],
    );
    assert_eq!(notes(&found[0]), ["update the reference itself, `a`"]);
    compiles(&of("a++;"));
}

#[test]
fn a_cast_the_run_time_cannot_test_is_its_rows_error() {
    for (source, at, code, row) in [
        (
            "function f<T>(u: unknown): number {\n  const p = u as Partial<T>;\n  return p === u ? 1 : 0;\n}\nfunction main(): number {\n  return f<{ a: number }>({});\n}\n",
            "u as Partial<T>",
            "STC0085",
            "cast-erased",
        ),
        (
            "function f(u: unknown): number {\n  const g = u as () => number;\n  return g();\n}\nfunction main(): number {\n  return f(() => 1);\n}\n",
            "u as () => number",
            "STC0086",
            "cast-targets",
        ),
        // I-116: a string is a `Sized<number>`, and the test of a
        // `Sized<T>` is one for every `T`.
        (
            "interface Sized<T> {\n  readonly length: number;\n  first?: T;\n}\nfunction f<T extends string>(u: unknown): number {\n  return (u as Sized<T>).length;\n}\nfunction main(): number {\n  return f<\"a\">(\"a\");\n}\n",
            "u as Sized<T>",
            "STC0085",
            "cast-erased",
        ),
    ] {
        let found = rejected(source, &[(code.to_string(), at.to_string(), Some(row))]);
        assert!(
            found[0].message.starts_with("a cast to `")
                && found[0].message.ends_with("cannot be checked at run time"),
            "{}",
            found[0].message
        );
        assert!(!found[0].help.is_empty() && !found[0].related.is_empty());
    }
    // The repair of a function's cast: the function itself, called.
    compiles(
        "function f(g: () => number): number {\n  return g();\n}\nfunction main(): number {\n  return f(() => 1);\n}\n",
    );
}
