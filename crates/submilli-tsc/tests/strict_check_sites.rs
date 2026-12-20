//! The strict check's remaining sites and over-refusals (PRF-023, D-934):
//! the elaboration of a strict error along the path its hook fired on
//! (I-783), an overload's compatibility with its implementation as a site
//! (I-793), and the programs PRF-020's rows rejected that TypeScript's
//! types hold soundly: a function expression inside a held literal
//! (I-799), a subclass of a prelude container at its readonly view and a
//! map's entries at an iterable of wider tuples (I-805), literals at two
//! parameters of a type argument the strict check takes as its constraint
//! (I-808), and a literal whose element or member is an assignment
//! (I-809). Each over-refusal's program is accepted in both modes, and the
//! unsound form it neighbours is still rejected in `submilli` mode, with
//! no error in `pin` mode. And row `overload-type-parameter-erasure` (the
//! operator's O-193, PRF-024): an overload whose constraint the
//! implementation's parameter does not take, where no hook explains it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const ARRAY_INVARIANCE: &str = "array-invariance";
const EMPTY_OBJECT_TYPE: &str = "empty-object-type";
const METHOD_PARAMETER_VARIANCE: &str = "method-parameter-variance";
const NOMINAL_ENUMS: &str = "nominal-enums";
const OVERLOAD_TYPE_PARAMETER_ERASURE: &str = "overload-type-parameter-erasure";
const PRIMITIVE_WEAK_COMPARABILITY: &str = "primitive-weak-comparability";
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";
const READONLY_MEMBER_VIEW: &str = "readonly-member-view";
const REST_AND_OVERRIDES: &str = "rest-and-overrides";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";

/// The structured diagnostics of `source`, the pin's where `pin`, else
/// the product's.
fn checked(source: &str, pin: bool) -> Vec<Diagnostic> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    if pin {
        return submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    }
    // (A feature's gate, off in these tests (overloads), is no row of
    // these.)
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error")
        .into_iter()
        .filter(|diagnostic| {
            !diagnostic
                .rule
                .is_some_and(|rule| rule.starts_with("feature:"))
        })
        .collect()
}

/// A diagnostic as the tests read it: its code, the text it spans, its
/// row.
type Seen = (String, String, Option<&'static str>);

fn seen(source: &str, diagnostics: &[Diagnostic]) -> Vec<Seen> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.code.to_string(),
                source[start..end].to_string(),
                diagnostic.rule,
            )
        })
        .collect()
}

fn error(code: &str, at: &str, row: &'static str) -> Seen {
    (code.to_string(), at.to_string(), Some(row))
}

/// The diagnostic's message, its chain and its notes, one text.
fn text(diagnostic: &Diagnostic) -> String {
    format!("{diagnostic:?}")
}

/// Asserts that `source` has exactly the errors `expected` in `submilli`
/// mode and no diagnostic in `pin` mode; gives the errors.
fn rejected_with(source: &str, expected: &[Seen]) -> Vec<Diagnostic> {
    assert_eq!(seen(source, &checked(source, true)), [], "pin: {source}");
    let ours = checked(source, false);
    assert_eq!(seen(source, &ours), expected, "{source}");
    ours
}

/// Asserts that `source` has exactly the error `code` at `at` naming `row`
/// in `submilli` mode, and no diagnostic in `pin` mode; gives the error.
fn rejected(source: &str, code: &str, at: &str, row: &'static str) -> Diagnostic {
    rejected_with(source, &[error(code, at, row)])
        .into_iter()
        .next()
        .unwrap()
}

/// Asserts that `source` has no diagnostic in either mode.
fn accepted(source: &str) {
    assert_eq!(seen(source, &checked(source, true)), [], "pin: {source}");
    assert_eq!(seen(source, &checked(source, false)), [], "{source}");
}

/// The time the product's check of `source` takes, its diagnostics
/// asserted by `expect`.
fn timed(source: &str, expect: impl FnOnce(&[Diagnostic])) -> Duration {
    let started = Instant::now();
    let diagnostics = checked(source, false);
    let elapsed = started.elapsed();
    expect(&diagnostics);
    elapsed
}

// ---------------------------------------------------------------------
// I-783: a strict error elaborated along the path its hook fired on
// ---------------------------------------------------------------------

#[test]
fn a_strict_error_in_a_literal_is_reported_at_the_part_the_pin_would_elaborate() {
    // The pin's `elaborateError` points at the literal's member, element
    // or arrow result; so does the strict check's error.
    let source =
        "export function f(e: {}): void {\n  const o: { a: object } = { a: e };\n  void o;\n}\n";
    let found = rejected(source, "TS2322", "a", EMPTY_OBJECT_TYPE);
    assert!(
        text(&found).contains("Type '{}' is not assignable to type 'object'"),
        "{found:#?}"
    );
    let enums = "enum E {\n  A = 1,\n}\n";
    for (body, at) in [
        ("const xs: E[] = [E.A, n];\n  void xs;\n", "n"),
        ("const g: () => E = () => n;\n  void g;\n", "n"),
        (
            "const o: { p: { q: E } } = { p: { q: n } };\n  void o;\n",
            "q",
        ),
    ] {
        let source = format!("{enums}export function f(n: number): void {{\n  {body}}}\n");
        // (The arrow's: its `async` hint's probe of `Promise`, which the
        // runtime's global scope has none of, adds no unlocated TS2318,
        // I-030.)
        rejected(&source, "TS2322", at, NOMINAL_ENUMS);
    }
    // A call inside the value keeps its own error, once: the elaboration's
    // check of the parts again meets no site.
    let source = "function f(xs: unknown[]): {} {\n  return xs;\n}\nexport function g(nums: number[]): void {\n  const o: { a: object } = { a: f(nums) };\n  void o;\n}\n";
    rejected_with(
        source,
        &[
            error("TS2322", "a", EMPTY_OBJECT_TYPE),
            error("TS2345", "nums", ARRAY_INVARIANCE),
        ],
    );
    // Each part's error names the row of the hook on its own path.
    let source = "enum E {\n  A = 1,\n}\nexport function f(e: {}, n: number): void {\n  const o: { a: object; b: { c: E } } = { a: e, b: { c: n } };\n  void o;\n}\n";
    rejected_with(
        source,
        &[
            error("TS2322", "a", EMPTY_OBJECT_TYPE),
            error("TS2322", "c", NOMINAL_ENUMS),
        ],
    );
    // A part whose path met no hook (`FOO`, excess at the constraint the
    // strict check's inference fell back to, as the row rejected the
    // inferred union) is no error of its own: the part the hook fired on
    // alone.
    let source = "function cm<T extends { type: string }>(c: {\n  events: T;\n  on?: { [K in T[\"type\"] as K extends Uppercase<string> ? K : never]?: (e: T) => void } & {\n    \"*\"?: (e: T) => void;\n  };\n}): void {\n  void c;\n}\nexport function f(ev: { type: \"FOO\" } | { type: \"bar\" }): void {\n  cm({ events: ev, on: { FOO: (e) => void e } });\n}\n";
    rejected_with(
        source,
        &[error("TS2322", "events", WRITABLE_MEMBER_INVARIANCE)],
    );
    // An argument's error, in the argument.
    let source = "function take(o: { a: object }): void {\n  void o;\n}\nexport function f(e: {}): void {\n  take({ a: e });\n}\n";
    rejected(source, "TS2322", "a", EMPTY_OBJECT_TYPE);
}

