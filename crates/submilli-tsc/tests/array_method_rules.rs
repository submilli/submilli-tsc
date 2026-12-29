//! The rules after the check of the calls of the array methods whose types
//! JavaScript does not keep (PRF-007, `array_rules/methods`), through the
//! API: `flat` (row `flat-static-type`, O-140, STC0089) and the methods
//! that change a tuple's length (rows `tuple-mutators`, O-123, and
//! `tuple-rest-mutators`, O-295, STC0092) or move its elements (row
//! `tuple-element-order`, O-252, STC0156), and `concat` of an array whose
//! elements are arrays (row `concat-array-element`, O-251, STC0155).
//! TypeScript accepts each rejected program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);
const FLAT: &str = "the type of this `flat` may not be what it gives: ";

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

/// That `source` has one error alone, at `at`, of `message` and `help`.
fn rejected(source: &str, at: &str, message: &str, help: &str) {
    assert_eq!(
        found(source),
        [(at.to_string(), message.to_string(), vec![help.to_string()])],
        "{source}"
    );
}

fn accepted(source: &str) {
    assert_eq!(found(source), [], "{source}");
}

/// The lines (from 1) of `source` with an error of `flat`'s rule; any
/// other error fails the test, but the lowering's refusals.
fn flat_lines(source: &str) -> BTreeSet<usize> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .filter(|diagnostic| {
            !diagnostic
                .message
                .starts_with("this compiler cannot lower ")
        })
        .map(|diagnostic| {
            assert!(diagnostic.message.starts_with(FLAT), "{diagnostic:?}");
            let start = usize::try_from(diagnostic.span.start).unwrap();
            source[..start].lines().count().max(1)
        })
        .collect()
}

/// That exactly the lines of `lines` said to be in error are.
fn check_flat_lines(lines: &[(&str, bool)]) {
    let source = lines
        .iter()
        .flat_map(|(line, _)| [*line, "\n"])
        .collect::<String>();
    let expected: BTreeSet<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, (_, rejected))| *rejected)
        .map(|(index, _)| index + 1)
        .collect();
    let found = flat_lines(&source);
    let differ: Vec<&str> = found
        .symmetric_difference(&expected)
        .map(|line| lines[line - 1].0)
        .collect();
    assert_eq!(differ, [] as [&str; 0]);
}

#[test]
fn a_flat_whose_type_may_differ_from_its_run_by_the_depth_is_rejected() {
    // By the depth: its type argument holds the literal `-1` (through a
    // `const`, a union's member, a type parameter's bound), another
    // literal the type knows no level of, or no `1` where the call may
    // run with none. Accepted for no depth and the depths from 0 to 20 or
    // of type `number`, and for a method `flat` the script declares.
    let lines: &[(&str, bool)] = &[
        ("const xs: number[][] = [[1, 2], [3]];", false),
        ("const a = xs.flat(-1);", true),
        ("const minus = -1;", false),
        ("const b = xs.flat(minus);", true),
        (
            "function f(d: -1 | 1): number { return xs.flat(d).length; }",
            true,
        ),
        ("const c = xs.flat!(-1);", true),
        ("const e = (xs.flat)(-1);", true),
        ("const g = xs.flat();", false),
        ("const h = xs.flat(0);", false),
        ("const i = xs.flat(1);", false),
        ("let n = -1;", false),
        ("const j = xs.flat(n);", false),
        ("interface Own { flat(depth: -1): number }", false),
        ("const own: Own = { flat: (depth: -1) => 5 };", false),
        ("const k = own.flat(-1);", false),
        ("const flatten = (depth: -1): number => depth;", false),
        ("const l = flatten(-1);", false),
        // Another method and a function of the global scope given `-1`.
        ("const m = xs.at(-1);", false),
        ("const s = String(-1);", false),
        // A type parameter's depth: one a caller may give `-1` (a bound
        // of `number`, a bound with `-1`), one no caller can.
        (
            "function generic<D extends number>(d: D): number { return xs.flat(d).length; }",
            true,
        ),
        (
            "function bounded<D extends -1 | 1>(d: D): number { return xs.flat(d).length; }",
            true,
        ),
        (
            "function safe<D extends 0 | 1>(d: D): number { return xs.flat(d).length; }",
            false,
        ),
        // A written depth's type with no depth passed: flattened once.
        ("const w0 = xs.flat<number[][], 0>();", true),
        ("const w1 = xs.flat<number[][], 1>();", false),
        ("const w2 = xs.flat<number[][], 2>();", true),
        ("const wm = xs.flat<number[][], -1>();", true),
        ("const wn = xs.flat<number[][], number>();", false),
        ("const wu = xs.flat<number[][], 0 | 1>();", false),
        ("const wp = xs.flat<number[][], 0>(0);", false),
        // A type parameter's depth with none passed: any type of its
        // bound is the caller's to give, so only a bound of `1` is sure.
        (
            "function once<D extends 0 | 1>(): number { return xs.flat<number[][], D>().length; }",
            true,
        ),
        (
            "function only<D extends 1>(): number { return xs.flat<number[][], D>().length; }",
            false,
        ),
        // A depth that may be `undefined` runs as none passed.
        (
            "function pick(n: number): 0 | undefined { return n > 0 ? 0 : undefined; }",
            false,
        ),
        ("const u0 = xs.flat(pick(0));", true),
        (
            "function pick1(n: number): 1 | undefined { return n > 0 ? 1 : undefined; }",
            false,
        ),
        ("const u1 = xs.flat(pick1(0));", false),
        ("const u2 = xs.flat<number[][], 0>(undefined);", true),
        // A spread may give no depth.
        ("const none: [] = [];", false),
        ("const s0 = xs.flat<number[][], 0>(...none);", true),
        ("const one: [1] = [1];", false),
        ("const s1 = xs.flat(...one);", false),
        // A literal depth that is no integer of the table's (JavaScript
        // truncates it), and a branded `-1`.
        ("const fr = xs.flat(0.5);", true),
        ("const hi = xs.flat(21);", true),
        ("const lo = xs.flat(-2);", true),
        ("const top = xs.flat(20);", false),
        ("type Minus = -1 & { brand?: true };", false),
        (
            "function branded(d: Minus): number { return xs.flat(d).length; }",
            true,
        ),
        ("type One = 1 & { brand?: true };", false),
        (
            "function brandedOne(d: One | undefined): number { return xs.flat(d).length; }",
            false,
        ),
        (
            "function fraction<D extends 0 | 0.5>(d: D): number { return xs.flat(d).length; }",
            true,
        ),
        // (A depth of `any`, a type that is no number's, is row `any-ban`'s
        // error, STC0065: no program that type checks.)
        // A method `flat` of the script with a depth's type parameter.
        (
            "interface Own2 { flat<A, D extends number>(depth?: D): number }",
            false,
        ),
        (
            "const own2: Own2 = { flat: <A, D extends number>(depth?: D): number => 1 };",
            false,
        ),
        ("const z = own2.flat<number[], -1>(-1);", false),
        ("function main(): number { return 0; }", false),
    ];
    check_flat_lines(lines);
}

