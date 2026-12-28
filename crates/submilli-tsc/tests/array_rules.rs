//! The rule after the check of the length form of the `Array` constructor
//! (the operator's O-180, D-676; INT-122, `array_rules`), through the API:
//! `new Array(n)` and `Array(n)` of a single argument that may be a number
//! are rejected (STC0040) in `submilli` mode with the repair, at the call,
//! and the lowering reports nothing of its own there (INT-026); the
//! element form (two or more arguments, or one that cannot be a number)
//! adds no error of the rule's, and neither does the length form of a
//! number that `.fill(v)` fills at once (D-1003, INT-154). TypeScript accepts each rejected program
//! with its `lib.d.ts` (`tsc --strict`), and under the runtime's prelude,
//! whose `ArrayConstructor` declares the construct signatures since 0.8.0
//! (SUB-2628), a `new` has the rule's error alone; the call `Array(…)`,
//! which it declares no signature of (row `array-constructor-signature`,
//! I-908), has the pin's TS2348 beside it, and nothing else.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

const MESSAGE: &str = "`new Array(n)` makes an array of `n` holes, which Submilli does not have";
const HELP: &str = "`Array.from({ length: n }, (_, i) => …)` builds it with a value at each index; for one element, write `[x]`";

/// The pin's error of a call of the prelude's `Array`, whose
/// `ArrayConstructor` has no call signature (I-908).
const NOT_CALLABLE: &str =
    "Value of type 'ArrayConstructor' is not callable. Did you mean to include 'new'?";

/// Each diagnostic of `source`: the text it is at, its message and its
/// help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    located(source, &diagnostics)
}

