//! Row `delete` (the operator's O-77; PRF-013, `delete_rules`): a `delete`
//! that removes no optional property (of an element, of a required
//! property whose type holds `undefined`, of an index signature's key, or
//! by a key of no one literal type) is rejected (STC0008) at the `delete`,
//! with why and the repair; the lowering's refusal of it is that error's.
//! TypeScript accepts each (`tsc --strict`); a `delete` of a required
//! property of no `undefined` is the pin's TS2790 alone. The feature
//! `delete` is on (off, as in the product, the gate rejects every `delete`:
//! `tests/gate.rs`, PRF-366).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::{Feature, Features};

const FILE: FileId = FileId(0);

const DELETE: &str =
    "'delete' of anything but an optional property is excluded from this language profile.";

const REQUIRED_REPAIR: &str =
    "declare the property optional, or keep the keys in a `Map` and call `map.delete(key)`";

const KEY_REPAIR: &str =
    "delete each property by a literal key, or keep the keys in a `Map` and call `map.delete(key)`";

const REFUSAL: &str = "this compiler cannot lower ";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::NONE.with(Feature::Delete), source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// Each diagnostic of `source`: the text it spans, its message and help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    diagnostics(source)
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// The error of a `delete` of `text`, which is not optional.
fn required(at: &str, text: &str) -> (String, String, Vec<String>) {
    (
        at.to_string(),
        DELETE.to_string(),
        vec![
            format!(
                "`delete` removes only an optional property (`p?: T`), and `{text}` is a required property, an index signature's key or an element"
            ),
            REQUIRED_REPAIR.to_string(),
        ],
    )
}

#[test]
fn a_delete_of_an_element_a_required_property_or_an_index_signatures_key_is_rejected() {
    let source = "let a: number[] = [1];\ndelete a[0];\nlet o: { p: number | undefined } = { p: 1 };\ndelete o.p;\nlet r: Record<string, number> = {};\ndelete r.k;\ndelete (r[\"j\"]);\nlet t: [number, number?] = [1];\ndelete t[1];\n";
    assert_eq!(
        found(source),
        [
            required("delete a[0]", "a[0]"),
            required("delete o.p", "o.p"),
            required("delete r.k", "r.k"),
            required("delete (r[\"j\"])", "r[\"j\"]"),
            required("delete t[1]", "t[1]"),
        ]
    );
}

#[test]
fn a_delete_by_a_key_of_no_one_literal_type_is_rejected_with_the_keys_repair() {
    let source = "let o: { a?: number; b: number } = { b: 1 };\nfunction f(k: \"a\" | \"b\"): void { delete o[k]; }\nlet m: Record<string, number> = {};\nlet s: string = \"x\";\ndelete m[s];\nf(\"a\");\n";
    let key = |text: &str| {
        format!(
            "`delete` removes only an optional property (`p?: T`), which its key names: the key of `{text}` may name a property that is not optional, an element or none"
        )
    };
    assert_eq!(
        found(source),
        [
            (
                "delete o[k]".to_string(),
                DELETE.to_string(),
                vec![key("o[k]"), KEY_REPAIR.to_string()]
            ),
            (
                "delete m[s]".to_string(),
                DELETE.to_string(),
                vec![key("m[s]"), KEY_REPAIR.to_string()]
            ),
        ]
    );
}

#[test]
fn a_delete_of_an_optional_property_is_accepted_and_lowered() {
    for source in [
        "let o: { p?: number } = {};\ndelete o.p;\n",
        "let o: { p?: number } = {};\ndelete o[\"p\"];\n",
        "let o: { p?: number } = {};\nconst k: \"p\" = \"p\";\ndelete o[k];\n",
        // A key whose names each name an optional property (INT-080).
        "let o: { a?: number; b?: number } = {};\nfunction f(k: \"a\" | \"b\"): void { delete o[k]; }\nf(\"a\");\n",
        "class C { p?: number; clear(): void { delete this.p; } }\nnew C().clear();\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn a_delete_the_pin_rejects_is_the_pins_error_alone() {
    // TS2790: a required property of no `undefined`.
    let source = "let o: { p: number } = { p: 1 };\ndelete o.p;\n";
    let all = found(source);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].0, "o.p");
    assert_eq!(
        all[0].1,
        "The operand of a 'delete' operator must be optional."
    );
    // A `delete` of no property access is no form of the row (the pin's
    // TS2703, under a directive too, which hides nothing: it covers the
    // `delete`).
    let source = "let x: number = 1;\nconsole.log(delete (x as any));\n";
    assert!(
        found(source)
            .iter()
            .all(|(_, message, _)| message != DELETE)
    );
    let source = "let x: number = 1;\n// @ts-ignore\nconsole.log(delete (x as any));\n";
    assert_eq!(
        found(source),
        [
            (
                "x as any".to_string(),
                "The operand of a 'delete' operator must be a property reference.".to_string(),
                vec!["to forget a variable or a value, assign the variable `undefined`; to remove a field, build an object without it (`const { name, ...rest } = object;`)".to_string()]
            ),
            // The cast's written `any` is row `any-ban`'s.
            (
                "any".to_string(),
                "The type 'any' is excluded from this language profile.".to_string(),
                vec!["write the type the value holds: a concrete type, an interface, or `unknown`, which is narrowed before it is used".to_string()]
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                    .to_string(),
                vec!["remove the directive: Submilli reports every error TypeScript reports, and a suppression directive hides none of them".to_string()]
            ),
        ]
    );
    // An error inside the operand (an unknown key): the pin's alone.
    let source = "let o: { p: number | undefined } = { p: 1 };\nconsole.log(delete o[missing]);\n";
    let all = found(source);
    assert!(
        all.iter().any(|(at, _, _)| at == "missing")
            && all.iter().all(|(_, message, _)| message != DELETE),
        "{all:?}"
    );
}

#[test]
fn a_key_of_one_literal_type_that_names_no_optional_property_has_the_property_repair() {
    // Not a key of no one literal type: the property's help, not the key's.
    let source =
        "let r: Record<string, number> = {};\nconst k: \"j\" = \"j\";\nconsole.log(delete r[k]);\n";
    assert_eq!(found(source), [required("delete r[k]", "r[k]")]);
}

#[test]
fn no_refusal_of_the_lowering_is_beside_the_rules_error() {
    let source = "let a: number[] = [1];\ndelete a[0];\nlet s: string = \"x\";\nlet m: Record<string, number> = {};\ndelete m[s];\n";
    let all = diagnostics(source);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(
        all.iter().all(|d| !d.message.starts_with(REFUSAL)),
        "{all:?}"
    );
}

#[test]
fn many_deletes_are_checked_within_a_time_bound() {
    let mut source = String::from("let a: number[] = [1];\nlet o: { p?: number } = {};\n");
    for _ in 0..4_000 {
        writeln!(source, "delete a[0];\ndelete o.p;").unwrap();
    }
    let started = Instant::now();
    let all = found(&source);
    assert_eq!(all.len(), 4_000);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}