#[test]
fn a_flat_whose_type_may_differ_from_its_run_by_an_element_is_rejected() {
    // By the array: an element the run may flatten whose type is no array
    // type and that an array or a tuple may be a value of (no required
    // member but an array's own, `length` and indexes among them), or a
    // type parameter's whose bound may be given such a type. Accepted for
    // elements that are arrays, interfaces over one, primitives,
    // `unknown`, functions, objects with a required member no array has,
    // or that the depth does not reach.
    let lines: &[(&str, bool)] = &[
        ("interface HasLength { length: number }", false),
        ("interface Point { x: number }", false),
        (
            "interface Tagged extends Array<number> { tag?: string }",
            false,
        ),
        ("const sized: HasLength[] = [[1, 2], [3]];", false),
        ("const a = sized.flat();", true),
        ("const b = sized.flat(0);", false),
        ("const objects: object[] = [[1]];", false),
        ("const c = objects.flat();", true),
        ("const either: (number | HasLength)[] = [1, [2]];", false),
        ("const d = either.flat();", true),
        ("const nested: HasLength[][] = [[[1]]];", false),
        ("const e = nested.flat();", false),
        ("const f = nested.flat(2);", true),
        ("const g = nested.flat(Number(\"2\"));", true),
        ("const tuple: [number, HasLength] = [1, [2]];", false),
        ("const h = tuple.flat();", true),
        (
            "function generic<T>(ts: T[]): number { return ts.flat().length; }",
            true,
        ),
        (
            "function inner<T>(ts: T[][]): number { return ts.flat().length; }",
            false,
        ),
        (
            "function receiver<A extends unknown[]>(a: A): number { return a.flat().length; }",
            true,
        ),
        (
            "function over(t: Tagged): number { return t.flat().length; }",
            false,
        ),
        (
            "interface Sized extends Array<HasLength> { tag?: string }",
            false,
        ),
        (
            "function deep(t: Sized, u: Tagged[]): number { return t.flat().length + u.flat(2).length; }",
            true,
        ),
        // A function is no array.
        ("const calls: (() => number)[] = [() => 1];", false),
        ("const w = calls.flat();", false),
        // Object types a tuple is a value of, and one of optional
        // members only.
        ("interface Pair { length: 2 }", false),
        ("const duo: [number, number] = [1, 2];", false),
        ("const pairs: Pair[] = [duo];", false),
        ("const q = pairs.flat();", true),
        ("interface First { 0: number }", false),
        ("const firsts: First[] = [[1, 2]];", false),
        ("const r = firsts.flat();", true),
        ("interface Loose { a?: number }", false),
        ("const looses: Loose[] = [{}];", false),
        ("const s = looses.flat();", true),
        (
            "interface Mapped { map: number; length: number; 0: number }",
            false,
        ),
        (
            "function mapped(ms: Mapped[]): number { return ms.flat().length; }",
            true,
        ),
        // An object with a required member no array has, beside others.
        (
            "interface Named { name: string; length: number; a?: number }",
            false,
        ),
        (
            "const named: Named[] = [{ name: \"n\", length: 1 }];",
            false,
        ),
        ("const t = named.flat();", false),
        ("const bytes: Uint8Array[] = [new Uint8Array(2)];", false),
        ("const u = bytes.flat();", false),
        // (A member of an empty name is no index.)
        ("interface Blank { \"\": number }", false),
        ("const blanks: Blank[] = [{ \"\": 1 }];", false),
        ("const v = blanks.flat();", false),
        // An array's type argument written as a union of array types.
        ("const numbers: number[][] = [[1], [2]];", false),
        (
            "const p = numbers.flat<number[][] | HasLength[], 1>();",
            true,
        ),
    ];
    check_flat_lines(lines);
}

#[test]
fn a_flat_of_a_type_parameters_elements_is_read_by_its_bound() {
    // The bound's types are the ones a caller may give.
    let lines: &[(&str, bool)] = &[
        ("interface HasLength { length: number }", false),
        ("interface Point { x: number }", false),
        (
            "function strings<T extends string | number>(ts: T[]): number { return ts.flat().length; }",
            false,
        ),
        (
            "function points2<T extends Point>(ts: T[]): number { return ts.flat().length; }",
            false,
        ),
        (
            "function sizes<T extends HasLength>(ts: T[]): number { return ts.flat().length; }",
            true,
        ),
        (
            "function rows<A extends readonly number[][]>(a: A): number { return a.flat().length; }",
            false,
        ),
        (
            "function anys<A extends readonly unknown[][]>(a: A): number { return a.flat(2).length; }",
            true,
        ),
        ("function main(): number { return 0; }", false),
    ];
    check_flat_lines(lines);
}

