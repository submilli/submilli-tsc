//! The rules after the check of the calls of the array methods whose types
//! JavaScript does not keep (PRF-007, `array_rules/methods`), through the
//! API: `flat` (row `flat-static-type`, O-140, STC0089) and the methods
//! that change a tuple's length (row `tuple-mutators`, O-123, STC0092).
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
                diagnostic.help.clone(),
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
        ("", "p: Two<number>", "Of<T>"),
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

#[test]
fn a_tuple_of_a_rest_element_is_none_of_the_rules() {
    // It has no fixed length (row `tuple-rest-mutators`, `Proposed`).
    // (`tuple-rest`, off by default, is on in the tests' front end.)
    for (parameter, call) in [
        ("p: [number, ...number[]]", "p.push(1)"),
        ("p: [number, ...number[]]", "p.pop()"),
        ("p: [string, ...number[]]", "p.unshift(\"a\")"),
        ("p: [string?, ...number[]]", "p.shift()"),
        ("p: [...number[], string]", "p.splice(0)"),
    ] {
        let source = format!("function f({parameter}): void {{\n  {call};\n}}\n");
        let rules: Vec<_> = found(&source)
            .into_iter()
            .filter(|(_, message, _)| message.contains("changes the length"))
            .collect();
        assert_eq!(rules, [], "{source}");
    }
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
