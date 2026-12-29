//! The rule after the check of a spread argument whose length decides
//! which parameter takes a value (PRF-007, `spread_rules`; row
//! `spread-position-shift`, O-145, STC0091) or whose elements TypeScript
//! checks against one of several (row `spread-over-optionals`, O-294, of the
//! same code), or whose optional elements TypeScript counts among a rest
//! parameter's (row `optional-spread-last`, O-583; PRF-158), through the
//! API. TypeScript accepts each rejected program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// Each diagnostic of `source`: the text it is at, its message and help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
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

fn accepted(source: &str) {
    assert_eq!(found(source), [], "{source}");
}

const REPAIR: &str = "pass the elements explicitly, or spread a tuple of fixed length";

/// That `source` has the rule's errors alone, at the spreads `spreads`,
/// each with its message.
fn rejected(source: &str, spreads: &[(&str, &str)]) {
    let expected: Vec<(String, String, Vec<String>)> = spreads
        .iter()
        .map(|(at, message)| {
            (
                (*at).to_string(),
                (*message).to_string(),
                vec![REPAIR.to_string()],
            )
        })
        .collect();
    assert_eq!(found(source), expected, "{source}");
}

/// The message of a spread of `spread` before the argument `value`, which
/// TypeScript checks against `parameter`.
fn shifts(value: &str, parameter: &str, spread: &str) -> String {
    format!(
        "TypeScript checks `{value}` against the parameter `{parameter}`, but the length of `{spread}`, known only at run time, decides which parameter takes it"
    )
}

const F: &str = "function f(a: number, b?: string, c?: number): string { return typeof b; }\n";

#[test]
fn a_spread_of_unknown_length_before_a_fixed_parameters_argument_is_rejected() {
    for (parameters, call, at, spread, value, parameter) in [
        // A tuple of an optional element.
        ("s: [number, string?]", "f(...s, 5)", "...s", "s", "5", "c"),
        // An array, a `Set`, a union of tuples of two lengths, a type
        // parameter's by its bound.
        ("s: string[]", "f(1, ...s, 5)", "...s", "s", "5", "c"),
        ("s: Set<string>", "f(1, ...s, 5)", "...s", "s", "5", "c"),
        ("s: [string] | []", "f(1, ...s, 5)", "...s", "s", "5", "c"),
        // An argument that is a spread too.
        (
            "s: [number, string?], t: [number]",
            "f(...s, ...t)",
            "...s",
            "s",
            "...t",
            "c",
        ),
    ] {
        rejected(
            &format!("{F}function g({parameters}): string {{\n  return {call};\n}}\n"),
            &[(at, &shifts(value, parameter, spread))],
        );
    }
    rejected(
        &format!(
            "{F}function g<T extends readonly string[]>(s: T): string {{\n  return f(1, ...s, 5);\n}}\n"
        ),
        &[("...s", &shifts("5", "c", "s"))],
    );
    // A `new`, and an argument whose static place is the rest parameter's
    // and whose own may be a fixed one's.
    rejected(
        "class C {\n  constructor(a: number, b?: string, c?: number) {}\n}\nfunction g(s: [number, string?]): C {\n  return new C(...s, 5);\n}\n",
        &[("...s", &shifts("5", "c", "s"))],
    );
    rejected(
        "function r(a?: string, ...rest: number[]): string { return typeof a; }\nfunction g(s: [string?]): string {\n  return r(...s, 5);\n}\n",
        &[("...s", &shifts("5", "rest", "s"))],
    );
}

#[test]
fn the_message_names_the_rest_parameter_or_none_past_the_others() {
    rejected(
        "function k(a: number, ...args: [b?: string, c?: number]): void {}\nfunction g(s: [number, string?]): void {\n  k(...s, 5);\n}\n",
        &[("...s", &shifts("5", "args", "s"))],
    );
    // (TypeScript lets a spread past the parameters be.)
    rejected(
        "function f(a?: string): void {}\nfunction g(s: string[], t: [number]): void {\n  f(...s, ...t);\n}\n",
        &[(
            "...s",
            "TypeScript checks `...t` against no parameter, but the length of `s`, known only at run time, decides which parameter takes it",
        )],
    );
}

#[test]
fn each_spread_that_shifts_an_argument_has_its_error_once() {
    rejected(
        "function h(a?: number, b?: number, c?: number, d?: number): void {}\nfunction g(s: [number?], t: [number?]): void {\n  h(...s, 1, ...t, 2);\n}\n",
        &[
            ("...s", &shifts("1", "b", "s")),
            ("...t", &shifts("2", "d", "t")),
        ],
    );
}