#[test]
fn a_flat_whose_elements_the_type_and_the_run_agree_on_is_accepted() {
    let lines: &[(&str, bool)] = &[
        ("interface Point { x: number }", false),
        ("const numbers: number[][] = [[1], [2]];", false),
        ("const i = numbers.flat();", false),
        ("const mixed: (number | number[])[] = [1, [2]];", false),
        ("const j = mixed.flat();", false),
        ("const points: Point[][] = [[{ x: 1 }]];", false),
        ("const k = points.flat(2);", false),
        ("const unknowns: unknown[] = [[1]];", false),
        ("const l = unknowns.flat();", false),
        (
            "const fixed: readonly [number[], string[]] = [[1], [\"a\"]];",
            false,
        ),
        ("const m = fixed.flat();", false),
        ("const texts: string[] = [\"ab\"];", false),
        ("const n = texts.flat(Number(\"3\"));", false),
        (
            "const o = numbers.flat<number[][] | string[][], 1>();",
            false,
        ),
        ("function main(): number { return 0; }", false),
    ];
    check_flat_lines(lines);
}

#[test]
fn a_flats_error_names_the_input_that_differs_and_the_repair() {
    const DEPTH: &str = "pass an integer depth from 0 to 20; `flat(0)` copies the array";
    let xs = "const xs: number[][] = [[1, 2], [3]];\n";
    rejected(
        &format!("{xs}const ys = xs.flat(-1);\n"),
        "xs.flat(-1)",
        &format!(
            "{FLAT}its depth is `-1`, and TypeScript knows the levels of the integers from 0 to 20 alone (it types a depth of `-1` as the array itself)"
        ),
        DEPTH,
    );
    rejected(
        &format!("{xs}const ys = xs[\"flat\"](0.5);\n"),
        "xs[\"flat\"](0.5)",
        &format!(
            "{FLAT}its depth is `0.5`, and TypeScript knows the levels of the integers from 0 to 20 alone (it types a depth of `-1` as the array itself)"
        ),
        DEPTH,
    );
    rejected(
        "function f<D extends number>(xs: number[][], d: D): number {\n  return xs.flat(d).length;\n}\n",
        "xs.flat(d)",
        &format!(
            "{FLAT}a caller may give its depth's type parameter `D` a depth TypeScript does not know the levels of (`-1`)"
        ),
        "bound the type parameter by the depths it takes (`D extends 0 | 1 | 2`), or type the depth `number`",
    );
    rejected(
        &format!("{xs}const ys = xs.flat<number[][], 0>();\n"),
        "xs.flat<number[][], 0>()",
        &format!(
            "{FLAT}it may run with no depth, which flattens one level, and is typed by a depth of `0`"
        ),
        "pass a depth that is not `undefined`, or leave the type arguments out",
    );
    rejected(
        "function f(xs: { length: number }[]): number {\n  return xs.flat().length;\n}\n",
        "xs.flat()",
        &format!(
            "{FLAT}an array may be a value of its element type `{{ length: number; }}`, which the run flattens and the type keeps"
        ),
        "write an element type that says what it holds (`(number | number[])[]`), or a member that no array has",
    );
    rejected(
        "function f<T>(xs: T[]): number {\n  return xs.flat().length;\n}\n",
        "xs.flat()",
        &format!(
            "{FLAT}a caller may give the type parameter `T` an element type that an array is a value of (`{{ length: number }}`), which the run flattens and the type keeps"
        ),
        "bound the type parameter by a type no array is a value of (`T extends string | number`), or write the element type out",
    );
    // An error of the pin within the call is that error's.
    let errors = found(&format!("{xs}const ys = xs.flat(\"1\");\n"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].1.starts_with("Argument of type "), "{errors:?}");
}

/// The message of a call of `method` of the tuple `text` of type `ty`.
fn tuple_message(method: &str, text: &str, ty: &str) -> String {
    format!(
        "`{method}` changes the length of the tuple `{text}`, whose type `{ty}` says which element is at each index"
    )
}

const TUPLE_REPAIR: &str = "write an element by its index, build a new tuple of the elements, or type the value as an array";

#[test]
fn a_call_that_changes_a_tuples_length_is_rejected() {
    for (method, call) in [
        ("push", "p.push(2)"),
        ("pop", "p.pop()"),
        ("shift", "p.shift()"),
        ("unshift", "p.unshift(1)"),
        ("splice", "p.splice(0, 1)"),
        ("pop", "p?.pop()"),
        ("pop", "p!.pop()"),
        ("pop", "(p.pop)()"),
        ("pop", "p[\"pop\"]()"),
    ] {
        let text = if call.starts_with("p!") { "p!" } else { "p" };
        rejected(
            &format!("function f(p: [number, string]): void {{\n  {call};\n}}\n"),
            call,
            &tuple_message(method, text, "[number, string]"),
            TUPLE_REPAIR,
        );
    }
}

#[test]
fn a_tuple_is_found_by_every_way_a_type_holds_one() {
    for (parameters, parameter, ty) in [
        ("", "p: [number, string] | string[]", "[number, string]"),
        ("<T extends [number, string]>", "p: T", "[number, string]"),
        (
            "",
            "p: [a: number, b?: string]",
            "[a: number, b?: string | undefined]",
        ),
        // (An interface that extends a tuple's type, as its alias names it.)
        ("", "p: Pair", "Alias"),
        // (Of a generic one, as it declares them.)
        ("", "p: Two<number>", "Of<number>"),
    ] {
        let source = format!(
            "interface Pair extends Alias {{}}\ninterface Two<T> extends Of<T> {{}}\ntype Of<T> = [T, string];\ntype Alias = [number, string];\nfunction f{parameters}({parameter}): void {{\n  p.pop();\n}}\n"
        );
        rejected(
            &source,
            "p.pop()",
            &tuple_message("pop", "p", ty),
            TUPLE_REPAIR,
        );
    }
    // An interface over an array is no tuple.
    accepted(
        "interface Pair extends Array<number | string> {}\nfunction f(p: Pair): void {\n  p.pop();\n}\n",
    );
}

