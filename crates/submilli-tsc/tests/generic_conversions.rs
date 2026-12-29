//! The rule of row `generic-value-conversions` (the operator's O-141,
//! D-314; INT-048, D-325) through the API: each form a generic function
//! value takes where its type arguments cannot reach it is rejected
//! (STC0036) in `submilli` mode, with its repair, at the value (or the
//! call, or the method), and its repair compiles. TypeScript accepts each
//! program (`tsc --strict` at the pin); the lowering reports nothing of
//! its own inside the rejected value (INT-026). Since INT-049 a type that
//! holds a generic function type inside it lowers, and a generic value
//! given to a type parameter bounded by a plain function type is G1
//! through the bound (I-232).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

const STC0036_EXPLANATIONS: [&str; 9] = [
    "a value given to a type parameter is used through its bound: the callee's body calls a generic function it holds as the bound's function type, with no type arguments, and the runtime gives a generic function its type arguments at each call",
    "a generic function becomes a function type without type parameters only where it is assigned, passed, returned or cast itself, which fixes its type arguments there; inside an object, an array, a union or a function's parameter or result it keeps its own, and the runtime would call it without them",
    "a generic function takes its type arguments by position: a call through the other type would pass them in its order, count and bounds",
    "TypeScript instantiates the generic function once for each signature, and one function value cannot hold the instances",
    "a call through `",
    "an optional chain calls a function value with no type arguments, and the runtime gives a generic function its type arguments at each call",
    "the runtime cannot pass the call's type arguments to whichever function the value holds",
    "a spread or an array pattern iterates the value with no type arguments, and the runtime gives a generic method its type arguments at each call",
    "TypeScript infers this call's type arguments from a generic function's own type parameters, so they are free at the call",
];

/// Each diagnostic of `source`, with the text it is at.
fn located(source: &str) -> Vec<(String, Diagnostic)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic)
        })
        .collect()
}

/// The rule's errors of `source` (the diagnostics whose help explains a
/// generic function's type arguments), with the text each is at.
fn rejected(source: &str) -> Vec<(String, String)> {
    located(source)
        .into_iter()
        .filter(|(_, diagnostic)| is_rule(diagnostic))
        .map(|(at, diagnostic)| (at, diagnostic.message))
        .collect()
}

fn is_rule(diagnostic: &Diagnostic) -> bool {
    diagnostic.help.first().is_some_and(|help| {
        STC0036_EXPLANATIONS
            .iter()
            .any(|explanation| help.starts_with(explanation))
    })
}

