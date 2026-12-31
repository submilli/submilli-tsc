//! The refusals of a type an error made in part (INT-105, I-524): in a
//! program with errors, a refusal is the error's only where the refused
//! type is refused for the parts the error made; a part of its own refused
//! for itself (a `symbol`, a class's value) keeps it refused once the error
//! is fixed, and a construct whose header an error covers still reports the
//! refusals of its own beside or under it. A written `any` is no such part
//! since PRF-015: row `any-ban`'s error at the keyword (STC0065) roots the
//! type, and its uses are covered (D-880). Each
//! case is a program with an error and its fixed form: the first refuses
//! what the second refuses, at the same places (the refused type's text
//! may differ: the error's `any` stands where the fixed program has its
//! type), beside the error.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";
const NOT_FOUND: &str = "Cannot find name 'nope'.";
const NOPE_TYPE: &str = "Cannot find name 'Nope'.";
/// Row `any-ban`'s error at a written `any` (STC0065, PRF-015).
const BANNED: &str = "The type 'any' is excluded from this language profile.";
/// Row `any-ban`'s error at an expression TypeScript types `any` with no
/// error of its own (STC0065, PRF-015).
const MADE_ANY: &str =
    "TypeScript types this expression 'any', whose 'any' is excluded from this language profile.";
/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn is_refusal(message: &str) -> bool {
    message.starts_with("this compiler cannot lower")
}

/// The places (source texts) of the refusals of `found`, sorted.
fn refused_at(found: &[(String, String)]) -> Vec<String> {
    let mut places: Vec<String> = found
        .iter()
        .filter(|(_, message)| is_refusal(message))
        .map(|(text, _)| text.clone())
        .collect();
    places.sort();
    places
}

/// Asserts that `source` gives the error `error` (at `at`) and refuses at
/// the places `fixed` (of no error) refuses at, where `fixed` writes the
/// same text there (`replace` maps the fixed program's texts to the
/// erroneous one's).
fn refuses_as_fixed(source: &str, fixed: &str, (at, error): (&str, &str), replace: (&str, &str)) {
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|(text, message)| text == at && message == error),
        "{source}\n{found:#?}"
    );
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
    let fixed_found = located(fixed);
    assert!(
        fixed_found.iter().all(|(_, message)| is_refusal(message)),
        "{fixed}\n{fixed_found:#?}"
    );
    let mut expected: Vec<String> = refused_at(&fixed_found)
        .into_iter()
        .map(|text| text.replace(replace.1, replace.0))
        .collect();
    expected.sort();
    assert_eq!(
        refused_at(&found),
        expected,
        "{source}\n{found:#?}\n{fixed}\n{fixed_found:#?}"
    );
}

/// Asserts that `source` gives the error `error` (at `at`), that it and
/// `fixed` (of no other error) each report row `any-ban`'s error at
/// `banned` written `any`s (STC0065, PRF-015), and that both refuse at the
/// same places.
fn refuses_as_fixed_banned(source: &str, fixed: &str, (at, error): (&str, &str), banned: usize) {
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|(text, message)| text == at && message == error),
        "{source}\n{found:#?}"
    );
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
    let fixed_found = located(fixed);
    let is_banned = |(text, message): &&(String, String)| text == "any" && message == BANNED;
    assert!(
        fixed_found
            .iter()
            .all(|diagnostic| is_refusal(&diagnostic.1) || is_banned(&diagnostic)),
        "{fixed}\n{fixed_found:#?}"
    );
    for (program, diagnostics) in [(source, &found), (fixed, &fixed_found)] {
        assert_eq!(
            diagnostics.iter().filter(is_banned).count(),
            banned,
            "{program}\n{diagnostics:#?}"
        );
    }
    assert_eq!(
        refused_at(&found),
        refused_at(&fixed_found),
        "{source}\n{found:#?}\n{fixed}\n{fixed_found:#?}"
    );
}

/// [`refuses_as_fixed`] of the forms `program` makes of an `f` of an
/// implicit `any` (`(x) => x`, TS7006) and of its fixed form.
fn through_implicit_any(program: &str) {
    let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
    let fixed = format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n");
    refuses_as_fixed(&source, &fixed, ("x", IMPLICIT_ANY), ("", ""));
}

/// [`refuses_as_fixed`] of `program` with `nope` (TS2304) and with it
/// declared (`const nope = 1`).
fn through_unresolved_name(program: &str) {
    let source = format!("{program}\nfunction main(): void {{}}\n");
    let fixed = format!("const nope = 1;\n{program}\nfunction main(): void {{}}\n");
    refuses_as_fixed(&source, &fixed, ("nope", NOT_FOUND), ("", ""));
}

/// [`refuses_as_fixed`] of `program` with a type `Nope` (TS2304) and with
/// `{ a: 1 }` in its place.
fn through_unresolved_type(program: &str) {
    let source = format!("{program}\nfunction main(): void {{}}\n");
    let fixed = format!(
        "{}\nfunction main(): void {{}}\n",
        program.replace("Nope", "{ a: 1 }")
    );
    refuses_as_fixed(&source, &fixed, ("Nope", NOPE_TYPE), ("Nope", "{ a: 1 }"));
}

/// Asserts that `source`, with an error, refuses nothing.
fn refuses_nothing(source: &str) {
    let found = located(source);
    assert!(
        found.iter().any(|(_, message)| !is_refusal(message)),
        "{source}\n{found:#?}"
    );
    assert!(refused_at(&found).is_empty(), "{source}\n{found:#?}");
}