/// That the function `f` of `parameter` whose body is `call` has one error
/// of the rules, at the call, of `message` and `repair`. (A tuple of a rest
/// element is lowered by none yet: `tuple-rest`, off by default, is on in
/// the tests' front end.)
fn rejected_call(parameter: &str, call: &str, message: &str, repair: &str) {
    assert_eq!(
        found_in_call(parameter, call),
        [(
            call.to_string(),
            message.to_string(),
            vec![repair.to_string()]
        )],
        "{parameter}: {call}"
    );
}

fn found_in_call(parameter: &str, call: &str) -> Vec<(String, String, Vec<String>)> {
    found(&format!(
        "function f({parameter}): void {{\n  {call};\n}}\n"
    ))
    .into_iter()
    .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "))
    .collect()
}

#[test]
fn a_call_that_removes_an_element_of_a_tuple_of_a_rest_element_is_rejected() {
    for (parameter, call) in [
        ("p: [number, ...string[]]", "p.pop()"),
        ("p: [number, ...string[]]", "p.shift()"),
        ("p: [number, ...string[]]", "p.splice(0, 1)"),
        ("p: [...number[], string]", "p.splice(0)"),
        ("p: [number?, ...string[]]", "p.shift()"),
        // Of one element type too: `pop` may take the required one.
        ("p: [number, ...number[]]", "p.pop()"),
    ] {
        let (_, ty) = parameter.split_once(": ").unwrap();
        let method = call.split(['.', '(']).nth(1).unwrap();
        let ty = ty.replace("number?", "(number | undefined)?");
        rejected_call(
            parameter,
            call,
            &format!(
                "`{method}` changes the length of the tuple `p`, whose type `{ty}` says which element is at each index"
            ),
            TUPLE_REPAIR,
        );
    }
}

#[test]
fn a_value_added_to_a_tuple_of_a_rest_element_must_be_one_of_its_place() {
    // `push` adds to the rest, `unshift` at the first place.
    for (parameter, call) in [
        ("p: [number, ...string[]]", "p.push(\"a\")"),
        ("p: [number, ...string[]]", "p.push(\"a\", \"b\")"),
        ("p: [number, ...string[]], s: string[]", "p.push(...s)"),
        ("p: [number, ...number[]]", "p.push(1)"),
        ("p: [number, ...number[]]", "p.unshift(1)"),
        // Each value of `unshift` at its own place.
        ("p: [number, ...(number | string)[]]", "p.unshift(1, \"a\")"),
        (
            "p: [number, ...(number | string)[]], v: [number, string]",
            "p.unshift(...v)",
        ),
    ] {
        assert_eq!(found_in_call(parameter, call), [], "{parameter}: {call}");
    }
    let message = |method: &str, value: &str, ty: &str| {
        format!(
            "`{method}` puts a value of type `{value}` in the tuple `p`, where its type `{ty}` says another element is"
        )
    };
    for (parameter, call, method, value, ty) in [
        (
            "p: [number, ...string[]]",
            "p.push(1)",
            "push",
            "1",
            "[number, ...string[]]",
        ),
        (
            "p: [number, ...string[]], n: number[]",
            "p.push(...n)",
            "push",
            "number",
            "[number, ...string[]]",
        ),
        // The last element is no rest: any value moves it.
        (
            "p: [...number[], string]",
            "p.push(\"a\")",
            "push",
            "\"a\"",
            "[...number[], string]",
        ),
        (
            "p: [number, ...string[]]",
            "p.unshift(\"a\")",
            "unshift",
            "\"a\"",
            "[number, ...string[]]",
        ),
        // The second value is put at the second place, and each that a spread
        // of any number gives, or that comes after one, at any from its own.
        (
            "p: [number, ...string[]]",
            "p.unshift(1, 2)",
            "unshift",
            "2",
            "[number, ...string[]]",
        ),
        (
            "p: [number, ...string[]], n: number[]",
            "p.unshift(...n)",
            "unshift",
            "number",
            "[number, ...string[]]",
        ),
        (
            "p: [number, ...(string | number)[]], n: number[]",
            "p.unshift(...n, \"a\")",
            "unshift",
            "\"a\"",
            "[number, ...(string | number)[]]",
        ),
        (
            "p: [number, ...string[]], v: [string, number]",
            "p.unshift(...v)",
            "unshift",
            "string",
            "[number, ...string[]]",
        ),
    ] {
        rejected_call(parameter, call, &message(method, value, ty), TUPLE_REPAIR);
    }
}

/// The error of row `concat-array-element` at `at`.
fn spread_whole(at: &str, array: &str, element: &str, result: &str, repair: &str) -> [Found; 1] {
    [(
        at.to_string(),
        format!(
            "`concat` spreads an array of type `{array}` into its elements, of type `{element}`, but the elements of the result are of type `{result}`"
        ),
        vec![repair.to_string()],
    )]
}

type Found = (String, String, Vec<String>);