/// That the repair `source` has none of the rule's errors and no error of
/// the checker: what remains is the lowering's refusals of what of a class
/// it does not lower yet (`owned`, the refusals' texts), each listed.
fn repair_compiles(source: &str, owned: &[&str]) {
    let found = located(source);
    let rest: Vec<String> = found
        .iter()
        .map(|(_, diagnostic)| diagnostic.message.clone())
        .collect();
    let expected: Vec<String> = owned
        .iter()
        .map(|construct| not_lowered(construct))
        .collect();
    assert_eq!(rest, expected, "{source}");
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

const ID: &str = "function id<T>(x: T): T {\n  return x;\n}\n";
const LOAD: &str = "const load = <T,>(key: string): T | undefined => undefined;\nconst loadNum = (key: string): number | undefined => -1;\n";

#[test]
fn g1_a_generic_function_inside_a_value_at_a_plain_member_is_rejected_with_its_repair() {
    // An array's element, an object's property, a class instance's method
    // at an interface's, a function's result and a parameter the value's
    // function receives, each held at a type of no type parameters there.
    let nested = |generic: &str, plain: &str, value: &str, slot: &str| {
        format!(
            "a value of the type `{value}` is used as `{slot}`: it holds the generic function type `{generic}` where `{slot}` holds `{plain}`, which takes no type arguments"
        )
    };
    let load = "<T>(key: string) => T | undefined";
    let load_num = "(key: string) => number | undefined";
    for (program, at, message) in [
        (
            format!(
                "{LOAD}function main(): number {{\n  const all = [load];\n  const numbers: ((key: string) => number | undefined)[] = all;\n  return 0;\n}}\n"
            ),
            "all",
            nested(
                load,
                load_num,
                "(<T>(key: string) => T | undefined)[]",
                "((key: string) => number | undefined)[]",
            ),
        ),
        (
            format!(
                "{ID}function main(): number {{\n  const o = {{ f: id }};\n  const p: {{ f: (x: number) => number }} = o;\n  return 0;\n}}\n"
            ),
            "o",
            nested(
                "<T>(x: T) => T",
                "(x: number) => number",
                "{ f: <T>(x: T) => T; }",
                "{ f: (x: number) => number; }",
            ),
        ),
        (
            "interface NumLoader {\n  load(key: string): number | undefined;\n}\nclass Store {\n  load<T>(key: string): T | undefined {\n    return undefined;\n  }\n}\nfunction main(): number {\n  const loader: NumLoader = new Store();\n  return 0;\n}\n".to_string(),
            "new Store()",
            nested(load, load_num, "Store", "NumLoader"),
        ),
        (
            format!(
                "{ID}function main(): number {{\n  const mk = (): (<T>(x: T) => T) => id;\n  const m: () => (x: number) => number = mk;\n  return m()(1);\n}}\n"
            ),
            "mk",
            nested(
                "<T>(x: T) => T",
                "(x: number) => number",
                "() => <T>(x: T) => T",
                "() => (x: number) => number",
            ),
        ),
        (
            format!(
                "{ID}function apply(f: (g: <T>(x: T) => T) => number): number {{\n  return f(id);\n}}\nfunction main(): number {{\n  return apply((g: (x: number) => number) => g(1));\n}}\n"
            ),
            "(g: (x: number) => number) => g(1)",
            nested(
                "<T>(x: T) => T",
                "(x: number) => number",
                "(g: (x: number) => number) => number",
                "(g: <T>(x: T) => T) => number",
            ),
        ),
        (
            format!(
                "{ID}function take(u: (<T>(x: T) => T) | undefined): number {{\n  const f: ((x: number) => number) | undefined = u;\n  return 0;\n}}\n"
            ),
            "u",
            nested(
                "<T>(x: T) => T",
                "(x: number) => number",
                "(<T>(x: T) => T) | undefined",
                "((x: number) => number) | undefined",
            ),
        ),
    ] {
        let found = rejected(&program);
        assert_eq!(found, [(at.to_string(), message)], "{program}");
    }
    // The repairs: the function converted where it is held itself, or a
    // function that calls it with its type arguments, which compile.
    repair_compiles(
        &format!(
            "{LOAD}function main(): number {{\n  const numbers: ((key: string) => number | undefined)[] = [load, (key) => load<number>(key)];\n  return numbers.length;\n}}\n"
        ),
        &[],
    );
    repair_compiles(
        &format!(
            "{ID}function main(): number {{\n  const p: {{ f: (x: number) => number }} = {{ f: (x) => id(x) }};\n  return p.f(1);\n}}\n"
        ),
        &[],
    );
    repair_compiles(
        &format!(
            "{ID}function main(): number {{\n  const m: () => (x: number) => number = (): ((x: number) => number) => id;\n  return m()(1);\n}}\n"
        ),
        &[],
    );
}

#[test]
fn g2_a_generic_function_at_a_generic_type_of_other_positions_is_rejected_with_its_repair() {
    // Count, bounds and order, at the value's root, inside a value, and a
    // part of a value TypeScript reduced to another generic type.
    let other = |generic: &str, other: &str| {
        format!(
            "the generic function type `{generic}` is used as the generic function type `{other}`, whose type parameters differ by position"
        )
    };
    let pick = "<A, B>(a: A, b: B) => A";
    let header = "function pick<A, B>(a: A, b: B): A {\n  return a;\n}\nfunction size<T extends { size: number }>(x: T): number {\n  return x.size;\n}\nfunction k2<B, A>(a: A, b: B): A {\n  return a;\n}\n";
    for (statement, at, message) in [
        (
            "const f: <X>(a: X, b: X) => X = pick;",
            "pick",
            other(pick, "<X>(a: X, b: X) => X"),
        ),
        (
            "const f: <U extends { size: number; n: 1 }>(x: U) => number = size;",
            "size",
            other(
                "<T extends { size: number; }>(x: T) => number",
                "<U extends { size: number; n: 1; }>(x: U) => number",
            ),
        ),
        (
            "const f: <X, Y>(a: Y, b: X) => Y = pick;",
            "pick",
            other(pick, "<X, Y>(a: Y, b: X) => Y"),
        ),
        (
            "const f = Math.random() > 2 ? pick : k2;\n  f(1, \"s\");",
            "k2",
            other("<B, A>(a: A, b: B) => A", pick),
        ),
        (
            "const p: { f: <X, Y>(a: X, b: Y) => X }[] = [{ f: pick }];\n  const q: { f: <X>(a: X, b: X) => X }[] = p;",
            "p",
            other("<X, Y>(a: X, b: Y) => X", "<X>(a: X, b: X) => X"),
        ),
    ] {
        let program =
            format!("{header}function main(): number {{\n  {statement}\n  return 0;\n}}\n");
        assert_eq!(
            rejected(&program),
            [(at.to_string(), message)],
            "{statement}"
        );
    }
    // The repairs: the type of the function's own positions, or a generic
    // function of the other type that calls it with its type arguments.
    for statement in [
        "const f: <X, Y>(a: X, b: Y) => X = pick;\n  return f(1, \"s\");",
        "const f: <X>(a: X, b: X) => X = <X,>(a: X, b: X): X => pick<X, X>(a, b);\n  return f(1, 2);",
        "const f: <U extends { size: number }>(x: U) => number = size;\n  return f({ size: 3 });",
        "const f = Math.random() > 2 ? pick : <A, B>(a: A, b: B): A => k2<B, A>(a, b);\n  return f(1, \"s\");",
    ] {
        repair_compiles(
            &format!("{header}function main(): number {{\n  {statement}\n}}\n"),
            &[],
        );
    }
}

#[test]
fn g3_a_generic_method_overriding_a_plain_one_is_rejected_with_its_repair() {
    let source = "class Base {\n  log(value: unknown): void {}\n}\nclass Child extends Base {\n  log<T>(value: T): void {}\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        rejected(source),
        [(
            "log".to_string(),
            "method `log` declares type parameters, but the method it overrides, `Base.log`, does not".to_string()
        )]
    );
    // A static method overrides the base constructor's.
    let source = "class Base {\n  static make(value: unknown): void {}\n}\nclass Child extends Base {\n  static make<T>(value: T): void {}\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        rejected(source),
        [(
            "make".to_string(),
            "method `make` declares type parameters, but the method it overrides, `Base.make`, does not".to_string()
        )]
    );
    // An override whose type parameters differ by position (G2).
    let source = "class Base {\n  m<A, C>(x: A, y: C): A {\n    return x;\n  }\n}\nclass Child extends Base {\n  m<C, A>(x: A, y: C): A {\n    return x;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        rejected(source),
        [(
            "m".to_string(),
            "the type parameters of method `m` differ by position from those of the method it overrides, `Base.m`".to_string()
        )]
    );
    // The repairs: the same type parameters on both, or none on either.
    repair_compiles(
        "class Base {\n  log<T>(value: T): void {}\n}\nclass Child extends Base {\n  log<T>(value: T): void {}\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    );
    repair_compiles(
        "class Base {\n  log(value: unknown): void {}\n}\nclass Child extends Base {\n  log(value: unknown): void {}\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    );
}

#[test]
fn g4_a_generic_function_at_several_signatures_is_rejected_with_its_repair() {
    // An intersection of function types, an interface's overloads, the
    // intersection a union's method takes (`(number[] | string[]).map`),
    // and a class's generic method implementing an interface's plain one.
    let overloads = |slot: &str| {
        format!(
            "the generic function type `<T>(x: T) => T` is used as `{slot}`, which has several call signatures"
        )
    };
    let header =
        format!("{ID}interface Over {{\n  (x: number): number;\n  (x: string): string;\n}}\n");
    for (statement, at, message) in [
        (
            "const f: ((x: number) => number) & ((x: string) => string) = id;",
            "id",
            overloads("((x: number) => number) & ((x: string) => string)"),
        ),
        ("const f: Over = id;", "id", overloads("Over")),
        (
            "const u: number[] | string[] = Math.random() < 2 ? [1] : [\"a\"];\n  const m = u.map(id);",
            "id",
            overloads(
                "((arg0: string, arg1: number, arg2: string[]) => unknown) & ((arg0: number, arg1: number, arg2: number[]) => unknown)",
            ),
        ),
    ] {
        let program =
            format!("{header}function main(): number {{\n  {statement}\n  return 0;\n}}\n");
        assert_eq!(
            rejected(&program),
            [(at.to_string(), message)],
            "{statement}"
        );
    }
    let source = "interface NumLoader {\n  load(key: string): number | undefined;\n}\nclass Store implements NumLoader {\n  load<T>(key: string): T | undefined {\n    return undefined;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        rejected(source),
        [(
            "load".to_string(),
            "method `load` declares type parameters, but `NumLoader.load`, which it implements, does not".to_string()
        )]
    );
    // The repairs: the place declared with the generic function's own type
    // or with one signature, a function that takes every signature's
    // arguments, and a method of the interface's own signature.
    for statement in [
        "const f: <U>(x: U) => U = id;\n  return f(1);",
        "const f: (x: number) => number = id;\n  return f(1);",
    ] {
        repair_compiles(
            &format!("{ID}function main(): number {{\n  {statement}\n}}\n"),
            &[],
        );
    }
    repair_compiles(
        &format!(
            "{ID}function main(): number {{\n  const u: number[] | string[] = Math.random() < 2 ? [1] : [\"a\"];\n  const m = u.map((x: number | string) => id(x));\n  return m.length;\n}}\n"
        ),
        &[],
    );
    repair_compiles(
        "interface NumLoader {\n  load(key: string): number | undefined;\n}\nclass Store implements NumLoader {\n  load(key: string): number | undefined {\n    return undefined;\n  }\n}\nfunction main(): number {\n  return 0;\n}\n",
        &[],
    );
}

