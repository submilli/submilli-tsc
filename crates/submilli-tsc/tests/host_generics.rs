//! Row `host-generics` (the operator's O-98; PRF-009, `lowering/host_generics`,
//! STC0127): a call of `llm.call`, `llm.batch`, `agents.run` or
//! `session.get` whose type argument the runtime cannot check is rejected at
//! the argument, or at the callee where none is written, with what of the
//! type it is and what to write; the parity crate's
//! `tests/lowering/1146_host_generics.ts` runs the accepted ones.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{
    FileId, FrontEnd, ModulePath, PackageDeclaration, PackageModule, PackageRequest,
    PackageSurface, ScriptRequest, Sources,
};
use submilli_tsc::{FeaturedFrontEnd, Features};

/// The front end with every feature on, as the lowering's other tests.
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

const FILE: FileId = FileId(0);

const IMPORTS: &str = "import * as agents from \"submilli:agents\";\nimport * as llm from \"submilli:llm\";\nimport * as session from \"submilli:session\";\n";

/// The declaration of a harness's `submilli:agents` (the runtime declares
/// it only where a harness provides the agents): `run` and `runText`.
fn agents(
    prelude: &[&PackageDeclaration],
    host: &[&PackageDeclaration],
    stdlib: &[&PackageDeclaration],
) -> PackageDeclaration {
    let mut sources = Sources::new();
    let root = ModulePath::from("lib");
    let source = "export function run<T>(agent: string, input: string): T { return JSON.parse(input) as T; }\nexport function runText(agent: string, input: string): string { return input; }\n";
    let file = sources.add("lib", source).unwrap();
    FRONT_END
        .check_package(&PackageRequest {
            name: "submilli:agents",
            root_module: &root,
            modules: &[PackageModule { path: &root, file }],
            sources: &sources,
            prelude,
            host,
            stdlib,
            dependencies: &[],
            transitive: &[],
            config: None,
            surface: PackageSurface::Public,
        })
        .unwrap()
        .declaration
}

/// Each diagnostic of `source`, after the imports: the text it spans, its
/// message, and its help and notes.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let source = format!("{IMPORTS}{source}");
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let mut stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let agents = agents(&prelude, &host, &stdlib);
    stdlib.push(&agents);
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let diagnostics = match FRONT_END.parse_script(source.clone(), FILE).check(&request) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    };
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            let mut texts = common::rule_help(diagnostic);
            texts.extend(diagnostic.notes.iter().map(|(_, note)| note.clone()));
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                texts,
            )
        })
        .collect()
}

