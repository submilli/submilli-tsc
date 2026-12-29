//! The rules after the check of exceptions (PRF-012, `exception_rules`),
//! through the API: a thrown value of no `Error` class (row
//! `throw-error-only`, the operator's O-19) is rejected (STC0043) at the
//! value; a catch clause after one that catches every error, and a clause
//! of a class an earlier clause catches (the same class or a base of it),
//! are rejected (STC0042, row `typed-multi-catch`, O-96), each with the
//! repair and the earlier clause as a note; every order an error may reach
//! each clause of lowers. TypeScript accepts each rejected program but the
//! later clauses' (`tsc --strict`; the pin's grammar has one clause).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

const AFTER_EVERY_ERROR: &str = "remove the clause, or move it before the clause that catches every error: the clauses are tried in their order";
const REORDER: &str = "reorder the clauses so the more specific error class comes first";
const EVERY: &str = "unreachable `catch` clause: an earlier clause already catches every error";

const CLASSES: &str = "class HttpError extends Error { status = 404; }\nclass NotFound extends HttpError { path = \"/\"; }\nclass Gone extends NotFound { }\n";

/// A finding: the text it is at, its message, its help, and its note's
/// text and message.
type Found = (String, String, Vec<String>, Vec<(String, String)>);

fn text_at(source: &str, start: u32, end: u32) -> String {
    source[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()].to_string()
}

fn located(source: &str, diagnostics: &[Diagnostic]) -> Vec<Found> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            (
                text_at(source, diagnostic.span.start, diagnostic.span.end),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
                diagnostic
                    .notes
                    .iter()
                    .map(|(span, note)| (text_at(source, span.start, span.end), note.clone()))
                    .collect(),
            )
        })
        .collect()
}

/// The function `f` of `clauses`, after the classes.
fn program(clauses: &str) -> String {
    format!(
        "{CLASSES}function f(k: number): number {{\n  try {{\n    if (k > 0) throw new Gone(\"g\");\n    k = 0;\n  }} {clauses}\n  return k;\n}}\nfunction main(): number {{ return f(1); }}\n"
    )
}

fn findings(clauses: &str) -> (String, Vec<Found>) {
    let source = program(clauses);
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let found = located(&source, &diagnostics);
    (source, found)
}

fn finding(at: &str, message: &str, help: &str, earlier: &str, note: &str) -> Found {
    (
        at.to_string(),
        message.to_string(),
        vec![help.to_string()],
        vec![(earlier.to_string(), note.to_string())],
    )
}

#[test]
fn a_clause_after_one_that_catches_every_error_is_rejected() {
    // A clause of no annotation (an `Error`, row `catch-binding-error`),
    // of `Error`, of `unknown`, of no variable: each catches every error,
    // and the clause after it, of any form, is reached by none.
    for (first, earlier) in [
        ("catch (e)", "e"),
        ("catch (e: Error)", "Error"),
        ("catch (e: unknown)", "unknown"),
        ("catch ({ message })", "{ message }"),
        ("catch", "catch"),
    ] {
        for (later, at) in [
            ("catch (x: TypeError)", "TypeError"),
            ("catch (x)", "x"),
            ("catch", "catch"),
        ] {
            let (source, found) = findings(&format!("{first} {{ k = 1; }} {later} {{ k = 2; }}"));
            assert_eq!(
                found,
                [finding(
                    at,
                    EVERY,
                    AFTER_EVERY_ERROR,
                    earlier,
                    "every error is caught here"
                )],
                "{source}"
            );
        }
    }
    // Each clause after it is its own error, noted at the same clause.
    let (_, found) = findings(
        "catch (e) { k = 1; } catch (a: TypeError) { k = 2; } catch (b: RangeError) { k = 3; }",
    );
    assert_eq!(
        found,
        [
            finding(
                "TypeError",
                EVERY,
                AFTER_EVERY_ERROR,
                "e",
                "every error is caught here"
            ),
            finding(
                "RangeError",
                EVERY,
                AFTER_EVERY_ERROR,
                "e",
                "every error is caught here"
            ),
        ]
    );
}