#[test]
fn an_optional_call_of_a_generic_value_is_rejected_with_its_repair() {
    let source =
        format!("{ID}function main(): number {{\n  const r = id?.(\"abc\");\n  return 0;\n}}\n");
    let found = located(&source);
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(at, diagnostic)| (at.as_str(), diagnostic.message.as_str()))
        .collect();
    // (The optional call lowers since INT-062: the rule's error alone.)
    assert_eq!(
        found,
        [(
            "id?.(\"abc\")",
            "a call in an optional chain of a value of the generic function type `<T>(x: T) => T`"
        )]
    );
    // A method in a chain is called with its type arguments: no rule's.
    let source = "interface Box {\n  get<T>(key: string): T | undefined;\n}\nfunction read(b: Box | undefined): number {\n  const r = b?.get<number>(\"k\");\n  return 0;\n}\n";
    assert_eq!(rejected(source), []);
    repair_compiles(
        &format!(
            "{ID}function main(): number {{\n  const r = id(\"abc\");\n  return r.length;\n}}\n"
        ),
        &[],
    ); // Of a value that may be `undefined`: called after a test of it.
    let source = "function call(f: (<T>(x: T) => T) | undefined): number {\n  const r = f?.(1);\n  return 0;\n}\n";
    assert_eq!(rejected(source).len(), 1, "{source}");
    repair_compiles(
        "function call(f: (<T>(x: T) => T) | undefined): number {\n  if (f !== undefined) {\n    return f(1);\n  }\n  return 0;\n}\n",
        &[],
    );
}

#[test]
fn a_call_of_a_union_typed_value_with_a_generic_member_is_rejected_with_its_repair() {
    let header = "const echo = <T,>(x: T): T => x;\nconst len = (x: string): number => x.length;\n";
    let message = "a call of a value of the union type `(<T>(x: T) => T) | ((x: string) => number)`, which has the generic member `<T>(x: T) => T`";
    for (statement, at) in [
        ("const r = u(\"abc\");", "u(\"abc\")"),
        // A branch of a conditional callee that is such a value.
        (
            "const r = (Math.random() > 2 ? u : len)(\"abc\");",
            "(Math.random() > 2 ? u : len)(\"abc\")",
        ),
        // A `??` callee is a value of the union type.
        ("const r = (n ?? echo)(\"abc\");", "(n ?? echo)(\"abc\")"),
    ] {
        let program = format!(
            "{header}function call(u: (<T>(x: T) => T) | ((x: string) => number), n: ((x: string) => number) | undefined): number {{\n  {statement}\n  return 0;\n}}\n"
        );
        assert_eq!(
            rejected(&program),
            [(at.to_string(), message.to_string())],
            "{statement}"
        );
        // The rule's error alone: it covers the call, and the lowering
        // adds nothing (the tagged form below is held to the same).
        assert_eq!(located(&program).len(), 1, "{statement}");
    }
    // The same of a tagged template, the call of its tag (INT-045).
    let program = format!(
        "{header}function tag(u: (<T>(s: readonly string[], x: T) => T) | ((s: readonly string[], x: string) => number)): number {{\n  const r = u`a${{\"abc\"}}`;\n  return 0;\n}}\n"
    );
    let found = located(&program);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "u`a${\"abc\"}`");
    assert!(is_rule(&found[0].1), "{found:#?}");
    // The repair: choose the function in the call itself.
    repair_compiles(
        &format!(
            "{header}function main(): number {{\n  const flag = Math.random() < 2;\n  const r = (flag ? echo : len)(\"abc\");\n  return 0;\n}}\n"
        ),
        &[],
    );
}

#[test]
fn a_generic_iterator_the_host_reads_is_rejected_with_its_repair() {
    // A script cannot name `Symbol` (STC0027), so the program has that
    // error too; a spread and an array pattern iterate the value.
    let header = "interface Gen {\n  [Symbol.iterator]<T>(): Iterator<T>;\n}\n";
    for (statement, at) in [
        ("const all = [...g];", "...g"),
        ("const [first] = g;", "[first]"),
    ] {
        let program =
            format!("{header}function read(g: Gen): number {{\n  {statement}\n  return 0;\n}}\n");
        assert_eq!(
            rejected(&program),
            [(
                at.to_string(),
                "the iterator of a value of the type `Gen` is generic".to_string()
            )],
            "{statement}"
        );
    }
    // (A host's parameter of an iterable, `Array.from(g)`, is the
    // prelude's `Iterable`, whose iterator is an internal key no script
    // writes, D-105: such a value is the checker's error, TS2345.)
    // The repair: an iterator of no type parameters.
    let program = "interface Gen {\n  [Symbol.iterator](): Iterator<number>;\n}\nfunction read(g: Gen): number {\n  const all = [...g];\n  return 0;\n}\n";
    assert_eq!(rejected(program), []);
}

#[test]
fn a_call_by_a_key_of_overloaded_methods_is_read_at_the_signature_it_resolves_to() {
    // The prelude's `find` and `findLast` have a generic signature, a
    // guard's, and a plain one: a call at the plain one has no type
    // arguments to pass, one at the guard's does.
    let program = |body: &str| {
        format!(
            "function f(xs: (number | string)[], k: \"find\" | \"findLast\"): string {{\n  return String({body});\n}}\nfunction main(): string {{\n  return f([1], \"find\");\n}}\n"
        )
    };
    repair_compiles(&program("xs[k]((x) => x !== 1)"), &[]);
    let guard = "xs[k]((x): x is number => typeof x === \"number\")";
    let found = rejected(&program(guard));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, guard);
    assert!(found[0].1.contains("a call of a value of the union type"));
}