#[test]
fn an_elaborated_spread_of_an_array_literal_publishes_its_errors() {
    // The elaboration checks the spread's literal again, in the target's
    // context: that check records nothing (I-820), so the lowering reads
    // the program check's records, one tree, and the errors are reported.
    let n = "const n: (1 | 2)[] = [1];\n";
    for (body, at) in [
        (
            "export const x: { c: number[] }[] = [...[{ c: n }]];\n",
            "...[{ c: n }]",
        ),
        (
            "export const x: { b: { c: number[] }[] } = { b: [...[{ c: n }]] };\n",
            "...[{ c: n }]",
        ),
        (
            "function f(xs: { c: number[] }[]): number {\n  return xs.length;\n}\nexport const r = f([...[{ c: n }]]);\n",
            "...[{ c: n }]",
        ),
    ] {
        let source = format!("{n}{body}");
        rejected(&source, "TS2322", at, ARRAY_INVARIANCE);
    }
    // The pin's own error there too.
    let source = "export const x: { c: string }[] = [...[{ c: 1 }]];\n";
    let codes = |pin: bool| -> Vec<String> {
        checked(source, pin)
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            .collect()
    };
    assert_eq!(codes(false), ["TS2322"]);
    assert_eq!(codes(true), ["TS2322"]);
}

#[test]
fn a_part_first_checked_by_an_elaboration_is_recorded() {
    // An arrow's body is checked after its site: where the arrow's result
    // is elaborated, the elaboration is the first check of its parts (a
    // call's resolved signature cached there, the body's check later
    // checks no callee or argument again), so it records them (I-820) and
    // the lowering refuses none: only the strict error.
    let header = "enum E {\n  A = 1,\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nclass C {\n  v = 1;\n  m(x: number): number {\n    return x;\n  }\n}\n";
    for value in [
        "id(n)",
        "new C().m(n)",
        "new C().v",
        "((y: number): number => y)(n)",
        "[n].map((x) => x)[0]",
    ] {
        let source = format!(
            "{header}export function f(n: number): number {{\n  const g: () => {{ a: E }} = (): {{ a: number }} => ({{ a: {value} }});\n  return g().a;\n}}\n"
        );
        rejected(&source, "TS2322", "a", NOMINAL_ENUMS);
    }
    // The pin's own elaboration too: its error alone.
    let source = format!(
        "{header}export const g: () => {{ a: string }} = (): {{ a: number }} => ({{ a: id(1) }});\n"
    );
    let codes: Vec<String> = checked(&source, false)
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect();
    assert_eq!(codes, ["TS2322"], "{source}");
}