fn located(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String, Vec<String>)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// Each diagnostic of `source` with its byte range.
fn spanned(source: &str) -> Vec<(usize, usize, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

/// The rule's errors of `source` (each with the exact message and help,
/// or the test fails), at their texts, and every other diagnostic's
/// range and message.
fn split(source: &str) -> (Vec<String>, Vec<(usize, usize, String)>) {
    let mut rule = Vec::new();
    let mut others = Vec::new();
    for (start, end, message, help) in spanned(source) {
        if message.contains("holes") {
            assert_eq!(message, MESSAGE, "{source}");
            assert_eq!(help, [HELP], "{source}");
            rule.push((start, end));
        } else {
            others.push((start, end, message));
        }
    }
    let rule = rule
        .into_iter()
        .map(|(start, end)| {
            // Nothing else is at or inside the call but the pin's error of
            // a call of the prelude's `Array`, and that of elements of two
            // types (the lowering's refusals there are the rule's error's,
            // INT-026).
            for (other_start, other_end, message) in &others {
                assert!(
                    !(start <= *other_start && *other_end <= end)
                        || message == NOT_CALLABLE
                        || mixed(message),
                    "{source}: {message}"
                );
            }
            source[start..end].to_string()
        })
        .collect();
    (rule, others)
}

/// Whether `message` is the pin's error of an element whose type is not
/// the first's (`new Array("a", 1)`, whose one `T` TypeScript infers of
/// the first), or of an argument that `readonly` elements do not fit.
fn mixed(message: &str) -> bool {
    message.starts_with("Argument of type ") && message.contains(" is not assignable to parameter")
}

/// That `source` has the rule's errors at `at` and, at them, only the
/// pin's errors `split` names.
fn rejected(source: &str, at: &[&str]) {
    let (rule, _) = split(source);
    assert_eq!(rule, at, "{source}");
}

/// That `source` has no error of the rule's.
fn accepted(source: &str) {
    let (rule, _) = split(source);
    assert!(rule.is_empty(), "{source}: {rule:?}");
}

#[test]
fn the_length_form_is_rejected_with_its_repair_at_the_call() {
    // The row's forms: a `new` and a call, with type arguments.
    let n = "const n: number = 3;\n";
    rejected(&format!("{n}const a = new Array(n);\n"), &["new Array(n)"]);
    rejected(&format!("{n}const a = Array(n);\n"), &["Array(n)"]);
    rejected(
        &format!("{n}const a = new Array<number>(n);\n"),
        &["new Array<number>(n)"],
    );
    rejected(
        &format!("{n}const a = Array<number>(n);\n"),
        &["Array<number>(n)"],
    );
    // A literal, `0` (no hole, but the length form all the same: `[]`
    // is the repair) and an invalid length (JavaScript's `RangeError`).
    rejected("const a = new Array(3);\n", &["new Array(3)"]);
    rejected("const a = new Array(0);\n", &["new Array(0)"]);
    rejected("const a = new Array(-1);\n", &["new Array(-1)"]);
    // Each argument the rule's criterion reads, in a function of its own.
    for (parameter, argument) in [
        ("x: unknown", "x"),
        ("x: any", "x"),
        ("x: number | string", "x"),
        ("x: number | undefined", "x"),
        ("x: {}", "x"),
        ("x: Object", "x"),
        ("x: 1 | 2", "x"),
        ("x: number & { readonly brand: \"id\" }", "x"),
        ("x: { toFixed(): string }", "x"),
        // A `void` value may be anything (`() => 3` is a `() => void`).
        ("x: void", "x"),
    ] {
        rejected(
            &format!("function f({parameter}) {{\n  return new Array({argument});\n}}\n"),
            &[&format!("new Array({argument})")],
        );
    }
}

/// The `new` forms of a number that `.fill(v)` fills at once (D-1003):
/// each accepted, with no error of any kind.
#[test]
fn a_length_form_that_fill_fills_at_once_is_accepted() {
    for filled in [
        "new Array(n).fill(0)",
        "new Array(3).fill(0)",
        // An invalid length is JavaScript's `RangeError`, at run time.
        "new Array(-1).fill(0)",
        "new Array<number>(n).fill(0)",
        "new Array<string>(n).fill(\"x\")",
        // What reads no element between them.
        "(new Array(n)).fill(0)",
        "new Array(n)!.fill(0)",
        "(new Array<number>(n) satisfies number[]).fill(0)",
        "(new Array(n) as number[]).fill(0)",
        "(<number[]>new Array(n)).fill(0)",
        "((new Array(n)) as number[])!.fill(0)",
        "(new Array(n) as unknown as number[]).fill(0)",
        "((new Array(n) as [number, number]) as unknown[]).fill(0)",
        "(new Array<number | string>(n)! as number[]).fill(0)",
        // The names and the call as JavaScript reads them.
        "new (Array)(n).fill(0)",
        "new Array(n)[\"fill\"](0)",
        "new Array(n)[`fill`](0)",
        "(new Array(n).fill)(0)",
        "new Array(n).fill!(0)",
        "new Array(n)?.fill(0)",
        // What reads the filled array.
        "new Array(n).fill(0).map((_, i) => i)",
        "new Array(n).fill(0).fill(1, 2)",
    ] {
        let source = format!("const n: number = 3;\nconst a = {filled};\n");
        assert_eq!(found(&source), [], "{filled}");
    }
    for (parameters, parameter) in [
        ("", "x: 1 | 2"),
        ("", "x: number & { readonly brand: \"id\" }"),
        ("<T extends number>", "x: T"),
    ] {
        let source = format!(
            "function f{parameters}({parameter}): number {{\n  return new Array(x).fill(0).length;\n}}\n"
        );
        assert_eq!(found(&source), [], "{parameter}");
    }
    assert_eq!(
        found(
            "enum E {\n  A,\n  B,\n}\nfunction f<T>(x: E, v: T): T[] {\n  return new Array<T>(x).fill(v);\n}\n"
        ),
        []
    );
}

/// I-1136: the constructor at type arguments of its own is the constructor:
/// its length form is the rule's, but where `.fill(v)` fills it at once.
#[test]
fn an_instantiation_expression_of_the_constructor_is_the_constructor() {
    let n = "const n: number = 3;\n";
    for filled in [
        "new (Array<string>)(n).fill(\"a\")",
        "(new (Array<string>)(n)).fill(\"a\")",
        "new ((Array)<string>)(n).fill(\"a\")",
        "(new (Array<number>)(n) as number[])[\"fill\"](0)",
        // The element form.
        "new (Array<string>)(\"a\")",
        "new (Array<number>)(n, n)",
        "new (Array<number>)()",
    ] {
        let source = format!("{n}const a = {filled};\n");
        assert_eq!(found(&source), [], "{filled}");
    }
    for (source, at) in [
        (
            "const a = new (Array<string>)(n);\n",
            "new (Array<string>)(n)",
        ),
        (
            "const a = new (Array<string>)(n).length;\n",
            "new (Array<string>)(n)",
        ),
        (
            "const a = new (Array<string>)(n).fill(\"a\", 1);\n",
            "new (Array<string>)(n)",
        ),
        (
            "function f(x: number | string) {\n  return new (Array<number | string>)(x).fill(0);\n}\n",
            "new (Array<number | string>)(x)",
        ),
    ] {
        rejected(&format!("{n}{source}"), &[at]);
    }
    // Held by another name or type, which the lowering does not take yet
    // (STC0025): the rule's error beside that.
    for (source, at) in [
        (
            "const A = Array<string>;\nconst a = new A(n);\n",
            "new A(n)",
        ),
        (
            "const A = Array<string>;\nconst a = new A(n).fill(\"a\");\n",
            "new A(n)",
        ),
        (
            "function f(C: typeof Array<string>) {\n  return new C(3);\n}\n",
            "new C(3)",
        ),
    ] {
        let (rule, _) = split(&format!("{n}{source}"));
        assert_eq!(rule, [at], "{source}");
    }
    // Another class's: a generic one, the prelude's, and one below `Array`,
    // whose signatures are the constructor's own.
    for source in [
        "class G<T> {\n  constructor(n: number, t?: T) {}\n}\nconst a = new (G<string>)(n);\n",
        "const a = new (Set<string>)();\n",
        "class K<T> extends Array<T> {}\nconst a = new (K<string>)(n);\n",
    ] {
        accepted(&format!("{n}{source}"));
    }
}

/// The call form has the pin's TS2348 alone, until the prelude declares it
/// (I-908).
#[test]
fn a_call_that_fill_fills_at_once_has_no_error_of_the_rules() {
    let n = "const n: number = 3;\n";
    for filled in ["Array(n).fill(\"x\")", "Array<string>(n).fill(\"x\")"] {
        let (rule, others) = split(&format!("{n}const a = {filled};\n"));
        assert!(rule.is_empty(), "{filled}");
        assert_eq!(others.len(), 1, "{filled}: {others:?}");
        assert_eq!(others[0].2, NOT_CALLABLE, "{filled}");
    }
    rejected(&format!("{n}const a = Array(n).join();\n"), &["Array(n)"]);
}

/// A type or a name the pin does not know, in the argument or a cast, is
/// that error's alone.
#[test]
fn a_filled_length_form_of_an_error_is_the_pins_alone() {
    for source in [
        "const a = new Array(missing).fill(0);\n",
        "const a = (new Array(3) as Missing[]).fill(0);\n",
        "const a = (new Array(3) as Missing).fill(0);\n",
        "const a = ((new Array(3) as Missing) as number[]).fill(0);\n",
        "function f(n: Missing) {\n  return new Array<number>(n).fill(0);\n}\n",
        "function f(n: Missing) {\n  return new Array<number>(n);\n}\n",
    ] {
        let diagnostics = found(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        assert!(
            diagnostics[0].1.starts_with("Cannot find name"),
            "{diagnostics:?}"
        );
    }
}

/// Each condition of D-1098, not met: the array is read or left with holes,
/// or its argument may be its element.
#[test]
fn a_length_form_that_fill_does_not_fill_at_once_is_rejected() {
    let n = "const n: number = 3;\n";
    for (source, at) in [
        // Read, held or copied before the `fill`.
        ("const a = new Array(n);\na.fill(0);\n", "new Array(n)"),
        ("const a = new Array(n).slice().fill(0);\n", "new Array(n)"),
        ("const a = [new Array(n)].fill([]);\n", "new Array(n)"),
        (
            "const a = (n > 1 ? new Array<number>(n) : [1]).fill(0);\n",
            "new Array<number>(n)",
        ),
        // A `fill` of a part leaves holes.
        ("const a = new Array(n).fill(0, 1);\n", "new Array(n)"),
        ("const a = new Array(n).fill(0, 0, 2);\n", "new Array(n)"),
        (
            "const v: [number, number] = [0, 1];\nconst a = new Array(n).fill(...v);\n",
            "new Array(n)",
        ),
        // Of no value, the pin's TS2554 beside it.
        ("const a = new Array(n).fill();\n", "new Array(n)"),
        // Another method, a `fill` that is no call of it, a call that is no
        // `fill`'s receiver.
        ("const a = new Array(n).join();\n", "new Array(n)"),
        ("const a = new Array(n).fill;\n", "new Array(n)"),
        ("const a = [0].fill(new Array(n));\n", "new Array(n)"),
        (
            "const o = { fill: (x: unknown) => x };\nconst a = o.fill(new Array(n));\n",
            "new Array(n)",
        ),
        // A key the program reads.
        (
            "const k = \"fill\";\nconst a = new Array(n)[k](0);\n",
            "new Array(n)",
        ),
        // A receiver of a tuple's type, whose length nothing proves.
        (
            "const a = (new Array(n) as [number, number]).fill(0);\n",
            "new Array(n)",
        ),
        // An interface's that extends `Array`, whose `fill` may be its own.
        (
            "interface L extends Array<number> { z?: number }\nconst a = (new Array(n) as L).fill(0);\n",
            "new Array(n)",
        ),
        // Another name of the constructor, and a spread that may give one
        // number.
        (
            "const A = Array;\nconst a = new A(n).fill(0);\n",
            "new A(n)",
        ),
        (
            "const xs: [number] = [3];\nconst a = new Array(...xs).fill(0);\n",
            "new Array(...xs)",
        ),
    ] {
        let (rule, _) = split(&format!("{n}{source}"));
        assert_eq!(rule, [at], "{source}");
    }
    // An argument that may be the array's one element.
    for (parameters, parameter) in [
        ("", "x: number | string"),
        ("", "x: number | undefined"),
        ("", "x: unknown"),
        ("", "x: any"),
        ("<T>", "x: T"),
        ("<T extends number | string>", "x: T"),
    ] {
        let source =
            format!("function f{parameters}({parameter}) {{\n  return new Array(x).fill(x);\n}}\n");
        let (rule, _) = split(&source);
        assert_eq!(rule, ["new Array(x)"], "{parameter}");
    }
}

#[test]
fn an_argument_of_a_type_parameter_is_read_through_its_constraint() {
    for (parameters, parameter) in [
        ("<T>", "x: T"),
        ("<T extends number>", "x: T"),
        ("<T extends string | number>", "x: T"),
        ("<T extends unknown>", "x: T"),
        ("<T extends {}>", "x: T"),
        ("<T>", "x: T | string"),
        ("<T>", "x: T & {}"),
        ("<T extends string>", "x: T | number"),
        ("<T extends number[]>", "x: T[0]"),
    ] {
        rejected(
            &format!("function f{parameters}({parameter}) {{\n  return new Array(x);\n}}\n"),
            &["new Array(x)"],
        );
    }
}

#[test]
fn a_key_of_a_type_parameter_may_be_a_number() {
    // `keyof T`'s base constraint is `string | number | symbol`. (The
    // lowering refuses the read of a type with `symbol` of its own.)
    let source = "function f<T>(x: keyof T) {\n  return new Array(x);\n}\n";
    let rule: Vec<String> = found(source)
        .into_iter()
        .filter(|(_, message, help)| message == MESSAGE && help == &[HELP])
        .map(|(at, ..)| at)
        .collect();
    assert_eq!(rule, ["new Array(x)"]);
}

#[test]
fn a_numeric_enum_is_a_number() {
    rejected(
        "enum E {\n  A,\n  B,\n}\nfunction f(x: E) {\n  return new Array(x);\n}\n",
        &["new Array(x)"],
    );
    accepted("enum S {\n  A = \"a\",\n}\nfunction f(x: S) {\n  return new Array(x);\n}\n");
}

#[test]
fn the_element_form_is_not_the_rules() {
    let n = "const n: number = 3;\n";
    for call in [
        "new Array(n, n)",
        "new Array(1, 2, 3)",
        "new Array()",
        "new Array",
        "new Array(\"s\")",
        "Array(\"s\")",
        "Array()",
        "new Array([n])",
        "new Array({ length: n })",
        "new Array({})",
        "new Array(null)",
        "new Array(undefined)",
        "new Array(true)",
        "new Array(3n)",
    ] {
        accepted(&format!("{n}const a = {call};\n"));
    }
    for parameter in [
        "x: string",
        "x: string | undefined",
        "x: number[]",
        "x: object",
        "x: () => number",
        "x: { length: number }",
        "x: `${number}`",
        "x: bigint",
        "x: never",
    ] {
        accepted(&format!(
            "function f({parameter}) {{\n  return new Array(x);\n}}\n"
        ));
    }
    for (parameters, parameter) in [
        ("<T extends string>", "x: T"),
        ("<T extends object>", "x: T"),
        ("<T>", "x: T & string"),
        ("<T extends string[]>", "x: T[0]"),
        // Two members of one constraint.
        ("<T extends string, U extends string>", "x: T | U"),
    ] {
        accepted(&format!(
            "function f{parameters}({parameter}) {{\n  return new Array(x);\n}}\n"
        ));
    }
}

#[test]
fn the_repairs_are_accepted() {
    accepted(
        "const n: number = 3;\nconst a = Array.from({ length: n }, (_, i) => i);\nconst b = [n];\nconst c = Array.of(n);\n",
    );
}

#[test]
fn an_argument_of_an_error_is_the_pins_alone() {
    // A name the pin does not know (TS2304) types its error type, which
    // is no number of the program's.
    let (rule, others) = split("const a = new Array(missing);\n");
    assert!(rule.is_empty(), "{others:?}");
    assert!(
        others
            .iter()
            .any(|(_, _, message)| message.contains("missing"))
    );
    // An enclosing `new Array(new Array(n))` is an array of the inner's:
    // the inner's error alone.
    rejected(
        "const n: number = 3;\nconst a = new Array(new Array(n));\n",
        &["new Array(n)"],
    );
}

#[test]
fn a_users_array_in_a_scope_of_its_own_is_not_the_preludes() {
    accepted(
        "function f(n: number) {\n  class Array {\n    constructor(readonly n: number) {}\n  }\n  return new Array(n);\n}\n",
    );
    accepted("class Array {\n  constructor(readonly n: number) {}\n}\nconst a = new Array(3);\n");
    accepted(
        "function f(n: number) {\n  const Array = (k: number) => [k];\n  return Array(n);\n}\n",
    );
    // A program's own type named `ArrayConstructor` is not the prelude's.
    accepted(
        "interface ArrayConstructor {\n  new (n: number): number[];\n}\nfunction f(C: ArrayConstructor) {\n  return new C(3);\n}\n",
    );
}

#[test]
fn the_constructor_through_another_name_or_its_type_is_rejected() {
    // Parentheses, a comma, `!` and an optional call name the prelude's
    // `Array` itself.
    let n = "const n: number = 3;\n";
    // (The pin's TS2695 at the comma's unused `0`, inside the call.)
    let rule: Vec<String> = found(&format!("{n}const a = new (0, Array)(n);\n"))
        .into_iter()
        .filter(|(_, message, help)| message == MESSAGE && help == &[HELP])
        .map(|(at, ..)| at)
        .collect();
    assert_eq!(rule, ["new (0, Array)(n)"]);
    rejected(
        &format!("{n}const a = new (Array)(n);\n"),
        &["new (Array)(n)"],
    );
    rejected(&format!("{n}const a = Array?.(n);\n"), &["Array?.(n)"]);
    rejected(
        &format!("{n}const a = new Array!(n);\n"),
        &["new Array!(n)"],
    );
    // A value the checker types as the prelude's `ArrayConstructor`, as
    // written, through a union or an intersection, or a type parameter's
    // constraint: the checker sees the constructor (D-680).
    rejected(
        &format!("{n}const A = Array;\nconst a = new A(n);\n"),
        &["new A(n)"],
    );
    for parameter in [
        "C: ArrayConstructor",
        "C: typeof Array",
        "C: ArrayConstructor | undefined",
        "C: ArrayConstructor | Uint8ArrayConstructor",
    ] {
        let (rule, _) = split(&format!(
            "function f({parameter}) {{\n  return new C!(3);\n}}\n"
        ));
        assert_eq!(rule, ["new C!(3)"], "{parameter}");
    }
    let (rule, _) =
        split("function f<C extends ArrayConstructor>(c: C) {\n  return new c(3);\n}\n");
    assert_eq!(rule, ["new c(3)"]);
    // A type variable of no constraint is not the constructor.
    let (rule, _) = split("function f<C>(c: C) {\n  return new c(3);\n}\n");
    assert!(rule.is_empty());
}

#[test]
fn a_construct_signature_beside_the_preludes_gives_the_rules_error_alone() {
    // A construct signature of an intersection with the prelude's
    // `ArrayConstructor`: the rule's error alone, and the lowering reports
    // nothing of its own there (INT-026).
    let source = "function f(C: ArrayConstructor & { new (n: number): number[] }): number[] {\n  return new C(3);\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (rule, _) = split(source);
    assert_eq!(rule, ["new C(3)"]);
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message == MESSAGE
                || diagnostic.message.contains("cannot lower the type")),
        "{diagnostics:?}"
    );
}