#[test]
fn a_concat_of_an_array_that_is_one_element_is_rejected() {
    let whole = "to append it as one element, write `[...rows, row]` or `rows.concat([row])`";
    for (parameters, call, expected) in [
        (
            "rows: number[][], row: number[]",
            "rows.concat(row)",
            spread_whole("row", "number[]", "number", "number[]", whole),
        ),
        // A tuple, also as written there; the second argument.
        (
            "rows: [string, number][], row: [string, number]",
            "rows.concat(row)",
            spread_whole(
                "row",
                "[string, number]",
                "string | number",
                "[string, number]",
                whole,
            ),
        ),
        (
            "rows: number[][], row: number[]",
            "rows.concat([[1]], row)",
            spread_whole("row", "number[]", "number", "number[]", whole),
        ),
        // Each value of a spread.
        (
            "rows: number[][], more: number[][]",
            "rows.concat(...more)",
            spread_whole(
                "...more",
                "number[]",
                "number",
                "number[]",
                "to append each value whole, write `[...rows, ...more]`",
            ),
        ),
        // By a type parameter's bound, a readonly array, a union's member.
        (
            "rows: (readonly number[])[], row: readonly number[]",
            "rows.concat(row)",
            spread_whole(
                "row",
                "readonly number[]",
                "number",
                "readonly number[]",
                whole,
            ),
        ),
        (
            "rows: (number[] | null)[], row: number[] | null",
            "rows.concat(row)",
            spread_whole("row", "number[]", "number", "number[] | null", whole),
        ),
    ] {
        let source = format!("function f({parameters}): void {{\n  {call};\n}}\n");
        assert_eq!(found(&source), expected, "{source}");
    }
    let source =
        "function f<T extends number[]>(rows: T[], row: T): void {\n  rows.concat(row);\n}\n";
    assert_eq!(
        found(source),
        spread_whole("row", "number[]", "number", "T", whole)
    );
}

#[test]
fn a_concat_that_spreads_elements_of_its_own_type_is_accepted() {
    for (parameters, call) in [
        // The repairs.
        ("rows: number[][], row: number[]", "[...rows, row]"),
        ("rows: number[][], row: number[]", "rows.concat([row])"),
        (
            "rows: number[][], more: number[][]",
            "rows.concat(more, [[1]])",
        ),
        ("xs: number[], ys: number[]", "xs.concat(1, ys, [2], ...ys)"),
        ("xs: (number | string)[], ys: string[]", "xs.concat(ys, 1)"),
        // An element type that takes both the array and its elements.
        (
            "xs: (number | number[])[], y: number | number[]",
            "xs.concat(y)",
        ),
        ("xs: { a: number }[], y: { a: number }", "xs.concat(y)"),
        // (An array of no element adds none.)
        ("rows: number[][]", "rows.concat([])"),
    ] {
        accepted(&format!(
            "function f({parameters}): void {{\n  console.log({call});\n}}\n"
        ));
    }
    // A type parameter of no bound that tells is TypeScript's; a method of
    // the program's own is none of the array's.
    accepted("function f<T>(xs: T[], x: T): T[] {\n  return xs.concat(x);\n}\n");
    accepted(
        "class Rows {\n  concat(row: number[]): number[][] { return [row]; }\n}\nconsole.log(new Rows().concat([1]).length);\n",
    );
}

#[test]
fn a_call_that_moves_a_tuples_elements_of_two_types_is_rejected() {
    let moves = |method: &str, ty: &str| {
        format!(
            "`{method}` moves the elements of the tuple `p`, whose type `{ty}` says which is at each index"
        )
    };
    let errors = |parameter: &str, call: &str| {
        let found = found_in_call(parameter, call);
        assert_eq!(found.len(), 1, "{parameter}: {call}: {found:?}");
        assert_eq!(found[0].0, call);
        (found[0].1.clone(), found[0].2[0].clone())
    };
    let (message, repair) = errors("p: [number, string]", "p.reverse()");
    assert_eq!(message, moves("reverse", "[number, string]"));
    assert!(
        repair.starts_with("write `p.toReversed()`, which gives a new array"),
        "{repair}"
    );
    let (message, repair) = errors("p: [number, string]", "p.sort()");
    assert_eq!(message, moves("sort", "[number, string]"));
    assert!(repair.contains("`p.toSorted("), "{repair}");
    let (message, repair) = errors("p: [number, string]", "p.copyWithin(0, 1)");
    assert_eq!(message, moves("copyWithin", "[number, string]"));
    assert!(repair.contains("new tuple"), "{repair}");
    let (message, _) = errors("p: [number, string]", "p.fill(1)");
    assert_eq!(
        message,
        "`fill` writes a value of type `1` to every index of the tuple `p`, whose type `[number, string]` says which element is at each"
    );
    // A union's member, a type parameter's bound, a rest element's.
    for (parameter, call) in [
        ("p: [number, number] | [number, string]", "p.reverse()"),
        ("p: [number, ...string[]]", "p.reverse()"),
        ("p: [number, boolean, number]", "p.sort((a, b) => 0)"),
    ] {
        errors(parameter, call);
    }
}

#[test]
fn a_call_that_moves_elements_of_one_type_or_of_a_copy_is_accepted() {
    for (parameter, call) in [
        ("p: [number, number]", "p.reverse()"),
        ("p: [number, number]", "p.sort((a, b) => a - b)"),
        ("p: [number, number]", "p.copyWithin(0, 1)"),
        ("p: [number, number]", "p.fill(0)"),
        ("p: [number | string, number]", "p.fill(0)"),
        ("p: (number | string)[]", "p.reverse()"),
        // The repairs.
        ("p: [number, string]", "p.toReversed()"),
        ("p: [number, string]", "p.toSorted()"),
        ("p: [number, string]", "[...p].reverse()"),
        ("p: [number]", "p.reverse()"),
        ("p: []", "p.reverse()"),
    ] {
        assert_eq!(found_in_call(parameter, call), [], "{parameter}: {call}");
    }
}