#[test]
fn a_site_an_elaboration_meets_first_is_checked() {
    // An arrow's body is checked after its site, and a function's return
    // expression once, for its inference: where the arrow's result is
    // elaborated, the elaboration meets their sites first (a call's
    // resolution, cached there, is not resolved again), so they are
    // checked (deferred while the strict check runs), each error once.
    let take =
        "function take(xs: (number | string)[]): number {\n  xs.push(\"s\");\n  return 1;\n}\n";
    let site = |value: &str| {
        format!(
            "enum E {{\n  A = 1,\n}}\n{take}export function f(nums: number[]): number {{\n  const g: () => {{ a: E }} = (): {{ a: number }} => ({{ a: {value} }});\n  return g().a;\n}}\n"
        )
    };
    // A call in the arrow's body.
    rejected_with(
        &site("take(nums)"),
        &[
            error("TS2322", "a", NOMINAL_ENUMS),
            error("TS2345", "nums", ARRAY_INVARIANCE),
        ],
    );
    // A call in another function's return expression.
    let source = format!(
        "{}function h(ns: number[]) {{\n  return take(ns);\n}}\n",
        site("h(nums)")
    );
    rejected_with(
        &source,
        &[
            error("TS2322", "a", NOMINAL_ENUMS),
            error("TS2345", "ns", ARRAY_INVARIANCE),
        ],
    );
    // A `new`.
    let source = format!(
        "class K {{\n  v: number;\n  constructor(xs: (number | string)[]) {{\n    xs.push(\"s\");\n    this.v = 1;\n  }}\n}}\n{}",
        site("new K(nums).v")
    );
    rejected_with(
        &source,
        &[
            error("TS2322", "a", NOMINAL_ENUMS),
            error("TS2345", "nums", ARRAY_INVARIANCE),
        ],
    );
    // An assignment in a return expression.
    let source = format!(
        "let store: (number | string)[] = [];\n{}function h(ns: number[]) {{\n  return (store = ns).length;\n}}\n",
        site("h(nums)")
    );
    rejected_with(
        &source,
        &[
            error("TS2322", "a", NOMINAL_ENUMS),
            error("TS2322", "store", ARRAY_INVARIANCE),
        ],
    );
    // An assignment and a comparison in the arrow's body itself, which
    // the program checks again after the elaboration met them: each error
    // once.
    let source = "enum E {\n  A = 1,\n}\nlet store: (number | string)[] = [];\nexport function f(nums: number[]): number {\n  const g: () => { a: E } = (): { a: number } => ({ a: (store = nums).length });\n  return g().a;\n}\n";
    rejected_with(
        source,
        &[
            error("TS2322", "a", NOMINAL_ENUMS),
            error("TS2322", "store", ARRAY_INVARIANCE),
        ],
    );
    let source = "interface W {\n  w?: string;\n}\nenum E {\n  A = 1,\n}\nexport function f(s: string, w: W): number {\n  const g: () => { a: E } = (): { a: number } => ({ a: s === w ? 1 : 0 });\n  return g().a;\n}\n";
    rejected_with(
        source,
        &[
            error("TS2322", "a", NOMINAL_ENUMS),
            error("TS2367", "s === w", PRIMITIVE_WEAK_COMPARABILITY),
        ],
    );
    // A comparison in a return expression.
    let source = "interface W {\n  w?: string;\n}\nenum E {\n  A = 1,\n}\nexport function f(s: string, w: W): number {\n  const g: () => { a: E } = (): { a: number } => ({ a: h(s, w) });\n  return g().a;\n}\nfunction h(s: string, w: W) {\n  return s === w ? 1 : 0;\n}\n";
    rejected_with(
        source,
        &[
            error("TS2322", "a", NOMINAL_ENUMS),
            error("TS2367", "s === w", PRIMITIVE_WEAK_COMPARABILITY),
        ],
    );
}

#[test]
fn the_pins_own_elaboration_of_an_arrow_keeps_its_errors() {
    // The pin's error of an arrow's result probes `Promise` for its
    // `async` hint, and in `submilli` mode the runtime's global scope has
    // none: the pin's unlocated TS2318 stays beside its TS2322 (D-852's
    // inclusion invariant; I-030, DIA-005); only the strict check's own
    // elaboration skips the probe.
    let source = "export const f: (a: number) => number = (x) => \"s\";\n";
    let codes = |pin: bool| -> Vec<String> {
        checked(source, pin)
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            .collect()
    };
    assert_eq!(codes(false), codes(true));
    assert!(
        codes(false).contains(&"TS2318".to_string()),
        "{:?}",
        codes(false)
    );
    assert!(
        codes(false).contains(&"TS2322".to_string()),
        "{:?}",
        codes(false)
    );
}

#[test]
fn a_strict_error_whose_reported_path_misses_the_hook_gives_the_hooks_reason() {
    // A discriminated target the pin accepts by decomposition: the
    // reported run's chain is the last member's, which the hook did not
    // fire on; the error is its head and the hook's reason.
    let source = "enum E {\n  A = 1,\n}\nexport function f(src: { k: \"a\" | \"b\"; e: number }): void {\n  const v: { k: \"a\"; e: E } | { k: \"b\"; e: E } = src;\n  void v;\n}\n";
    let found = rejected(source, "TS2322", "v", NOMINAL_ENUMS);
    let written = text(&found);
    assert!(
        written.contains("Type 'number' is not assignable to type 'E'"),
        "{found:#?}"
    );
    assert!(
        !written.contains("is not assignable to type '\"b\"'"),
        "{found:#?}"
    );
    // The pin elaborates a source's first signature; the hook fired in the
    // second.
    let source = "enum E {\n  A = 1,\n}\ninterface S {\n  f: { (x: string): E; (x: number): number };\n}\ninterface T {\n  f: (x: number) => E;\n}\nexport function g(s: S): void {\n  const w: T = s;\n  void w;\n}\n";
    let error = rejected(source, "TS2322", "w", NOMINAL_ENUMS);
    assert!(
        text(&error).contains("Type 'number' is not assignable to type 'E'"),
        "{error:#?}"
    );
    // A literal source at a target of no literal is named by its base
    // type, as the pin names it.
    let source = "class C<T extends { length: number }> {\n  constructor(x: T) {\n    void x;\n  }\n  foo<U extends T>(x: U) {\n    function bar<V extends U>(y: V) {\n      return y;\n    }\n    return bar;\n  }\n}\nconst c = new C({ length: 2 });\nexport const r = c.foo(\"\");\n";
    let error = rejected(source, "TS2345", "\"\"", READONLY_MEMBER_VIEW);
    let written = text(&error);
    assert!(
        written.contains(
            "Argument of type 'string' is not assignable to parameter of type '{ length: number; }'"
        ),
        "{error:#?}"
    );
    assert!(written.contains("read-only"), "{error:#?}");
}

// ---------------------------------------------------------------------
// I-793: an overload's compatibility with its implementation
// ---------------------------------------------------------------------

const IMPLEMENTATION: &str =
    "This overload signature is not compatible with its implementation signature.";