#[test]
fn what_runs_exactly_is_no_part_of_the_rule() {
    // A conversion at the value's root (INT-038), at an interface of one
    // call signature, at a union of function types and in a cast, a
    // generic value at a generic type of its own positions, a generic
    // value passed where the call infers, and a conditional callee.
    let program = format!(
        "{ID}interface NumFn {{\n  (x: number): number;\n}}\nfunction main(): number {{\n  const f: (x: number) => number = id;\n  const g: NumFn = id;\n  const u: ((x: number) => string) | ((x: number) => number) = id;\n  const c = id as (x: number) => number;\n  const s: <U>(x: U) => U = id;\n  const m = [1, 2].map(id);\n  const r = (Math.random() < 2 ? id : (x: number) => x + 1)(3);\n  return f(1) + g(2) + c(3) + s(4) + m.length + r;\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&program, FILE);
    assert_eq!(diagnostics, []);
    // A type parameter no parameter or result names is the target's by
    // position too: no rule's error.
    let program = "interface Own {\n  flat<A, D extends number>(depth?: D): number;\n}\nfunction main(): number {\n  const own: Own = { flat: <A, D extends number>(depth?: D): number => 1 };\n  return 0;\n}\n";
    assert_eq!(rejected(program), []);
}

#[test]
fn the_rules_walk_is_linear_in_the_flows_and_bounded_in_a_deep_type() {
    // Many flows of distinct object types holding a generic function, and
    // a type nested 40 levels deep, within the walk's 64: each flow is
    // walked once, the deep one to its generic function.
    let time = |count: usize| {
        let mut body = String::new();
        for i in 0..count {
            write!(
                body,
                "  const o{i} = {{ f{i}: id }};\n  const p{i}: {{ f{i}: (x: number) => number }} = o{i};\n"
            )
            .unwrap();
        }
        let mut deep = "id".to_string();
        let mut deep_type = "(x: number) => number".to_string();
        for _ in 0..40 {
            deep = format!("{{ d: {deep} }}");
            deep_type = format!("{{ d: {deep_type} }}");
        }
        let program = format!(
            "{ID}function main(): number {{\n{body}  const deep = {deep};\n  const held: {deep_type} = deep;\n  return 0;\n}}\n"
        );
        let started = std::time::Instant::now();
        let found = rejected(&program);
        let elapsed = started.elapsed();
        assert_eq!(found.len(), count + 1, "{count}");
        elapsed
    };
    let small = time(100);
    let large = time(400);
    // Four times the flows in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(200),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn plain_functions_in_arrays_and_tuples_at_readonly_ones_are_no_rules() {
    // An array's index signature is related to the receiver's, not its
    // methods (`typeRelatedToIndexInfo`): no generic function is held
    // where a plain one is received.
    for (types, statement) in [
        (
            "type F = (x: number) => number;\n",
            "const fs: F[] = [(x) => x + 1];\n  const r: readonly F[] = fs;\n  return r[0](2);",
        ),
        (
            "type F = (x: number) => number;\n",
            "const t: [F, F] = [(x) => x, (x) => x];\n  const r: readonly F[] = t;\n  return r.length;",
        ),
        (
            "type F = (x: number) => number;\n",
            "const t: [F, string] = [(x) => x, \"s\"];\n  const r: readonly (F | string)[] = t;\n  return r.length;",
        ),
        (
            "type F = (x: number) => number;\n",
            "const n: F[][] = [[(x) => x]];\n  const r: readonly (readonly F[])[] = n;\n  return r.length;",
        ),
        (
            "interface Handler {\n  (x: number): number;\n}\n",
            "const hs: Handler[] = [(x) => x];\n  const r: readonly Handler[] = hs;\n  return r.length;",
        ),
        (
            "",
            "const g: (<U>(x: U) => U)[] = [];\n  const r: ReadonlyArray<<U>(x: U) => U> = g;\n  return r.length;",
        ),
    ] {
        let program = format!("{types}function main(): number {{\n  {statement}\n}}\n");
        assert_eq!(rejected(&program), [], "{statement}");
    }
    repair_compiles(
        "type F = (x: number) => number;\nfunction first(hs: readonly F[]): number {\n  return hs[0](2);\n}\nfunction main(): number {\n  const fs: F[] = [(x) => x + 1];\n  return first(fs);\n}\n",
        &[],
    );
}

#[test]
fn a_value_of_a_type_parameter_bounded_by_a_generic_function_is_walked_through_its_bound() {
    // G1 through a type parameter's bound.
    let source = "function f<G extends <T>(key: string) => T | undefined>(g: G): number {\n  const h: (key: string) => number | undefined = g;\n  return h(\"n\") ?? -1;\n}\n";
    let found = rejected(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "g");
}

#[test]
fn a_conversion_the_checker_rejected_under_a_directive_is_the_pins_error() {
    // `@ts-ignore` hides no checker's error (row `suppression-directives`):
    // the pin's error is reported and covers the value, with the
    // directive's warning; no rule's error (the flow is no form of the
    // row), and no refusal of the lowering beside it.
    const WARNING: &str =
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";
    let header = format!("{ID}function take(f: <A, B>(a: A, b: B) => B): void {{}}\n");
    for (statement, at, error) in [
        (
            "const h: <A, B>(a: A, b: B) => B = id;",
            "h",
            "Type '<T>(x: T) => T' is not assignable to type '<A, B>(a: A, b: B) => B'.",
        ),
        (
            "const h: <A extends string>(a: A) => number = id;",
            "h",
            "Type '<T>(x: T) => T' is not assignable to type '<A extends string>(a: A) => number'.",
        ),
        (
            "take(id);",
            "id",
            "Argument of type '<T>(x: T) => T' is not assignable to parameter of type '<A, B>(a: A, b: B) => B'.",
        ),
        (
            "const h: <A, B>(a: A, b: B) => B = (Math.random() < 2 ? id : id);",
            "h",
            "Type '<T>(x: T) => T' is not assignable to type '<A, B>(a: A, b: B) => B'.",
        ),
        (
            "const h: ((x: number) => string) | ((x: string) => number) = id;",
            "h",
            "Type '<T>(x: T) => T' is not assignable to type '((x: number) => string) | ((x: string) => number)'.",
        ),
        (
            "const h: ((x: number) => string) & ((x: string) => string) = id;",
            "h",
            "Type '<T>(x: T) => T' is not assignable to type '((x: number) => string) & ((x: string) => string)'.",
        ),
        (
            "const h: (x: number) => string = id;",
            "h",
            "Type '<T>(x: T) => T' is not assignable to type '(x: number) => string'.",
        ),
        (
            "const k: { (x: number): string } = id;",
            "k",
            "Type '<T>(x: T) => T' is not assignable to type '(x: number) => string'.",
        ),
    ] {
        let program = format!(
            "{header}function main(): number {{\n  // @ts-ignore\n  {statement}\n  return 0;\n}}\n"
        );
        assert_eq!(
            located_messages(&program),
            [
                (at.to_string(), error.to_string()),
                ("// @ts-ignore".to_string(), WARNING.to_string()),
            ],
            "{statement}"
        );
    }
    // An assignment in an initializer: the error is at its target, and each
    // directive (the first hides nothing either) gets its warning.
    let program = format!(
        "{header}function main(): number {{\n  // @ts-ignore\n  let a: <A, B>(a: A, b: B) => B = (a, b) => b;\n  // @ts-ignore\n  const g = (a = id);\n  return 0;\n}}\n"
    );
    assert_eq!(
        located_messages(&program),
        [
            (
                "a".to_string(),
                "Type '<T>(x: T) => T' is not assignable to type '<A, B>(a: A, b: B) => B'."
                    .to_string()
            ),
            ("// @ts-ignore".to_string(), WARNING.to_string()),
            ("// @ts-ignore".to_string(), WARNING.to_string()),
        ]
    );
}

#[test]
fn the_rules_walk_is_bounded_on_expanding_types_and_shares_its_work_between_flows() {
    // Flows of a generic type that grows at each level (the checker's
    // deeply nested types), and many flows of distinct roots over one
    // large shared pair: each pair is explored once, and an expanding type
    // stops at the checker's nesting.
    fn expanding(count: usize) -> String {
        let mut methods = String::new();
        for i in 0..count {
            write!(
                methods,
                "  m{i}(x: X<{i}>): Y<{i}> {{\n    return x;\n  }}\n"
            )
            .unwrap();
        }
        format!(
            "interface X<T> {{\n  a: X<[T, 1]>;\n  b: X<[T, 2]>;\n  f: <U>(x: U) => U;\n  v: T;\n}}\ninterface Y<T> {{\n  a: Y<[T, 1]>;\n  b: Y<[T, 2]>;\n  f: <U>(x: U) => U;\n  v: T;\n}}\nclass C {{\n{methods}}}\n"
        )
    }
    fn shared(count: usize) -> String {
        let mut members = String::new();
        for i in 0..200 {
            writeln!(members, "  p{i}: (x: number) => number;").unwrap();
        }
        let mut methods = String::new();
        for i in 0..count {
            write!(
                methods,
                "  f{i}(x: {{ a: Big; k{i}: number }}): {{ a: Big2; k{i}: number }} {{\n    return x;\n  }}\n"
            )
            .unwrap();
        }
        format!(
            "interface Big {{\n{members}  g: <T>(x: T) => T;\n}}\ninterface Big2 {{\n{members}  g: <T>(x: T) => T;\n}}\nclass C {{\n{methods}}}\n"
        )
    }
    for program in [expanding as fn(usize) -> String, shared] {
        let time = |count: usize| {
            let source = program(count);
            let started = std::time::Instant::now();
            let found = rejected(&source);
            assert_eq!(found, [], "{count}");
            started.elapsed()
        };
        let small = time(200);
        let large = time(800);
        assert!(
            large < small * 10 + std::time::Duration::from_millis(300),
            "{small:?} -> {large:?}"
        );
    }
}

#[test]
fn the_walks_findings_are_the_relations_whatever_other_flows_came_first() {
    // A flow cut by the checker's nesting keeps the pairs above the cut out
    // of what later flows skip: a flow of three boxes is reported after one
    // of five (review round 2); four boxes, which the checker relates in
    // full (its nesting counts newer instantiations only), are walked in
    // full.
    let header = "interface Box<T> {\n  v: T;\n}\n";
    let program = format!(
        "{header}function f(b5: Box<Box<Box<Box<Box<<T>(x: T) => T>>>>>, o: {{ a: Box<Box<Box<<T>(x: T) => T>>> }}): number {{\n  const c: Box<Box<Box<Box<Box<(x: number) => number>>>>> = b5;\n  const q: {{ a: Box<Box<Box<(x: number) => number>>> }} = o;\n  return 0;\n}}\n"
    );
    let at: Vec<String> = rejected(&program).into_iter().map(|(at, _)| at).collect();
    assert_eq!(at, ["b5", "o"]);
    let program = format!(
        "{header}function f(b: Box<Box<Box<Box<<T>(x: T) => T>>>>): number {{\n  const c: Box<Box<Box<Box<(x: number) => number>>>> = b;\n  return 0;\n}}\n"
    );
    assert_eq!(rejected(&program).len(), 1);
    // A tuple's every element, the generic one at index 1 too.
    let program = "function f(tup: [number, <T>(x: T) => T]): number {\n  const t: [number, (x: number) => number] = tup;\n  return 0;\n}\n";
    assert_eq!(rejected(program).len(), 1);
}

#[test]
fn a_satisfies_around_a_generic_value_is_one_flow() {
    let program = format!(
        "{ID}interface Two {{\n  (x: number): number;\n  (x: string): string;\n}}\nfunction main(): number {{\n  const f: Two = id satisfies <T>(x: T) => T;\n  return 0;\n}}\n"
    );
    assert_eq!(rejected(&program).len(), 1);
}

#[test]
fn every_array_pattern_of_a_generic_iterator_is_a_host_read() {
    // A parameter's pattern and a nested one (`Symbol` is STC0027's).
    let header = "interface Gen {\n  [Symbol.iterator]<T>(): Iterator<T>;\n}\n";
    for function in [
        "function read([first]: Gen): number {\n  return 0;\n}\n",
        "function read(g: Gen): number {\n  const [[a]] = [g];\n  return 0;\n}\n",
    ] {
        let program = format!("{header}{function}");
        assert_eq!(
            rejected(&program),
            [(
                if function.contains("[[a]]") {
                    "[a]"
                } else {
                    "[first]"
                }
                .to_string(),
                "the iterator of a value of the type `Gen` is generic".to_string()
            )],
            "{function}"
        );
    }
}

#[test]
fn an_override_or_implementation_is_read_against_the_owners_own_members() {
    // `Object`'s members are no interface's: a generic `toString` of a
    // class implementing an interface that has none is no rule's. A
    // static method's owner is named as written, not `typeof B`.
    let program = "interface I {\n  n: number;\n}\nclass D implements I {\n  n = 1;\n  toString<T>(): string {\n    return \"d\";\n  }\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(rejected(program), []);
    let program = "class B {\n  static make(v: unknown): void {}\n}\nclass C extends B {\n  static make<T>(v: T): void {}\n}\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        rejected(program),
        [(
            "make".to_string(),
            "method `make` declares type parameters, but the method it overrides, `B.make`, does not".to_string()
        )]
    );
}