// ---------------------------------------------------------------------
// A part of its own beside the error's `any`
// ---------------------------------------------------------------------

#[test]
fn an_evolving_variables_part_of_its_own_keeps_its_reads_refused() {
    // The error's `any` absorbs the part of its own (`any | symbol` is
    // `any`): the walk's parts decide, a push's or an assignment's value,
    // a closure's result, a class's value.
    for program in [
        "const a = [];\na.push(f(1));\na.push(1 as unknown as symbol);\nconst o = { a };",
        "let v;\nv = (y = f(1)) => 1 as unknown as symbol;\nconst o = { v };",
        "let v;\nv = class { constructor(p = f(1)) {} };\nconst o = { v };",
        "let v;\nv = f(1);\nv = 1 as unknown as symbol;\nconst o = [v];",
    ] {
        through_implicit_any(program);
    }
    // (A written `any` is no part of its own since PRF-015: row `any-ban`'s
    // STC0065 at the keyword roots it, and the read is covered, refused in
    // neither program, D-880.)
    let program = "let v;\nv = f(1);\nv = { a: 1 as any };\nconst o = { v };";
    refuses_as_fixed_banned(
        &format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n"),
        &format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n"),
        ("x", IMPLICIT_ANY),
        1,
    );
}

#[test]
fn a_values_part_of_its_own_keeps_what_reads_it_refused() {
    // A closure's result beside a parameter the error typed, a branch of a
    // conditional, an array literal's element, a function's other return
    // (of a condition that is not `true`, under which the other return is
    // unreachable code, TS7027, INT-008).
    for program in [
        "const v = (y = f(1)) => 1 as unknown as symbol;\nconst o = { v };",
        "const c = (y = f(1)) => {\n  return 1 as unknown as symbol;\n};\nconst o = [c];",
        "const c = true;\nconst x = c ? f(1) : 1 as unknown as symbol;\nconst o = [x];",
        "const o = [f(1), 1 as unknown as symbol];",
        "let c = true;\nfunction g() {\n  if (c) {\n    return f(1);\n  }\n  return 1 as unknown as symbol;\n}\nconst o = [g];",
        "const x = f(1) || (1 as unknown as symbol);\nconst o = [x];",
    ] {
        through_implicit_any(program);
    }
}

#[test]
fn a_part_the_error_made_alone_is_covered() {
    // The same forms of parts that lower: the error's alone.
    for program in [
        "const a = [];\na.push(f(1));\na.push(1);\nconst o = { a };",
        "let v;\nv = (y = f(1)) => 1;\nconst o = { v };",
        "const c = true;\nconst x = c ? f(1) : null;\nconst o = [x];",
        "const o = [f(1), 2];",
        "let c = true;\nfunction g() {\n  if (c) {\n    return f(1);\n  }\n  return 2;\n}\nconst o = [g];",
    ] {
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        let mut expected = refused_at(&located(&format!(
            "const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n"
        )));
        expected.sort();
        // (The fixed forms refuse what an evolving array's `[]` is, alone.)
        assert_eq!(refused_at(&found), expected, "{source}\n{found:#?}");
    }
}

#[test]
fn an_alias_type_literal_beside_a_tainted_typeof_is_refused_for_its_own_part() {
    through_implicit_any(
        "const v = f(1);\ntype A = { a: typeof v; s: symbol };\nfunction h(x: A) {}",
    );
}