#[test]
fn a_spread_that_may_give_one_number_is_rejected() {
    // A spread gives as many arguments as its value has elements: one of
    // them, a number, is the length form.
    for (parameter, call) in [
        ("xs: number[]", "new Array(...xs)"),
        ("xs: readonly number[]", "new Array(...xs)"),
        ("xs: [number]", "new Array(...xs)"),
        ("xs: [number?]", "new Array(...xs)"),
        ("xs: [number, ...string[]]", "new Array(...xs)"),
        ("xs: unknown[]", "new Array(...xs)"),
        // An empty spread beside a number.
        ("xs: string[]", "new Array(...xs, 1)"),
        ("xs: string[]", "new Array(1, ...xs)"),
        ("xs: string[]", "new Array(...xs, 1, ...xs)"),
        ("xs: []", "new Array(...xs, 1)"),
        // A rest element's or an optional one's number, where no element
        // is required.
        ("xs: [string?, ...number[]]", "new Array(...xs)"),
        ("xs: [number?, ...string[]]", "new Array(...xs)"),
    ] {
        rejected(
            &format!("function f({parameter}) {{\n  return {call};\n}}\n"),
            &[call],
        );
    }
    // A type variable's elements, spread as itself or as a variadic
    // element of a tuple.
    rejected(
        "function f<T extends number[]>(xs: T) {\n  return new Array(...xs);\n}\n",
        &["new Array(...xs)"],
    );
    rejected(
        "function f<T extends number[]>(xs: [...T]) {\n  return new Array(...xs);\n}\n",
        &["new Array(...xs)"],
    );
}