#[test]
fn a_clause_of_a_class_an_earlier_clause_catches_is_rejected() {
    let (_, found) = findings("catch (e: HttpError) { k = 1; } catch (e: HttpError) { k = 2; }");
    assert_eq!(
        found,
        [finding(
            "HttpError",
            "duplicate `catch` clause for `HttpError`",
            "remove the clause: an earlier clause already catches `HttpError`",
            "HttpError",
            "previously caught here"
        )]
    );
    // A class derived from an earlier clause's, through any number of
    // bases, noted at the first earlier clause that catches it.
    let (_, found) = findings(
        "catch (e: RangeError) { k = 1; } catch (e: HttpError) { k = 2; } catch (e: NotFound) { k = 3; } catch (e: Gone) { k = 4; }",
    );
    assert_eq!(
        found,
        [
            finding(
                "NotFound",
                "unreachable `catch` clause: `NotFound` extends `HttpError`, which an earlier clause already catches",
                REORDER,
                "HttpError",
                "`HttpError` caught here"
            ),
            finding(
                "Gone",
                "unreachable `catch` clause: `Gone` extends `HttpError`, which an earlier clause already catches",
                REORDER,
                "HttpError",
                "`HttpError` caught here"
            ),
        ]
    );
    // Of two earlier clauses whose classes it derives from, the first is
    // noted, though the walk of its bases meets the nearer one too.
    let (_, found) = findings(
        "catch (e: NotFound) { k = 1; } catch (e: HttpError) { k = 2; } catch (e: Gone) { k = 3; }",
    );
    assert_eq!(
        found,
        [finding(
            "Gone",
            "unreachable `catch` clause: `Gone` extends `NotFound`, which an earlier clause already catches",
            REORDER,
            "NotFound",
            "`NotFound` caught here"
        )]
    );
    let (_, found) = findings(
        "catch (e: HttpError) { k = 1; } catch (e: RangeError) { k = 2; } catch (e: Gone) { k = 3; }",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].3.first().map(|note| note.1.as_str()),
        Some("`HttpError` caught here")
    );
    // A pattern's annotation is where it is reported.
    let (_, found) =
        findings("catch (e: TypeError) { k = 1; } catch ({ message }: TypeError) { k = 2; }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "TypeError");
}

#[test]
fn every_order_an_error_reaches_each_clause_of_lowers() {
    // Subclasses before their bases, unrelated classes in any order, a
    // catch-all last; nested `try`s; each lowers with no diagnostic.
    for clauses in [
        "catch (e: Gone) { k = 1; } catch (e: NotFound) { k = 2; } catch (e: HttpError) { k = 3; } catch (e) { k = 4; }",
        "catch (e: TypeError) { k = 1; } catch (e: RangeError) { k = 2; } catch (e: HttpError) { k = 3; }",
        "catch (e: RangeError) { k = 1; } catch (e: TypeError) { k = 2; } finally { }",
        "catch (e: NotFound) { try { k = 1; } catch (x: TypeError) { k = 2; } catch (x: HttpError) { k = 3; } } catch (e: HttpError) { k = 4; }",
        "catch (e: HttpError) { k = 1; } catch (e: Error) { k = 2; }",
        "catch (e: HttpError) { k = 1; } catch { k = 2; }",
    ] {
        let (source, found) = findings(clauses);
        assert_eq!(found, Vec::<Found>::new(), "{source}");
    }
}

#[test]
fn a_clause_the_checker_rejects_makes_no_later_clause_unreachable() {
    // An annotation of no `Error` class is the pin's TS1196 alone: its
    // clause binds the checker's error type, which the rule does not read
    // as catching anything; a clause after it is reached.
    let (_, found) = findings(
        "catch (e: string) { k = 1; } catch (e: TypeError) { k = 2; } catch (e) { k = 3; }",
    );
    let messages: Vec<&str> = found.iter().map(|found| found.1.as_str()).collect();
    assert_eq!(
        messages,
        ["Catch clause variable type annotation must be 'any' or 'unknown' if specified."]
    );
    // An annotation that names nothing is the pin's TS2304 alone, with or
    // without type arguments: its clause binds nothing either.
    for annotation in ["Missing", "Missing<number>"] {
        let (_, found) = findings(&format!(
            "catch (e: {annotation}) {{ k = 1; }} catch (e) {{ k = 2; }}"
        ));
        let messages: Vec<&str> = found.iter().map(|found| found.1.as_str()).collect();
        assert_eq!(messages, ["Cannot find name 'Missing'."], "{annotation}");
    }
    // A union of classes is TS1196 too.
    let (_, found) =
        findings("catch (e: TypeError | RangeError) { k = 1; } catch (e: TypeError) { k = 2; }");
    let messages: Vec<&str> = found.iter().map(|found| found.1.as_str()).collect();
    assert_eq!(
        messages,
        ["Catch clause variable type annotation must be 'any' or 'unknown' if specified."]
    );
}

