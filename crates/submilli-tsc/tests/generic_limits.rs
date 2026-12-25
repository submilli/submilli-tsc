//! Row `generic-limits` (the operator's O-34, "adopt the runtime's
//! limits"; PRF-021, D-935, `generic_rules::limits`, STC0077): a type
//! argument of the type `never`, a type query of a binding inside its own
//! type or of a parameter inside its own signature, and a tuple's element
//! read by a key that is no numeric literal. TypeScript accepts each
//! rejected program (`tsc --strict`); `pin` mode is unchanged.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::{Diagnostic, Help};

const ROW: &str = "generic-limits";

const NEVER: &str = "The type argument 'never' is excluded from this language profile.";

/// The product's structured diagnostics of `source` and the pin's, with
/// the product's time.
fn timed(source: &str) -> (Vec<Diagnostic>, Duration, Vec<Diagnostic>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    let started = Instant::now();
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    (ours, started.elapsed(), pin)
}

/// The text a diagnostic spans, its message and its notes.
type Found = (String, String, Vec<String>);

fn found(source: &str, diagnostics: &[Diagnostic]) -> Vec<Found> {
    diagnostics
        .iter()
        .filter(|diagnostic| !common::is_lowerings(diagnostic.rule))
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            let notes = diagnostic
                .help
                .iter()
                .filter_map(|help| match help {
                    Help::Note { text } => Some(text.clone()),
                    _ => None,
                })
                .collect();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                notes,
            )
        })
        .collect()
}

/// The `submilli` errors of `source` (each of the row's code), where the
/// pin reports nothing.
fn errors(source: &str) -> Vec<Found> {
    let (ours, _, pin) = timed(source);
    assert_eq!(found(source, &pin), [], "pin: {source}");
    // (A feature's gate, off in these tests, is no row of this one.)
    let ours: Vec<Diagnostic> = ours
        .into_iter()
        .filter(|diagnostic| {
            !diagnostic
                .rule
                .is_some_and(|rule| rule.starts_with("feature:"))
        })
        .collect();
    for diagnostic in &ours {
        if !common::is_lowerings(diagnostic.rule) {
            assert_eq!(diagnostic.code.to_string(), "STC0077", "{diagnostic:#?}");
            assert_eq!(diagnostic.rule, Some(ROW));
        }
    }
    found(source, &ours)
}

fn never(at: &str) -> Found {
    (
        at.to_string(),
        NEVER.to_string(),
        vec!["write the type of the values the argument stands for: `undefined` where there is none (`Promise<undefined>`), `unknown` where any value may come, or a type of its own; `never` holds no value".to_string()],
    )
}

fn binding(name: &str) -> Found {
    (
        format!("typeof {name}"),
        format!("'typeof {name}' names '{name}' inside its own type; this is excluded from this language profile."),
        vec!["name the type with an `interface` or a `type` alias, which may refer to itself, and declare the binding with it".to_string()],
    )
}

fn parameter(name: &str) -> Found {
    (
        format!("typeof {name}"),
        format!(
            "'typeof {name}' names the parameter '{name}' inside its own signature; this is excluded from this language profile."
        ),
        vec![
            "write the parameter's type itself where the query is, or name it with a `type` alias"
                .to_string(),
        ],
    )
}

fn tuple(at: &str, ty: &str) -> Found {
    (
        at.to_string(),
        format!("A tuple of type '{ty}' is indexed by a key that is no numeric literal; this language profile reads a tuple's element only by a numeric literal."),
        vec!["read the element by a numeric literal (`t[0]`) or destructure the tuple (`const [a, b] = t`); to index it by a computed number, hold it at an array type (`const xs: (A | B)[] = t`) and read `xs[i]`".to_string()],
    )
}

// ---------------------------------------------------------------------
// `never` as a type argument
// ---------------------------------------------------------------------

