//! The rule after the check of a spread of a value of an index signature over
//! a member of an object literal (row `record-spread-over-member`, O-1138,
//! STC0731; PRF-472, D-2135, `computed_key_rules`), through the API.
//! TypeScript accepts each rejected program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{FileId, PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const FILE: FileId = FileId(4);

/// The types that the programs of the tables write.
const TYPES: &str = "type S = { name: string; n?: number };\ntype R = Record<string, number>;\ntype U = Record<string, unknown>;\n";

/// What `submilli` mode's check reports of `source`, over the runtime's
/// declarations.
fn checked(source: &str) -> Vec<Diagnostic> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error")
}

/// Each diagnostic of `source`: its code, the text it is at and its message.
fn found(source: &str) -> Vec<(String, String, String)> {
    checked(source)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.code.to_string(),
                source[start..end].to_string(),
                diagnostic.message.clone(),
            )
        })
        .collect()
}

fn accepted(programs: &[&str]) {
    for program in programs {
        let source = format!("{TYPES}{program}\n");
        assert_eq!(found(&source), [], "{source}");
    }
}

/// The message of the record `at`, of values of the type `value`, over the
/// member `member` of the type `ty`.
fn over(at: &str, member: &str, ty: &str, value: &str) -> String {
    format!(
        "`{at}` may have a property `{member}`, which is copied over the one whose type stays `{ty}`: its index signature gives values of type `{value}`"
    )
}

/// That each program has the rule's error alone: at the record, over the
/// member of the type, of values of the type.
fn rejected(programs: &[(&str, [&str; 4])]) {
    for (program, [at, member, ty, value]) in programs {
        let source = format!("{TYPES}{program}\n");
        let expected = (
            "STC0731".to_string(),
            (*at).to_string(),
            over(at, member, ty, value),
        );
        assert_eq!(found(&source), [expected], "{source}");
    }
}

/// The help of the one error of `source`.
fn help(source: &str) -> String {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("one error: {diagnostics:?}");
    };
    common::rule_help(diagnostic).join("\n")
}

#[test]
fn a_record_over_a_member_of_another_type_is_rejected_with_its_repair() {
    let source = "type S = { name: string };\nexport function apply(s: S, r: Record<string, number>): S { return { ...s, ...r }; }\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].message,
        over("r", "name", "string", "number")
    );
    assert_eq!(
        help(source),
        "spread a value of the members' own types (`Partial<S>`), or spread the record first (`{ ...r, ...s }`), so that the members stay"
    );
    let checked = checked(source);
    assert_eq!(checked[0].rule, Some("record-spread-over-member"));
    let related = &checked[0].related[0];
    let start = usize::try_from(related.span.start).unwrap();
    let end = usize::try_from(related.span.end).unwrap();
    assert_eq!(&source[start..end], "name: string");
    assert_eq!(related.message, "`name` is declared here");
    // Each repair.
    accepted(&[
        "const f = (s: S, r: Partial<S>): S => ({ ...s, ...r });",
        "const f = (s: { name: string }, r: R): { name: string } => ({ ...r, ...s });",
    ]);
}

#[test]
fn a_repair_puts_the_record_first_only_where_each_member_is_surely_there() {
    // `{ ...r, ...s }` keeps the record's `n` where `s` has none.
    assert_eq!(
        help(
            "export const f = (s: { name: string; n?: string }, r: Record<string, number>) => ({ ...s, ...r });\n"
        ),
        "spread a value of the members' own types (`Partial<S>`, `S` the type of the value it spreads)"
    );
    assert_eq!(
        help(
            "export const f = (o: { s: { name: string } }, r: Record<string, number>) => ({ ...o.s, ...r });\n"
        ),
        "spread a value of the members' own types (`Partial<S>`, `S` the type of the value it spreads), or spread the record first, so that the members stay"
    );
}

/// A `Partial` of a union is of none of its members.
#[test]
fn a_repair_of_a_spread_of_a_union_names_one_type_of_it() {
    assert_eq!(
        help(
            "type D = { t: \"a\"; v: string } | { t: \"b\"; v: number };\nexport const f = (d: D, r: Record<string, unknown>) => ({ ...d, ...r });\n"
        ),
        "spread a value of the members' own types (`Partial<S>`, `S` the one type of its union that a test leaves of the value it spreads), or spread the record first (`{ ...r, ...d }`), so that the members stay"
    );
}

#[test]
fn a_record_over_a_literals_own_member_says_to_type_or_to_write_it_after() {
    assert_eq!(
        help("export const f = (r: Record<string, unknown>) => ({ id: 1, ...r });\n"),
        "spread a value whose type has `id` as `number` (`{ id?: number }`), write the member after the spread, or give the object a type that takes every value in it (`const o: Record<string, unknown> = { … }`)"
    );
    let quoted = help("export const f = (r: Record<string, unknown>) => ({ \"a-b\": 1, ...r });\n");
    assert!(quoted.contains("(`{ \"a-b\"?: number }`)"), "{quoted}");
    let of_no_name = help("export const f = (r: Record<string, string>) => ({ \"\": 1, ...r });\n");
    assert!(of_no_name.contains("(`{ \"\"?: number }`)"), "{of_no_name}");
    accepted(&[
        "const f = (r: { id?: number }) => ({ id: 1, ...r });",
        "const f = (r: U) => ({ ...r, id: 1 });",
        "const f = (r: U) => { const o: Record<string, unknown> = { id: 1, ...r }; return o; };",
    ]);
}

