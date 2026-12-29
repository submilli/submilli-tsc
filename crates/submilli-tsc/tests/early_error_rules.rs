//! Rows `early-error-rest-pattern` (the operator's O-183) and
//! `early-error-constructor-accessor` (O-184; PRF-013, `early_error_rules`):
//! JavaScript's early errors that `tsc` accepts in these forms; and row
//! `catch-block-function` (O-591; PRF-158), a function declared in a catch
//! block by the name of the clause's variable (STC0371), at the name. An object
//! rest of an assignment pattern whose target is a pattern is rejected
//! (STC0060) at the target; a class accessor, not `static`, named
//! `constructor` by a string is rejected (STC0061) at the name. Each has
//! the row's repair.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const REST: &str = "An object rest whose target is a pattern is a syntax error in JavaScript and is excluded from this language profile.";
const REST_REPAIR: &str = "assign the rest to a variable and take that apart";
const ACCESSOR: &str = "A class accessor named 'constructor' is a syntax error in JavaScript and is excluded from this language profile.";
const ACCESSOR_REPAIR: &str = "name the accessor otherwise";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::ALL, source, FILE) {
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

fn error(at: &str, message: &str, repair: &str) -> (String, String, Vec<String>) {
    (
        at.to_string(),
        message.to_string(),
        vec![repair.to_string()],
    )
}

#[test]
fn an_object_rest_whose_target_is_a_pattern_is_rejected_at_the_target() {
    let source = "let o = { a: { b: 1 }, g: 2 };\nlet g: number = 0;\nlet b: number = 0;\nlet x: unknown;\n({ ...{ g } } = o);\n({ a: { ...{ b } } } = o);\nfor ({ ...{ g } } of [o]) {}\n({ ...([x]) } = o);\n[{ ...{ g } }] = [o];\nconsole.log(g, b, x);\n";
    // Where the pin reports an error at the target (TS2701 of an array
    // pattern in parentheses, TS2501 where it asks the right operand's
    // contextual type), that error alone: the rule leaves it.
    assert_eq!(
        found(source),
        [
            error(
                "([x])",
                "The target of an object rest assignment must be a variable or a property access.",
                "assign to a variable or a field"
            ),
            error(
                "{ g }",
                "A rest element cannot contain a binding pattern.",
                "name the rest, and read its parts in the next statement"
            ),
            error("{ g }", REST, REST_REPAIR),
            error("{ b }", REST, REST_REPAIR),
            error("{ g }", REST, REST_REPAIR),
        ]
    );
}

#[test]
fn an_object_rest_of_a_reference_and_a_spread_of_a_literal_are_accepted() {
    let source = "let o = { a: 1, g: 2 };\nlet rest: { g: number };\nlet t = { r: {} };\n({ a: rest.g, ...t.r } = o);\n({ ...rest } = o);\nconst { ...copy } = o;\nconst spread = { ...{ g: 1 }, ...[1] };\nconsole.log(rest, copy, spread);\n";
    let all = found(source);
    assert!(all.iter().all(|(_, message, _)| message != REST), "{all:?}");
}

#[test]
fn a_target_the_pin_reports_an_error_at_under_a_directive_is_the_pins_error() {
    // An array literal as the target (the pin's TS2488 there), and a rest
    // nested through an array pattern's spread and a `!` (the pin's TS2501
    // and TS2364): a directive hides none of the pin's errors (row
    // `suppression-directives`), so each is reported at the target, beside
    // the directive's warning, and the rule leaves it.
    let warning = error(
        "// @ts-ignore",
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        "remove the directive: Submilli reports every error TypeScript reports, and a suppression directive hides none of them",
    );
    // The written `any` is row `any-ban`'s, which covers the lowering's
    // refusal of the type.
    let any = error(
        "any",
        "The type 'any' is excluded from this language profile.",
        "write the type the value holds: a concrete type, an interface, or `unknown`, which is narrowed before it is used",
    );
    for (source, expected) in [
        (
            "let o: any = {}; let x: unknown;\n// @ts-ignore\n({ ...[x] } = o);\nconsole.log(x);\n",
            vec![
                error(
                    "[x]",
                    "Type '{}' must have a '[Symbol.iterator]()' method that returns an iterator.",
                    "use an array, a string, a `Map`, a `Set` or another iterable here: for the values of an object, write `Object.values(value)`; for one value, `[value]`",
                ),
                any,
                warning.clone(),
            ],
        ),
        (
            "let o = { g: 1 }; let g: number = 0;\n// @ts-ignore\n[...[{ ...{ g } }]] = [o];\nconsole.log(g);\n",
            vec![
                error(
                    "{ g }",
                    "A rest element cannot contain a binding pattern.",
                    "name the rest, and read its parts in the next statement",
                ),
                warning.clone(),
            ],
        ),
        (
            "let o = { g: 1 }; let g: number = 0;\n// @ts-ignore\n[...[{ ...{ g } }!]] = [o];\nconsole.log(g);\n",
            vec![
                error(
                    "{ ...{ g } }!",
                    "The left-hand side of an assignment expression must be a variable or a property access.",
                    "assign to a variable, a field (`object.field = value`) or an element (`items[index] = value`)",
                ),
                error(
                    "{ g }",
                    "A rest element cannot contain a binding pattern.",
                    "name the rest, and read its parts in the next statement",
                ),
                warning,
            ],
        ),
    ] {
        assert_eq!(found(source), expected, "{source}");
    }
}

#[test]
fn a_rest_of_a_rest_is_rejected_at_each_target() {
    let source =
        "let o = { g: 1 }; let g: number = 0;\n({ ...{ ...{ g } } } = o);\nconsole.log(g);\n";
    assert_eq!(
        found(source),
        [
            error("{ ...{ g } }", REST, REST_REPAIR),
            error("{ g }", REST, REST_REPAIR),
        ]
    );
}

#[test]
fn an_accessor_named_otherwise_or_of_no_class_is_no_error_of_the_row() {
    // Another string name; an object literal's and an interface's
    // `get "constructor"` (no class's: the refusals beside are the
    // lowering's own).
    let source = "class E { get \"x\"(): number { return 1; } }\nconst o = { get \"constructor\"(): number { return 1; } };\ninterface I { get \"constructor\"(): number }\nconsole.log(new E(), o);\n";
    let all = found(source);
    assert!(
        all.iter().all(|(_, message, _)| message != ACCESSOR),
        "{all:?}"
    );
}

#[test]
fn a_class_accessor_named_constructor_by_a_string_is_rejected_at_the_name() {
    let source = "class E {\n  get \"constructor\"(): number { return 4; }\n  set 'constructor'(v: number) {}\n}\nconsole.log(new E());\n";
    assert_eq!(
        found(source),
        [
            error("\"constructor\"", ACCESSOR, ACCESSOR_REPAIR),
            error("'constructor'", ACCESSOR, ACCESSOR_REPAIR),
        ]
    );
}

#[test]
fn a_static_or_computed_accessor_named_constructor_is_accepted() {
    // A static accessor so named is JavaScript's own; a computed name
    // names no constructor.
    let source = "class E {\n  static get \"constructor\"(): number { return 4; }\n  get [\"constructor\"](): number { return 5; }\n}\nconsole.log(new E());\n";
    let all = found(source);
    assert!(
        all.iter().all(|(_, message, _)| message != ACCESSOR),
        "{all:?}"
    );
    // An identifier name is the pin's TS1341 alone.
    let all = found("class E { get constructor(): number { return 4; } }\n");
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].1, "Class constructor may not be an accessor.");
}