/// What the row says of `llm.call` at `ty`, after `declarations`: the reason.
fn reason(declarations: &str, ty: &str) -> String {
    let source =
        format!("{declarations}\nconst r = llm.call<{ty}>(\"m\", \"p\");\nconsole.log(r === r);\n");
    let found = found(&source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    let (at, message, _) = &found[0];
    assert_eq!(at, ty, "{source}\n{message}");
    message
        .strip_prefix("`llm.call` cannot ask for the type `")
        .and_then(|rest| rest.split_once("`: "))
        .unwrap_or_else(|| panic!("{message}"))
        .1
        .to_string()
}

#[test]
fn a_type_of_no_schema_is_rejected_with_the_part_that_has_none() {
    let class = "it is a class, whose instances JSON has no form of";
    let runtime = "a value of the runtime's own, which JSON has no form of";
    for (declarations, ty, why) in [
        (
            "enum L { A, B }",
            "L",
            "it is an enum, whose schema the runtime does not write",
        ),
        (
            "enum L { A, B }",
            "{ l: L.A }",
            "`l` is an enum, whose schema the runtime does not write",
        ),
        (
            "",
            "object",
            "it is a type of any value, which a schema says nothing of",
        ),
        (
            "",
            "{ a: unknown }",
            "`a` is a type of any value, which a schema says nothing of",
        ),
        ("", "Map<string, number>", class),
        ("class C { a = 1; }", "C", class),
        (
            "",
            "{ b: bigint[] }",
            "`b[]` is a `bigint`, which JSON has no form of",
        ),
        (
            "",
            "{ a: { h: () => void }[] }",
            "`a[].h` is a function, which JSON has no form of",
        ),
        (
            "interface M { m(): void }",
            "M",
            "`m` is a function, which JSON has no form of",
        ),
        (
            "",
            "undefined",
            "it is an `undefined`, which JSON has no form of",
        ),
        ("", "{ a: never }", "`a` is a `never`, which has no value"),
        (
            "interface N { kids: N[] }",
            "N",
            "`kids[]` is a type that holds itself, and a schema is written out whole",
        ),
        (
            "",
            "Record<number, string>",
            "it is a record of number keys, which no pattern of a schema tells",
        ),
        (
            "",
            "{ [k: string]: () => void }",
            "`[key]` is a function, which JSON has no form of",
        ),
        (
            "",
            "`a${number}`",
            "it is a template of a number, whose text no pattern of a schema tells",
        ),
        (
            "",
            "[number, bigint]",
            "`[1]` is a `bigint`, which JSON has no form of",
        ),
        (
            "",
            "number[] & { x: 1 }",
            "it is an array with members of its own, which JSON has no form of",
        ),
    ] {
        assert_eq!(reason(declarations, ty), why, "{ty}");
    }
    assert_eq!(reason("", "Iterable<number>"), format!("it is {runtime}"));
    // (A class of the global scope is one beside a value of its name too.)
    for ty in ["RegExp", "Error", "TextEncoder"] {
        assert_eq!(reason("", ty), class, "{ty}");
    }
    assert_eq!(reason("", "{ b: Uint8Array }"), format!("`b` is {runtime}"));
}

#[test]
fn a_schema_that_does_not_end_or_does_not_fit_is_rejected_in_bounded_time() {
    let started = Instant::now();
    // Every level is another type.
    assert!(
        reason("interface N<T> { n?: N<T[]>; v?: T }", "N<string>")
            .ends_with("is a type that holds itself, and a schema is written out whole")
    );
    // Written out, each level twice the one under it.
    let mut doubling = String::from("interface D0 { a: string; b: string }\n");
    for level in 1..60 {
        let under = level - 1;
        writeln!(
            doubling,
            "interface D{level} {{ a: D{under}; b: D{under} }}"
        )
        .unwrap();
    }
    let why = reason(&doubling, "D59");
    assert!(
        why.starts_with("its schema is ")
            && why.ends_with(" bytes, written out, and a request carries 262144"),
        "{why}"
    );
    // A number is its digits.
    let numbers: Vec<String> = (1..=50)
        .map(|n| format!("1.2345678901234567e{}", 200 + n))
        .collect();
    let mut wide = format!(
        "type U = {};\ninterface D0 {{ x: U; y: U }}\n",
        numbers.join(" | ")
    );
    for level in 1..=7 {
        let under = level - 1;
        writeln!(wide, "interface D{level} {{ a: D{under}; b: D{under} }}").unwrap();
    }
    assert!(reason(&wide, "D7").starts_with("its schema is "));
    // Nested past the levels a schema is written for, and holding nothing of
    // itself.
    let deep = reason("", &format!("number{}", "[]".repeat(300)));
    assert!(
        deep.ends_with("is a type nested deeper than the 200 levels a schema is written for"),
        "{deep}"
    );
    // One type at many calls is walked once.
    let fields: Vec<String> = (0..2_000).map(|n| format!("f{n}: number; ")).collect();
    let fields = fields.concat();
    let calls = "llm.call<Wide>(\"m\", \"p\");\n".repeat(2_000);
    assert_eq!(
        found(&format!("interface Wide {{ {fields} }}\n{calls}")),
        []
    );
    let text = "x".repeat(300_000);
    let long = reason(&format!("type S = \"{text}\";"), "{ s: S }");
    assert!(long.starts_with("its schema is 300"), "{long}");
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn data_is_accepted_by_every_call_of_the_row() {
    let ty = "{ kind: \"a\" | \"b\"; n: number; on?: boolean | null; tags: string[]; at: [number, string?]; by: Record<string, { v: 1 }>; id: `id-${string}` }";
    for call in [
        format!("llm.call<{ty}>(\"m\", \"p\")"),
        format!("llm.batch<{ty}>(\"m\", [\"p\"])"),
        format!("session.get<{ty}>(\"k\")"),
        // A template of a brand, and the names of an array's members.
        "llm.call<`a${string & { __b: 1 }}`>(\"m\", \"p\")".to_string(),
        "llm.call<keyof number[]>(\"m\", \"p\")".to_string(),
        // One type may stand twice, and a named one in itself is session's
        // alone: its test follows the reference.
        "session.get<N>(\"k\")".to_string(),
        "session.get<Map<string, number>>(\"k\")".to_string(),
        "session.get<L>(\"k\")".to_string(),
        // The caller narrows an `unknown`.
        "session.get(\"k\")".to_string(),
    ] {
        let source = format!(
            "interface N {{ kids: N[] }}\nenum L {{ A, B }}\nconst r = {call};\nconsole.log(r === r);\n"
        );
        assert_eq!(found(&source), [], "{source}");
    }
}

#[test]
fn each_call_names_itself_and_what_to_write() {
    let source = "const a = llm.batch<bigint>(\"m\", [\"p\"]);\nfunction f(): bigint { return agents.run<bigint>(\"a\", \"i\"); }\nconst c = session.get<() => void>(\"k\");\nconst d = session.get<unknown>(\"k\");\nconsole.log(a, f, c === d);\n";
    let sends = |callee: &str| {
        format!(
            "`{callee}` sends the JSON Schema of its type argument with the request, and checks the answer against the type"
        )
    };
    assert_eq!(
        found(source),
        [
            (
                "bigint".to_string(),
                "`llm.batch` cannot ask for the type `bigint`: it is a `bigint`, which JSON has no form of".to_string(),
                vec![
                    sends("llm.batch"),
                    "use a `number`, or a `string` of its digits, or call `llm.texts(model, prompts)` for the texts of the answers".to_string(),
                ],
            ),
            (
                "bigint".to_string(),
                "`agents.run` cannot ask for the type `bigint`: it is a `bigint`, which JSON has no form of".to_string(),
                vec![
                    sends("agents.run"),
                    "use a `number`, or a `string` of its digits, or call `agents.runText(agent, input)` for the text of the answer".to_string(),
                ],
            ),
            (
                "() => void".to_string(),
                "`session.get` cannot check its value against `() => void`".to_string(),
                vec![
                    "the run-time test of a type does not tell `() => void`".to_string(),
                    "use a type of data: an object of fields, an array, a primitive (`session.get<Progress>(key)`), or write no type argument and test the `unknown` value it gives".to_string(),
                ],
            ),
            (
                "unknown".to_string(),
                "`session.get<unknown>` checks nothing".to_string(),
                vec![
                    "every value is an `unknown`, so there is no type to check the value against".to_string(),
                    "write the type you expect, `session.get<Progress>(key)`, or write no type argument and test the `unknown` value it gives".to_string(),
                ],
            ),
        ]
    );
}

#[test]
fn a_call_of_no_type_argument_is_told_by_the_type_expected_of_it() {
    // None is expected.
    assert_eq!(
        found("const r = llm.call(\"m\", \"p\");\nconsole.log(r);\n"),
        [(
            "llm.call".to_string(),
            "`llm.call` needs a type argument".to_string(),
            vec![
                "it asks for an answer of the type and checks the answer against it, and neither a type argument nor the type expected of the call names one".to_string(),
                "write the type you expect, `llm.call<Severity>(model, prompt)`, or call `llm.text(model, prompt)` for the text of the answer".to_string(),
            ],
        )]
    );
    assert_eq!(
        found("const r: { a: number } = agents.run(\"m\", \"p\");\nconsole.log(r.a);\n"),
        []
    );
    let inferred = found("const r: { a: bigint } = agents.run(\"m\", \"p\");\nconsole.log(r.a);\n");
    assert_eq!(inferred.len(), 1, "{inferred:#?}");
    assert_eq!(inferred[0].0, "agents.run");
    assert_eq!(
        inferred[0].1,
        "`agents.run` cannot ask for the type `{ a: bigint; }`: `a` is a `bigint`, which JSON has no form of"
    );
    assert!(
        inferred[0].2[0].ends_with(
            "; no type argument is written, so the type expected of the call gives `{ a: bigint; }`"
        ),
        "{inferred:#?}"
    );
}

#[test]
fn a_type_parameter_is_the_callers_to_answer_for() {
    assert_eq!(
        found(
            "function ask<T>(p: string): T { return agents.run<T>(\"a\", p); }\nfunction load<T>(k: string): T | undefined { return session.get<T>(k); }\nconsole.log(ask<number>(\"p\"), load<number>(\"k\"));\n"
        ),
        []
    );
    for (ty, why) in [
        (
            "T[]",
            "`[]` is built from a type parameter, whose schema only the caller knows",
        ),
        (
            "{ v: T; }",
            "`v` is built from a type parameter, whose schema only the caller knows",
        ),
        (
            "Partial<T>",
            "it is built from a type parameter, whose schema only the caller knows",
        ),
    ] {
        let found = found(&format!(
            "function ask<T>(p: string): void {{ const r = llm.call<{ty}>(\"m\", p); console.log(r === r); }}\nask<{{ a: 1 }}>(\"p\");\n"
        ));
        assert_eq!(found.len(), 1, "{ty}\n{found:#?}");
        assert_eq!(found[0].0, ty);
        assert_eq!(
            found[0].1,
            format!("`llm.call` cannot ask for the type `{ty}`: {why}")
        );
        assert!(
            found[0].2[1].starts_with(
                "pass the type parameter itself and let the caller name the whole type, or "
            ),
            "{found:#?}"
        );
    }
}

#[test]
fn the_functions_are_told_by_what_they_are_not_by_their_names() {
    // By any import.
    let named = found(
        "import { call as ask } from \"submilli:llm\";\nconst r = ask<bigint>(\"m\", \"p\");\nconsole.log(r);\n",
    );
    assert_eq!(named.len(), 1, "{named:#?}");
    assert_eq!(named[0].0, "bigint");
    // A function of the program's of the same name is none of them, and a
    // cast to the type is its own check.
    assert_eq!(
        found(
            "function call<T>(m: string, p: string): T | undefined { return undefined; }\nconst r = call<bigint>(\"m\", \"p\");\nconsole.log(r);\n"
        ),
        []
    );
    // An error in the call is the call's one error.
    let wrong = found("const r = llm.call<bigint>(1, \"p\");\nconsole.log(r);\n");
    assert_eq!(wrong.len(), 1, "{wrong:#?}");
    assert_eq!(wrong[0].0, "1");
}

#[test]
fn a_written_never_is_a_type_the_host_cannot_be_asked_for() {
    // (`never` is a type argument like another, row `never-type-argument`.)
    let messages: Vec<String> = found("llm.call<never>(\"m\", \"p\");\n")
        .into_iter()
        .map(|(_, message, _)| message)
        .collect();
    assert_eq!(
        messages,
        ["`llm.call` cannot ask for the type `never`: it is a `never`, which has no value"]
    );
}
