//! Row `typed-json-slot` (the operator's O-114; PRF-009, D-1089): an
//! annotated `const` or `let` a direct `JSON.parse(…)` call initializes
//! holds the call's value under the checked cast `JSON.parse(…) as T` is, at
//! the call; every other place stays TypeScript's error of an `unknown`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, FileId, Type};

const FILE: FileId = FileId(0);

/// Each diagnostic of `source`: the text it spans and its message.
fn found(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

/// The casts of the tree of `source`, which must lower: the text each
/// spans, its target, and whether it is checked.
fn casts(source: &str) -> Vec<(String, String, bool)> {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .filter_map(|expr| {
            let TypedExprKind::Cast {
                target_ty, check, ..
            } = &expr.kind
            else {
                return None;
            };
            assert_eq!(&expr.ty, target_ty);
            let start = usize::try_from(expr.span.start).unwrap();
            let end = usize::try_from(expr.span.end).unwrap();
            Some((
                source[start..end].to_string(),
                target_ty.to_string(),
                check.is_some(),
            ))
        })
        .collect()
}

#[test]
fn a_direct_parse_initializes_an_annotated_variable_under_its_check() {
    for (declaration, at, target) in [
        (
            "const a: number = JSON.parse(\"1\");",
            "JSON.parse(\"1\")",
            "number",
        ),
        (
            "let a: string[] = JSON.parse(\"[]\");",
            "JSON.parse(\"[]\")",
            "string[]",
        ),
        (
            "const a: number = JSON[\"parse\"](\"1\");",
            "JSON[\"parse\"](\"1\")",
            "number",
        ),
        (
            "const a: number = (JSON.parse(\"1\"));",
            "(JSON.parse(\"1\"))",
            "number",
        ),
        (
            "const a: number = (JSON).parse(\"1\");",
            "(JSON).parse(\"1\")",
            "number",
        ),
        // The value the pattern reads is of the annotation.
        (
            "const [a]: [number] = JSON.parse(\"[1]\");",
            "JSON.parse(\"[1]\")",
            "[number]",
        ),
    ] {
        let source = format!("function main(): void {{\n  {declaration}\n  console.log(a);\n}}\n");
        assert_eq!(
            casts(&source),
            [(at.to_string(), target.to_string(), true)],
            "{source}"
        );
    }
    // At the top level, and in a loop's head.
    assert_eq!(casts("const a: boolean = JSON.parse(\"true\");\n").len(), 1);
    assert_eq!(
        casts("for (let i: number = JSON.parse(\"0\"); i < 2; i++) { console.log(i); }\n").len(),
        1
    );
}

#[test]
fn a_slot_of_unknown_and_an_unannotated_one_hold_the_value_as_it_is() {
    assert_eq!(
        casts(
            "const a: unknown = JSON.parse(\"1\");\nconst b = JSON.parse(\"2\");\nconsole.log(a, b);\n"
        ),
        []
    );
}

#[test]
fn the_slots_variable_is_of_its_annotation() {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "const a: number = JSON.parse(\"1\");\nconsole.log(a + 1);\n",
        FILE,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(typed_ast.globals.len(), 1);
    assert_eq!(typed_ast.globals[0].ty, Type::Number);
}

#[test]
fn every_other_place_keeps_typescripts_error() {
    let unknown = |ty: &str| format!("Type 'unknown' is not assignable to type '{ty}'.");
    for (body, at) in [
        ("let a = 1;\na = JSON.parse(\"1\");", "a"),
        (
            "function f(): number { return JSON.parse(\"1\"); }",
            "return",
        ),
        (
            "const p: unknown = JSON.parse(\"1\");\nconst a: number = p;",
            "a",
        ),
        (
            "const c = true;\nconst a: number = c ? JSON.parse(\"1\") : 2;",
            "a",
        ),
        ("const a: number = JSON?.parse(\"1\");", "a"),
        ("const a: number = JSON.parse?.(\"1\");", "a"),
        (
            "const P = { parse(t: string): unknown { return t; } };\nconst a: number = P.parse(\"1\");",
            "a",
        ),
        (
            "function g(JSON: { parse(t: string): unknown }): void { const a: number = JSON.parse(\"1\"); }",
            "a",
        ),
        ("class C { a: number = JSON.parse(\"1\"); }", "a"),
    ] {
        assert_eq!(found(body), [(at.to_string(), unknown("number"))], "{body}");
    }
    assert_eq!(
        found("function f(a: number): void {}\nf(JSON.parse(\"1\"));"),
        [(
            "JSON.parse(\"1\")".to_string(),
            "Argument of type 'unknown' is not assignable to parameter of type 'number'."
                .to_string()
        )]
    );
}

#[test]
fn a_type_the_run_time_does_not_tell_is_rejected_at_the_annotation() {
    let message = |ty: &str| {
        format!("the value `JSON.parse` gives the type `{ty}` cannot be checked at run time")
    };
    assert_eq!(
        found("const f: () => number = JSON.parse(\"1\");\nconsole.log(f());\n"),
        [("() => number".to_string(), message("() => number"))]
    );
    assert_eq!(
        found(
            "function g<T>(): void {\n  const x: Partial<T> = JSON.parse(\"1\");\n  console.log(x);\n}\ng<{ a: 1 }>();\n"
        ),
        [("Partial<T>".to_string(), message("Partial<T>"))]
    );
    // An error inside the call is its own.
    assert_eq!(
        found("const a: number = JSON.parse(1);\nconsole.log(a);\n"),
        [(
            "1".to_string(),
            "Argument of type 'number' is not assignable to parameter of type 'string'."
                .to_string()
        )]
    );
}

#[test]
fn a_pattern_of_no_element_is_a_slot_too() {
    for pattern in ["{}: { a: number }", "[]: number[]"] {
        assert_eq!(
            found(&format!("const {pattern} = JSON.parse(\"null\");\n")),
            [],
            "{pattern}"
        );
    }
}