#[test]
fn many_concats_and_moves_of_wide_types_are_checked_within_a_time_bound() {
    // A union of many tuple types, given to and moved by many calls: each
    // type is read once.
    let mut source = String::new();
    let mut tuples = Vec::new();
    for index in 0..400 {
        writeln!(source, "interface P{index} {{ x{index}: number }}").unwrap();
        tuples.push(format!("[P{index}, number]"));
    }
    writeln!(source, "type Pair = {};", tuples.join(" | ")).unwrap();
    writeln!(source, "function f(rows: Pair[], p: Pair): void {{").unwrap();
    for _ in 0..200 {
        writeln!(source, "  rows.concat(p);\n  p.reverse();\n  p.fill(1);").unwrap();
    }
    // One call of many arguments.
    writeln!(source, "  rows.concat({}p);", "[p], ".repeat(1_000)).unwrap();
    writeln!(source, "}}").unwrap();
    // One `unshift` of many spreads of a wide tuple past a spread of any
    // number.
    let numbers = "number, ".repeat(400);
    writeln!(
        source,
        "function g(t: [{numbers}...number[]], u: [{numbers}], s: number[]): void {{ t.unshift(...s, {}); }}",
        "...u, ".repeat(400)
    )
    .unwrap();
    let started = Instant::now();
    let errors: Vec<_> = found(&source)
        .into_iter()
        .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "))
        .collect();
    assert_eq!(errors.len(), 601, "{:?}", errors.first());
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn what_keeps_a_tuples_length_or_is_no_tuple_is_accepted() {
    for body in [
        "const xs: number[] = [1];\n  xs.push(2);\n  xs.pop();\n  xs.splice(0, 1);",
        "const p: [number, string] = [1, \"a\"];\n  p[0] = 2;\n  p[1] = \"b\";\n  console.log(p.map((x) => String(x)).join(), p.slice(1).length, p.length);",
        "const s = new Stack();\n  s.push(1);\n  console.log(s.pop());",
        "const p: [number, string] = [1, \"a\"];\n  const xs = [...p];\n  xs.push(2);",
    ] {
        accepted(&format!(
            "class Stack {{\n  n = 0;\n  push(n: number): void {{ this.n = n; }}\n  pop(): number {{ return this.n; }}\n}}\nfunction f(): void {{\n  {body}\n}}\n"
        ));
    }
    // A readonly tuple has none of them: the pin's error alone.
    let errors = found("function f(p: readonly [number, string]): void {\n  p.pop();\n}\n");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].1.starts_with("Property 'pop' does not exist"),
        "{errors:?}"
    );
    // A write past a tuple's length, or of another type, is the pin's.
    for (write, message) in [
        (
            "p[2] = 1",
            "Type '1' is not assignable to type 'undefined'.",
        ),
        (
            "p[1] = 1",
            "Type 'number' is not assignable to type 'string'.",
        ),
        ("p.length = 1", "Type '1' is not assignable to type '2'."),
    ] {
        let errors = found(&format!(
            "function f(p: [number, string]): void {{\n  {write};\n}}\n"
        ));
        assert!(
            errors.iter().any(|(_, found, _)| found == message),
            "{write}: {errors:?}"
        );
    }
}