#[test]
fn a_type_argument_of_never_is_rejected() {
    for (source, at) in [
        ("export const xs: Array<never> = [];\n", "never"),
        (
            "export function id<T>(x: T): T {\n  return x;\n}\nexport const c = id<never>;\n",
            "never",
        ),
        (
            "export function mk<T>(): T[] {\n  return [];\n}\nexport const xs = mk<never>();\n",
            "never",
        ),
        (
            "class Box<T> {\n  constructor(public v: T[]) {}\n}\nexport const b = new Box<never>([]);\n",
            "never",
        ),
        (
            "class Box<T> {\n  v: T[] = [];\n}\nexport class Empty extends Box<never> {}\n",
            "never",
        ),
        // By an alias, and nested.
        (
            "type N = never;\nexport let r: Record<string, N> = {};\n",
            "N",
        ),
        ("export let r: Array<Array<never>> = [];\n", "never"),
        // A type query's, inside a declaration's type and a signature.
        (
            "export function id<T>(x: T): T {\n  return x;\n}\nexport const c: typeof id<never> = id;\n",
            "never",
        ),
        (
            "export function id<T>(x: T): T {\n  return x;\n}\nexport function g(h: typeof id<never>): number {\n  return 1;\n}\n",
            "never",
        ),
        // A type the checker resolves to `never`.
        (
            "export let r: Array<Exclude<\"a\", \"a\">> = [];\n",
            "Exclude<\"a\", \"a\">",
        ),
    ] {
        assert_eq!(errors(source), [never(at)], "{source}");
    }
}

#[test]
fn a_type_argument_of_a_value_type_is_accepted() {
    for source in [
        "export const xs: Array<number> = [];\n",
        "export let r: Record<string, undefined> = {};\n",
        "export let u: Array<unknown> = [];\n",
        // `never` elsewhere: a return type, a union, a conditional's branch.
        "export function fail(): never {\n  throw new Error(\"x\");\n}\n",
        "type NonNull<T> = T extends null ? never : T;\nexport let v: NonNull<string> = \"a\";\n",
        // A type parameter, which a use may instantiate at `never`.
        "export function id<T>(x: T): Array<T> {\n  return [x];\n}\n",
    ] {
        assert_eq!(errors(source), [], "{source}");
    }
}

// ---------------------------------------------------------------------
// A type query of a binding in its own type
// ---------------------------------------------------------------------

#[test]
fn a_type_query_of_a_binding_in_its_own_type_is_rejected() {
    for (source, expected) in [
        (
            "export let g: { x: typeof g } | undefined = undefined;\n",
            binding("g"),
        ),
        (
            "export const g: { f: () => typeof g } = { f: () => g };\n",
            binding("g"),
        ),
        // A parameter in its own signature: another parameter's type, the
        // return type, a function type's.
        (
            "export function f(q: number): typeof q {\n  return q;\n}\n",
            parameter("q"),
        ),
        (
            "export const h = (q: number, z: typeof q): number => q + z;\n",
            parameter("q"),
        ),
        (
            "export let k: ((q: number) => typeof q) | undefined = undefined;\n",
            parameter("q"),
        ),
        (
            "export function f({ q }: { q: number }): typeof q {\n  return q;\n}\n",
            parameter("q"),
        ),
        // A dotted path names its first value.
        (
            "export function f(q: { r: number }): typeof q.r {\n  return q.r;\n}\n",
            ("typeof q.r".to_string(), "'typeof q.r' names the parameter 'q' inside its own signature; this is excluded from this language profile.".to_string(), parameter("q").2),
        ),
        (
            "export const o: { a: number; b: typeof o.a } = { a: 1, b: 2 };\n",
            ("typeof o.a".to_string(), "'typeof o.a' names 'o' inside its own type; this is excluded from this language profile.".to_string(), binding("o").2),
        ),
    ] {
        assert_eq!(errors(source), [expected], "{source}");
    }
}

