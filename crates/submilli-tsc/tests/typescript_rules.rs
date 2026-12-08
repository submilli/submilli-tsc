//! TypeScript's rules in submilli mode (INT-008, §13 of
//! `docs/divergences.md`, D-125 as restated by D-225): submilli mode sets
//! `noImplicitReturns`, `allowUnreachableCode: false`,
//! `noFallthroughCasesInSwitch` and `strictPropertyInitialization`, so this
//! checker reports a missing return, unreachable code, a top-level
//! `return`, a clause that falls through and a property never assigned as
//! the pin does under those options: its codes' messages, at its spans, as
//! errors. Each row has the programs it rejects and the programs it
//! accepts; the forms are upstream's rule fixtures
//! (`tests/fixtures/package_rules/*` at the contract pin), which the
//! parity crate also runs through the engine (`tests/rules.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::{FileId, Severity};

const FILE: FileId = FileId(0);

const MISSING_RETURN: &str =
    "Function lacks ending return statement and return type does not include 'undefined'.";
const NOT_ALL_PATHS: &str = "Not all code paths return a value.";
const UNREACHABLE: &str = "Unreachable code detected.";
const TOP_LEVEL_RETURN: &str = "A 'return' statement can only be used within a function body.";
const FALLTHROUGH: &str = "Fallthrough case in switch.";

fn unassigned(name: &str) -> String {
    format!(
        "Property '{name}' has no initializer and is not definitely assigned in the constructor."
    )
}