/// The time and the diagnostics' count of checking and lowering `source`.
fn timed(source: &str) -> (std::time::Duration, usize) {
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    (started.elapsed(), diagnostics.len())
}

/// Asserts that `source`'s rule work is within a bound of `control`'s
/// time: the same classes, which the check and the lowering of a class
/// chain take superlinear time over themselves (I-713, D-799), with no
/// rule work. Returns `source`'s diagnostics' count.
fn within_control(source: &str, control: &str) -> usize {
    let (spent, found) = timed(source);
    let (control_spent, _) = timed(control);
    assert!(
        spent < control_spent * 2 + std::time::Duration::from_secs(1),
        "{spent:?} against {control_spent:?}"
    );
    found
}

#[test]
fn the_rule_runs_within_a_time_bound() {
    // The rule's work is a walk of each clause's base classes per `try`
    // (clauses times the class chain's depth), and each thrown value's
    // type decided once in the whole check, each class's descent from
    // `Error` once.
    let function = |classes: &str, order: &mut dyn Iterator<Item = usize>| {
        let mut source = classes.to_string();
        source.push_str("function f(): number {\n  try { return 0; }");
        for i in order {
            let _ = write!(source, " catch (e: C{i}) {{ return {i}; }}");
        }
        source.push_str("\n}\nfunction main(): number { return f(); }\n");
        source
    };
    let control = |classes: &str| {
        format!(
            "{classes}function f(): number {{\n  try {{ return 0; }} catch (e) {{ return 1; }}\n}}\nfunction main(): number {{ return f(); }}\n"
        )
    };
    // One `try` of many clauses of unrelated classes: each clause's walk
    // of its bases is its own class's and `Error`'s.
    let count = 3_000;
    let mut flat = String::new();
    for i in 0..count {
        let _ = writeln!(flat, "class C{i} extends Error {{ }}");
    }
    assert_eq!(
        within_control(&function(&flat, &mut (0..count)), &control(&flat)),
        0
    );
    // Clauses of a chain of classes, each deriving from the one before:
    // from the deepest up, each reached; from the base down, each after
    // the first unreachable. Each clause walks its class's whole ancestry
    // once, as the checker's `hasBaseType` of it does.
    let depth = 200;
    let mut chain = String::from("class C0 extends Error { }\n");
    for i in 1..depth {
        let _ = writeln!(chain, "class C{i} extends C{} {{ }}", i - 1);
    }
    assert_eq!(
        within_control(&function(&chain, &mut (0..depth).rev()), &control(&chain)),
        0
    );
    assert_eq!(
        within_control(&function(&chain, &mut (0..depth)), &control(&chain)),
        depth - 1
    );
    // Many throws of a union of a chain's classes: the union, and each
    // class of the chain, is decided once, not per throw, member and
    // base (which took seconds here).
    let (depth, throws) = (300, 2_000);
    let mut chain = String::from("class C0 extends Error { }\n");
    for i in 1..depth {
        let _ = writeln!(chain, "class C{i} extends C{} {{ }}", i - 1);
    }
    chain.push_str("type U = C0");
    for i in 1..depth {
        let _ = write!(chain, " | C{i}");
    }
    chain.push_str(";\n");
    let program = |thrown: &str| {
        let mut source = chain.clone();
        for i in 0..throws {
            let _ = writeln!(source, "function f{i}(u: U): void {{ throw {thrown}; }}");
        }
        source.push_str("function main(): number { return 0; }\n");
        source
    };
    assert_eq!(
        within_control(&program("u"), &program("new Error(\"x\")")),
        0
    );
}