#[test]
fn a_spread_of_no_single_number_is_not_the_rules() {
    for (parameter, call) in [
        ("xs: string[]", "new Array(...xs)"),
        ("xs: [number, number]", "new Array(...xs)"),
        ("xs: [string]", "new Array(...xs)"),
        ("xs: []", "new Array(...xs)"),
        ("xs: number[]", "new Array(1, 2, ...xs)"),
        ("xs: number[]", "new Array(...xs, ...xs, 1, 2)"),
        // One mandatory argument, which is no number: the other parts give
        // nothing where the call has one argument.
        ("xs: number[]", "new Array(\"s\", ...xs)"),
        (
            "xs: [number, number]",
            "new Array(...xs, ...([] as number[]))",
        ),
        ("xs: [string?, ...string[]]", "new Array(...xs)"),
        // A value TypeScript cannot spread is the pin's error (TS2488).
        ("xs: number", "new Array(...xs)"),
    ] {
        accepted(&format!(
            "function f({parameter}) {{\n  return {call};\n}}\n"
        ));
    }
    // A type variable of no constraint is no value TypeScript can spread
    // (the pin's TS2488 alone).
    for parameters in ["<T>", "<T extends unknown>"] {
        let (rule, others) = split(&format!(
            "function f{parameters}(xs: T) {{\n  return new Array(...xs);\n}}\n"
        ));
        assert!(rule.is_empty(), "{parameters}");
        assert!(
            others
                .iter()
                .any(|(_, _, message)| message.contains("[Symbol.iterator]()")),
            "{others:?}"
        );
    }
    accepted("function f<T extends string[]>(xs: T) {\n  return new Array(...xs);\n}\n");
    accepted("function f<T extends string[]>(xs: [...T]) {\n  return new Array(...xs);\n}\n");
}