#[test]
fn a_generic_function_at_a_bound_through_a_union_type_argument_is_rejected() {
    // G1 through a bound where the type argument is a union with a member
    // of a generic function type (INT-050's review, round 11): the value
    // reaches the plain bound there too.
    let header = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction plain(key: string): number | undefined {\n  return 1;\n}\ntype P = (k: string) => number | undefined;\n";
    for (decl, call) in [
        (
            "function call<F extends P>(f: F): number {\n  return f(\"s\") ?? -100;\n}\n",
            "call<typeof load | typeof plain>(load)",
        ),
        (
            "function call<F extends P | undefined>(f: F): number {\n  return f!(\"s\") ?? -100;\n}\n",
            "call<typeof load | typeof plain>(load)",
        ),
    ] {
        let source = format!("{header}{decl}function main(): number {{\n  return {call};\n}}\n");
        let found = rejected(&source);
        assert!(
            matches!(found.as_slice(), [(at, message)] if at == "load" && message.contains("whose bound")),
            "{source}\n{found:#?}"
        );
    }
}

const PIPE: &str = "function pipe<A, B>(f: (a: A) => B): (a: A) => B {\n  return f;\n}\n";

#[test]
fn a_held_result_of_higher_order_inference_is_rejected_with_its_repair() {
    // The operator's D-347: `pipe(id)` is `<T>(a: T) => T`, its type
    // arguments `id`'s own `T`, free at the call; held as a value (a
    // variable, a statement, an element, a property, an operand of `!`, a
    // branch of a conditional held, a generic function's local), each
    // call of it would instantiate it again while the call ran once.
    let held = "a call whose generic result `<T>(a: T) => T` TypeScript infers from a generic argument is held as a value";
    for (body, count) in [
        ("  const h = pipe(id);\n  return h(3);", 1),
        (
            "  const h = pipe(id);\n  return h(3) + (h(\"s\") === \"s\" ? 1 : 0);",
            1,
        ),
        ("  pipe(id);\n  return 0;", 1),
        ("  const hs = [pipe(id)];\n  return hs.length;", 1),
        ("  const o = { f: pipe(id) };\n  return o.f(3);", 1),
        ("  const h = pipe(id)!;\n  return h(3);", 1),
        (
            "  const flag = Math.random() < 2;\n  const h = flag ? pipe(id) : pipe(id);\n  return h(3);",
            2,
        ),
    ] {
        let program = format!("{ID}{PIPE}function main(): number {{\n{body}\n}}\n");
        let expected = vec![("pipe(id)".to_string(), held.to_string()); count];
        assert_eq!(located_messages(&program), expected, "{body}");
    }
    // The outer call where one higher-order call is given to another: the
    // inner is instantiated where it flows, at the outer's parameter.
    let program = format!(
        "{ID}{PIPE}function main(): number {{\n  const h = pipe(pipe(id));\n  return h(2);\n}}\n"
    );
    assert_eq!(
        located_messages(&program),
        [("pipe(pipe(id))".to_string(), held.to_string())]
    );
    // In a generic function of a type parameter of the argument's name.
    let program = format!(
        "{ID}{PIPE}function outer<T>(v: T): number {{\n  const g = pipe(id);\n  return g<string>(\"s\") === \"s\" ? 1 : 0;\n}}\nfunction main(): number {{\n  return outer(5);\n}}\n"
    );
    assert_eq!(
        located_messages(&program),
        [("pipe(id)".to_string(), held.to_string())]
    );
    // Its help: why, and the repair.
    let program = format!(
        "{ID}{PIPE}function main(): number {{\n  const h = pipe(id);\n  return h(3);\n}}\n"
    );
    let (_, diagnostic) = located(&program).into_iter().next().unwrap();
    assert_eq!(
        diagnostic.help,
        [
            "TypeScript infers this call's type arguments from a generic function's own type parameters, so they are free at the call: each call of the held value would instantiate it again, while the call runs once, and the runtime passes a call its type arguments where it runs",
            "declare the place with the function type it is called at, without type parameters (an instance of `<T>(a: T) => T`), from which TypeScript then infers the call's type arguments, or call the result where the call makes it (`f(g)(x)`)",
        ]
    );
    // The repairs compile: the place declared with the function type it
    // is called at (one for each instance), or the result called where
    // the call makes it.
    for body in [
        "  const h: (a: number) => number = pipe(id);\n  return h(3);",
        "  const hn: (a: number) => number = pipe(id);\n  const hs: (a: string) => string = pipe(id);\n  return hn(3) + (hs(\"s\") === \"s\" ? 1 : 0);",
        "  return pipe(id)(3);",
        "  const o: { f: (a: number) => number } = { f: pipe(id) };\n  return o.f(3);",
        "  const hs: ((a: number) => number)[] = [pipe(id)];\n  return hs.length;",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id) : pipe(id))(3);",
        "  return pipe(id)!(3);",
        "  return (Math.random(), pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id) : pipe(id))!(3);",
        "  const flag = Math.random() < 2;\n  return (Math.random(), flag ? pipe(id) : pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? (Math.random(), pipe(id)) : pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id)! : pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id)! : pipe(id)!)(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? (Math.random(), pipe(id)) : (Math.random(), pipe(id)))(3);",
    ] {
        repair_compiles(
            &format!("{ID}{PIPE}function main(): number {{\n{body}\n}}\n"),
            &[],
        );
    }
}