const EXPECTED_ERROR_HELP: &str =
    "throw `new Error(\"...\")` or an instance of a class that `extends Error`";
const RETHROW_UNKNOWN_HELP: &str = "remove the `: unknown` annotation (an unannotated catch variable is an `Error`), or narrow the value with `if (e instanceof Error) throw e;`";
const ERROR_SHAPED_HELP: &str = "a value of an interface or an object type may be a plain object, which is no `Error` though it has `Error`'s members: throw `new Error(\"...\")` or an instance of a class that `extends Error`";

/// The findings of `body` as a function's, after the classes.
fn thrown(body: &str) -> Vec<Found> {
    let source = format!(
        "{CLASSES}interface Shaped {{ name: string; message: string }}\nclass Plain {{ }}\nclass Gen<T> {{ v?: T; }}\nfunction f<T, E extends HttpError, U extends Error | string>(k: number, t: T, e: E, u: U, s: Shaped, a: any): void {{\n  {body}\n}}\nfunction main(): number {{ return 0; }}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    located(&source, &diagnostics)
        .into_iter()
        .filter(|found| !found.1.starts_with("this compiler"))
        // The parameter `a: any` (and a body's `catch (x: any)`) writes the
        // type `any`, which row `any-ban` reports at its keyword
        // (`tests/any_rules.rs`); a read of `a` is TypeScript's `any`,
        // reported at its written type alone.
        .filter(|found| !(found.0 == "any" && found.1 == ANY_WRITTEN))
        .collect()
}

const ANY_WRITTEN: &str = "The type 'any' is excluded from this language profile.";

#[test]
fn a_thrown_value_of_no_error_class_is_rejected() {
    for (value, ty) in [
        ("\"s\"", "\"s\""),
        ("k", "number"),
        ("{ code: k }", "{ code: number; }"),
        ("undefined", "undefined"),
        ("null", "null"),
        ("t", "T"),
        ("u", "U"),
        ("k > 0 ? new TypeError(\"t\") : \"s\"", "\"s\" | TypeError"),
        // An instance of a class of no `Error` base, generic or not.
        ("new Plain()", "Plain"),
        ("new Gen<number>()", "Gen<number>"),
        ("k > 0 ? new Plain() : new Gone(\"g\")", "Gone | Plain"),
    ] {
        assert_eq!(
            thrown(&format!("throw {value};")),
            [(
                value.to_string(),
                format!("expected `Error`, got `{ty}`"),
                vec![EXPECTED_ERROR_HELP.to_string()],
                Vec::new()
            )],
            "{value}"
        );
    }
    // A value TypeScript assigns to `Error` by its members alone (an
    // interface's, an object type's): the help says why it is no `Error`.
    for (value, ty) in [
        ("s", "Shaped"),
        (
            "{ name: \"n\", message: \"m\" }",
            "{ name: string; message: string; }",
        ),
    ] {
        assert_eq!(
            thrown(&format!("throw {value};")),
            [(
                value.to_string(),
                format!("expected `Error`, got `{ty}`"),
                vec![ERROR_SHAPED_HELP.to_string()],
                Vec::new()
            )],
            "{value}"
        );
    }
    // A rethrow of a catch variable annotated `unknown`, in parentheses or
    // not: the help keeps the caught error. An `unknown` of no catch
    // clause, and a catch variable's value through another name, take the
    // plain help.
    for (annotation, value) in [("unknown", "x"), ("unknown", "(x)"), ("Unknown", "x")] {
        assert_eq!(
            thrown(&format!(
                "type Unknown = unknown;\n  try {{ }} catch (x: {annotation}) {{ throw {value}; }}"
            )),
            [(
                value.to_string(),
                "expected `Error`, got `unknown`".to_string(),
                vec![RETHROW_UNKNOWN_HELP.to_string()],
                Vec::new()
            )],
            "{value}"
        );
    }
    for body in [
        "const x: unknown = k; throw x;",
        "try { } catch (y: unknown) { const x = y; throw x; }",
        "try { } catch (x: any) { const y: unknown = x; throw y; }",
        "throw arguments;",
    ] {
        // (The `arguments` object is row `arguments`' error too, beside
        // this rule's: PRF-013.)
        let found: Vec<Found> = thrown(body)
            .into_iter()
            .filter(|(_, message, _, _)| {
                message != "The 'arguments' object is excluded from this language profile."
            })
            .collect();
        assert_eq!(found.len(), 1, "{body}");
        assert_eq!(found[0].2, [EXPECTED_ERROR_HELP.to_string()], "{body}");
    }
    // A rethrow of a catch variable annotated `unknown`; a type
    // parameter's value past a `typeof` test, whose type TypeScript keeps
    // `U` there (it narrows a type parameter's value where a constraint is
    // needed, not at a `throw`).
    assert_eq!(thrown("try { } catch (x: unknown) { throw x; }").len(), 1);
    assert_eq!(
        thrown("if (typeof u === \"string\") { return; } throw u;").len(),
        1
    );
}

#[test]
fn a_thrown_error_is_accepted() {
    // The global `Error`, a built-in subclass, a script's subclass at any
    // depth, a type parameter bounded by one, a union of them, an
    // intersection with one, a catch variable rethrown (an `Error`, row
    // `catch-binding-error`, or of its clause's class), `any` (the
    // lowering's refusal alone) and `never`.
    for value in [
        "new Error(\"e\")",
        "new TypeError(\"t\")",
        "new NotFound(\"n\")",
        "new Gone(\"g\")",
        "e",
        "k > 0 ? new RangeError(\"r\") : new Gone(\"g\")",
        "Object.assign(new HttpError(\"h\"), { code: 1 })",
        "a",
    ] {
        assert_eq!(
            thrown(&format!("throw {value};")),
            Vec::<Found>::new(),
            "{value}"
        );
    }
    for body in [
        "try { } catch (x) { throw x; }",
        "try { } catch (x: Error) { throw x; }",
        "try { } catch (x: NotFound) { throw x; } catch (x: HttpError) { throw x; }",
        "const n: never = k as never; throw n;",
    ] {
        assert_eq!(thrown(body), Vec::<Found>::new(), "{body}");
    }
}

#[test]
fn a_mixins_class_derived_from_error_is_an_error() {
    // A class whose base is a mixin's class over `Error`: its base type
    // is an intersection, one part of which derives from `Error`.
    let source = "function Mix<B extends new (...a: any[]) => object>(b: B) { return class extends b { m = 1; }; }\nclass ME extends Mix(Error) { }\nclass MP extends Mix(Object) { }\nfunction f(k: number): void {\n  if (k > 0) throw new ME(\"m\");\n  throw new MP();\n}\nfunction main(): number { return 0; }\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<(String, String)> = located(source, &diagnostics)
        .into_iter()
        .filter(|found| found.1.starts_with("expected `Error`"))
        .map(|found| (found.0, found.1))
        .collect();
    assert_eq!(
        found,
        [(
            "new MP()".to_string(),
            "expected `Error`, got `MP`".to_string()
        )]
    );
}

#[test]
fn a_suppression_directive_hides_no_rules_error() {
    // `// @ts-nocheck` skips no check in `submilli` mode (row
    // `suppression-directives`, PRF-002): the rules' errors stay, beside
    // the directive's warning.
    let body = "function f(k: number): number {\n  if (k > 0) throw 1;\n  try { return 0; } catch (e: TypeError) { return 1; } catch (e: TypeError) { return 2; }\n}\nfunction main(): number { return f(1); }\n";
    let rules = |source: &str| -> Vec<String> {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .filter(|message| {
                message.starts_with("expected `Error`") || message.starts_with("duplicate `catch`")
            })
            .collect()
    };
    assert_eq!(
        rules(body),
        [
            "expected `Error`, got `1`",
            "duplicate `catch` clause for `TypeError`"
        ]
    );
    let nocheck = format!("// @ts-nocheck\n{body}");
    assert_eq!(rules(&nocheck), rules(body));
    let (_, diagnostics) = typecheck_to_typed_ast(&nocheck, FILE);
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic.message
            == "Diagnostic suppression directive '@ts-nocheck' has no effect; fix the reported errors"),
        "{diagnostics:#?}"
    );
    // Nor does a `// @ts-ignore` hide them.
    let ignored = body.replace("  if (k > 0)", "  // @ts-ignore\n  if (k > 0)");
    assert_eq!(rules(&ignored), rules(body));
}