#[test]
fn a_spread_of_a_union_or_a_type_variable_is_read_by_its_alternatives() {
    // Each member of a union, or of a type variable's constraint, is one
    // argument list: the length form where one of them may give one
    // number alone.
    for (parameters, parameter, call) in [
        ("", "t: [number] | string[]", "new Array(...t)"),
        ("", "t: [string, string] | [number]", "new Array(...t)"),
        (
            "",
            "t: [string] | [string?, ...number[]]",
            "new Array(...t)",
        ),
        ("", "t: [] | [string]", "new Array(1, ...t)"),
        (
            "<T extends [number] | [string, string]>",
            "t: T",
            "new Array(...t)",
        ),
        (
            "<T extends [number, number] | number[]>",
            "t: T",
            "new Array(...t)",
        ),
    ] {
        rejected(
            &format!("function f{parameters}({parameter}) {{\n  return {call};\n}}\n"),
            &[call],
        );
    }
    for (parameters, parameter, call) in [
        ("", "t: [string] | [string, number]", "new Array(...t)"),
        ("", "t: [string] | [number, number]", "new Array(...t)"),
        ("", "t: [] | [number]", "new Array(\"s\", ...t)"),
        ("<T extends [number, number]>", "t: T", "new Array(...t)"),
        (
            "<T extends [number, number] | [string]>",
            "t: T",
            "new Array(...t)",
        ),
    ] {
        accepted(&format!(
            "function f{parameters}({parameter}) {{\n  return {call};\n}}\n"
        ));
    }
}