#[test]
fn a_call_held_at_a_generic_type_whose_type_parameters_it_infers_is_rejected_with_its_repair() {
    // `const g: <U>(u: U) => U = pipe(id)` is `pipe<U, U>(id)`: TypeScript
    // infers from the contextual generic signature's own `U`, which no
    // scope of the call declares (D-347). At an initializer, in
    // parentheses, at a return, at an arrow's declared result, at a cast.
    let at = |generic: &str| {
        format!(
            "a call whose type arguments TypeScript infers from the type parameters of the generic function type `{generic}` is held at that type"
        )
    };
    for (program, at_text, generic) in [
        (
            format!(
                "{ID}{PIPE}function main(): number {{\n  const g: <U>(u: U) => U = pipe(id);\n  return g(1);\n}}\n"
            ),
            "pipe(id)",
            "<U>(u: U) => U",
        ),
        (
            format!(
                "{ID}{PIPE}function main(): number {{\n  const g: <U>(u: U) => U = (pipe(id));\n  return g(1);\n}}\n"
            ),
            "pipe(id)",
            "<U>(u: U) => U",
        ),
        (
            format!(
                "{ID}{PIPE}function mk(): <U>(u: U) => U {{\n  return pipe(id);\n}}\nfunction main(): number {{\n  return mk()(2);\n}}\n"
            ),
            "pipe(id)",
            "<U>(u: U) => U",
        ),
        (
            format!(
                "{ID}{PIPE}function main(): number {{\n  const mk = (): (<U>(u: U) => U) => pipe(id);\n  return mk()(4);\n}}\n"
            ),
            "pipe(id)",
            "<U>(u: U) => U",
        ),
        // (A contextually typed closure as the type argument: `T` of `id`
        // is `(u: U) => U`, its parameter the contextual `U`.)
        (
            format!(
                "{ID}function main(): number {{\n  const g: <U>(u: U) => U = id((u) => u);\n  return g(4);\n}}\n"
            ),
            "id((u) => u)",
            "<U>(u: U) => U",
        ),
    ] {
        assert_eq!(
            located_messages(&program),
            [(at_text.to_string(), at(generic))],
            "{program}"
        );
    }
    for body in [
        "  const g: (u: number) => number = pipe(id);\n  return g(1);",
        "  const mk = (): ((u: number) => number) => pipe(id);\n  return mk()(4);",
    ] {
        repair_compiles(
            &format!("{ID}{PIPE}function main(): number {{\n{body}\n}}\n"),
            &[],
        );
    }
    // A generic contextual type the call's type arguments do not name is
    // no such call, a deferred conditional type of a type parameter in
    // scope among them too (its instantiation is identical to it).
    let program = "function konst<A>(): (u: unknown) => number {\n  return (u) => 0;\n}\nfunction f<T>(t: T): number {\n  const g: <U>(u: U) => number = konst<T extends string ? 1 : 2>();\n  return g(t);\n}\nfunction main(): number {\n  return f(1);\n}\n";
    assert_eq!(rejected(program), [], "{program}");
    // Nor is a type argument that is the generic function type the place is
    // declared with (its own type parameters bound inside it, by a
    // declaration, an arrow or a local alias, at an initializer or an
    // argument), or a generic value at a type parameter's bound (that
    // row's G1 through a bound alone, no higher-order inference).
    for body in [
        "  const g: typeof ident = id(ident);\n  return g(3);",
        "  const g: typeof ident = memo(ident);\n  return g(3);",
        "  const g: typeof arrow = id(arrow);\n  return g(3);",
        "  return use(id(ident));",
        "  type Id2 = <T>(x: T) => T;\n  const myId: Id2 = (x) => x;\n  const g: Id2 = id(myId);\n  return g(3);",
    ] {
        repair_compiles(
            &format!(
                "{ID}function ident<T>(x: T): T {{\n  return x;\n}}\nconst arrow = <T,>(x: T): T => x;\nfunction memo<F>(f: F): F {{\n  return f;\n}}\nfunction use(f: typeof ident): number {{\n  return f(1);\n}}\nfunction main(): number {{\n{body}\n}}\n"
            ),
            &[],
        );
    }
    let program = "function ident<T>(x: T): T {\n  return x;\n}\nfunction once<F extends (x: never) => unknown>(f: F): F {\n  return f;\n}\nfunction main(): number {\n  const g: typeof ident = once(ident);\n  return g(3);\n}\n";
    // (A bound of a parameter, not a rest: a rest one is also row
    // `rest-and-overrides`' error, O-35(b), D-918.)
    assert_eq!(
        located_messages(program),
        [(
            "ident".to_string(),
            "a value of the type `<T>(x: T) => T` is used as `F`, whose bound `(x: never) => unknown` takes no type arguments".to_string()
        )]
    );
    // An instantiation expression fixes the instance (`pipe(id)<number>`):
    // no held call; the call is lowered at that instance (I-360, INT-073),
    // read as a value and called.
    for program in [
        format!(
            "{ID}{PIPE}function main(): number {{\n  const f = pipe(id)<number>;\n  return f(3);\n}}\n"
        ),
        format!("{ID}{PIPE}function main(): number {{\n  return (pipe(id)<number>)(3);\n}}\n"),
    ] {
        assert_eq!(located_messages(&program), [], "{program}");
    }
    // (`wrap(5)` infers `number` from its argument.)
    repair_compiles(
        &format!(
            "{ID}function wrap<A>(a: A): () => A {{\n  return () => a;\n}}\nfunction main(): number {{\n  const g: <U>() => number = wrap(5);\n  return g();\n}}\n"
        ),
        &[],
    );
}