#[test]
fn a_global_scope_of_no_error_class_has_no_rules_error() {
    // A caller's prelude whose `Error` is gone: the checker keeps the
    // pin's `unknown` catch variable, and the rules report nothing (as no
    // value is an `Error` they could ask for).
    use submilli_front_end::{FrontEnd, PackageDeclaration, ScriptRequest};
    let [prelude, host, stdlib] = common::runtime_groups();
    let mut value = serde_json::to_value(&prelude[0]).unwrap();
    value["types"].as_object_mut().unwrap().remove("Error");
    let prelude: Vec<PackageDeclaration> = vec![serde_json::from_value(value).unwrap()];
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let source = "class Mine { }\nfunction f(k: number): number {\n  if (k > 0) throw 1;\n  try { return 0; } catch (e) { return e.message.length; }\n}\nfunction g(): number {\n  try { return 0; } catch (e: Mine) { return 1; } catch (e: Mine) { return 2; }\n}\nfunction main(): number { return f(1) + g(); }\n";
    let messages: Vec<String> = submilli_tsc::TscFrontEnd
        .parse_script(source.to_string(), FILE)
        .check(&request)
        .unwrap()
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert!(
        messages
            .iter()
            .all(|message| !message.starts_with("expected `Error`")),
        "{messages:?}"
    );
    assert!(
        messages.contains(&"'e' is of type 'unknown'.".to_string()),
        "{messages:?}"
    );
    // A class annotation is the pin's TS1196 (no `Error` class to derive
    // from), and no clause is the rule's.
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("Catch clause variable type annotation")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .all(|message| !message.starts_with("duplicate `catch`")),
        "{messages:?}"
    );
}

