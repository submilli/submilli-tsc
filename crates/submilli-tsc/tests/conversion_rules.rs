//! Row `to-string-shape` (O-17, STC0117, a warning; PRF-008,
//! `conversion_rules`), through the API.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{FileId, Severity};

const FILE: FileId = FileId(4);
const REPAIR: &str = "give it a signature with no required parameter and a `string` result, or rename it and call it by name";

/// Each warning of `source`, which has no error: the text it is at and its
/// message.
fn warned(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            assert_eq!(diagnostic.severity, Severity::Warning, "{diagnostic:?}");
            assert_eq!(common::rule_help(diagnostic), [REPAIR]);
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn to_string(ty: &str) -> (String, String) {
    (
        "toString".to_string(),
        format!(
            "`toString` of the type `{ty}` is not used by string conversion, which calls `toString(): string`"
        ),
    )
}

fn to_json(ty: &str) -> (String, String) {
    (
        "toJson".to_string(),
        format!(
            "`toJson` of the type `{ty}` is not used by `JSON.stringify`, which calls `toJson(): string`"
        ),
    )
}

#[test]
fn a_member_no_conversion_calls_is_warned_of() {
    for (source, warnings) in [
        // A class's method, field, accessor and parameter property.
        (
            "class C { toString(radix: number): string { return \"r\" + String(radix); } }\n",
            vec![to_string("(radix: number) => string")],
        ),
        (
            "class C { toString = (radix: number): string => \"r\" + String(radix); }\n",
            vec![to_string("(radix: number) => string")],
        ),
        (
            "class C { get toString(): () => number { return () => 1; } }\n",
            vec![to_string("() => number")],
        ),
        (
            "class C { constructor(public toString: () => number) {} }\n",
            vec![to_string("() => number")],
        ),
        // An interface's, once for its parts; a type literal's of both.
        (
            "interface T { toString(radix: number): string; }\n",
            vec![to_string("(radix: number) => string")],
        ),
        (
            "type T = { toString: (a: number) => string; toJson: () => number };\n",
            vec![to_string("(a: number) => string"), to_json("() => number")],
        ),
        // An object literal's, a value that is no function too.
        (
            "const o = { toString(): number { return 7; } };\n",
            vec![to_string("() => number")],
        ),
        ("const o = { toString: 5 };\n", vec![to_string("number")]),
        (
            "function toJson(k: number): string { return \"a\"; }\nconst o = { toJson };\n",
            vec![to_json("(k: number) => string")],
        ),
        // A result that may be no string.
        (
            "class C { toString(): string | undefined { return \"a\"; } }\n",
            vec![to_string("() => string | undefined")],
        ),
        // One for a literal written for a type that declares the member.
        (
            "interface T { toString(radix: number): string }\nconst t: T = { toString(radix: number): string { return \"a\" + String(radix); } };\n",
            vec![to_string("(radix: number) => string")],
        ),
        // A computed name of a literal type.
        (
            "class C { [\"toString\"](radix: number): string { return \"a\" + String(radix); } }\n",
            vec![(
                "[\"toString\"]".to_string(),
                to_string("(radix: number) => string").1,
            )],
        ),
        (
            "const k = \"toJson\";\nconst o = { [k](n: number): number { return n; } };\n",
            vec![("[k]".to_string(), to_json("(n: number) => number").1)],
        ),
        // A literal whose type is inferred from it; one inside another.
        (
            "function id<T>(x: T): T { return x; }\nconst o = id({ toString(n: number): string { return \"p\" + String(n); } });\n",
            vec![to_string("(n: number) => string")],
        ),
        (
            "const xs = [1].map((x) => ({ toString(n: number): number { return n + x; } }));\n",
            vec![to_string("(n: number) => number")],
        ),
        (
            "const o = { toString: { toString: 1 } };\n",
            vec![to_string("{ toString: number; }"), to_string("number")],
        ),
    ] {
        assert_eq!(warned(source), warnings, "{source}");
    }
}

#[test]
fn a_member_a_conversion_calls_and_any_other_have_no_warning() {
    for source in [
        "class C { toString(): string { return \"c\"; } toJson(): string { return \"j\"; } }\n",
        // Called with no argument for a string (D-1067), as in JavaScript.
        "class C { toString(radix?: number): string { return \"r\" + String(radix); } }\n",
        "class C { toString(radix = 2): string { return \"r\" + String(radix); } }\n",
        "class C { toString(...xs: number[]): string { return \"r\" + String(xs.length); } }\n",
        "class C { toString(): \"c\" { return \"c\"; } }\n",
        "class C { toString = (): string => \"f\"; }\n",
        "type T = { toString?: () => string };\n",
        // A static, a function, and a member of another name.
        "class C { static toString2(radix: number): string { return \"c\" + String(radix); } }\n",
        "function toString(radix: number): string { return \"f\" + String(radix); }\n",
        "class C { toText(radix: number): string { return \"c\" + String(radix); } }\n",
        // A computed name of no literal type, and a pattern, which reads.
        "const k: string = \"toString\";\nconst o = { [k]: 1 };\n",
        // A private name is no member a conversion reads.
        "class C { #toString(radix: number): string { return \"c\" + String(radix); } m(): string { return this.#toString(1); } }\n",
    ] {
        assert_eq!(warned(source), [], "{source}");
    }
}

#[test]
fn a_pattern_that_reads_a_member_declares_none() {
    // The type's member alone; the pattern's own `toString` is `x`'s name.
    assert_eq!(
        warned(
            "const o: { toString: number } = { toString: 5 };\nlet x: unknown = 1;\n({ toString: x } = o);\nconsole.log(x);\n"
        ),
        [to_string("number")]
    );
}

#[test]
fn a_member_a_spread_overwrites_is_the_spread_s() {
    // TypeScript's TS2783 is at the overwritten one, which no conversion
    // meets. One the spread may leave is the literal's.
    let count = |source: &str| {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Warning)
            .count()
    };
    assert_eq!(
        count("const p = { toString: 5 };\nconst o = { toString: true, ...p };\n"),
        1
    );
    assert_eq!(
        count(
            "function f(p: { toString?: () => string }): void { const o = { toString: 5, ...p }; console.log(o); }\n"
        ),
        1
    );
}

#[test]
fn a_nest_of_members_no_conversion_calls_is_checked_within_a_time_bound() {
    // Each member's value holds the rest of the nest, which is checked
    // once, whether a spread overwrites the member or not.
    let mut value = String::from("1");
    let mut overwritten = String::from("1");
    for _ in 0..300 {
        value = format!("{{ toString: {value} }}");
        overwritten = format!("{{ toString: {overwritten}, ...e }}");
    }
    let started = Instant::now();
    let source = format!("const e = {{ toString: \"e\" }};\nconst o = {overwritten};\n");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let warnings = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Warning);
    assert_eq!(warnings.count(), 1);
    // (The type nests deeper than the lowering takes, an error of its own.)
    let (_, diagnostics) = typecheck_to_typed_ast(&format!("const o = {value};\n"), FILE);
    let warnings = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Warning);
    assert_eq!(warnings.count(), 300);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}