#[test]
fn a_type_query_of_a_value_declared_before_is_accepted() {
    for source in [
        "const origin = { x: 0, y: 0 };\nexport let p: typeof origin = origin;\n",
        // In the body, of the parameter.
        "export function f(q: number): number {\n  const y: typeof q = q;\n  return y;\n}\n",
        // Another binding, a shadowing parameter.
        "const q = 1;\nexport function f(r: typeof q): number {\n  return r;\n}\n",
        "const g = 1;\nexport function f(g: string): void {}\nexport let h: typeof g = g;\n",
        // A query of a later declaration of the same name in another scope.
        "export function f(): number {\n  const q = 1;\n  const r: typeof q = q;\n  return r;\n}\n",
        // Patterns of holes bind nothing.
        "export function f([, b]: number[], [,]: number[]): number {\n  const [, c]: number[] = [1, 2];\n  return (b ?? 0) + (c ?? 0);\n}\n",
    ] {
        assert_eq!(errors(source), [], "{source}");
    }
}

#[test]
fn a_query_the_pin_rejects_is_left_to_its_error() {
    for source in [
        // `let g: typeof g` is TS2502 at `g`.
        "export let g: typeof g = 1;\n",
        // A name of a pattern its own type reads is circular (TS7022 at the
        // name).
        "export const { a }: { a: number; b: () => typeof a } = { a: 1, b: () => 1 };\n",
    ] {
        let (ours, _, pin) = timed(source);
        assert!(!pin.is_empty(), "{source}");
        assert!(ours.iter().all(|d| d.rule != Some(ROW)), "{ours:#?}");
    }
}

// ---------------------------------------------------------------------
// A tuple's element by a key that is no numeric literal
// ---------------------------------------------------------------------

#[test]
fn a_tuple_read_by_a_computed_number_is_rejected() {
    let pair = "const t: [string, number] = [\"a\", 1];\n";
    for (body, at, ty) in [
        (
            "export function f(i: number): string | number {\n  return t[i];\n}\n",
            "i",
            "[string, number]",
        ),
        (
            "export function f(k: 0 | 1): string | number {\n  return t[k];\n}\n",
            "k",
            "[string, number]",
        ),
        (
            "export function f(i: number): string | number {\n  return t[i + 0];\n}\n",
            "i + 0",
            "[string, number]",
        ),
        // A write, an optional receiver, a readonly tuple, a union with one.
        (
            "export function f(i: number): void {\n  t[i] = 1;\n}\n",
            "i",
            "[string, number]",
        ),
        (
            "export function f(u: [number, number] | undefined, i: number): number {\n  return u ? u[i] : 0;\n}\n",
            "i",
            "[number, number]",
        ),
        (
            "export function f(r: readonly [number, number], i: number): number {\n  return r[i];\n}\n",
            "i",
            "readonly [number, number]",
        ),
        (
            "export function f(u: [number, number] | number[], i: number): number {\n  return u[i];\n}\n",
            "i",
            "number[] | [number, number]",
        ),
        // An intersection with a tuple.
        (
            "export function f(r: [number, number] & { extra?: number }, i: number): number {\n  return r[i];\n}\n",
            "i",
            "[number, number] & { extra?: number | undefined; }",
        ),
        // A union of tuples only.
        (
            "export function f(u: [number, number] | [string], i: number): number | string {\n  return u[i];\n}\n",
            "i",
            "[string] | [number, number]",
        ),
        // A type parameter's, of a tuple constraint.
        (
            "export function f<T extends [number, number]>(x: T, i: number): number {\n  return x[i];\n}\n",
            "i",
            "[number, number]",
        ),
    ] {
        let source = format!("{pair}{body}");
        let mut expected = tuple(at, ty);
        // (A union that holds a tuple and another may be another; an
        // intersection with one, and a union of tuples only, is a tuple.)
        if ty == "number[] | [number, number]" {
            expected.1 = expected.1.replace(
                &format!("A tuple of type '{ty}'"),
                &format!("A value of type '{ty}', which may be a tuple,"),
            );
        }
        assert_eq!(errors(&source), [expected], "{source}");
    }
}

#[test]
fn reads_of_one_tuple_type_each_name_it() {
    // The tuple's type printed once, named by every read.
    let source = "const t: [string, number] = [\"a\", 1];\nexport function f(i: number, j: number): string | number {\n  return t[i] ?? t[j];\n}\n";
    assert_eq!(
        errors(source),
        [
            tuple("i", "[string, number]"),
            tuple("j", "[string, number]")
        ],
        "{source}"
    );
}