#[test]
fn a_clause_of_a_mixins_class_derives_through_the_mixins_base() {
    // A class whose base is a mixin's class over an earlier clause's
    // class: its base type is an intersection, one part of which is that
    // class. After it, unreachable; before it, each reached.
    let program = |clauses: &str| {
        format!(
            "class HttpError extends Error {{ status = 404; }}\nfunction Mix<B extends new (...a: any[]) => object>(b: B) {{ return class extends b {{ m = 1; }}; }}\nclass MH extends Mix(HttpError) {{ }}\nfunction f(k: number): number {{\n  try {{ if (k > 0) throw new MH(\"m\"); return 0; }} {clauses}\n}}\nfunction main(): number {{ return f(1); }}\n"
        )
    };
    let clause_findings = |clauses: &str| -> Vec<Found> {
        let source = program(clauses);
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        located(&source, &diagnostics)
            .into_iter()
            .filter(|found| found.1.contains("`catch` clause"))
            .collect()
    };
    assert_eq!(
        clause_findings("catch (e: HttpError) { return 1; } catch (e: MH) { return 2; }"),
        [finding(
            "MH",
            "unreachable `catch` clause: `MH` extends `HttpError`, which an earlier clause already catches",
            REORDER,
            "HttpError",
            "`HttpError` caught here"
        )]
    );
    assert_eq!(
        clause_findings("catch (e: MH) { return 2; } catch (e: HttpError) { return 1; }"),
        Vec::<Found>::new()
    );
}