#[test]
fn a_file_under_ts_nocheck_is_checked_and_a_decorator_is_the_lowerings_alone() {
    // `@ts-nocheck` skips no file in `submilli` mode (row
    // `suppression-directives`): the file is checked, the pin's error and
    // the rule's at the call, and the directive's warning.
    let source = "// @ts-nocheck\nconst n: number = 1;\nconst a = new Array(n);\n";
    let (rule, others) = split(source);
    assert_eq!(rule, ["new Array(n)"]);
    assert_eq!(
        others,
        [(
            0,
            14,
            "Diagnostic suppression directive '@ts-nocheck' has no effect; fix the reported errors"
                .to_string()
        ),]
    );
    // The checker records nothing of a decorator (R-12); the lowering
    // refuses it.
    let (rule, others) = split("const n: number = 1;\n@Array(n)\nclass Y {}\n");
    assert!(rule.is_empty());
    assert!(!others.is_empty());
}

#[test]
fn a_tagged_template_is_the_element_form() {
    // A tag's first argument is the template's strings, no number.
    accepted("const n: number = 3;\nconst a = Array`${n}`;\nconst b = Array`x`;\n");
}

#[test]
fn many_calls_and_deep_arguments_are_checked_in_linear_time() {
    // Many calls, each of a fresh argument type, and a union of many
    // members: each type is asked once.
    let mut source = String::new();
    for index in 0..4_000 {
        writeln!(
            source,
            "function f{index}(x: number | \"s{index}\") {{\n  return new Array(x);\n}}"
        )
        .unwrap();
    }
    let started = Instant::now();
    let (rule, _) = split(&source);
    assert_eq!(rule.len(), 4_000);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    let members: Vec<String> = (0..2_000).map(|index| format!("\"m{index}\"")).collect();
    let union = members.join(" | ");
    let mut source = format!("type U = {union};\n");
    for index in 0..2_000 {
        writeln!(
            source,
            "function g{index}(x: U | number[]) {{\n  return new Array(x, x) && new Array(x);\n}}"
        )
        .unwrap();
    }
    let started = Instant::now();
    let (rule, _) = split(&source);
    assert!(rule.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    // Many unions of one large union and a member of their own: each
    // shared member is asked once.
    // (The checker builds each union whole: 1,000 of them.)
    let mut source = format!("type U = {union};\n");
    for index in 0..1_000 {
        writeln!(
            source,
            "function h{index}(x: U | \"z{index}\") {{\n  return new Array(x);\n}}"
        )
        .unwrap();
    }
    let started = Instant::now();
    let (rule, _) = split(&source);
    assert!(rule.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    // Many filled forms, some under many parentheses.
    let mut source = String::from("const n: number = 3;\n");
    for index in 0..2_000 {
        writeln!(
            source,
            "const a{index} = new Array<number>(n).fill({index});"
        )
        .unwrap();
    }
    let depth = 200;
    for index in 0..100 {
        writeln!(
            source,
            "const b{index} = {}new Array<number>(n){}.fill(0);",
            "(".repeat(depth),
            ")".repeat(depth)
        )
        .unwrap();
    }
    let started = Instant::now();
    assert_eq!(found(&source), []);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    // Nested calls as deep as the parser takes them, with an explicit
    // stack.
    let depth = 2_000;
    let source = format!(
        "const n: number = 3;\nconst a = {}n{};\n",
        "new Array(".repeat(depth),
        ")".repeat(depth)
    );
    let started = Instant::now();
    let _ = found(&source);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_constructor_through_an_import_is_rejected() {
    use std::collections::BTreeMap;
    use submilli_front_end::{ModulePath, PackageDeclaration, Sources};
    use submilli_tsc::SyntaxTree;
    use submilli_tsc::typechecker::infer::infer_package_checked;

    let modules = [
        (
            "main",
            "import { A } from \"./a\";\nexport const xs = new A(3);\n",
        ),
        ("a", "export const A = Array;\n"),
    ];
    let mut sources = Sources::new();
    let parsed: Vec<(ModulePath, FileId, SyntaxTree)> = modules
        .iter()
        .map(|(path, text)| {
            let file = sources.add(*path, *text).unwrap();
            let (tree, _) = SyntaxTree::parse(text, file).unwrap();
            (ModulePath::from(*path), file, tree)
        })
        .collect();
    let packages: BTreeMap<String, PackageDeclaration> = common::runtime()
        .into_iter()
        .map(|declaration| (declaration.package_name.clone(), declaration))
        .collect();
    let (_, _, diagnostics) = infer_package_checked(
        "@acme/app",
        ModulePath::from("main"),
        parsed
            .iter()
            .map(|(path, file, tree)| (path.clone(), *file, tree))
            .collect(),
        &sources,
        packages,
        BTreeMap::new(),
    )
    .unwrap();
    let main = parsed[0].1;
    let rule: Vec<&str> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message == MESSAGE)
        .map(|diagnostic| {
            assert_eq!(diagnostic.span.file, main);
            &modules[0].1[usize::try_from(diagnostic.span.start).unwrap()
                ..usize::try_from(diagnostic.span.end).unwrap()]
        })
        .collect();
    assert_eq!(rule, ["new A(3)"], "{diagnostics:?}");
}