#[test]
fn a_tuple_read_by_a_literal_or_by_name_is_accepted() {
    let pair = "const t: [string, number] = [\"a\", 1];\n";
    for body in [
        "export function f(): string {\n  return t[0];\n}\n",
        "export function f(): number {\n  return t[(1)];\n}\n",
        "export function f(): number {\n  return t[\"length\"];\n}\n",
        // An array, by any number.
        "export function f(xs: number[], i: number): number {\n  return xs[i];\n}\n",
        // A tuple of a rest element, read by any index as an array.
        "export function f(r: [number, ...string[]], i: number): number | string | undefined {\n  return r[i];\n}\n",
        // A type's indexed access is no read.
        "export type E = (typeof t)[number];\n",
        // A destructuring.
        "export function f(): string {\n  const [a] = t;\n  return a;\n}\n",
    ] {
        let source = format!("{pair}{body}");
        assert_eq!(errors(&source), [], "{source}");
    }
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn many_queries_and_type_arguments_are_checked_in_linear_time() {
    let time = |n: usize| {
        let mut source = String::from("const t: [string, number] = [\"a\", 1];\n");
        for i in 0..n {
            let _ = writeln!(
                source,
                "export function f{i}(q: number, i: number): typeof q {{\n  const x: Array<never> = [];\n  const y: typeof q = q;\n  return y + x.length + (t[i] === 1 ? 1 : 0);\n}}"
            );
        }
        let (ours, elapsed, _) = timed(&source);
        assert_eq!(
            ours.iter().filter(|d| d.rule == Some(ROW)).count(),
            3 * n,
            "{:#?}",
            ours.first()
        );
        elapsed
    };
    let small = time(300);
    let large = time(1_200);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
    // Many queries inside one deep signature, each decided once.
    let mut source = String::from("export function f(q: number");
    for i in 0..1_000 {
        let _ = write!(source, ", p{i}: typeof q");
    }
    source.push_str("): void {}\n");
    let (ours, _, _) = timed(&source);
    assert_eq!(ours.iter().filter(|d| d.rule == Some(ROW)).count(), 1_000);
}

// ---------------------------------------------------------------------
// A tuple's element read by a computed key of a destructuring pattern
// (I-813)
// ---------------------------------------------------------------------

#[test]
fn a_tuple_destructured_by_a_computed_number_is_rejected() {
    let pair = "[number, string]";
    for (source, at) in [
        (
            format!(
                "export function f(t: {pair}, i: number): number | string {{\n  const {{ [i]: x }} = t;\n  return x;\n}}\n"
            ),
            "i",
        ),
        (
            format!(
                "export function f(t: {pair}, i: number): number | string {{\n  let x: number | string = 0;\n  ({{ [i]: x }} = t);\n  return x;\n}}\n"
            ),
            "i",
        ),
        (
            format!(
                "export function f({{ [0 + 1]: x }}: {pair}): number | string {{\n  return x;\n}}\n"
            ),
            "0 + 1",
        ),
        // Nested in an array pattern, an object pattern, a default.
        (
            format!(
                "export function f(t: [{pair}], i: number): number | string {{\n  const [{{ [i]: x }}] = t;\n  return x;\n}}\n"
            ),
            "i",
        ),
        (
            format!(
                "export function f(t: {{ a: {pair} }}, i: number): number | string {{\n  let x: number | string = 0;\n  ({{ a: {{ [i]: x }} }} = t);\n  return x;\n}}\n"
            ),
            "i",
        ),
        (
            format!(
                "export function f(t: [{pair}], i: number): unknown {{\n  let x: unknown = 0;\n  [{{ [i]: x }}] = t;\n  return x;\n}}\n"
            ),
            "i",
        ),
        // Below a computed key of an array, whose pattern the pin's
        // `getAssignedType` gives the error type.
        (
            format!(
                "export function f(ts: {pair}[], i: number, j: number): unknown {{\n  let x: unknown = 0;\n  ({{ [i]: {{ [j]: x }} }} = ts);\n  return x;\n}}\n"
            ),
            "j",
        ),
        (
            format!(
                "export function f(ts: {pair}[], i: number, j: number, d: {pair}): unknown {{\n  let x: unknown = 0;\n  ({{ [i]: {{ [j]: x }} = d }} = ts);\n  return x;\n}}\n"
            ),
            "j",
        ),
        (
            format!(
                "export function f(ts: {pair}[], i: number, j: number): unknown {{\n  const {{ [i]: {{ [j]: x }} }} = ts;\n  return x;\n}}\n"
            ),
            "j",
        ),
    ] {
        assert_eq!(errors(&source), [tuple(at, pair)], "{source}");
    }
}

#[test]
fn a_tuple_destructured_by_a_literal_or_an_array_by_any_key_is_accepted() {
    for source in [
        "export function f(t: [number, string]): number {\n  const { [0]: x } = t;\n  return x;\n}\n",
        // A negative literal names a property, as `"-1"` does.
        "export function f(t: [number, string]): unknown {\n  const { [-1]: b = 0 } = t;\n  return b;\n}\n",
        "export function f(t: [number, string], k: \"length\"): number {\n  const { [k]: n } = t;\n  return n;\n}\n",
        "export function f(t: number[], i: number): number {\n  const { [i]: x } = t;\n  return x;\n}\n",
        "export function f(ts: number[][], i: number, j: number): unknown {\n  let x: unknown = 0;\n  ({ [i]: { [j]: x } } = ts);\n  return x;\n}\n",
        // A rest element is an array.
        "export function f(t: [number, string], j: number): unknown {\n  let x: unknown = 0;\n  [...{ [j]: x }] = t;\n  return x;\n}\n",
        // A literal of a computed key is no pattern.
        "export function f(t: [number, string], i: number): unknown {\n  return { [i]: t };\n}\n",
        // A pattern of a literal key is no read by a computed one.
        "export function f(t: [number, string]): unknown {\n  let x: unknown = 0;\n  ({ 1: x } = t);\n  return x;\n}\n",
    ] {
        assert_eq!(errors(source), [], "{source}");
    }
}

#[test]
fn a_pattern_below_a_key_of_no_type_reads_no_tuple() {
    // `o[i]` of an object of no index signature has no type to destructure
    // (the pin's error): the parts below it, of each kind, read no tuple.
    for part in [
        "{ a: { [j]: x } }",
        "[{ [j]: x }]",
        "[...{ [j]: x }]",
        "{ [j]: x } = d",
    ] {
        for key in ["number", "boolean"] {
            let source = format!(
                "export function f(o: {{ k: {{ a: [number, string] }} }}, d: [number, string], i: {key}, j: number): unknown {{\n  let x: unknown = 0;\n  ({{ [i]: {part} }} = o);\n  void d;\n  return x;\n}}\n"
            );
            let (ours, _, _) = timed(&source);
            for diagnostic in &ours {
                assert_ne!(diagnostic.rule, Some(ROW), "{source}\n{diagnostic:#?}");
                assert!(
                    !diagnostic.message.contains("internal"),
                    "{source}\n{diagnostic:#?}"
                );
            }
        }
    }
}

#[test]
fn nested_assignment_patterns_are_typed_in_linear_time() {
    // Each level's computed key reads an array, the last a tuple: each
    // pattern's type is taken from its holder's, once.
    let time = |depth: usize| {
        let ty = format!("[number, string]{}", "[]".repeat(depth));
        let pattern = (0..depth).fold("{ [j]: x }".to_string(), |inner, _| {
            format!("{{ [i]: {inner} }}")
        });
        let source = format!(
            "export function f(ts: {ty}, i: number, j: number): unknown {{\n  let x: unknown = 0;\n  ({pattern} = ts);\n  return x;\n}}\n"
        );
        let (ours, elapsed, pin) = timed(&source);
        assert_eq!(found(&source, &pin), [], "pin");
        assert_eq!(
            ours.iter().filter(|d| d.rule == Some(ROW)).count(),
            1,
            "{:#?}",
            ours.first()
        );
        elapsed
    };
    let small = time(25);
    let large = time(200);
    assert!(
        large < small * 16 + Duration::from_millis(200),
        "{small:?} {large:?}"
    );
}