/// `inner` in an outer `try` whose clause reads `x`, `string | number` and
/// a string before the `try`, as a string's length.
fn nested(classes: &str, inner: &str) -> Vec<(String, String)> {
    let source = format!(
        "{classes}function f(k: number): number {{\n  let x: string | number = \"a\";\n  try {{\n    {inner}\n  }} catch (e) {{\n    return x.length;\n  }}\n  return 0;\n}}\nfunction main(): number {{ return f(1); }}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    located(&source, &diagnostics)
        .into_iter()
        .map(|(at, message, ..)| (at, message))
        .collect()
}

const WRITES: &str = "x = 1; throw new Error(\"b\");";

#[test]
fn an_error_no_clause_catches_carries_the_writes_before_it_to_the_outer_clause() {
    // Row `nested-try-rethrow-flow` (O-196, PRF-009): a typed clause lets an
    // error of another class out, so the outer clause sees the writes of the
    // inner `try`.
    let number = (
        "length".to_string(),
        "Property 'length' does not exist on type 'string | number'.".to_string(),
    );
    let own = "class Own extends Error { }\n";
    for clauses in [
        "catch (e: RangeError) { x = \"c\"; }",
        "catch (e: RangeError) { x = \"c\"; } catch (e: TypeError) { x = \"d\"; }",
        "catch (e: Own) { x = \"c\"; }",
        "catch ({ message }: Own) { x = message; }",
    ] {
        assert_eq!(
            nested(own, &format!("try {{ {WRITES} }} {clauses}")),
            std::slice::from_ref(&number),
            "{clauses}"
        );
    }
    // Two levels of it, and one inside a clause.
    assert_eq!(
        nested(
            "",
            &format!(
                "try {{ try {{ {WRITES} }} catch (e: RangeError) {{ x = \"c\"; }} }} catch (e: TypeError) {{ x = \"d\"; }}"
            )
        ),
        std::slice::from_ref(&number)
    );
    // A class of the program's named `Error` catches its own alone.
    assert_eq!(
        nested(
            "class Error extends RangeError { }\n",
            "try { x = 1; throw new RangeError(\"b\"); } catch (e: Error) { x = \"c\"; }"
        ),
        std::slice::from_ref(&number)
    );
    // An alias, of the name `Error` too, is what it names.
    for (declared, annotation) in [
        ("type Error = RangeError;\n", "Error"),
        ("export type Error = RangeError;\n", "Error"),
        ("type Error<T> = RangeError;\n", "Error<1>"),
        ("type R = RangeError;\ntype S = (R);\n", "S"),
        ("", "(RangeError)"),
    ] {
        assert_eq!(
            nested(
                declared,
                &format!("try {{ {WRITES} }} catch (e: {annotation}) {{ x = \"c\"; }}")
            ),
            std::slice::from_ref(&number),
            "{declared}{annotation}"
        );
    }
}

#[test]
fn many_clauses_of_a_chain_of_aliases_are_bound_in_bounded_time() {
    let started = std::time::Instant::now();
    let aliases: Vec<String> = (1..3_000)
        .map(|index| format!("type A{index} = A{};\n", index - 1))
        .collect();
    let declared = format!("type A0 = unknown;\n{}", aliases.concat());
    let clauses = "try { x = \"b\"; } catch (e: A2999) { x = \"c\"; }\n".repeat(3_000);
    nested(&declared, &clauses);
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn clauses_that_catch_every_error_keep_typescripts_flow() {
    for clauses in [
        "catch { x = \"c\"; }",
        "catch (e) { x = \"c\"; }",
        "catch (e: Error) { x = \"c\"; }",
        "catch (e: unknown) { x = \"c\"; }",
        "catch (e: RangeError) { x = \"c\"; } catch (e) { x = \"d\"; }",
        // An explicit rethrow is TypeScript's own hole, kept (O-196).
        "catch (e) { if (k > 0) throw e; }",
    ] {
        assert_eq!(
            nested("", &format!("try {{ {WRITES} }} {clauses}")),
            [],
            "{clauses}"
        );
    }
    // Through parentheses and aliases.
    for (declared, annotation) in [
        ("", "(unknown)"),
        ("", "(Error)"),
        ("type U = unknown;\n", "U"),
        ("type U = (Error);\ntype V = U;\n", "V"),
    ] {
        assert_eq!(
            nested(
                declared,
                &format!("try {{ {WRITES} }} catch (e: {annotation}) {{ x = \"c\"; }}")
            ),
            [],
            "{declared}{annotation}"
        );
    }
    // What the inner `try` leaves as it was keeps its narrowing, and so
    // does the code after it.
    assert_eq!(
        nested(
            "",
            "try { throw new Error(\"b\"); } catch (e: RangeError) { x = \"c\"; }\n    k = x.length;"
        ),
        []
    );
}