#[test]
fn many_calls_of_wide_types_are_checked_within_a_time_bound() {
    // A union of many array types flattened, and a union of many tuples
    // popped, by many calls: each type is read once.
    let mut source = String::new();
    let mut arrays = Vec::new();
    let mut tuples = Vec::new();
    for index in 0..400 {
        writeln!(source, "interface P{index} {{ x{index}: number }}").unwrap();
        arrays.push(format!("P{index}[]"));
        tuples.push(format!("[P{index}, number]"));
    }
    writeln!(source, "type Rows = ({})[];", arrays.join(" | ")).unwrap();
    writeln!(source, "type Pairs = {};", tuples.join(" | ")).unwrap();
    writeln!(source, "function f(rows: Rows, d: number): void {{").unwrap();
    for _ in 0..1_000 {
        writeln!(source, "  rows.flat();\n  rows.flat(-1);").unwrap();
    }
    writeln!(source, "}}\nfunction g(pairs: Pairs): void {{").unwrap();
    for _ in 0..100 {
        writeln!(source, "  pairs.pop();").unwrap();
    }
    writeln!(source, "}}").unwrap();
    let started = Instant::now();
    let errors = found(&source);
    assert_eq!(errors.len(), 1_100, "{:?}", errors.first());
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_flat_of_an_array_type_that_expands_at_each_level_is_walked_within_a_bound() {
    // Each level doubles the array types, none met before: 2^20 of them.
    // (The first call is the pin's TS2589, the second none's.)
    let source = "interface N<T> extends Array<N<[T]> | N<T[]>> {}\nfunction f(x: N<number>): void {\n  x.flat(20);\n  x.flat(20);\n}\n";
    let started = Instant::now();
    let errors = found(source);
    assert!(
        errors
            .iter()
            .all(|(_, message, _)| !message.starts_with(FLAT)),
        "{errors:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

/// The error of row `array-from-array-like` at `at`, of the element type `ty`.
fn missing(at: &str, ty: &str) -> (String, String, Vec<String>) {
    (
        at.to_string(),
        format!(
            "`Array.from` gives `undefined` for each element of a value that has only a `length`, and the element type `{ty}` does not hold `undefined`"
        ),
        vec!["build each element from its index, with no type on the callback's first parameter (`Array.from({ length: n }, (_, i) => …)`), or give the elements a type that holds `undefined`".to_string()],
    )
}

#[test]
fn an_array_from_whose_elements_are_missing_is_rejected() {
    // Row `array-from-array-like` (O-124, PRF-009).
    for (declared, call, ty) in [
        (
            "const xs: number[] = ",
            "Array.from({ length: 2 })",
            "number",
        ),
        ("const xs = ", "Array.from<string>({ length: 2 })", "string"),
        (
            "const xs = ",
            "Array[\"from\"]<string>({ length: 2 })",
            "string",
        ),
        (
            "const xs = ",
            "Array.from({ length: 2 }, (v: number, i) => v + i)",
            "number",
        ),
        (
            "const n = 2;\nconst xs: string[] = ",
            "Array.from({ length: n, step: 1 } as { length: number })",
            "string",
        ),
        (
            "interface L { length: number }\nconst l: L = { length: 2 };\nconst xs: string[] = ",
            "Array.from(l)",
            "string",
        ),
        (
            "const s: number[] | { length: number } = [1].length > 0 ? { length: 1 } : [1];\nconst xs: number[] = ",
            "Array.from<number>(s)",
            "number",
        ),
        (
            "function f<T>(): T[] { return ",
            "Array.from<T>({ length: 1 })",
            "T",
        ),
        (
            "const args: [{ length: number }] = [{ length: 1 }];\nconst xs: number[] = ",
            "Array.from(...args)",
            "number",
        ),
        // A generic callback is read as the call instantiates it.
        (
            "const xs = ",
            "Array.from<number, number>({ length: 2 }, <T,>(x: T) => x)",
            "number",
        ),
        (
            "const xs = ",
            "Array.from<number, number>({ length: 2 }, <T extends number>(x: T) => x)",
            "number",
        ),
        // The callback of a spread tuple.
        (
            "const args: [{ length: number }, (v: number) => number] = [{ length: 1 }, (v) => v];\nconst xs = ",
            "Array.from(...args)",
            "number",
        ),
        (
            "const args: [{ length: number }] = [{ length: 1 }];\nconst xs = ",
            "Array.from(...args, (v: string) => v)",
            "string",
        ),
        (
            "const args: [{ length: number }, ((v: unknown) => number)?] = [{ length: 1 }];\nconst xs = ",
            "Array.from<string, number>(...args)",
            "string",
        ),
        (
            "function f<T>(g: (v: T, i: number) => T): T[] { return ",
            "Array.from({ length: 1 }, g)",
            "T",
        ),
    ] {
        let end = if declared.starts_with("function") {
            "; }\nconsole.log(f);"
        } else {
            ";\nconsole.log(xs);"
        };
        assert_eq!(
            found(&format!("{declared}{call}{end}\n")),
            [missing(call, ty)],
            "{call}"
        );
    }
    // A callback that may be absent: the result holds the elements.
    let source = "function f(g?: (v: unknown) => number): (string | number)[] { return Array.from<string, number>({ length: 1 }, g); }\nconsole.log(f());\n";
    assert_eq!(
        found(source),
        [missing(
            "Array.from<string, number>({ length: 1 }, g)",
            "string"
        )]
    );
}

#[test]
fn an_array_from_of_a_union_of_other_elements_is_rejected() {
    // One member of the union gives the element type (row
    // `array-from-array-like`).
    for (union, value, ty, part, given) in [
        (
            "string[] | number[]",
            "[\"a\"]",
            "string",
            "number[]",
            "number",
        ),
        (
            "string | number[]",
            "\"ab\"",
            "string",
            "number[]",
            "number",
        ),
    ] {
        let source = format!(
            "const s: {union} = [1].length > 1 ? [1] : {value};\nconst xs = Array.from(s);\nconsole.log(xs);\n"
        );
        assert_eq!(
            found(&source),
            [(
                "Array.from(s)".to_string(),
                format!(
                    "`Array.from` gives the elements of `{part}`, a member of the source's union, as `{given}`, and the element type `{ty}` does not hold them"
                ),
                vec!["write an element type that holds the elements of every member of the source's union (`Array.from<string | number>(…)` for `string[] | number[]`)".to_string()],
            )],
            "{union}"
        );
    }
}

#[test]
fn an_array_from_of_elements_or_of_none_read_is_accepted() {
    for source in [
        "const xs = Array.from({ length: 2 }, (_, i) => i);",
        "const xs: string[] = Array.from({ length: 2 }, (_, i) => String(i));",
        "const xs = Array.from({ length: 2 }, () => 0);",
        "const xs = Array.from({ length: 2 });",
        "const xs: (number | undefined)[] = Array.from({ length: 2 });",
        "const xs = Array.from({ length: 2 }, (v: number | undefined, i) => i);",
        "const xs = Array.from<number, number>({ length: 2 }, (v: unknown, i) => i);",
        "const xs: number[] = Array.from([1, 2]);",
        "const xs = Array.from([1, 2], (v: number) => v + 1);",
        "const xs: string[] = Array.from(\"ab\");",
        "const xs = Array.from(new Set([1]), (v: number) => v);",
        "const xs = Array.from(new Map([[\"a\", 1]]).keys(), (v: string) => v);",
        "const r: readonly number[] = [1];\nconst xs: number[] = Array.from(r);",
        "const s: number[] | Set<number> = [1];\nconst xs: number[] = Array.from<number>(s);",
        "function pair<T>(_: T, i: number): [number, number] { return [i, i + 1]; }\nconst xs: [number, number][] = Array.from({ length: 2 }, pair);",
        "const xs = Array.from({ length: 2 }, <T,>(x: T): T => x);",
        "const xs = Array.from({ length: 2 }, <T,>(x: T | string, i: number) => i);",
        "const xs = Array.from({ length: 2 }, <T,>(...x: T[]) => x.length);",
        "const args: [number[], (x: number, i: number) => number] = [[5], (x, i) => x + i];\nconst xs: number[] = Array.from(...args);",
        "const args = [[5, 6], (x: number) => x * 2] as const;\nconst xs = Array.from(...args);",
        "const args: [number[], undefined] = [[5], undefined];\nconst xs: number[] = Array.from(...args);",
        "const args: [number[], ((x: number) => number)?] = [[5]];\nconst xs = Array.from(...args);",
        "const xs: number[] = Array.from<number, number>(...([{ length: 1 }] as const), ...([(_: unknown, i: number) => i] as const));",
        "const args: [{ length: number }] = [{ length: 1 }];\nconst xs: number[] = Array.from<number, number>(...args, (_: unknown, i) => i);",
        "function w(...args: [string, (x: string) => string]): string[] { return Array.from(...args); }\nconst xs = w(\"ab\", (x) => x);",
        "const s: string[] | number[] = [1].length > 1 ? [\"a\"] : [1];\nconst xs = Array.from<string | number>(s);",
        "const s: string[] | number[] = [1].length > 1 ? [\"a\"] : [1];\nconst xs = Array.from(s, (v: string | number) => v);",
        "class Own { static from<T>(x: { length: number }): T[] { return []; } }\nconst xs: number[] = Own.from<number>({ length: 1 });",
    ] {
        accepted(&format!("{source}\nconsole.log(xs);\n"));
    }
    // The pin's error in the call is the one error.
    let unknown = found("const xs: number[] = Array.from({ length: nope });\nconsole.log(xs);\n");
    assert_eq!(unknown.len(), 1, "{unknown:?}");
}

#[test]
fn a_call_that_moves_a_tuples_elements_beside_a_rest_element_is_rejected() {
    // Row `tuple-rest-moved-elements` (O-590): an `unshift` moves the
    // elements up to the rest element as many places on as it adds values, or
    // any number where a spread gives them.
    for (parameter, call, moved, ty) in [
        (
            "p: [number, string, ...string[]]",
            "p.unshift(0)",
            "number",
            "[number, string, ...string[]]",
        ),
        (
            "p: [number, ...string[]]",
            "p.unshift(1, \"a\")",
            "number",
            "[number, ...string[]]",
        ),
        (
            "p: [number | string, ...string[]]",
            "p.unshift(\"a\")",
            "string | number",
            "[string | number, ...string[]]",
        ),
        (
            "p: [number?, ...string[]]",
            "p.unshift(1)",
            "number | undefined",
            "[(number | undefined)?, ...string[]]",
        ),
        (
            "p: [number, string, number, string, ...(number | string)[]]",
            "p.unshift(0)",
            "number",
            "[number, string, number, string, ...(string | number)[]]",
        ),
    ] {
        rejected_call(
            parameter,
            call,
            &format!(
                "`unshift` moves the element of type `{moved}` of the tuple `p` to where its type `{ty}` says another element is"
            ),
            TUPLE_REPAIR,
        );
    }
    // A `push` puts a value where an optional element is missing, or past the
    // values before it.
    for (parameter, call, value, ty) in [
        (
            "p: [number, string?, ...boolean[]]",
            "p.push(true)",
            "true",
            "[number, (string | undefined)?, ...boolean[]]",
        ),
        (
            "p: [number, string?, ...boolean[]], b: boolean[]",
            "p.push(...b)",
            "boolean",
            "[number, (string | undefined)?, ...boolean[]]",
        ),
        (
            "p: [number, string?, boolean?, ...(string | boolean)[]]",
            "p.push(\"a\")",
            "\"a\"",
            "[number, (string | undefined)?, (boolean | undefined)?, ...(string | boolean)[]]",
        ),
        // The second of two, which the first optional element's place is not
        // for.
        (
            "p: [number, (string | boolean)?, string?, ...(string | boolean)[]]",
            "p.push(\"a\", true)",
            "true",
            "[number, (string | boolean | undefined)?, (string | undefined)?, ...(string | bo…",
        ),
    ] {
        rejected_call(
            parameter,
            call,
            &format!(
                "`push` puts a value of type `{value}` in the tuple `p`, where its type `{ty}` says another element is"
            ),
            TUPLE_REPAIR,
        );
    }
}

#[test]
fn a_call_that_moves_each_element_to_a_place_that_takes_it_is_accepted() {
    for (parameter, call) in [
        ("p: [number, number, ...number[]]", "p.unshift(0)"),
        ("p: [number, ...(number | string)[]]", "p.unshift(0)"),
        // Two places on, where the types repeat.
        (
            "p: [number, string, number, string, ...(number | string)[]]",
            "p.unshift(0, \"a\")",
        ),
        // The elements after the rest element keep their places from the end.
        ("p: [...number[], string]", "p.unshift(1)"),
        // No value, none moved.
        ("p: [number, ...string[]], n: []", "p.unshift(...n)"),
        ("p: [number, ...string[]]", "p.unshift()"),
        ("p: [number, string?, ...boolean[]]", "p.push()"),
        // Each place from the first optional element's takes the value, or
        // each from the one past the value before it.
        ("p: [number, string?, ...string[]]", "p.push(\"a\")"),
        (
            "p: [number, string?, ...(string | boolean)[]]",
            "p.push(\"a\", true)",
        ),
        ("p: [number, string, ...boolean[]]", "p.push(true)"),
        // As many places on as the single values are, or further.
        (
            "p: [number, string, ...(string | number)[]], xs: number[]",
            "p.unshift(0, \"b\", ...xs)",
        ),
    ] {
        assert_eq!(found_in_call(parameter, call), [], "{parameter}: {call}");
    }
}

#[test]
fn many_values_added_to_a_wide_tuple_are_checked_within_a_time_bound() {
    // 1,000 values of one type, and 200 of types of their own, pushed on a
    // tuple of 200 optional elements, in 20 calls each.
    let mut source = String::from("type P = [number, ");
    source.push_str(&"(number | string)?, ".repeat(200));
    source.push_str("...(number | string)[]];\nfunction f(p: P, n: number): void {\n");
    let same = "n, ".repeat(1_000);
    let other: Vec<String> = (0..200).map(|i| i.to_string()).collect();
    for _ in 0..20 {
        let _ = writeln!(source, "  p.push({same});\n  p.push({});", other.join(", "));
    }
    source.push_str("}\n");
    // 8,192 values pushed on as many optional elements, and moved by them.
    source.push_str("type A0 = [number?];\ntype B0 = [number];\n");
    for power in 1..=13 {
        let half = power - 1;
        let _ = writeln!(
            source,
            "type A{power} = [...A{half}, ...A{half}];\ntype B{power} = [...B{half}, ...B{half}];"
        );
    }
    source.push_str(
        "function g(p: [number, ...A13, ...(number | undefined)[]], q: B13, n: number[]): void {\n",
    );
    source.push_str(&"  p.push(...q);\n  p.unshift(...n);\n".repeat(20));
    source.push_str("}\n");
    let started = Instant::now();
    let errors: Vec<_> = found(&source)
        .into_iter()
        .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower "))
        .collect();
    assert_eq!(errors, []);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}
