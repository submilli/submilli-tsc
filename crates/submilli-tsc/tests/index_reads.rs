//! Reads and writes by an index in `submilli` mode (PRF-007): an element's
//! read is `T`, as the pin types it with `noUncheckedIndexedAccess` off,
//! the option's fixed value (row `array-index-type`, D-098; what a missing
//! element does at run time is row `missing-value`), a tuple's element is
//! written by a literal index (row `tuple-index-write`), and an object is
//! read by a key TypeScript knows (row `dynamic-object-index`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

fn messages(source: &str) -> Vec<String> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The program that reads `expression` at the type `ty`.
fn read(expression: &str, ty: &str) -> String {
    let declarations = concat!(
        "interface Point { x: number }\n",
        "const xs: number[] = [1];\nconst ro: readonly Point[] = [{ x: 1 }];\nconst text = \"abc\";\nconst scores: Record<string, number> = { a: 1 };\nconst byId: Record<number, Point> = { 1: { x: 1 } };\nconst indexed: { [name: string]: string } = { a: \"b\" };\nconst match = \"ab\".match(/(a)(x)?/)!;\nconst found = /(a)(x)?/.exec(\"ab\")!;\nconst pair: [number, string] = [1, \"a\"];\nlet i = 0;\ni += 0;\nlet key = \"a\";\nkey += \"\";",
    );
    format!("{declarations}\nconst read: {ty} = {expression};\nconsole.log(read);\n")
}

#[test]
fn an_elements_read_is_of_the_elements_type() {
    for (expression, ty) in [
        ("xs[0]", "number"),
        ("xs[i]", "number"),
        ("xs[xs.length]", "number"),
        ("ro[i]", "Point"),
        ("ro[i].x", "number"),
        ("text[0]", "string"),
        ("text[i]", "string"),
        ("scores[key]", "number"),
        ("scores[\"a\"]", "number"),
        ("scores.missing", "number"),
        ("byId[i]", "Point"),
        ("indexed[key]", "string"),
        ("match[1]", "string"),
        ("match[i]", "string"),
        ("found[2]", "string"),
        ("pair[0]", "number"),
        ("pair[1]", "string"),
    ] {
        let source = read(expression, ty);
        assert_eq!(messages(&source), [] as [&str; 0], "{source}");
        // The type is no wider: at `never`, the error names it.
        assert_eq!(
            messages(&read(expression, "never")),
            [format!("Type '{ty}' is not assignable to type 'never'.")],
            "{expression}"
        );
    }
}

#[test]
fn a_pattern_reads_an_element_at_its_type() {
    let source = "const [a, b] = [1, 2] as number[];\nconst { x, y } = { x: 1 } as Record<string, number>;\nconst [whole, group] = \"ab\".match(/(a)/)!;\nconst sum: number = a + b + x + y;\nconst joined: string = whole + group;\nconst g: string = group;\nconsole.log(sum, joined, g);\n";
    assert_eq!(messages(source), [] as [&str; 0]);
}

#[test]
fn a_tuples_element_is_written_by_a_literal_index_at_its_type() {
    let program = |write: &str| {
        format!("const pair: [number, string] = [1, \"a\"];\n{write};\nconsole.log(pair[0]);\n")
    };
    for write in [
        "pair[0] = 2",
        "pair[1] = \"b\"",
        "pair[0] += 1",
        "pair[0]++",
    ] {
        assert_eq!(messages(&program(write)), [] as [&str; 0], "{write}");
    }
    for (write, message) in [
        (
            "pair[0] = \"b\"",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "pair[1] = 2",
            "Type 'number' is not assignable to type 'string'.",
        ),
        (
            "pair[2] = 2",
            "Type '2' is not assignable to type 'undefined'.",
        ),
    ] {
        let found = messages(&program(write));
        assert!(found.iter().any(|one| one == message), "{write}: {found:?}");
    }
}

#[test]
fn an_object_is_read_by_a_key_typescript_knows() {
    // Row `dynamic-object-index`: the pin's own error, TS7053.
    let program = |read: &str| {
        format!(
            "const o = {{ a: 1, b: 2 }};\nfunction f(key: string, known: \"a\" | \"b\", of: keyof typeof o): number {{\n  return {read};\n}}\nconsole.log(f(\"a\", \"a\", \"b\"));\n"
        )
    };
    for read in ["o[\"a\"]", "o[known]", "o[of]"] {
        assert_eq!(messages(&program(read)), [] as [&str; 0], "{read}");
    }
    let found = messages(&program("o[key]"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with(
            "Element implicitly has an 'any' type because expression of type 'string' can't be used to index type '{ a: number; b: number; }'."
        ),
        "{found:?}"
    );
}