/// Every diagnostic of `source`: the text it is at and its message, each
/// an error (the four options make each rule's report an error, as the
/// pin makes it under them).
fn reported(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            assert_eq!(diagnostic.severity, Severity::Error, "{diagnostic:#?}");
            let span = usize::try_from(diagnostic.span.start).unwrap()
                ..usize::try_from(diagnostic.span.end).unwrap();
            (source[span].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn at(text: &str, message: &str) -> (String, String) {
    (text.to_string(), message.to_string())
}

/// Asserts that `source` has no diagnostic.
fn accepted(source: &str) {
    assert_eq!(reported(source), [], "{source}");
}

#[test]
fn a_function_whose_end_a_path_reaches_returns_on_every_path() {
    // Row `missing-return`: TS2366 where the written result does not take
    // `undefined`; TS7030 (`noImplicitReturns`) where it does (`unknown`
    // too) and where the result is inferred; in a function, a method, a
    // getter and an arrow function.
    let main = "function main(): number { return 0; }\n";
    assert_eq!(
        reported(&format!(
            "function pick(flag: boolean): number {{\n  if (flag) {{\n    return 1;\n  }}\n}}\n{main}"
        )),
        [at("number", MISSING_RETURN)]
    );
    assert_eq!(
        reported(&format!(
            "function pick(flag: boolean): number | undefined {{\n  if (flag) {{\n    return 1;\n  }}\n}}\n{main}"
        )),
        [at("number | undefined", NOT_ALL_PATHS)]
    );
    assert_eq!(
        reported(&format!(
            "function pick(flag: boolean) {{\n  if (flag) {{\n    return 1;\n  }}\n}}\n{main}"
        )),
        [at("pick", NOT_ALL_PATHS)]
    );
    assert_eq!(
        reported(&format!(
            "function pick(flag: boolean): unknown {{\n  if (flag) {{\n    return 1;\n  }}\n}}\n{main}"
        )),
        [at("unknown", NOT_ALL_PATHS)]
    );
    // Upstream's `class_missing_return`: a method and a getter.
    assert_eq!(
        reported(&format!(
            "class Picker {{\n  private flag: boolean = true;\n  pick(flag: boolean): number {{\n    if (flag) {{\n      return 1;\n    }}\n  }}\n  get first(): number {{\n    if (this.flag) {{\n      return 1;\n    }}\n  }}\n}}\n{main}"
        )),
        [at("number", MISSING_RETURN), at("number", MISSING_RETURN)]
    );
    assert_eq!(
        reported(&format!(
            "const pick = (flag: boolean): number => {{\n  if (flag) {{\n    return 1;\n  }}\n}};\n{main}"
        )),
        [at("number", MISSING_RETURN)]
    );
}

#[test]
fn a_function_that_returns_on_every_path_or_returns_nothing_is_accepted() {
    // Every path returns or throws; a `void`, `undefined` or `any`
    // result needs no `return`; a function that never returns a value
    // may end; an arrow function of an expression body.
    accepted(
        "function pick(flag: boolean): number {\n  if (flag) {\n    return 1;\n  }\n  return 0;\n}\nfunction fail(flag: boolean): number {\n  if (flag) {\n    return 1;\n  }\n  throw new Error(\"no\");\n}\nfunction log(flag: boolean): void {\n  if (flag) {\n    return;\n  }\n  console.log(\"x\");\n}\nfunction none(flag: boolean): undefined {\n  if (flag) {\n    return undefined;\n  }\n}\nfunction quiet(flag: boolean) {\n  if (flag) {\n    console.log(\"y\");\n  }\n}\nconst twice = (n: number): number => n * 2;\nclass C {\n  get v(): number {\n    return 1;\n  }\n}\nfunction main(): number { return pick(true) + fail(true) + twice(1) + new C().v; }\n",
    );
}

#[test]
fn a_statement_no_path_reaches_is_unreachable_code() {
    // Row `unreachable-code`: TS7027 is an error (`allowUnreachableCode:
    // false`), over the statements no path reaches: after a `return`, a
    // `throw`, a `break` and a `continue`, in a function, a method, a
    // constructor, a setter and an arrow function (upstream's
    // `unreachable_code`, `class_unreachable_code`, `class_member_bodies`).
    let main = "function main(): number { return 0; }\n";
    assert_eq!(
        reported(&format!(
            "function pick(): number {{\n  return 1;\n  const after = 2;\n}}\n{main}"
        )),
        [at("const after = 2;", UNREACHABLE)]
    );
    assert_eq!(
        reported(&format!(
            "function pick(n: number): number {{\n  for (const x of [n]) {{\n    if (x > 0) {{\n      break;\n      console.log(\"a\");\n    }}\n    continue;\n    console.log(\"b\");\n  }}\n  throw new Error(\"x\");\n  console.log(\"c\");\n  console.log(\"d\");\n}}\n{main}"
        )),
        [
            at("console.log(\"a\");", UNREACHABLE),
            at("console.log(\"b\");", UNREACHABLE),
            at("console.log(\"c\");\n  console.log(\"d\");", UNREACHABLE),
        ]
    );
    assert_eq!(
        reported(&format!(
            "class Machine {{\n  private state: number = 0;\n  constructor() {{\n    return;\n    this.state = 1;\n  }}\n  set level(value: number) {{\n    throw new Error(\"read-only\");\n    this.state = value;\n  }}\n  read(): number {{\n    return 1;\n    console.log(\"after return\");\n  }}\n}}\nconst f = (): number => {{\n  return 1;\n  console.log(\"after\");\n}};\n{main}"
        )),
        [
            at("this.state = 1;", UNREACHABLE),
            at("this.state = value;", UNREACHABLE),
            at("console.log(\"after return\");", UNREACHABLE),
            at("console.log(\"after\");", UNREACHABLE),
        ]
    );
    // An `if (false)` branch and code after `while (true)`.
    assert_eq!(
        reported(&format!(
            "function f(): number {{\n  if (false) {{\n    console.log(\"never\");\n  }}\n  while (true) {{}}\n  return 1;\n}}\n{main}"
        )),
        [
            at("console.log(\"never\");", UNREACHABLE),
            at("return 1;", UNREACHABLE)
        ]
    );
}

#[test]
fn a_statement_some_path_reaches_is_no_unreachable_code() {
    // After an `if` that returns on one path, after a loop that may end,
    // in a `catch` and a `finally`, a function declaration after a
    // `return` (hoisted, so no statement of the flow).
    accepted(
        "function pick(n: number): number {\n  if (n > 0) {\n    return 1;\n  }\n  while (n < 0) {\n    n++;\n  }\n  try {\n    n = 2;\n  } catch (e) {\n    n = 3;\n  } finally {\n    n++;\n  }\n  return helper(n);\n  function helper(x: number): number {\n    return x;\n  }\n}\nfunction main(): number { return pick(1); }\n",
    );
}

#[test]
fn a_return_outside_a_function_is_the_pins_error() {
    // Row `return-outside-function`: a top-level `return`, alone and in a
    // block, is TS1108 (upstream's `top_level_return`).
    assert_eq!(
        reported("if (true) {\n  return;\n}\nfunction main(): number { return 0; }\n"),
        [at("return", TOP_LEVEL_RETURN)]
    );
    assert_eq!(
        reported("return;\nfunction main(): number { return 0; }\n"),
        [at("return", TOP_LEVEL_RETURN)]
    );
}

#[test]
fn a_return_in_a_function_at_the_top_level_is_accepted() {
    // In a function, an arrow function and a method of a class at the
    // top level.
    accepted(
        "const f = (): number => {\n  return 1;\n};\nclass C {\n  m(): number {\n    return f();\n  }\n}\nfunction main(): number {\n  return new C().m();\n}\n",
    );
}

#[test]
fn a_clause_of_statements_that_falls_into_the_next_is_the_pins_error() {
    // Row `no-fallthrough`: TS7029 at the label of a clause of statements
    // whose end a path reaches, in a function, a method and an arrow
    // function (upstream's `switch_fallthrough`, `class_switch_fallthrough`,
    // `class_member_bodies`); a `default` that falls into a `case` too.
    let main = "function main(): number { return 0; }\n";
    assert_eq!(
        reported(&format!(
            "function pick(value: number): void {{\n  switch (value) {{\n    case 1: {{\n      const seen = value;\n    }}\n    case 2:\n      break;\n  }}\n}}\n{main}"
        )),
        [at("case 1:", FALLTHROUGH)]
    );
    assert_eq!(
        reported(&format!(
            "class Router {{\n  state: number = 0;\n  route(code: number): void {{\n    const handle = (): void => {{\n      switch (code) {{\n        case 1:\n          this.state = 1;\n        case 2:\n          break;\n      }}\n    }};\n    handle();\n    switch (code) {{\n      default:\n        this.state = 2;\n      case 3:\n        this.state = 3;\n    }}\n  }}\n}}\n{main}"
        )),
        [at("case 1:", FALLTHROUGH), at("default:", FALLTHROUGH)]
    );
}

#[test]
fn clauses_that_share_a_body_or_end_in_a_jump_do_not_fall_through() {
    // Labels of no statement share the next clause's body; a clause that
    // ends in `break`, `return`, `throw` or `continue`, or in a block or
    // an `if` whose every path does; the last clause, which TypeScript
    // and the runtime accept with no `break` (upstream's rule rejects it:
    // the recorded relaxation of row `no-fallthrough`).
    accepted(
        "function pick(value: number, xs: number[]): number {\n  let t = 0;\n  for (const x of xs) {\n    switch (x) {\n      case 0:\n      case 1:\n        t++;\n        break;\n      case 2:\n        continue;\n      case 3: {\n        return t;\n      }\n      case 4:\n        if (value > 0) {\n          return 1;\n        } else {\n          throw new Error(\"no\");\n        }\n      default:\n        t--;\n    }\n  }\n  return t;\n}\nfunction main(): number { return pick(1, [0]); }\n",
    );
}

#[test]
fn a_property_no_constructor_assigns_is_the_pins_error() {
    // Row `definite-assignment`: TS2564 (`strictPropertyInitialization`)
    // at a property of no initializer that the constructor may leave
    // unassigned, or of a class of no constructor (upstream's
    // `unassigned_class_field`).
    let main = "function main(): number { return 0; }\n";
    assert_eq!(
        reported(&format!(
            "class Holder {{\n  name: string;\n  constructor() {{}}\n}}\n{main}"
        )),
        [at("name", &unassigned("name"))]
    );
    assert_eq!(
        reported(&format!(
            "class Holder {{\n  name: string;\n  count: number;\n  constructor(flag: boolean) {{\n    if (flag) {{\n      this.name = \"a\";\n    }}\n    this.count = 1;\n  }}\n}}\nclass Bare {{\n  size: number;\n}}\n{main}"
        )),
        [
            at("name", &unassigned("name")),
            at("size", &unassigned("size"))
        ]
    );
}

#[test]
fn a_property_with_a_value_on_every_path_is_accepted() {
    // An initializer, an assignment on every path of the constructor, a
    // parameter property, a definite assignment assertion, an optional
    // property, a property whose type takes `undefined`.
    accepted(
        "class Holder {\n  a: string = \"a\";\n  b: number;\n  c!: number;\n  d?: number;\n  e: number | undefined;\n  constructor(public g: number, flag: boolean) {\n    if (flag) {\n      this.b = 1;\n    } else {\n      this.b = 2;\n    }\n  }\n}\nfunction main(): number { return new Holder(1, true).b; }\n",
    );
}