#[test]
fn a_written_any_is_a_part_of_its_own() {
    // A method's written result beside a constraint's error; an alias's
    // `any` beside its own grammar error (TS1047). (Since PRF-015 a written
    // `any` is row `any-ban`'s STC0065 at the keyword, whose error roots
    // the type, and its uses are covered (D-880, which deletes D-618's
    // mark of it as a part refused for itself): no refusal, beside the
    // error as in the fixed program.)
    refuses_as_fixed_banned(
        "const o = { m<T extends Nope>(): any { return 1; } };\nconst r = o.m();\nconst x = [r];\nfunction main(): void {}\n",
        "const o = { m<T extends number>(): any { return 1; } };\nconst r = o.m();\nconst x = [r];\nfunction main(): void {}\n",
        ("Nope", NOPE_TYPE),
        1,
    );
    let found = located(
        "const o = { m<T extends number>(): any { return 1; } };\nconst r = o.m();\nconst x = [r];\nfunction main(): void {}\n",
    );
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    let found = located("type F = (...args?: any[]) => void;\nfunction main(): void {}\n");
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    assert!(
        found
            .iter()
            .any(|(text, message)| text == "any" && message == BANNED),
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// A covered header that still reports what is of its own
// ---------------------------------------------------------------------

#[test]
fn a_covered_header_still_reports_the_refusals_of_its_own() {
    // A function whose result the error made: its body's refusal; a
    // closure whose parameter the error made: its result's.
    through_implicit_any("function g() {\n  const a = [];\n  return f(1);\n}");
    through_implicit_any("const c = (y = f(1)) => 1 as unknown as symbol;\nc();");
    // A parameter's type node of an error, a gate's error in a default.
    refuses_as_fixed(
        "((x: Nope) => 1 as unknown as symbol)(1);\nfunction main(): void {}\n",
        "((x: number) => 1 as unknown as symbol)(1);\nfunction main(): void {}\n",
        ("Nope", NOPE_TYPE),
        ("Nope", "number"),
    );
    let found = located(
        "function k(x = Symbol) {\n  return 1 as unknown as symbol;\n}\nfunction main(): void {}\n",
    );
    assert_eq!(refused_at(&found), vec!["k".to_string()], "{found:#?}");
}

#[test]
fn a_covered_header_of_parts_the_error_made_alone_reports_nothing() {
    refuses_nothing(
        "const f = (x) => x;\nfunction g() {\n  const a = 1;\n  return f(1);\n}\nconst c = (y = f(1)) => 1;\nc();\nfunction main(): void {}\n",
    );
}

// ---------------------------------------------------------------------
// The walk's marks
// ---------------------------------------------------------------------

#[test]
fn an_object_rest_targets_error_type_is_no_errors() {
    // `getAssignedType` has no case for an object rest's target: TypeScript
    // types the pattern `any`, row `any-ban`'s error there (PRF-015),
    // which roots the read of `v` (I-761), with or without another error.
    for source in [
        "const f = (x) => x;\nlet v;\n({ ...v } = { a: f(1) });\nconst o = { v };\nfunction main(): void {}\n",
        "let v;\n({ ...v } = { a: 1 });\nconst o = { v };\nfunction main(): void {}\n",
    ] {
        let found = located(source);
        assert!(
            found.contains(&("{ ...v }".to_string(), MADE_ANY.to_string())),
            "{found:#?}"
        );
        assert_eq!(refused_at(&found), Vec::<String>::new(), "{found:#?}");
    }
}

#[test]
fn a_method_read_as_a_value_before_the_push_is_refused() {
    through_implicit_any(
        "function foo(x: unknown): void {}\nconst a = [];\nfoo(a.push);\na.push(f(1));",
    );
}

#[test]
fn a_returned_conditionals_condition_decides_nothing_of_its_function() {
    through_implicit_any(
        "function g() {\n  return [f(1)].length > 0 ? 1 as unknown as symbol : 2;\n}\nconst o = { g };",
    );
}

#[test]
fn an_error_in_a_type_node_makes_the_type_written_there() {
    // A predicate of no parameter (TS1225) read through an evolving
    // variable or array; a `for…of` of a `keyof Nope`; a cast's type in an
    // unannotated value; narrowing by such a predicate.
    for (source, error) in [
        (
            "function k(x: unknown): y is string {\n  return true;\n}\nlet v;\nv = k;\nconst o = { v };\nfunction main(): void {}\n",
            "Cannot find parameter 'y'.",
        ),
        (
            "function k(x: unknown): y is string {\n  return true;\n}\nconst a = [];\na.push(k);\nconst o = { a };\nfunction main(): void {}\n",
            "Cannot find parameter 'y'.",
        ),
        (
            "function ks(): (keyof Nope)[] {\n  return [];\n}\nlet e;\nfor (e of ks()) {}\nconst o = [e];\nfunction main(): void {}\n",
            NOPE_TYPE,
        ),
        (
            "const i = { p: \"a\" as keyof Nope };\nconst o = { i };\nfunction main(): void {}\n",
            NOPE_TYPE,
        ),
        (
            "function isK(u: unknown): u is keyof Nope {\n  return true;\n}\nfunction t(u: unknown) {\n  if (isK(u)) {\n    const o = [u];\n  }\n  const q = isK(u) ? [u] : [];\n}\nfunction main(): void {}\n",
            NOPE_TYPE,
        ),
    ] {
        let found = located(source);
        assert!(
            found.iter().any(|(_, message)| message == error),
            "{source}\n{found:#?}"
        );
        assert!(refused_at(&found).is_empty(), "{source}\n{found:#?}");
    }
}

#[test]
fn an_error_in_a_type_node_covers_the_parts_it_makes_alone() {
    // A mapped type's template beside a constraint of an error.
    through_unresolved_type("type M = { [P in keyof Nope]: symbol };");
}

#[test]
fn a_casts_conversion_error_leaves_its_type_its_own() {
    // TS2352 at `"a" as symbol`: the cast's type, refused as `"a" as
    // unknown as symbol` is.
    let found = located("const c = \"a\" as symbol;\nfunction main(): void {}\n");
    assert_eq!(
        refused_at(&found),
        vec!["\"a\" as symbol".to_string()],
        "{found:#?}"
    );
    // One that lowers is a placeholder.
    refuses_nothing("const c = \"a\" as number;\nfunction main(): void {}\n");
}

#[test]
fn an_error_type_under_a_directive_is_its_error_beside_an_unrelated_one() {
    // A name not found under `@ts-ignore` is the pin's error, which a
    // directive does not hide (row `suppression-directives`) and which
    // covers it, beside an unrelated error, with the directive's warning:
    // no refusal.
    let found =
        located("const f = (x) => x;\n// @ts-ignore\nconst y = nope;\nfunction main(): void {}\n");
    assert_eq!(
        found,
        [
            ("x".to_string(), IMPLICIT_ANY.to_string()),
            ("nope".to_string(), NOT_FOUND.to_string()),
            ("// @ts-ignore".to_string(), WARNING.to_string()),
        ]
    );
    // The parser's missing node is its error's.
    let found = located("throw\na;\nfunction main(): number {\n  return 0;\n}\n");
    assert!(refused_at(&found).is_empty(), "{found:#?}");
}

#[test]
fn an_inferring_calls_argument_error_covers_only_what_it_makes() {
    // Of a result that holds no type parameter, or an error outside what
    // decides the argument's type, nothing; of a `keyof T`, the call's.
    through_unresolved_name(
        "function h<T>(x: T): symbol[] {\n  return [];\n}\nconst o = { r: h(nope) };",
    );
    through_unresolved_name(
        "function h<T>(x: T): T {\n  return x;\n}\nconst o = { r: h(() => {\n  nope;\n  return 1 as unknown as symbol;\n}) };",
    );
    refuses_nothing(
        "function g<T>(x: T): (keyof T)[] {\n  return [];\n}\nconst o = { r: g(nope) };\nfunction main(): void {}\n",
    );
}

// ---------------------------------------------------------------------
// Writes whose value is dropped
// ---------------------------------------------------------------------

#[test]
fn a_dropped_logical_assignment_of_an_evolving_variable_is_its_statement() {
    for source in [
        "let v;\nv ??= 1, v ??= 2;\nfunction main(): void {}\n",
        "let v;\n(v ??= 1);\nvoid (v ??= 2);\nfunction main(): void {}\n",
        "let v;\nfor (v ??= 1; false; v ??= 2) {}\nfunction main(): void {}\n",
        "let v;\nconst r = (v ??= 1, 2);\nfunction main(): void {}\n",
        "let v;\nvoid (v ||= 1, v &&= 2);\nfunction main(): void {}\n",
    ] {
        let found = located(source);
        assert!(found.is_empty(), "{source}\n{found:#?}");
    }
    // A value used is TypeScript's `any` (its target read at the declared
    // evolving type), with no error of its own: row `any-ban`'s STC0065
    // (PRF-015, D-880), which covers the lowering's refusal of it.
    let found = located("let v;\nconst r = (1, v ??= 2);\nfunction main(): void {}\n");
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    assert!(
        found.contains(&("v ??= 2".to_string(), MADE_ANY.to_string())),
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn the_parts_and_guards_are_found_in_bounded_time() {
    // Many parts of their own, nested branches and guards: linear in the
    // script.
    let count = 4000;
    let mut source = String::from("const f = (x) => x;\nconst c = true;\nlet v;\n");
    for index in 0..count {
        writeln!(
            source,
            "v = c ? f({index}) : (c ? {index} : 1 as unknown as symbol);"
        )
        .unwrap();
    }
    source.push_str("const o = [v];\n");
    // Guards nested deep, each around every read, and many in a row.
    source.push_str("function isK(u: unknown): u is keyof Nope {\n  return true;\n}\nfunction t(u: unknown) {\n");
    for _ in 0..300 {
        source.push_str("  if (isK(u)) {\n");
    }
    for _ in 0..count {
        source.push_str("    [u, u];\n");
    }
    for _ in 0..300 {
        source.push_str("  }\n");
    }
    source.push_str("}\n");
    for function in 0..40 {
        writeln!(source, "function t{function}(u: unknown) {{").unwrap();
        for _ in 0..100 {
            source.push_str("  if (isK(u)) {\n    [u];\n  }\n");
        }
        source.push_str("}\n");
    }
    source.push_str("function main(): void {}\n");
    let started = Instant::now();
    let found = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(
        refused_at(&found).contains(&"[v]".to_string()),
        "{found:#?}"
    );
}

#[test]
fn the_marks_negative_forms_keep_the_bases_covers_and_refusals() {
    let _trusted = common::trusting_guards();
    // A conditional whose branch the error made is covered, whatever its
    // condition holds.
    refuses_nothing(
        "const f = (x) => x;\nfunction g() {\n  return [f(1)].length > 0 ? f(1) : 2;\n}\nconst o = { g };\nfunction main(): void {}\n",
    );
    // A predicate of no error narrows to a type of its own: refused beside
    // an unrelated error.
    through_implicit_any(
        "function isS(u: unknown): u is symbol {\n  return true;\n}\nfunction t(u: unknown) {\n  if (isS(u)) {\n    const o = [u];\n  }\n}",
    );
    // A part of a type parameter's type is asked nothing (its scope is the
    // function's): the error's cover stays, as at the base.
    refuses_nothing(
        "const f = (x) => x;\nfunction g<T>(t: T) {\n  const a = [f(1), t];\n  return 1;\n}\nfunction main(): void {}\n",
    );
    // An error-typed read of a declaration that is no evolving variable is
    // its error's.
    refuses_nothing(
        "function h(): Nope {\n  return 1;\n}\nconst y = h();\nconst o = [y];\nfunction main(): void {}\n",
    );
}

// ---------------------------------------------------------------------
// Review round 1 (D-618)
// ---------------------------------------------------------------------

#[test]
fn a_written_any_an_operator_makes_nothing_of_is_no_part_of_its_own() {
    let _trusted = common::trusting_guards();
    // A conditional's check type, a generic's argument, a predicate's
    // operand: the type the part has holds no `any`. (The written `any` is
    // row `any-ban`'s STC0065 at the keyword in both programs, PRF-015.)
    for program in [
        "const v = [f(1), 1 as unknown as (any extends 1 ? number : number)];\nconst o = { v };",
        "const v = [f(1), 1 as unknown as ReturnType<(x: any) => number>];\nconst o = { v };",
        "function k(x: unknown): x is (any extends 1 ? number : number) {\n  return true;\n}\nconst v = [f(1), k];\nconst o = { v };",
    ] {
        refuses_as_fixed_banned(
            &format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n"),
            &format!("const f = (x: number) => x;\n{program}\nfunction main(): void {{}}\n"),
            ("x", IMPLICIT_ANY),
            1,
        );
    }
    through_implicit_any("const t = [f(1), \"a\"] as const;\nconst o = { t };");
}

#[test]
fn a_casts_operand_decides_nothing_of_the_type_it_writes() {
    through_implicit_any("let v = f(1) as number | symbol;\nconst o = { v };");
}

#[test]
fn a_predicate_whose_type_no_error_decides_narrows_to_its_own() {
    let _trusted = common::trusting_guards();
    // The error in another parameter of the predicate's function.
    refuses_as_fixed(
        "function isS(u: unknown, n: Nope): u is symbol {\n  return true;\n}\nconst u: unknown = 1;\nif (isS(u, 1)) {\n  const o = [u];\n}\nfunction main(): void {}\n",
        "function isS(u: unknown, n: number): u is symbol {\n  return true;\n}\nconst u: unknown = 1;\nif (isS(u, 1)) {\n  const o = [u];\n}\nfunction main(): void {}\n",
        ("Nope", NOPE_TYPE),
        ("Nope", "number"),
    );
}

#[test]
fn a_predicate_of_a_gates_error_narrows_to_a_type_its_error_makes() {
    // `Function`, which the gate rejects, is the root of what the narrowed
    // read is refused for: one root.
    let found = located(
        "function isFunction(value: unknown): value is Function {\n  return typeof value === \"function\";\n}\nfunction f(x: unknown) {\n  if (isFunction(x)) {\n    return x;\n  }\n  return 1;\n}\nfunction main(): void {}\n",
    );
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    assert!(
        found
            .iter()
            .any(|(text, message)| text == "Function" && message.contains("not available")),
        "{found:#?}"
    );
    // A predicate of no error: the function's refusal stays beside an
    // unrelated one.
    let found = located(
        "const g = (y) => y;\nfunction isS(value: unknown): value is symbol {\n  return true;\n}\nfunction f(x: unknown) {\n  if (isS(x)) {\n    return x;\n  }\n  return 1;\n}\nfunction main(): void {}\n",
    );
    assert!(refused_at(&found).contains(&"f".to_string()), "{found:#?}");
}

#[test]
fn an_aliases_own_error_makes_no_use_of_it_the_errors() {
    // A mixin's base of a constructor alias of an error of its own: the
    // class's base is refused as in the fixed program. (`E`'s constructor
    // takes the alias's rest: one of fixed parameters is row
    // `rest-and-overrides`' error, O-35, D-918.)
    let found = located(
        "type Ctor = new (...args?: any[]) => {};\nfunction Mixin<T extends Ctor>(Base: T) {\n  return class extends Base {};\n}\nclass E {\n  constructor(...args: any[]) {}\n}\nclass X extends Mixin(E) {}\nfunction main(): void {}\n",
    );
    assert!(
        refused_at(&found).contains(&"Mixin(E)".to_string()),
        "{found:#?}"
    );
}

#[test]
fn an_error_type_on_a_line_under_a_directive_is_the_pins_error() {
    // A member, a call, a `new` of a name not found or of no member: the
    // pin's error, which a directive does not hide (row
    // `suppression-directives`) and which covers the construct, beside an
    // unrelated error, with the directive's warning: no refusal.
    for (line, at, error) in [
        ("const y = nope.foo;", "nope", NOT_FOUND),
        ("nope();", "nope", NOT_FOUND),
        ("const y = new Nope();", "Nope", NOPE_TYPE),
        (
            "const o = { a: 1 };\n// @ts-ignore\nconst y = o.nope;",
            "nope",
            "Property 'nope' does not exist on type '{ a: number; }'.",
        ),
    ] {
        let directive = if line.contains("@ts-ignore") {
            ""
        } else {
            "// @ts-ignore\n"
        };
        let source =
            format!("{directive}{line}\nconst f = (x) => x;\nfunction main(): void {{}}\n");
        assert_eq!(
            located(&source),
            [
                (at.to_string(), error.to_string()),
                ("x".to_string(), IMPLICIT_ANY.to_string()),
                ("// @ts-ignore".to_string(), WARNING.to_string()),
            ],
            "{source}"
        );
    }
}

#[test]
fn a_member_of_an_object_rest_target_is_the_patterns_any() {
    let found = located(
        "const f = (x) => x;\nlet v;\n({ ...v } = { a: 1 });\nconst n: number = v.a;\nfunction main(): void {}\n",
    );
    // (Row `any-ban`'s error at the pattern roots the read, I-761.)
    assert_eq!(refused_at(&found), Vec::<String>::new(), "{found:#?}");
    assert!(
        found.contains(&("{ ...v }".to_string(), MADE_ANY.to_string())),
        "{found:#?}"
    );
}

#[test]
fn a_function_body_walked_after_a_covered_result_is_reported_once() {
    for (body, construct) in [
        ("class C {}", "class C {}"),
        ("import.meta;", "import.meta"),
    ] {
        let source = format!(
            "const f = (x) => x;\nfunction g() {{\n  {body}\n  return f(1);\n}}\ng();\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(
            refused_at(&found)
                .iter()
                .filter(|text| text.as_str() == construct)
                .count(),
            1,
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn literals_and_types_of_many_parts_are_split_in_bounded_time() {
    let elements = vec!["0"; 100_000].join(", ");
    let members: Vec<String> = (0..20_000).map(|index| index.to_string()).collect();
    for source in [
        format!("let e: Nope;\nconst a = [{elements}];\nfunction main(): void {{}}\n"),
        format!(
            "let e: Nope;\nlet x: {};\nfunction main(): void {{}}\n",
            members.join(" | ")
        ),
        format!(
            "let e: Nope;\nlet x: [{}];\nfunction main(): void {{}}\n",
            members.join(", ")
        ),
        format!(
            "let e: Nope;\nfunction g() {{\n  return [{elements}];\n}}\nfunction main(): void {{}}\n"
        ),
    ] {
        let started = Instant::now();
        let _ = located(&source);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }
}

// ---------------------------------------------------------------------
// Review round 2 (D-619)
// ---------------------------------------------------------------------

#[test]
fn a_read_an_operator_makes_something_else_of_carries_no_part_of_its_own() {
    // A member, `typeof`, a comparison, a length: no `symbol` in what the
    // part is of; an element read of an array is of its parts.
    for program in [
        "const v = { n: 1, s: 1 as unknown as symbol };\nconst x = [v.n, f(1)];",
        "const s = 1 as unknown as symbol;\nconst x = { y: typeof s, z: f(1) };",
        "const s = 1 as unknown as symbol;\nconst x = { y: s === s, z: f(1) };",
        "const v = [1, 1 as unknown as symbol];\nconst x = { y: v.length, z: f(1) };",
        "const v = [f(1), 1 as unknown as symbol];\nconst x = { y: v[0] };",
    ] {
        through_implicit_any(program);
    }
}

#[test]
fn an_operator_whose_type_does_not_hold_its_right_operand_takes_no_part_of_it() {
    // `any ?? b` is the left one's (a fixed left one is rarely nullish);
    // a `satisfies` writes no type of the value.
    for program in [
        "const v = f(1) ?? (1 as unknown as symbol);\nconst o = { v };",
        "const v = [f(1)] satisfies any[];\nconst o = { v };",
        "const v = { a: f(1) } satisfies { a: any };\nconst o = { v };",
    ] {
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        let refused = refused_at(&found);
        assert!(
            !refused.contains(&"{ v }".to_string()),
            "{source}\n{found:#?}"
        );
    }
    // A left one that may be nullish: the right one is a part.
    let found = located(
        "const f = (x) => x;\nconst n = undefined as number | undefined;\nconst v = n ?? [f(1), 1 as unknown as symbol];\nconst o = { v };\nfunction main(): void {}\n",
    );
    assert!(
        refused_at(&found).contains(&"{ v }".to_string()),
        "{found:#?}"
    );
}

#[test]
fn a_covered_this_parameter_stops_its_header() {
    let found = located(
        "function m(this, a: number) {\n  return this.anything + a;\n}\nfunction main(): void {}\n",
    );
    assert!(!refused_at(&found).contains(&"m".to_string()), "{found:#?}");
}

#[test]
fn a_read_of_a_declaration_on_a_directives_line_is_its_declarations() {
    // Its root, TS2307 at the import, is reported: covered.
    let found = located(
        "import { q } from \"./missing\";\n// @ts-ignore\nconst w = q;\nconst f = (x) => x;\nfunction main(): void {}\n",
    );
    assert!(!refused_at(&found).contains(&"q".to_string()), "{found:#?}");
}

#[test]
fn the_directive_rules_other_arms_by_their_programs() {
    // An error inside the line's expression is its root: covered; with
    // none, refused as `any`.
    let found = located(
        "const f = (x) => x;\nfunction h(x: number): number {\n  return x;\n}\n// @ts-ignore\nconst y = h(\n  nope);\nfunction main(): void {}\n",
    );
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    // The parser's missing node under a directive is its error's.
    let found = located(
        "const f = (x) => x;\n// @ts-ignore\nthrow\na;\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(refused_at(&found).is_empty(), "{found:#?}");
}

#[test]
fn a_method_read_as_a_value_is_covered_by_an_error_inside_it() {
    let found = located(
        "function foo(x: unknown): void {}\nconst a = [1];\nfoo((a satisfies Nope).push);\nfunction main(): void {}\n",
    );
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    let found = located(
        "const q: Nope = 1;\nfunction foo(x: unknown): void {}\nconst a = [1];\nfoo((a satisfies number[]).push);\nfunction main(): void {}\n",
    );
    assert_eq!(
        refused_at(&found),
        vec!["(a satisfies number[]).push".to_string()],
        "{found:#?}"
    );
}

#[test]
fn chains_of_the_error_type_are_walked_once() {
    // Long call and element chains of a name not found: linear.
    let calls = "()".repeat(4000);
    let elements = "[0]".repeat(4000);
    let mut source = String::from("const f = (x) => x;\n");
    for _ in 0..60 {
        writeln!(source, "nope{calls};").unwrap();
        writeln!(source, "nope{elements};").unwrap();
    }
    source.push_str("function main(): void {}\n");
    let started = Instant::now();
    let _ = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

// ---------------------------------------------------------------------
// Review round 3 (D-620)
// ---------------------------------------------------------------------

#[test]
fn types_past_the_limit_end_the_questions_of_their_parts() {
    // Distinct annotation types nested past the contract's 512 levels,
    // beside an error: the own parts' questions stop at the first limit.
    let mut source = String::from("let e: Nope;\n");
    for index in 0..10 {
        writeln!(source, "let x{index}: {index}{};", "[]".repeat(4000)).unwrap();
    }
    source.push_str("function main(): void {}\n");
    let started = Instant::now();
    let _ = located(&source);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn an_angle_bracket_cast_is_a_cast_of_its_own() {
    // TS2352 at `<symbol>"a"` leaves its type its own; a tainted operand
    // decides nothing of `<number | symbol>f(1)`.
    let found = located("const c = <symbol>\"a\";\nfunction main(): void {}\n");
    assert_eq!(
        refused_at(&found),
        vec!["<symbol>\"a\"".to_string()],
        "{found:#?}"
    );
    through_implicit_any("let v = <number | symbol>f(1);\nconst o = { v };");
}

// ---------------------------------------------------------------------
// Review round 4 (D-621)
// ---------------------------------------------------------------------

#[test]
fn the_questions_of_own_parts_end_at_their_cap() {
    // Past `MAX_OWN_QUESTIONS` distinct types a part is asked nothing and
    // the error's cover is the base's; the walk meets the last statements
    // first, so the cap falls on the first ones.
    let program = |count: usize, before: bool| {
        let held = "const s = 1 as unknown as symbol;\nconst o = [s, f(1)];\n";
        let mut source = String::from("const f = (x) => x;\n");
        if before {
            source.push_str(held);
        }
        for index in 0..count {
            writeln!(source, "const a{index} = {index};").unwrap();
        }
        if !before {
            source.push_str(held);
        }
        source.push_str("function main(): void {}\n");
        source
    };
    let held = "[s, f(1)]".to_string();
    assert!(refused_at(&located(&program(65_000, true))).contains(&held));
    assert!(refused_at(&located(&program(66_000, false))).contains(&held));
    assert!(!refused_at(&located(&program(66_000, true))).contains(&held));
}

#[test]
fn a_predicate_made_mixed_by_a_part_of_its_own_narrows_its_names_to_it() {
    let _trusted = common::trusting_guards();
    // Only the guards' pass of `mixed` reaches the spread's narrowed read:
    // the predicate's written type (`symbol[]`) is a part of its own,
    // whatever its parameters hold (round 7 takes the guard by the
    // written predicate alone, D-624).
    let program = |default: &str, f: &str| {
        format!(
            "const f = {f};\nfunction isS(u: unknown, k = {default}): u is symbol[] {{\n  return true;\n}}\nfunction t(u: unknown) {{\n  if (isS(u)) {{\n    const o = [...u, f(1)];\n  }}\n}}\nfunction main(): void {{}}\n"
        )
    };
    for default in ["1 as unknown as symbol", "1"] {
        refuses_as_fixed(
            &program(default, "(x) => x"),
            &program(default, "(x: number) => x"),
            ("x", IMPLICIT_ANY),
            ("", ""),
        );
    }
}

#[test]
fn a_rejected_casts_type_past_the_limit_fails_at_the_cast() {
    let nested = format!("{}number{}", "Array<".repeat(600), ">".repeat(600));
    for source in [
        format!("(\"a\" as {nested});\nfunction main(): void {{}}\n"),
        format!("(1 as unknown as {nested});\nfunction main(): void {{}}\n"),
    ] {
        let found = located(&source);
        assert!(
            found
                .iter()
                .any(|(_, message)| message.contains("type nesting exceeds the compiler limit")),
            "{found:#?}"
        );
    }
}

#[test]
fn a_written_any_of_a_part_of_no_question_is_its_own() {
    // A binding element's default asks nothing of its type: its written
    // `any` is row `any-ban`'s STC0065 at the keyword, which roots it
    // (PRF-015, D-880: no part refused for itself), in both programs; a
    // default of no `any` is none.
    for (default, banned) in [("1 as any", 1), ("1", 0)] {
        let program = |f: &str| {
            format!(
                "const f = {f};\nconst o = {{ a: 2 }} as {{ a?: number }};\nconst {{ a = {default} }} = o;\nconst r = [a, f(1)];\nfunction main(): void {{}}\n"
            )
        };
        refuses_as_fixed_banned(
            &program("(x) => x"),
            &program("(x: number) => x"),
            ("x", IMPLICIT_ANY),
            banned,
        );
    }
}

// ---------------------------------------------------------------------
// Review round 5 (D-622): every arm of its own decided by a test
// ---------------------------------------------------------------------

#[test]
fn a_left_operand_nullish_of_its_own_type_makes_the_right_one_a_part() {
    // `undefined`, `null`, `unknown` alone (no union): the right operand is
    // a part; so for a left one never nullish by its type, whose value may
    // be stale (D-1021), and not for one that makes its value.
    for (left, refused) in [
        ("undefined", true),
        ("null", true),
        ("1 as unknown", true),
        ("1 as number", true),
    ] {
        let source = format!(
            "const f = (x) => x;\nconst n = {left};\nconst v = n ?? [f(1), 1 as unknown as symbol];\nconst o = {{ v }};\nfunction main(): void {{}}\n"
        );
        // (Of `unknown`, `{ v }` is of `unknown`, which lowers: the right
        // operand is refused for its part of its own.)
        let found = located(&source);
        assert_eq!(
            !refused_at(&found).is_empty(),
            refused,
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_directive_hides_no_error_past_blank_and_comment_lines() {
    // Wherever the next line of code is (row `suppression-directives`):
    // the pin's error, which covers the member, and the directive's
    // warning.
    for between in ["\n", "// a note\n", "\n// a note\n", "const z = 1;\n"] {
        let source = format!(
            "const f = (x) => x;\n// @ts-ignore\n{between}const y = nope.foo;\nfunction main(): void {{}}\n"
        );
        assert_eq!(
            located(&source),
            [
                ("x".to_string(), IMPLICIT_ANY.to_string()),
                ("nope".to_string(), NOT_FOUND.to_string()),
                ("// @ts-ignore".to_string(), WARNING.to_string()),
            ],
            "{source}"
        );
    }
}

#[test]
fn a_closures_covered_this_parameter_stops_its_header() {
    let found = located(
        "const g = function (this: Nope, a: symbol) {\n  return a;\n};\nfunction main(): void {}\n",
    );
    assert!(refused_at(&found).is_empty(), "{found:#?}");
    // A parameter of its own after a covered one that is no `this`: asked.
    let found = located(
        "const g = function (b: Nope, a: symbol) {\n  return 1;\n};\nfunction main(): void {}\n",
    );
    assert!(!refused_at(&found).is_empty(), "{found:#?}");
}

#[test]
fn a_part_of_a_type_the_script_declares_and_refuses_is_rooted_there() {
    // Written through a refused alias while the types are declared, or of
    // a refused interface: its root is the declaration's refusal, no part
    // of its own beside it.
    through_implicit_any(
        "type S = symbol;\nconst v = f(1);\ntype A = { a: typeof v; s: S };\nfunction h(x: A) {}",
    );
    through_implicit_any(
        "interface I {\n  s: symbol;\n}\nconst i = 1 as unknown as I;\nconst o = [i, f(1)];",
    );
}

#[test]
fn the_remaining_arms_of_parts_and_aliases_by_their_programs() {
    // An object spread's operand flows into the literal; an alias written
    // in parentheses while the types are declared is the alias's.
    through_implicit_any(
        "const v = { a: 1 as unknown as symbol };\nconst x = { ...v, b: f(1) };\nconst o = [x];",
    );
    through_implicit_any(
        "type S = symbol;\nconst v = f(1);\ntype A = { a: typeof v; s: (S) };\nfunction h(x: A) {}",
    );
}

// ---------------------------------------------------------------------
// Review round 6 (D-623)
// ---------------------------------------------------------------------

#[test]
fn every_form_of_an_object_rest_targets_read_is_the_patterns_any() {
    // The target read through an element, a call, `!` and parentheses: of
    // the `any` row `any-ban`'s error is at, which roots it, beside an
    // unrelated error too (I-761).
    for (program, at) in [
        (
            "let v;\n({ ...v } = { a: 1 });\nconst n: number = v[0];",
            "{ ...v }",
        ),
        ("let v;\n({ ...v } = { a: 1 });\nv();", "{ ...v }"),
        (
            "let v;\n({ ...v } = { a: 1 });\nconst n: number = v!.a;",
            "{ ...v }",
        ),
        (
            "let v;\n({ ...v } = { a: 1 });\nconst n: number = (v).a;",
            "{ ...v }",
        ),
    ] {
        let source = format!("const f = (x) => x;\n{program}\nfunction main(): void {{}}\n");
        let found = located(&source);
        assert_eq!(refused_at(&found), Vec::<String>::new(), "{source}");
        assert!(
            found.contains(&(at.to_string(), MADE_ANY.to_string())),
            "{source}\n{found:#?}"
        );
    }
    // A `for…of` head's rest target, at which no error is: the read is
    // refused, as in the program of none.
    let source = "const f = (x) => x;\nconst o = { a: 1 };\nlet w;\nfor ({ ...w } of [o]) {\n  const n: number = w.a;\n}\nfunction main(): void {}\n";
    assert_eq!(refused_at(&located(source)), ["w.a"]);
}

#[test]
fn a_void_left_operand_makes_the_right_one_a_part() {
    let found = located(
        "const f = (x) => x;\nconst n = undefined as void;\nconst v = n ?? [f(1), 1 as unknown as symbol];\nconst o = { v };\nfunction main(): void {}\n",
    );
    assert!(
        refused_at(&found).contains(&"{ v }".to_string()),
        "{found:#?}"
    );
}

#[test]
fn a_body_stopped_inside_after_a_covered_result_is_searched_once() {
    // The body's walk stops at a covered statement: the search of what is
    // left out reports the rest, each refusal once.
    let found = located(
        "const f = (x) => x;\nfunction g() {\n  f(1).x;\n  class C {}\n  return f(1);\n}\ng();\nfunction main(): void {}\n",
    );
    assert_eq!(
        refused_at(&found)
            .iter()
            .filter(|text| text.as_str() == "class C {}")
            .count(),
        1,
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// Review round 7 (D-624)
// ---------------------------------------------------------------------

#[test]
fn a_guard_narrows_to_a_part_of_its_own_only_in_the_predicate_it_writes() {
    let _trusted = common::trusting_guards();
    // A part of its own elsewhere in the predicate's declaration (a
    // parameter's default or annotation) is none of the narrowed type.
    for (parameter, guarded) in [
        (
            "k: symbol | undefined = undefined",
            "isS(u) ? [u, f(1)] : []",
        ),
        ("k = 1 as unknown as symbol", "isS(u) ? [u, f(1)] : []"),
    ] {
        let program = |f: &str| {
            format!(
                "const f = {f};\nfunction isS(u: unknown, {parameter}): u is {{ n: number }} {{\n  return true;\n}}\nfunction t(u: unknown) {{\n  const o = {guarded};\n}}\nfunction main(): void {{}}\n"
            )
        };
        refuses_as_fixed(
            &program("(x) => x"),
            &program("(x: number) => x"),
            ("x", IMPLICIT_ANY),
            ("", ""),
        );
    }
}