#[test]
fn deep_nested_rests_are_checked_within_a_time_bound() {
    // Each rest's target nested in the last: the climb to the assignment
    // is shared, not repeated for each.
    let depth = 500;
    let mut pattern = String::from("{ g }");
    for _ in 0..depth {
        pattern = format!("{{ ...{pattern} }}");
    }
    let source =
        format!("let o = {{ g: 1 }};\nlet g: number;\n({pattern} = o);\nconsole.log(g);\n");
    let started = Instant::now();
    let all = found(&source);
    assert_eq!(
        all.iter().filter(|(_, message, _)| message == REST).count(),
        depth,
        "{:?}",
        all.first()
    );
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

const CATCH: &str = "A function declared in a catch block by the name of the clause's variable is a syntax error in JavaScript and is excluded from this language profile.";
const CATCH_REPAIR: &str = "rename the function or the clause's variable, or leave the variable out (`catch { … }`), which the block cannot read beside the function";

#[test]
fn a_function_named_as_its_catch_clauses_variable_is_rejected_at_its_name() {
    for source in [
        "try {\n  console.log(1);\n} catch (e) {\n  function e(): number {\n    return 2;\n  }\n  console.log(e());\n}\n",
        // The variable's type written, in a function's body.
        "function f(): void {\n  try {\n    console.log(1);\n  } catch (e: unknown) {\n    console.log(1);\n    function e(): number {\n      return 2;\n    }\n    console.log(e());\n  }\n}\nf();\n",
    ] {
        assert_eq!(found(source), [error("e", CATCH, CATCH_REPAIR)], "{source}");
    }
    // Each name a pattern binds, at any depth. (Its lowering is not asked:
    // the names are of an `Error`.)
    let source = "try {\n  console.log(1);\n} catch ({ message, stack: s = \"\" }) {\n  function message(): number {\n    return 1;\n  }\n  function s(): number {\n    return 2;\n  }\n  function stack(): number {\n    return 3;\n  }\n  console.log(message() + s() + stack());\n}\n";
    let found = found(source);
    let rows: Vec<&str> = found
        .iter()
        .filter(|(_, message, _)| message == CATCH)
        .map(|(at, _, _)| at.as_str())
        .collect();
    assert_eq!(rows, ["message", "s"], "{found:#?}");
}

#[test]
fn a_function_of_another_name_or_scope_in_a_catch_clause_is_accepted() {
    for source in [
        "try {\n  console.log(1);\n} catch (e) {\n  function g(): number {\n    return 2;\n  }\n  console.log(g(), e);\n}\n",
        "try {\n  console.log(1);\n} catch {\n  function e(): number {\n    return 2;\n  }\n  console.log(e());\n}\n",
        // In a block or a function within, and in the blocks beside it.
        "try {\n  function e(): number {\n    return 1;\n  }\n  console.log(e());\n} catch (e) {\n  {\n    function e(): number {\n      return 2;\n    }\n    console.log(e());\n  }\n  const g = (): number => {\n    function e(): number {\n      return 3;\n    }\n    return e();\n  };\n  console.log(g(), e);\n} finally {\n  function e(): number {\n    return 4;\n  }\n  console.log(e());\n}\n",
        // A function expression's name is its own.
        "try {\n  console.log(1);\n} catch (e) {\n  const g = function e(): number {\n    return 2;\n  };\n  console.log(g(), e);\n}\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
    // Of a `let`, TypeScript's own error alone.
    let source = "try {\n  console.log(1);\n} catch (e) {\n  let e = 1;\n  console.log(e);\n}\n";
    let found = found(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].1.contains("in catch clause"), "{found:#?}");
}

#[test]
fn many_functions_in_catch_blocks_are_checked_within_a_time_bound() {
    // A pattern of 2,000 names beside 2,000 functions, and 200 clauses, one in
    // the other.
    let names: Vec<String> = (0..2_000).map(|i| format!("message: m{i}")).collect();
    let mut wide = format!("try {{\n}} catch ({{ {} }}) {{\n", names.join(", "));
    for name in 0..2_000 {
        wide.push_str("  function m");
        wide.push_str(&name.to_string());
        wide.push_str("(): number { return 1; }\n");
    }
    wide.push_str("}\n");
    let mut deep = String::new();
    for _ in 0..200 {
        deep.push_str("try { } catch (e) { function e(): void {}\n");
    }
    deep.push_str(&"}".repeat(200));
    for (source, count) in [(wide, 2_000), (deep, 200)] {
        let started = Instant::now();
        let found = found(&source);
        assert!(started.elapsed() < Duration::from_secs(10));
        let of_row = found.iter().filter(|(_, message, _)| message == CATCH);
        assert_eq!(of_row.count(), count);
    }
}