#[test]
fn a_spread_of_any_length_into_a_closed_tuples_rest_is_rejected() {
    let message = "the length of `xs`, known only at run time, may give the rest parameter more elements than its tuple type has";
    for source in [
        "function k(...args: [number, string?]): number { return args.length; }\nfunction g(xs: string[]): number {\n  return k(1, ...xs);\n}\n",
        "function g(k: (...args: [number, string?]) => number, xs: string[]): number {\n  return k(1, ...xs);\n}\n",
    ] {
        rejected(source, &[("...xs", message)]);
    }
}

#[test]
fn the_elements_after_a_tuples_rest_element_shift_by_its_own_length() {
    // (Of `[number, ...string[], boolean]`: the last element runs at the
    // position of `b` where the rest element gives none.)
    let source = "function f(a: number, b?: string, ...c: (string | boolean)[]): void {}\nfunction g(s: [number, ...string[], boolean]): void {\n  f(...s);\n}\n";
    let errors: Vec<_> = found(source)
        .into_iter()
        .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "))
        .collect();
    assert_eq!(
        errors,
        [(
            "...s".to_string(),
            "TypeScript checks the elements after the rest element of `s` by their places in its type, but its length, known only at run time, decides which parameters take them".to_string(),
            vec![REPAIR.to_string()]
        )]
    );
}

#[test]
fn a_spread_that_shifts_nothing_is_accepted() {
    for body in [
        // Of a known length, wherever it is.
        "const s: [number, string] = [1, \"a\"]; f(...s, 5);",
        "const s: [] = []; f(...s, 1, \"a\");",
        "f(...[1, \"a\"] as [number, string], 5);",
        "const s = [1, \"a\"] as const; f(...s, 5);",
        // Of a union's members of one length.
        "const s: [number, string] | [number, undefined] = [1, \"a\"]; f(...s, 5);",
        // The last argument, or before a spread of nothing.
        "const s: [number, string?] = [1]; f(...s);",
        "const s: [number, string?] = [1]; const none: [] = []; f(...s, ...none);",
        "const xs: string[] = []; one(1, ...xs);",
        // Among the arguments of an array's rest parameter.
        "const xs = [1, 2]; Math.max(...xs, 0); Math.max(0, ...xs, ...xs, 3);",
        "const xs: number[] = []; const ys = [0]; ys.push(...xs, 1); console.log(ys);",
        "const s: number[] = []; r(1, \"a\", ...s, 5);",
        // A rest parameter of a tuple with a rest element.
        "const xs: number[] = []; rest(\"a\", ...xs, 5);",
    ] {
        let source = format!(
            "{F}function one(a: number, b?: string): void {{}}\nfunction r(a: number, b: string, ...c: number[]): void {{}}\nfunction rest(...a: [string, ...number[]]): void {{}}\nfunction g(): void {{\n  {body}\n}}\n"
        );
        let errors: Vec<_> = found(&source)
            .into_iter()
            .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "))
            .collect();
        assert_eq!(errors, [], "{source}");
    }
}

#[test]
fn a_circular_reads_spread_is_judged_at_its_variables_type() {
    // (Rows `circular-pattern-read` and `any-ban`: the check records the
    // read of `s` as `any`, and its variable's type is `[number]`.)
    let program = |items: &str| {
        format!(
            "function id<T>(x: T): T {{\n  return x;\n}}\nfunction pair(a?: number, b?: number): number {{\n  return (a ?? 0) + (b ?? 0);\n}}\nconst [s, t = id(pair(...s, 3))] = id([{items}]);\nfunction main(): void {{}}\n"
        )
    };
    accepted(&program("[4] as [number]"));
    rejected(
        &program("[4] as [number?]"),
        &[("...s", &shifts("3", "b", "s"))],
    );
}

#[test]
fn a_call_with_an_error_of_typescripts_has_that_error_alone() {
    let errors = found(&format!(
        "{F}function g(s: [number, string?]): string {{\n  return f(...s, \"x\");\n}}\n"
    ));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].1.starts_with("Argument of type "), "{errors:?}");
}