#[test]
fn an_overload_the_implementation_cannot_take_is_rejected() {
    // A method's overload wider than its implementation: a call through
    // it passes a number where the body reads a string.
    let error = rejected(
        "export class C {\n  m(x: string | number): string;\n  m(x: string): string {\n    return x.toUpperCase();\n  }\n}\n",
        "TS2394",
        "m",
        METHOD_PARAMETER_VARIANCE,
    );
    assert_eq!(error.message, IMPLEMENTATION, "{error:#?}");
    assert!(
        text(&error).contains("Type 'string | number' is not assignable to type 'string'"),
        "{error:#?}"
    );
    assert!(
        text(&error).contains("The implementation signature is declared here."),
        "{error:#?}"
    );
    // A constructor's, and the second of a method's overloads.
    rejected(
        "export class C {\n  constructor(x: string | number);\n  constructor(x: string) {\n    void x.length;\n  }\n}\n",
        "TS2394",
        "constructor",
        METHOD_PARAMETER_VARIANCE,
    );
    rejected(
        "export class D {\n  m(x: string): void;\n  m(x: string | number): void;\n  m(x: string): void {\n    void x.length;\n  }\n}\n",
        "TS2394",
        "m",
        METHOD_PARAMETER_VARIANCE,
    );
    // A fixed callback where the implementation calls a rest one.
    let error = rejected(
        "export function f(cb: (x: number) => number): number;\nexport function f(cb: (...xs: number[]) => number): number {\n  return cb(1, 2);\n}\n",
        "TS2394",
        "f",
        REST_AND_OVERRIDES,
    );
    assert_eq!(error.message, IMPLEMENTATION, "{error:#?}");
    // Two overloads it cannot take: one error, at the first, as the pin
    // reports one.
    rejected(
        "export class E {\n  m(x: string | number): void;\n  m(x: string | boolean): void;\n  m(x: string): void {\n    void x;\n  }\n}\n",
        "TS2394",
        "m",
        METHOD_PARAMETER_VARIANCE,
    );
}