#[test]
fn a_record_that_writes_no_member_of_another_type_is_accepted() {
    accepted(&[
        // Over no declared member.
        "const f = (r: R) => ({ ...r });",
        "const f = (r: R, q: Record<string, string>) => ({ ...r, ...q });",
        "const f = (r: R, s: { name: string }) => ({ ...r, ...s });",
        // Each member takes its values.
        "const f = (s: { a: number; b: number | string }, r: R) => ({ ...s, ...r });",
        "const f = (h: Record<string, string>) => ({ accept: \"json\", ...h });",
        "const f = (s: { a: unknown }, r: U) => ({ ...s, ...r });",
        // Written again after it.
        "const f = (s: { name: string }, r: R) => ({ ...s, ...r, name: \"a\" });",
        "const f = (s: { name: string }, r: R, t: { name: string }) => ({ ...s, ...r, ...t });",
        // Of no index signature.
        "const f = (s: S, r: Record<\"name\", string>) => ({ ...s, ...r });",
        // A property that its type lists beside it.
        "const f = (s: { name: string }, r: { name: string; [key: string]: string | number }) => ({ ...s, ...r });",
        // A signature of names that no member has.
        "const f = (s: { name: string }, r: { [key: number]: number }) => ({ ...s, ...r });",
        "const f = (s: { name: string }, r: { [key: `x_${string}`]: number }) => ({ ...s, ...r });",
        // A cast's type is what the copy is read by, and the run tests it.
        "const f = (s: S, r: U) => ({ ...s, ...(r as Partial<S>) });",
        // No property of a value that is no object.
        "const f = (s: S, r: U | undefined) => ({ ...s, ...(r && { name: \"a\" }) });",
    ]);
}

#[test]
fn a_record_over_a_member_of_another_type_is_rejected_in_each_of_its_forms() {
    let name = |at, value| [at, "name", "string", value];
    rejected(&[
        (
            "const f = (s: S, r: R) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, r: U) => ({ ...s, ...r });",
            name("r", "unknown"),
        ),
        // One member takes the values, and another does not.
        (
            "const f = (s: { a: number; name: string }, r: R) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        (
            "const f = (r: R) => ({ name: \"a\", ...r });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, r?: R) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, r: Partial<Record<string, string>>) => ({ ...s, ...r });",
            name("r", "string | undefined"),
        ),
        (
            "const f = (s: S, r: { zz: number } | R) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, r: { a: number } & R) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        (
            "interface I { [key: string]: number }\nconst f = (s: S, r: I) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        (
            "const f = <T extends R>(s: S, r: T) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, r: Map<string, number>) => ({ ...s, ...Object.fromEntries(r) });",
            name("Object.fromEntries(r)", "number"),
        ),
        // A signature of names that a member has.
        (
            "const f = (s: { 1: string }, r: { [key: number]: number }) => ({ ...s, ...r });",
            ["r", "1", "string", "number"],
        ),
        (
            "const f = (s: { x_a: string }, r: { [key: `x_${string}`]: number }) => ({ ...s, ...r });",
            ["r", "x_a", "string", "number"],
        ),
        // A property of its own over another's.
        (
            "const f = (s: S, r: { n: number; [key: string]: number }) => ({ ...s, ...r });",
            name("r", "number"),
        ),
        // Each way that gives the copy, and a part of a literal that is copied.
        (
            "const f = (s: S, c: boolean, r: R) => ({ ...s, ...(c ? r : {}) });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, c: boolean, r: R) => ({ ...s, ...(c && r) });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, r: R | undefined) => ({ ...s, ...(r ?? {}) });",
            name("r", "number"),
        ),
        (
            "const f = (s: S, r: R) => ({ ...s, ...{ b: 1, ...r } });",
            name("r", "number"),
        ),
        // A place whose type has the member.
        (
            "const f = (s: S, r: U): { name: string } => ({ ...s, ...r });",
            name("r", "unknown"),
        ),
    ]);
}

#[test]
fn each_record_has_one_error_and_none_where_typescript_has_one() {
    let source = "export const f = (s: { a: string }, r: Record<string, number>, q: Record<string, number>, c: boolean) => ({ ...s, ...(c ? r : q), ...r });\n";
    let at: Vec<String> = found(source).into_iter().map(|(_, at, _)| at).collect();
    assert_eq!(at, ["r", "q", "r"]);
    // Two signatures of one record that may each name the member.
    let source = "export const f = (s: { x_a: string }, r: { [key: string]: number; [key: `x_${string}`]: number }) => ({ ...s, ...r });\n";
    let at: Vec<String> = found(source).into_iter().map(|(_, at, _)| at).collect();
    assert_eq!(at, ["r"]);
    let source =
        "export const f = (s: { a: string }, r: Record<string, number>) => ({ ...s, ...g(r) });\n";
    let codes: Vec<String> = found(source).into_iter().map(|(code, ..)| code).collect();
    assert_eq!(codes, ["TS2304"]);
    // A spread of an array is an error of its own (row `spread-built-in`).
    let source = "export const f = (s: { 0: string }, r: number[]) => ({ ...s, ...r });\n";
    let codes: Vec<String> = found(source).into_iter().map(|(code, ..)| code).collect();
    assert_eq!(codes, ["STC0173"]);
}

#[test]
fn many_records_over_many_members_are_checked_in_bounded_time() {
    let mut members = String::new();
    for at in 0..300 {
        write!(members, "m{at}: {{ a: number }}; ").unwrap();
    }
    for record in [
        "Record<string, { a: number }>",
        "{ z: { a: number }; [key: string]: { a: number } }",
    ] {
        let spreads = vec!["...r"; 1_000].join(", ");
        let source = format!(
            "type Many = {{ {members} }};\nexport const f = (s: Many, r: {record}) => ({{ ...s, {spreads} }});\n"
        );
        let started = Instant::now();
        assert_eq!(found(&source).len(), 0);
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{record}: {:?}",
            started.elapsed()
        );
    }
}