#[test]
fn calls_of_many_spreads_and_a_wide_tuple_are_checked_within_a_time_bound() {
    let mut source = String::from(
        "function r(...xs: (number | undefined)[]): void {}\nfunction f(a?: number): void {}\n",
    );
    let wide = vec!["number?"; 1_000].join(", ");
    writeln!(source, "function g(s: [{wide}], n: number[]): void {{").unwrap();
    for _ in 0..1_000 {
        writeln!(source, "  r(...s);").unwrap();
    }
    writeln!(source, "  r({}1);", "...n, ".repeat(5_000)).unwrap();
    writeln!(source, "}}").unwrap();
    let started = Instant::now();
    assert_eq!(found(&source).len(), 0);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_tuple_that_spreads_a_type_parameter_is_as_long_as_its_bound() {
    let g = "function g(a: number, b?: string, c?: number): void {}\nfunction h(a: number, b?: string, ...r: number[]): void {}\n";
    accepted(&format!(
        "{g}function f<T extends [string]>(t: [number, ...T], u: T): void {{\n  g(...t, 5);\n  h(...[1, ...u], 5);\n  g(1, ...u, 5);\n}}\n"
    ));
    accepted(&format!(
        "{g}function f<T extends [\"x\"] | [\"y\"]>(t: [number, ...T], u: T): void {{\n  g(...t, 5);\n  g(...[1, ...u], 5);\n}}\n"
    ));
    for bound in ["[string?]", "[string] | []", "string[]"] {
        let errors = found(&format!(
            "{g}function f<T extends {bound}>(t: [number, ...T]): void {{\n  g(...t, 5);\n}}\n"
        ));
        assert_eq!(errors.len(), 1, "{bound}: {errors:?}");
        assert_eq!(errors[0].0, "...t", "{bound}");
    }
}

#[test]
fn a_tuple_that_spreads_a_long_chain_of_bounds_is_read_without_recursion() {
    // `T1 extends [...T0, 1]` and so on: a chain of tuples has a length,
    // one from an array none.
    let chain = |first: &str| {
        let mut source = format!(
            "interface A extends Array<number> {{}}\nfunction g(a?: unknown, ...xs: unknown[]): void {{}}\nfunction f<T0 extends {first}"
        );
        for level in 1..2_000 {
            write!(source, ", T{level} extends [...T{}, 1]", level - 1).unwrap();
        }
        source.push_str(">(y: [...T1999, 1]): void { g(...y, 1); }\n");
        source
    };
    accepted(&chain("[1]"));
    // (TypeScript writes an array's bound into the next tuple, and leaves
    // an interface's over one, whose chain alone is long.)
    for first in ["number[]", "A"] {
        let errors = found(&chain(first));
        assert_eq!(errors.len(), 1, "{first}: {errors:?}");
        assert_eq!(errors[0].0, "...y", "{first}");
    }
}

/// The message of a spread of `spread`, of elements of the type `ty`, which
/// TypeScript checks against `checked` alone and `untaken`, of the type
/// `holds`, may take.
fn over(spread: &str, ty: &str, checked: &str, untaken: &str, holds: &str) -> String {
    format!(
        "TypeScript checks the elements of `{spread}`, of type `{ty}`, against the parameter `{checked}` alone, but its length, known only at run time, may give one to the parameter `{untaken}`, which takes a `{holds}`"
    )
}

#[test]
fn a_spread_over_optional_parameters_of_other_types_is_rejected() {
    let to_number = |spread: &str| over(spread, "string", "b", "c", "number | undefined");
    for (parameters, call, at, message) in [
        ("s: string[]", "f(1, ...s)", "...s", to_number("s")),
        ("s: Set<string>", "f(1, ...s)", "...s", to_number("s")),
        ("s: readonly string[]", "f(1, ...s)", "...s", to_number("s")),
        // The rest parameter takes what is past the optional one.
        (
            "s: number[]",
            "g(...s)",
            "...s",
            over("s", "number", "a", "r", "string"),
        ),
    ] {
        rejected(
            &format!(
                "{F}function g(a?: number, ...r: string[]): void {{}}\nfunction h({parameters}): void {{\n  {call};\n}}\n"
            ),
            &[(at, &message)],
        );
    }
}

/// A tuple gives any number of its rest element's values alone, from that
/// element's place on. (Its type is not lowered: `tuple-rest`.)
#[test]
fn a_tuples_rest_element_over_optional_parameters_is_rejected() {
    let declared = "function t(a: number, b?: string, c?: string, d?: boolean): void {}\nfunction u(a: number, b?: string, d?: boolean): void {}\nfunction all(a: number, b?: string, c?: string): void {}\n";
    let errors = |head: &str, call: &str| -> Vec<(String, String)> {
        found(&format!(
            "{declared}function h{head}: void {{\n  {call};\n}}\n"
        ))
        .into_iter()
        .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "))
        .map(|(at, message, _)| (at, message))
        .collect()
    };
    for (head, call, checked) in [
        ("(s: [string, ...string[]])", "t(1, ...s)", "c"),
        ("<T extends string[]>(s: [string, ...T])", "t(1, ...s)", "c"),
        ("(s: string[] | [string])", "u(1, ...s)", "b"),
    ] {
        assert_eq!(
            errors(head, call),
            [(
                "...s".to_string(),
                over("s", "string", checked, "d", "boolean | undefined")
            )],
            "{head}: {call}"
        );
    }
    assert_eq!(errors("(s: [string, ...string[]])", "all(1, ...s)"), []);
}

#[test]
fn a_spread_whose_every_parameter_takes_its_elements_is_accepted() {
    let declared = "function f(a: number, b?: string, c?: number): void {}\nfunction same(a: number, b?: string, c?: string): void {}\nfunction wide(a: number, b?: string, c?: string | number): void {}\nfunction last(a: number, b?: string): void {}\nfunction rest(a: number, ...r: string[]): void {}\nfunction mixed(a?: string, ...r: string[]): void {}\n";
    for (parameters, call) in [
        ("s: string[]", "same(1, ...s)"),
        ("s: string[]", "wide(1, ...s)"),
        // Past the last parameter JavaScript drops an element.
        ("s: string[]", "last(1, ...s)"),
        ("s: string[]", "rest(1, ...s)"),
        ("s: string[]", "mixed(...s)"),
        // The repairs: the elements, or a tuple of a length.
        ("s: string[]", "f(1, s[0], 2)"),
        ("s: [string, number]", "f(1, ...s)"),
        ("s: [string]", "f(1, ...s)"),
    ] {
        accepted(&format!(
            "{declared}function h({parameters}): void {{\n  {call};\n}}\n"
        ));
    }
}

#[test]
fn many_spreads_over_many_optional_parameters_are_checked_within_a_time_bound() {
    let parameters: Vec<String> = (0..1_000).map(|at| format!("p{at}?: string")).collect();
    let mut source = format!(
        "function f({}, z?: number): void {{}}\n",
        parameters.join(", ")
    );
    writeln!(source, "function g(s: string[]): void {{").unwrap();
    for _ in 0..1_000 {
        writeln!(source, "  f(...s);").unwrap();
    }
    writeln!(source, "}}").unwrap();
    let started = Instant::now();
    assert_eq!(found(&source).len(), 1_000);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_spread_that_shifts_a_rest_parameters_own_elements_is_rejected() {
    // Row `optional-spread-generic-rest` (O-170): a rest of a type
    // parameter's type, of a tuple's and of a union of tuples (I-410).
    for (declared, call, at, value, parameter, spread) in [
        (
            "function h<T extends number[]>(f: (a: number, b?: number, ...ys: T) => number, xs: T, pair: [number, number?]): number",
            "f(...pair, ...xs)",
            "...pair",
            "...xs",
            "ys",
            "pair",
        ),
        (
            "function f(a: number, b?: number, ...ys: [number, number]): number { return ys.length; }\nfunction g(opt: [number, number?], xs: [number, number]): number",
            "f(...opt, ...xs)",
            "...opt",
            "...xs",
            "ys",
            "opt",
        ),
        (
            "function u(...xs: [number, string | undefined, number] | [boolean]): number { return xs.length; }\nfunction g(one: [number, string?]): number",
            "u(...one, 5)",
            "...one",
            "5",
            "xs",
            "one",
        ),
        (
            "function f(a: number, ...xs: [number | undefined, number] | [string]): number { return xs.length; }\nfunction g(opt: [number, number?]): number",
            "f(...opt, 5)",
            "...opt",
            "5",
            "xs",
            "opt",
        ),
    ] {
        rejected(
            &format!("{declared} {{ return {call}; }}\n"),
            &[(at, &shifts(value, parameter, spread))],
        );
    }
    // Tuples of a known length, a spread that ends the arguments, and
    // spreads that TypeScript types by the elements each may give.
    for source in [
        "function f(a: number, ...xs: [number, number] | [string]): number { return xs.length; }\nfunction g(t: [number, number]): number { return f(...t, 5); }\n",
        "function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T, pair: [number, number]): number { return f(...pair, ...xs); }\n",
        "function h<T extends number[]>(f: (a: number, ...ys: T) => number, xs: T): number { return f(1, ...xs); }\n",
        "function z(...xs: [number, number] | [string, string, number]): number { return xs.length; }\nfunction g(v: [number] | [string, string]): number { return z(...v, 4); }\n",
        "function u(...xs: number[] | string[]): number { return xs.length; }\nfunction g(xs: number[]): number { return u(...xs, 1); }\n",
    ] {
        accepted(source);
    }
}

/// The message of the row `optional-spread-last`.
fn leaves(spread: &str, count: usize, ty: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!(
        "TypeScript gives the parameter `xs` each optional element of `{spread}`, but its length, known only at run time, may leave {count} element{plural} there, which is no value of its type `{ty}`"
    )
}

#[test]
fn a_tuples_optional_elements_that_end_the_arguments_are_counted_by_a_rest_parameter() {
    // Row `optional-spread-last` (O-583).
    const PAIR: &str = "[number | undefined] | [string, string]";
    for (parameters, spread, call, count, ty) in [
        (
            "a: number, ...xs: [number | undefined] | [string, string]",
            "[number, number?]",
            "f(...s)",
            0,
            PAIR,
        ),
        // The tuple begins within the rest parameter, or before it by a
        // spread of a known length, or an empty one follows.
        (
            "a: number, ...xs: [number | undefined] | [string, string]",
            "[number?]",
            "f(1, ...s)",
            0,
            PAIR,
        ),
        (
            "...xs: [number, number, number | undefined] | [string]",
            "[number, number?]",
            "f(...one, ...s)",
            2,
            "[string] | [number, number, number | undefined]",
        ),
        (
            "a: number, ...xs: [number | undefined] | [string, string]",
            "[number, number?]",
            "f(...s, ...none)",
            0,
            PAIR,
        ),
        // Of one tuple, and of a length between two its type has.
        (
            "a: number, ...xs: [number | undefined]",
            "[number, number?]",
            "f(...s)",
            0,
            "[number | undefined]",
        ),
        (
            "...xs: [number] | [number, number | undefined, number | undefined]",
            "[number, number?, number?]",
            "f(...s)",
            2,
            "[number] | [number, number | undefined, number | undefined]",
        ),
    ] {
        let source = format!(
            "function f({parameters}): number {{ return xs.length; }}\nfunction g(s: {spread}, one: [number], none: []): number {{ return {call}; }}\n"
        );
        rejected(&source, &[("...s", &leaves("s", count, ty))]);
    }
    // Of a class's constructor, and of a type parameter the call infers from
    // the spread.
    rejected(
        "class C { constructor(a: number, ...xs: [number | undefined]) { console.log(a, xs.length); } }\nfunction g(s: [number, number?]): C { return new C(...s); }\n",
        &[("...s", &leaves("s", 0, "[number | undefined]"))],
    );
    rejected(
        "function f<T extends readonly unknown[]>(...xs: T): T { return xs; }\nfunction g(s: [number, number?]): number { return f(...s).length; }\n",
        &[("...s", &leaves("s", 1, "[number, number | undefined]"))],
    );
}

#[test]
fn a_run_of_optional_elements_that_a_rest_parameter_takes_is_accepted() {
    for (parameters, spread, call) in [
        // Each shorter run is a member's, or an array's.
        (
            "a: number, ...xs: [number?]",
            "[number, number?]",
            "f(...s)",
        ),
        (
            "a: number, ...xs: [] | [number | undefined] | [string, string]",
            "[number, number?]",
            "f(...s)",
        ),
        (
            "...xs: [number] | [number, number | undefined]",
            "[number, number?]",
            "f(...s)",
        ),
        (
            "a: number, ...xs: (number | undefined)[]",
            "[number, number?]",
            "f(...s)",
        ),
        // It ends before the rest parameter, or its elements are there.
        (
            "a: number, b?: number, ...xs: [] | [string]",
            "[number, number?]",
            "f(...s)",
        ),
        (
            "a: number, ...xs: [number | undefined] | [string, string]",
            "[number, number]",
            "f(...s)",
        ),
        ("a: number, b?: number", "[number, number?]", "f(...s)"),
    ] {
        accepted(&format!(
            "function f({parameters}): void {{}}\nfunction g(s: {spread}): void {{ {call}; }}\n"
        ));
    }
}

/// A function of any arguments.
const GENERIC: &str = "function f<U extends unknown[]>(...xs: U): number { return xs.length; }\n";

#[test]
fn a_spread_of_a_type_parameter_or_a_union_beside_optional_elements_is_one_element() {
    // TypeScript passes a value of a type parameter on as it is, so that a
    // wrapper gives its function each run it was given.
    for source in [
        "function memo<A extends [string, number?]>(f: (...a: A) => string): (...a: A) => string { return (...a: A) => f(...a); }\nconsole.log(memo);\n",
        "function g<U extends (number | undefined)[]>(...xs: U): number { return xs.length; }\nfunction f<T extends [number?]>(t: T): number { return g(...t); }\nf([]);\n",
    ] {
        accepted(source);
    }
    // Each run is of a member beside what the spread before gives. (The
    // lowering refuses the call.)
    let refused = found(
        "function f(...xs: [number, number, (number | undefined)?] | [string]): number { return xs.length; }\nfunction g(u: [number, number] | [number, 1], o: [number?]): number { return f(...u, ...o); }\n",
    );
    assert_eq!(refused.len(), 1, "{refused:#?}");
    assert!(refused[0].1.contains("cannot lower"), "{refused:#?}");
    // Before a tuple's optional elements, it is one element of the tuple
    // the rest parameter takes, of as many values as it has.
    for (function, call, count, ty) in [
        (
            GENERIC,
            "function g(u: [number] | [string], o: [number?]): number { return f(...u, ...o); }\n",
            1,
            "[string, number | undefined] | [number, number | undefined]",
        ),
        (
            GENERIC,
            "function g(u: [number, number] | [string, number], o: [number?]): number { return f(...u, ...o); }\n",
            2,
            "[string, number, number | undefined] | [number, number, number | undefined]",
        ),
        (
            GENERIC,
            "function g<A extends [number]>(u: A, o: [number?]): number { return f(...u, ...o); }\n",
            1,
            "[...A, number | undefined]",
        ),
    ] {
        rejected(
            &format!("{function}{call}"),
            &[("...o", &leaves("o", count, ty))],
        );
    }
    // TypeScript's own error at the call stands alone.
    let own = found(
        "function f(...xs: [number | undefined]): number { return xs.length; }\nfunction g<T extends [number?]>(t: T): number { return f(...t); }\n",
    );
    assert_eq!(own.len(), 1, "{own:#?}");
    assert!(!own[0].1.starts_with("TypeScript gives"), "{own:#?}");
}

#[test]
fn the_runs_of_a_tuple_that_doubles_are_checked_within_a_time_bound() {
    // Each length of 8,192 optional elements is of the rest parameter by two
    // of its members together, none of which takes them all.
    let mut source = String::from("type A0 = [number?];\n");
    for power in 1..=13 {
        let half = power - 1;
        let _ = writeln!(source, "type A{power} = [...A{half}, ...A{half}];");
    }
    source.push_str("function f(...xs: [true, ...A13] | [false, ...A13]): void {}\nfunction g(o: [boolean, ...A13]): void {\n");
    source.push_str(&"  f(...o);\n".repeat(20));
    source.push_str("}\n");
    // Beside a union of 1,000 tuples, each length is a tuple for each.
    let digits: Vec<String> = (0..10).map(|digit| format!("'{digit}'")).collect();
    let digit = format!("${{{}}}", digits.join(" | "));
    let _ = writeln!(
        source,
        "type S = `{digit}{digit}{digit}`;\ntype D<X> = X extends string ? [X] : never;\nfunction h(...xs: [`0${{string}}`, ...A9] | [`${{1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9}}${{string}}`, ...A9]): void {{}}\nfunction k(u: D<S>, o: A9): void {{ h(...u, ...o); }}"
    );
    let started = Instant::now();
    accepted(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn many_runs_of_a_wide_tuple_are_checked_within_a_time_bound() {
    // A tuple of 150 optional elements, whose each length but the first is a
    // member's of the rest parameter, in 200 calls.
    let mut source = String::from("type S = [");
    source.push_str(&"number?, ".repeat(150));
    source.push_str("];\ntype R = ");
    for length in 1..=150 {
        let _ = write!(source, " | [{}]", "number | undefined, ".repeat(length));
    }
    source.push_str(";\nfunction f(...xs: R): void {}\nfunction g(s: S): void {\n");
    for _ in 0..200 {
        source.push_str("  f(...s);\n");
    }
    source.push_str("}\n");
    let started = Instant::now();
    assert_eq!(found(&source).len(), 200);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}