#[test]
fn an_overload_a_member_or_container_row_rejects_is_rejected() {
    // Every hook of the strict assignability runs at the overload's
    // relation: a call through `{ a: number }` lets the body write a
    // string into the caller's object, through `number[]` push one into
    // the caller's array, and through `{ a: string }` hold a value whose
    // own `b` the body reads as a number.
    rejected(
        "export class D {\n  m(x: { a: number }): void;\n  m(x: { a: number | string }): void {\n    x.a = \"s\";\n  }\n}\n",
        "TS2394",
        "m",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected(
        "export function f(x: number[]): void;\nexport function f(x: (number | string)[]): void {\n  x.push(\"s\");\n}\n",
        "TS2394",
        "f",
        ARRAY_INVARIANCE,
    );
    rejected(
        "export function f(o: { a: string }): void;\nexport function f(o: { a: string; b?: number }): void {\n  void o;\n}\n",
        "TS2394",
        "f",
        OPTIONAL_MEMBER_WIDTH,
    );
    // A generic overload, at its type parameters' constraints: the pin's
    // erasure to `any` would pass every hook.
    rejected(
        "export function g<T extends number[]>(x: T): void;\nexport function g(x: (number | string)[]): void {\n  x.push(\"s\");\n}\n",
        "TS2394",
        "g",
        ARRAY_INVARIANCE,
    );
    // A method's type parameter kept fails even the pin's bivariant
    // relation of its parameter (`T` and `string` neither way), so its
    // failure is the erasure's, row O-193's, not the bivariance's (D-952).
    rejected(
        "export class C {\n  m<T extends string | number>(x: T): void;\n  m(x: string): void {\n    void x.length;\n  }\n}\n",
        "TS2394",
        "m",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    // A generic implementation, at the type arguments the overload infers
    // for it, each the strict check rejects at its constraint taken as the
    // constraint (D-907): through `number[]` the body pushes a string into
    // the caller's array, through `{ p: number }` writes one into `p`.
    rejected(
        "export function f(x: number[]): void;\nexport function f<U extends unknown[]>(x: U): void {\n  x.push(\"s\");\n}\n",
        "TS2394",
        "f",
        ARRAY_INVARIANCE,
    );
    rejected(
        "export class D {\n  m(x: { p: number }): void;\n  m<U extends { p: unknown }>(x: U): void {\n    x.p = \"s\";\n  }\n}\n",
        "TS2394",
        "m",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected(
        "export function k<T extends number[]>(x: T): void;\nexport function k<U extends unknown[]>(x: U): void {\n  x.push(\"s\");\n}\n",
        "TS2394",
        "k",
        ARRAY_INVARIANCE,
    );
    // A method's generic implementation, its type argument inferred from
    // `T` and taken at its constraint `string` (as the pin's inference
    // takes one that fails its constraint): `m(1)` runs a body that reads
    // a string; `T` kept fails the bivariant relation too (D-952).
    rejected(
        "export class C {\n  m<T extends string | number>(x: T): void;\n  m<U extends string>(x: U): void {\n    void x.length;\n  }\n}\n",
        "TS2394",
        "m",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    // A body parametric in its type parameter: `V` is inferred as `U`.
    accepted(
        "class List<T> {\n  data: T;\n  constructor(d: T) {\n    this.data = d;\n  }\n}\nexport function other<T extends List<U>, U>(): void {\n  function foo4<V>(x: T): void;\n  function foo4<V>(x: List<V>): void {\n    void x;\n  }\n  void foo4;\n}\n",
    );
}

#[test]
fn an_overload_whose_constraint_the_implementation_does_not_take_is_rejected() {
    // O-193 (I-823): a failure at the constraints no hook explains (a
    // function's parameter, which the pin's strict variance relates, at a
    // wider constraint), which the pin's erasure to `any` passes: `h(1)`
    // runs a body that reads a string's `length` of a number.
    let error = rejected(
        "export function h<T extends string | number>(x: T): void;\nexport function h(x: string): void {\n  void x.length;\n}\n",
        "TS2394",
        "h",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    assert_eq!(error.message, IMPLEMENTATION, "{error:#?}");
    // The relation's own elaboration, and the pin's note.
    for part in [
        "Types of parameters 'x' and 'x' are incompatible.",
        "Type 'string | number' is not assignable to type 'string'.",
        "The implementation signature is declared here.",
    ] {
        assert!(text(&error).contains(part), "{part}: {error:#?}");
    }
    // A generic implementation at a narrower constraint (its type argument
    // inferred from `string | number`, taken at its constraint).
    rejected(
        "export function h2<T extends string | number>(x: T): void;\nexport function h2<U extends string>(x: U): void {\n  void x.length;\n}\n",
        "TS2394",
        "h2",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    // A non-generic overload over a generic implementation it fails the
    // constraint of; an unconstrained type parameter (`unknown`); a
    // callback's parameter (`(v: T) => void` at `(v: string) => void`
    // relates `string` to `T`'s constraint, which a call can pass a
    // number to).
    rejected(
        "export function k(x: number): void;\nexport function k<U extends string>(x: U): void {\n  void x.length;\n}\n",
        "TS2394",
        "k",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    rejected(
        "export function u<T>(x: T): void;\nexport function u(x: string): void {\n  void x.length;\n}\n",
        "TS2394",
        "u",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    rejected(
        "export function c<T extends string | number>(x: T, f: (v: T) => void): void;\nexport function c(x: string, f: (v: string) => void): void {\n  f(x);\n}\n",
        "TS2394",
        "c",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    // A key of a type parameter, which a call can pass at any key its type
    // argument has (`get({ 0: "x" }, 0)` passes a number), and a member
    // of it by such a key: kept, related through `string | number |
    // symbol` and `unknown`, as `getBaseSignature`'s `keyof unknown` (that
    // is, `never`) is not (behavior review round 1).
    for (source, name) in [
        (
            "export function get<T, K extends keyof T>(o: T, k: K): T[K];\nexport function get(o: unknown, k: string): unknown {\n  void o;\n  return k.length;\n}\n",
            "get",
        ),
        (
            "export function get<T extends object, K extends keyof T>(o: T, k: K): T[K];\nexport function get(o: object, k: string): unknown {\n  void o;\n  return k.length;\n}\n",
            "get",
        ),
        (
            "export function key<T extends { a: number }, K extends keyof T>(o: T, k: K): void;\nexport function key(o: { a: number }, k: \"a\"): void {\n  void o;\n  void k;\n}\n",
            "key",
        ),
        (
            "export function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void;\nexport function set(o: unknown, k: string | number | symbol, v: string): void {\n  void o;\n  void k;\n  void v.length;\n}\n",
            "set",
        ),
    ] {
        rejected(source, "TS2394", name, OVERLOAD_TYPE_PARAMETER_ERASURE);
    }
    // The second of two overloads, the first compatible: one error, at it.
    rejected(
        "export function t(x: string): void;\nexport function t<T extends string | boolean>(x: T): void;\nexport function t(x: string): void {\n  void x.length;\n}\n",
        "TS2394",
        "t",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    // A static method (its type parameter kept fails the pin's bivariant
    // relation too, D-952) and a nested function: the site is every
    // overloaded declaration's.
    rejected(
        "export class S {\n  static s<T extends string | number>(x: T): void;\n  static s(x: string): void {\n    void x.length;\n  }\n}\n",
        "TS2394",
        "s",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
    rejected(
        "export function outer(): void {\n  function n<T extends string | number>(x: T): void;\n  function n(x: string): void {\n    void x.length;\n  }\n  n(\"a\");\n}\n",
        "TS2394",
        "n",
        OVERLOAD_TYPE_PARAMETER_ERASURE,
    );
}

#[test]
fn an_overload_whose_implementation_takes_its_constraint_is_accepted() {
    // The neighbours of O-193: an implementation that takes the
    // constraint, or a wider type; a constraint the implementation's
    // parameter holds; a generic implementation at the overload's
    // inferred type argument; a type parameter in the result only (return
    // types keep the pin's answer).
    accepted(
        "export function h<T extends string | number>(x: T): void;\nexport function h(x: string | number): void {\n  void x;\n}\n",
    );
    accepted(
        "export function h<T extends string>(x: T): void;\nexport function h(x: string | number): void {\n  void x;\n}\n",
    );
    accepted(
        "export function g<T extends string>(x: T): T;\nexport function g<U extends string>(x: U): U {\n  return x;\n}\n",
    );
    accepted("export function r<T>(): T[];\nexport function r(): unknown[] {\n  return [];\n}\n");
    accepted(
        "export function e<K extends \"a\" | \"b\">(k: K): void;\nexport function e(k: string): void {\n  void k.length;\n}\n",
    );
    // A key of a type parameter at every key, and its member at
    // `unknown`; a key of a string's keys only.
    accepted(
        "export function get<T, K extends keyof T>(o: T, k: K): T[K];\nexport function get(o: unknown, k: string | number | symbol): unknown {\n  void o;\n  return k;\n}\n",
    );
    accepted(
        "export function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void;\nexport function set(o: unknown, k: string | number | symbol, v: unknown): void {\n  void o;\n  void k;\n  void v;\n}\n",
    );
    accepted(
        "export function s<T, K extends keyof T & string>(o: T, k: K): void;\nexport function s(o: unknown, k: string): void {\n  void o;\n  void k.length;\n}\n",
    );
    // A bound that holds an outer type parameter (`U extends T`), kept as
    // it is, in a function and in a generic class's method (behavior and
    // rust review round 2: at its base constraint `T` was `unknown`).
    accepted(
        "export function outer<T>(t: T): void {\n  function f<U extends T>(x: U): void;\n  function f(x: T): void {\n    void x;\n  }\n  f(t);\n}\n",
    );
    accepted(
        "export function outer<T extends { a: number }>(t: T): void {\n  function f<U extends T>(x: U): void;\n  function f(x: T): void {\n    void x.a;\n  }\n  f(t);\n}\n",
    );
    accepted(
        "export class C<T> {\n  f<U extends T>(x: U): void;\n  f(x: T): void {\n    void x;\n  }\n}\n",
    );
    // A generic implementation whose instance the overload infers
    // (`T = string`) does not take it, but its base signature (`T` at
    // `string | number`) does: no call can misuse it.
    accepted(
        "export function f(x: string, y: number): void;\nexport function f<T extends string | number>(x: T, y: T): void {\n  void x;\n  void y;\n}\n",
    );
}

#[test]
fn an_overload_whose_type_parameter_a_body_can_misuse_in_any_position_is_rejected() {
    // A type parameter is kept, not taken at its constraint, which proves
    // only a covariant position (behavior and rust review round 2,
    // D-952): a callback's parameter takes no `string` the body passes it
    // (`f<"x">((v: "x") => …)`), an event map's member none of another
    // event's, and a `T[]` (row `array-invariance`) no `number` the body
    // pushes into a caller's `1[]`.
    for source in [
        "export function f<T extends string>(cb: (v: T) => void): void;\nexport function f(cb: (v: string) => void): void {\n  cb(\"a\");\n}\n",
        "interface Events {\n  a: number;\n  b: string;\n}\nexport function f<K extends keyof Events>(k: K, cb: (v: Events[K]) => void): void;\nexport function f(k: keyof Events, cb: (v: number | string) => void): void {\n  void k;\n  cb(\"str\");\n}\n",
    ] {
        rejected(source, "TS2394", "f", OVERLOAD_TYPE_PARAMETER_ERASURE);
    }
    for source in [
        "export function f<T extends number>(x: T[]): void;\nexport function f(x: number[]): void {\n  x.push(2);\n}\n",
        "export function f<T extends string, U extends T[]>(x: U): void;\nexport function f(x: string[]): void {\n  x.push(\"b\");\n}\n",
    ] {
        rejected(source, "TS2394", "f", ARRAY_INVARIANCE);
    }
}

#[test]
fn an_overload_of_a_circular_constraint_keeps_the_pins_errors_alone() {
    // The pin's TS2313 at each type parameter; no relation of a constraint
    // it cannot resolve adds a TS2394 (rust review round 2).
    let source = "export function f<T extends U, U extends T>(x: T): void;\nexport function f(x: string): void {\n  void x;\n}\n";
    let pin = checked(source, true);
    let ours = checked(source, false);
    assert_eq!(seen(source, &ours), seen(source, &pin), "{source}");
    assert!(
        ours.iter()
            .all(|diagnostic| diagnostic.code.to_string() == "TS2313"),
        "{ours:#?}"
    );
    assert_eq!(ours.len(), 2, "{ours:#?}");
}

#[test]
fn overloads_the_implementation_takes_are_accepted() {
    // An overload's own rest at fixed parameters: a call through it is
    // lowered to the implementation's signature, whose slots its
    // arguments fill (O-35 holds for a callback's signatures only).
    accepted(
        "export function r(...xs: [number, number]): void;\nexport function r(a: number, b: number): void {\n  void a;\n  void b;\n}\n",
    );
    accepted(
        "export function q(...xs: number[]): void;\nexport function q(a?: number, b?: number): void {\n  void a;\n  void b;\n}\n",
    );
    accepted(
        "export function f(x: string): void;\nexport function f(x: number): void;\nexport function f(x: string | number): void {\n  void x;\n}\n",
    );
    accepted(
        "export class C {\n  m(x: string): string;\n  m(x: number): string;\n  m(x: string | number): string {\n    return String(x);\n  }\n  constructor(x: string);\n  constructor(x: number);\n  constructor(x: string | number) {\n    void x;\n  }\n}\n",
    );
    accepted(
        "export function g(cb: (...xs: number[]) => number): number;\nexport function g(cb: (...xs: number[]) => number): number {\n  return cb(1, 2);\n}\n",
    );
    accepted(
        "export function h(cb: (x: number) => number): number;\nexport function h(cb: (x: number) => number): number {\n  return cb(1);\n}\n",
    );
    // Return types keep the pin's answer, related either way.
    accepted(
        "export function k(x: string): string;\nexport function k(x: string): string | number {\n  return x;\n}\n",
    );
    // A generic overload is related with its type parameters kept.
    accepted(
        "export function p<T>(x: T): T;\nexport function p(x: unknown): unknown {\n  return x;\n}\n",
    );
    accepted(
        "export function q<T extends number[]>(x: T, f: (v: T) => void): void;\nexport function q<U extends readonly number[]>(x: U, f: (v: U) => void): void {\n  f(x);\n}\n",
    );
}

#[test]
fn an_overload_the_pin_rejects_keeps_the_pins_error_alone() {
    let source = "export function f(x: string): number;\nexport function f(x: number): string {\n  return \"\";\n}\n";
    let pin = checked(source, true);
    let ours = checked(source, false);
    assert_eq!(seen(source, &ours), seen(source, &pin), "{source}");
    assert_eq!(ours.len(), 1, "{ours:#?}");
}

#[test]
fn many_overloads_are_checked_in_linear_time() {
    let time = |count: usize| {
        let mut source = String::new();
        for i in 0..count {
            let _ = writeln!(
                source,
                "export function f{i}(x: string): void;\nexport function f{i}(x: number): void;\nexport function f{i}(x: string | number): void {{\n  void x;\n}}\nexport class C{i} {{\n  m(x: string | number): void;\n  m(x: string): void {{\n    void x;\n  }}\n}}"
            );
        }
        timed(&source, |ours| {
            assert_eq!(ours.len(), count, "{:#?}", ours.first());
        })
    };
    let small = time(200);
    let large = time(1_600);
    assert!(
        large < small * 16 + Duration::from_millis(200),
        "{small:?} {large:?}"
    );
}

// ---------------------------------------------------------------------
// I-799: a function expression inside a held literal
// ---------------------------------------------------------------------

const FIELD: &str = "function field<F extends (x: number) => number>(o: { m: F & { tag?: 1 } }): number {\n  return o.m(1);\n}\n";

#[test]
fn a_function_expression_written_in_a_held_literal_is_held_there_alone() {
    // The arrow is a fresh value nothing else holds: its optional member
    // `tag` is the target's to add, as the literal's own are.
    accepted(&format!(
        "{FIELD}field({{ m: (x: number): number => x * 2 }});\n"
    ));
    accepted(&format!(
        "{FIELD}field({{ m: ((x: number): number => x * 2) }});\n"
    ));
    accepted(&format!(
        "{FIELD}field({{ m: function (x: number): number {{\n  return x;\n}} }});\n"
    ));
    // A method the literal declares is its own function too.
    accepted(&format!(
        "{FIELD}field({{\n  m(x: number): number {{\n    return x;\n  }},\n}});\n"
    ));
}

#[test]
fn a_function_held_elsewhere_in_a_held_literal_is_still_rejected() {
    // `fn` is held by its binding at a type of no `tag`, written through
    // the target's.
    rejected(
        &format!("{FIELD}const fn = (x: number): number => x * 2;\nfield({{ m: fn }});\n"),
        "TS2322",
        "m",
        OPTIONAL_MEMBER_WIDTH,
    );
    // A spread's member copies the function another literal holds.
    for held in [
        "const lit = { m: (x: number): number => x };\n",
        "const lit = {\n  m(x: number): number {\n    return x;\n  },\n};\n",
    ] {
        rejected(
            &format!("{FIELD}{held}field({{ ...lit }});\n"),
            "TS2345",
            "{ ...lit }",
            OPTIONAL_MEMBER_WIDTH,
        );
    }
    rejected(
        "const fn = (x: number): number => x;\nexport const w: { m: ((x: number) => number) & { tag?: 1 } } = { m: fn };\n",
        "TS2322",
        "m",
        OPTIONAL_MEMBER_WIDTH,
    );
    // A shorthand member reads its binding's function.
    rejected(
        "const m = (x: number): number => x;\nexport const w: { m: ((x: number) => number) & { tag?: 1 } } = { m };\n",
        "TS2322",
        "m",
        OPTIONAL_MEMBER_WIDTH,
    );
}

// ---------------------------------------------------------------------
// I-805: prelude containers' subclasses and entries
// ---------------------------------------------------------------------

#[test]
fn a_subclass_of_a_prelude_container_at_its_readonly_view_is_accepted() {
    accepted(
        "class MyMap extends Map<string, number> {}\nexport const r: ReadonlyMap<string, number | string> = new MyMap();\n",
    );
    accepted(
        "class Gen<V> extends Map<string, V> {}\nclass Gen2 extends Gen<number> {}\nexport const r: ReadonlyMap<string, number | string> = new Gen2();\nexport const s: ReadonlyMap<string, number | string> = new Gen<number>();\n",
    );
    accepted(
        "class MySet extends Set<number> {}\nexport const s: ReadonlySet<number | string> = new MySet();\n",
    );
    // Three levels, whose middle base is an instantiated reference no
    // relation resolved the members of; a class of members of other names.
    accepted(
        "class A extends Map<string, number> {}\nclass B extends A {}\nclass C extends B {}\nexport const r: ReadonlyMap<string, number | string> = new C();\n",
    );
    accepted(
        "class A extends Map<string, number> {}\nclass B extends A {}\nclass C<T> extends B {\n  t: T[] = [];\n}\nexport const r: ReadonlyMap<string, number | string> = new C<boolean>();\n",
    );
    accepted(
        "class M extends Map<string, number> {\n  extra = 1;\n  total(): number {\n    return this.extra;\n  }\n}\nexport const r: ReadonlyMap<string, number | string> = new M();\n",
    );
}

#[test]
fn a_subclass_chain_is_followed_to_its_container_for_64_bases() {
    use std::fmt::Write as _;
    // `prelude_container_base` follows at most 64 classes from the source
    // to the prelude's container; past them the class relates
    // structurally, where its iterator's entry tuples hold the map's
    // values at their own type (`array-invariance`).
    let chain = |classes: usize| -> String {
        let mut source = String::from("class C0 extends Map<string, number[]> {}\n");
        for i in 1..classes {
            let _ = writeln!(source, "class C{i} extends C{} {{}}", i - 1);
        }
        source
    };
    // `C62`: 63 classes, then `Map`, its 64th step.
    accepted(&format!(
        "{}export const r: ReadonlyMap<string, readonly number[]> = new C62();\n",
        chain(63)
    ));
    let source = format!(
        "{}export const r: ReadonlyMap<string, readonly number[]> = new C63();\n",
        chain(64)
    );
    rejected(&source, "TS2322", "r", ARRAY_INVARIANCE);
}

#[test]
fn a_subclass_that_declares_a_containers_member_stays_invariant() {
    // An override's results are its own: an `iterator()` or `entries()`
    // that gives a stored tuple, which a write through the view reaches.
    rejected(
        "class M extends Map<string, number> {\n  stored: [string, number] = [\"a\", 1];\n  override iterator(): Iterator<[string, number]> {\n    const s = this.stored;\n    let done = false;\n    return {\n      next(): IteratorResult<[string, number]> {\n        if (done) return { done: true, value: undefined };\n        done = true;\n        return { done: false, value: s };\n      },\n    };\n  }\n}\nconst m = new M();\nexport const i: Iterable<[string, number | string]> = m;\nfor (const e of i) { e[1] = \"s\"; }\nexport const n: number = m.stored[1];\n",
        "TS2322",
        "i",
        ARRAY_INVARIANCE,
    );
    rejected(
        "class M extends Map<string, number> {\n  stored: [string, number] = [\"a\", 1];\n  override entries(): Iterator<[string, number]> {\n    const s = this.stored;\n    let done = false;\n    return {\n      next(): IteratorResult<[string, number]> {\n        if (done) return { done: true, value: undefined };\n        done = true;\n        return { done: false, value: s };\n      },\n    };\n  }\n}\nconst m = new M();\nexport const r: ReadonlyMap<string, number | string> = m;\nconst it = r.entries().next();\nif (!it.done) { it.value[1] = \"s\"; }\nexport const n: number = m.stored[1];\n",
        "TS2322",
        "r",
        ARRAY_INVARIANCE,
    );
    rejected(
        "class S extends Set<number> {\n  stored: [number, number] = [1, 1];\n  override entries(): Iterator<[number, number]> {\n    const s = this.stored;\n    return { next: (): IteratorResult<[number, number]> => ({ done: false, value: s }) };\n  }\n}\nexport const r: ReadonlySet<number | string> = new S();\n",
        "TS2322",
        "r",
        ARRAY_INVARIANCE,
    );
    // A member of a computed name is taken to be one.
    rejected(
        "class M extends Map<string, number> {\n  [\"k\"](): number {\n    return 1;\n  }\n}\nexport const r: ReadonlyMap<string, number | string> = new M();\n",
        "TS2322",
        "r",
        ARRAY_INVARIANCE,
    );
    // A chain past its bound reaches no container.
    let mut source = String::from("class C0 extends Map<string, number> {}\n");
    for i in 1..70 {
        let _ = writeln!(source, "class C{i} extends C{} {{}}", i - 1);
    }
    source.push_str("export const r: ReadonlyMap<string, number | string> = new C69();\n");
    rejected(&source, "TS2322", "r", ARRAY_INVARIANCE);
}

#[test]
fn a_maps_entries_at_an_iterable_of_wider_tuples_are_accepted() {
    // Each iteration makes a fresh entry tuple: nothing else holds it.
    accepted(
        "const m = new Map<string, number>();\nexport const i: Iterable<[string, number | string]> = m;\n",
    );
    accepted(
        "class MyMap extends Map<string, number> {}\nexport const i: Iterable<[string, number | string]> = new MyMap();\n",
    );
    accepted(
        "const m = new Map<string, number>();\nexport const i: Iterable<readonly [string, number | string]> = m;\n",
    );
}

#[test]
fn a_containers_values_or_a_mutable_view_stay_invariant() {
    // The entries are fresh, the arrays the map holds are not.
    rejected(
        "const m = new Map<string, number[]>();\nexport const i: Iterable<[string, (number | string)[]]> = m;\n",
        "TS2322",
        "i",
        ARRAY_INVARIANCE,
    );
    rejected(
        "class MyMap extends Map<string, number> {}\nexport const m: Map<string, number | string> = new MyMap();\n",
        "TS2322",
        "m",
        ARRAY_INVARIANCE,
    );
    rejected(
        "export const i: Iterable<(number | string)[]> = new Set<number[]>();\n",
        "TS2322",
        "i",
        ARRAY_INVARIANCE,
    );
}

// ---------------------------------------------------------------------
// I-808: literals at parameters of one type argument
// ---------------------------------------------------------------------

#[test]
fn literals_at_parameters_of_one_type_argument_are_accepted() {
    // `T` is taken as its constraint `unknown[]` (D-907): each literal is
    // held by its parameter alone.
    accepted(
        "function pair<T extends unknown[]>(a: T, b: T): number {\n  return a.length + b.length;\n}\npair([1], [2]);\n",
    );
    accepted(
        "function three<T extends unknown[]>(a: T, b: T, c: T): number {\n  return a.length + b.length + c.length;\n}\nthree([1], [2], [3]);\n",
    );
}

#[test]
fn an_array_held_elsewhere_at_a_parameter_of_the_type_argument_is_still_rejected() {
    // `xs` is held at `number[]` by the caller, at `unknown[]` by `pair`,
    // which may write a string into it.
    rejected(
        "function pair<T extends unknown[]>(a: T, b: T): number {\n  return a.length + b.length;\n}\nexport function k(xs: number[]): void {\n  pair(xs, [2]);\n}\n",
        "TS2345",
        "xs",
        ARRAY_INVARIANCE,
    );
    // A callback receives the literal at the pin's `number[]`, while the
    // body may write a string into it at `unknown[]`.
    rejected(
        "function h<T extends unknown[]>(a: T, cb: (x: T) => void): void {\n  cb(a);\n}\nh([1], (x: number[]): void => {\n  void x;\n});\n",
        "TS2345",
        "[1]",
        ARRAY_INVARIANCE,
    );
}

// ---------------------------------------------------------------------
// I-809: a literal whose element or member is an assignment
// ---------------------------------------------------------------------

#[test]
fn an_assignment_inside_a_literal_held_at_its_own_type_is_accepted() {
    accepted("let a: unknown[] = [];\nexport const b: unknown[] = [(a = [])];\nvoid a;\n");
    accepted(
        "let o: { p: number } = { p: 1 };\nexport const c: { q: unknown } = { q: (o = { p: 2 }) };\nvoid o;\n",
    );
    // Nested, each literal held by its assignment's target and its slot at
    // one type but for `undefined`.
    accepted(
        "type O = { p?: O };\nexport function h(o0: O, o1: O, o2: O, o3: O): void {\n  o0 = { p: (o1 = { p: (o2 = { p: (o3 = {}) }) }) };\n  void [o0, o1, o2, o3];\n}\n",
    );
}

#[test]
fn an_assignment_inside_a_literal_held_at_another_type_is_still_rejected() {
    // `a` holds the inner array at `unknown[]`, `b` at `number[]`.
    // (Elaborated at the element, I-783.)
    rejected(
        "let a: unknown[] = [];\nexport const b: number[][] = [(a = [])];\nvoid a;\n",
        "TS2322",
        "a = []",
        ARRAY_INVARIANCE,
    );
    rejected(
        "let a: unknown[] = [];\nexport const b: number[][] = [(a = [1])];\nvoid a;\n",
        "TS2322",
        "a",
        ARRAY_INVARIANCE,
    );
    // `w` holds the inner literal at `{ p?: number }`, `x.k` at
    // `{ p?: string }`.
    rejected(
        "let w: { p?: number } = {};\nexport const x: { k: { p?: string } } = { k: (w = {}) };\nvoid w;\n",
        "TS2322",
        "k",
        OPTIONAL_MEMBER_WIDTH,
    );
    // `o6` holds the inner literal at `{ p: unknown }`, the array's
    // element at `{ p: number }`.
    let found = checked(
        "let o6: { p: unknown } = { p: 1 };\nexport const s: { p: number }[] = [(o6 = { p: 1 })];\nvoid o6;\n",
        false,
    );
    assert!(!found.is_empty(), "{found:#?}");
}