/// Every diagnostic of `source`, by the text it is at and its message.
fn located_messages(source: &str) -> Vec<(String, String)> {
    located(source)
        .into_iter()
        .map(|(at, diagnostic)| (at, diagnostic.message))
        .collect()
}

#[test]
fn the_walk_of_a_held_calls_type_arguments_is_bounded_by_the_programs_budget() {
    // `id((b, u) => u)` at `<U>(b: { … }, u: U) => U` names the contextual
    // `U` in its closure's second parameter, found by a walk of its parts
    // (`higher_order::Names`) after the first's. Within the program's
    // budget it is the held call.
    let held = |members: usize| {
        // (`u` after `b`: the walk looks into `b`'s type literal first, which
        // may name `U`.)
        let mut big = String::from("{");
        for i in 0..members {
            let _ = write!(big, " m{i}: {{ n: number }};");
        }
        format!(
            "{ID}function main(): number {{\n  const g: <U>(b: {big} }}, u: U) => U = id((b, u) => u);\n  return 0;\n}}\n"
        )
    };
    let found = located_messages(&held(100));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("is held at that type"), "{found:?}");
    // Past it the walk is undecided: the rule reports nothing, and the
    // lowering refuses the call as held (fail-safe).
    let undecided = not_lowered(
        "a call whose type arguments TypeScript infers from a generic function type's own type parameters",
    );
    let found = located_messages(&held(18_000));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, undecided, "{found:?}");
    // A call after it whose type arguments hold no type parameter is
    // decided without the budget (`wrap(5)` at `<U>(u: U) => U`).
    let after = held(18_000).replace(
        "  return 0;\n}\n",
        "  const k: <U>(u: U) => U = wrap(5);\n  return 0;\n}\nfunction wrap<T>(x: T): <U>(u: U) => U {\n  return (u) => u;\n}\n",
    );
    let found = located_messages(&after);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, undecided, "{found:?}");
    // So where a closure around binds the same `U` (the lowering would
    // write the call's type argument as that closure's): the call is no
    // tree either way.
    let shared = |members: usize| {
        let mut big = String::from("{");
        for i in 0..members {
            let _ = write!(big, " m{i}: {{ n: number }};");
        }
        format!(
            "{ID}type G = <U>(b: {big} }}, u: U) => U;\nfunction main(): number {{\n  const g: G = (b, u) => {{\n    const inner: G = id((c, v) => v);\n    return inner(b, u);\n  }};\n  return 0;\n}}\n"
        )
    };
    let found = located_messages(&shared(100));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("is held at that type"), "{found:?}");
    let found = located_messages(&shared(18_000));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, undecided, "{found:?}");
    // A part past the walk's depth leaves it undecided too: `U` 70 levels
    // down is refused, 10 levels down rejected.
    let deep = |levels: usize| {
        let nested = format!("{}U{}", "{ a: ".repeat(levels), " }".repeat(levels));
        format!(
            "{ID}type D = <U>(w: {nested}) => {nested};\nfunction main(): number {{\n  const g: D = (w) => {{\n    const inner: D = id((x) => x);\n    return inner(w);\n  }};\n  return 0;\n}}\n"
        )
    };
    let found = located_messages(&deep(10));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("is held at that type"), "{found:?}");
    let found = located_messages(&deep(70));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, undecided, "{found:?}");
    // A type found closed (no type parameter in it) is looked into once in
    // the program: three hundred calls of one large value spend no budget
    // after the first, and a held call after them is still found.
    let mut source = String::from(
        "function wrap<T>(x: T): <U>(u: U) => U {\n  return (u) => u;\n}\nconst big = {",
    );
    for i in 0..500 {
        let _ = write!(source, " m{i}: (x: number): number => x,");
    }
    let _ = write!(source, " }};\n{ID}function main(): number {{\n");
    for i in 0..300 {
        let _ = writeln!(source, "  const g{i}: <U>(u: U) => U = wrap(big);");
    }
    source.push_str("  const h: <U>(u: U) => U = id((u) => u);\n  return 0;\n}\n");
    let found = located_messages(&source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "id((u) => u)", "{found:?}");
    assert!(found[0].1.contains("is held at that type"), "{found:?}");
}

#[test]
fn the_walks_of_many_calls_held_at_generic_types_share_one_budget() {
    use std::time::{Duration, Instant};
    // 1,000 calls at a generic contextual type, each of a type argument of
    // 500 members that names none of its type parameters: the walks of
    // one program are bounded together, not once per call.
    let mut source = String::from(
        "function wrap<T>(x: T): <U>(u: U) => U {\n  return (u) => u;\n}\nconst big = {",
    );
    for i in 0..500 {
        let _ = write!(source, " m{i}: (x: number): number => x,");
    }
    source.push_str(" };\nfunction main(): number {\n");
    for i in 0..1_000 {
        let _ = writeln!(source, "  const g{i}: <U>(u: U) => U = wrap(big);");
    }
    source.push_str("  return g0(1);\n}\n");
    let started = Instant::now();
    let found = rejected(&source);
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(found, []);
}

#[test]
fn the_walk_of_a_held_calls_type_arguments_stops_at_an_expanding_alias() {
    use std::time::{Duration, Instant};
    // `F<W>` expands at each level (`F<[X]>`, `F<{ a: X }>`, `F<X[]>`, one
    // of twenty properties each): it names no `U` of the contextual type,
    // and the walk stops where TypeScript's relation does
    // (`isDeeplyNestedType`), with no finding.
    for alias in [
        "type F<X> = { inner: F<[X]>; v: X };",
        "type F<X> = { inner: F<{ a: X }>; v: X };",
        "type F<X> = { inner: F<X[]>; v: X };",
        "type F<X> = { a: F<[X]>; b: F<{ x: X }>; v: X };",
        "type F<X> = { p0: F<[X, 0]>; p1: F<[X, 1]>; p2: F<[X, 2]>; p3: F<[X, 3]>; p4: F<[X, 4]>; p5: F<[X, 5]>; p6: F<[X, 6]>; p7: F<[X, 7]>; p8: F<[X, 8]>; p9: F<[X, 9]>; p10: F<[X, 10]>; p11: F<[X, 11]>; p12: F<[X, 12]>; p13: F<[X, 13]>; p14: F<[X, 14]>; p15: F<[X, 15]>; p16: F<[X, 16]>; p17: F<[X, 17]>; p18: F<[X, 18]>; p19: F<[X, 19]>; v: X };",
    ] {
        let program = format!(
            "function wrap<T>(x: T): <U>(u: U) => U {{\n  return (u) => u;\n}}\n{alias}\nfunction outer<W>(f: F<W>): number {{\n  const g: <U>(u: U) => U = wrap(f);\n  return g(1);\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let started = Instant::now();
        let found = rejected(&program);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{alias}: {:?}",
            started.elapsed()
        );
        assert_eq!(found, [], "{alias}");
    }
}

// ---------------------------------------------------------------------
// One inference, one error (I-814)
// ---------------------------------------------------------------------

const ID_PIPE: &str = "export function id<T>(x: T): T {\n  return x;\n}\nfunction pipe<A, B>(f: (a: A) => B): (a: A) => B {\n  return f;\n}\n";

/// The messages of `source`'s diagnostics, each with the text it is at.
fn messages(source: &str) -> Vec<(String, String)> {
    located(source)
        .into_iter()
        .map(|(at, diagnostic)| (at, diagnostic.message))
        .collect()
}

#[test]
fn a_call_row_shared_type_parameter_assignment_reports_is_no_conversion_too() {
    // `pipe(id)` infers `A` and `B` from `id`'s own `T`: row
    // `shared-type-parameter-assignment` (O-185) reports its TS2322 at the
    // value the call is; the rule's STC0036 at the call, of the same
    // inference, is not reported beside it.
    for (body, at, message) in [
        (
            "export const g: typeof id = pipe(id);\n",
            "g",
            "Type '(a: T) => T' is not assignable to type '<T>(x: T) => T'.",
        ),
        (
            // (The branch a union absorbed is a site of its own, D-924.)
            "export const g: typeof id = Math.random() > 0.5 ? (pipe(id)) : id;\n",
            "(pipe(id))",
            "Type '(a: T) => T' is not assignable to type '<T>(x: T) => T'.",
        ),
        (
            "export function use(h: typeof id): number {\n  return h(1);\n}\nuse(pipe(id));\n",
            "pipe(id)",
            "Argument of type '(a: T) => T' is not assignable to parameter of type '<T>(x: T) => T'.",
        ),
    ] {
        let source = format!("{ID_PIPE}{body}");
        assert_eq!(
            messages(&source),
            [(at.to_string(), message.to_string())],
            "{source}"
        );
    }
}

#[test]
fn a_free_inference_row_shared_type_parameter_assignment_does_not_report_is_a_conversion() {
    // Held at a generic function of a type parameter of its own, the
    // instance holds no type parameter of `id`'s: O-185 reports nothing,
    // and the rule rejects the call, whose type arguments are free.
    let source = format!("{ID_PIPE}export const g: <U>(u: U) => U = pipe(id);\n");
    let found = rejected(&source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "pipe(id)", "{found:#?}");
    // And a call no row reports at stays the rule's.
    let source =
        format!("{ID_PIPE}const p = pipe(id);\nexport const n: number = p(1) as number;\n");
    assert_eq!(rejected(&source).len(), 1, "{source}");
}

#[test]
fn a_row_shared_type_parameter_assignment_error_in_a_literal_is_the_values() {
    // The value is a literal whose element or member the call is: O-185's
    // error is the literal's, at its site (not elaborated into the part,
    // whose type the target's own type parameters reach), and the program
    // publishes its errors. The rule's error at the call says no more, and is
    // dropped (I-821).
    for (body, at) in [
        ("export const gs: (typeof id)[] = [pipe(id)];\n", "gs"),
        ("export const o: { f: typeof id } = { f: pipe(id) };\n", "o"),
        (
            "export const o: { f: typeof id; n: number } = { f: pipe(id), n: 1 };\n",
            "o",
        ),
        (
            "export function use(h: { f: typeof id }): number {\n  return h.f(1);\n}\nuse({ f: pipe(id) });\n",
            "{ f: pipe(id) }",
        ),
    ] {
        let source = format!("{ID_PIPE}{body}");
        let found = messages(&source);
        let places: Vec<&str> = found.iter().map(|(place, _)| place.as_str()).collect();
        assert_eq!(places, [at], "{source}\n{found:#?}");
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.contains("internal")),
            "{source}\n{found:#?}"
        );
    }
}

/// The elements of an array, a tuple and an iterator at the prelude's
/// `Iterable`, whose member an array does not declare (INT-186, D-1288), are
/// paired as those of a `Set` are, and as an array's at a readonly array.
#[test]
fn a_generic_function_an_iterable_gives_at_a_plain_one_is_rejected() {
    const PLAIN: &str = "(x: number) => number";
    for (setup, at, target) in [
        ("const a = [id];", "a", format!("Iterable<{PLAIN}>")),
        (
            "const a = new Set([id]);",
            "a",
            format!("Iterable<{PLAIN}>"),
        ),
        (
            "const a = [id].values();",
            "a",
            format!("Iterable<{PLAIN}>"),
        ),
        (
            "const a: [typeof id] = [id];",
            "a",
            format!("Iterable<{PLAIN}>"),
        ),
        (
            "const a = [[id]];",
            "a",
            format!("Iterable<Iterable<{PLAIN}>>"),
        ),
        (
            "const a = [{ f: id }];",
            "a",
            format!("Iterable<{{ readonly f: {PLAIN} }}>"),
        ),
    ] {
        let source = format!("{ID}{setup}\nexport const e: {target} = {at};\n");
        let found = rejected(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at, "{source}\n{found:#?}");
    }
    for element in ["(x) => x", "(x) => id(x)"] {
        let source = format!("{ID}export const e: Iterable<{PLAIN}> = [{element}];\n");
        assert_eq!(located(&source), [], "{source}");
    }
}
