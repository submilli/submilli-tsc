//! Row `shared-contextual-type-parameters` (the operator's O-143, D-381;
//! PRF-017, `generic_rules`): a function literal of no type parameters of
//! its own that a generic contextual signature types takes that
//! signature's type parameters themselves, shared with the function whose
//! signature it is and with every literal it types. STC0073 at each
//! reference in such a literal to a value declared outside it whose type
//! holds free a type parameter it shares (I-231), read or written; a value
//! of the generic type itself binds its own, and a value of the literal's
//! own instance (its parameters, its locals) is TypeScript's.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const REPAIR: &str = "give the function its own type parameters (`<U,>(y: U): U => …`), or a type of no type parameter, so that the value keeps the enclosing function's type";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::ALL, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// A diagnostic: the text it spans, its message and its help.
type Found = (String, String, Vec<String>);

fn found(source: &str) -> Vec<Found> {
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

fn shared(at: &str, parameter: &str) -> Found {
    (
        at.to_string(),
        format!(
            "'{at}' holds a value of the enclosing function's type parameter '{parameter}', which this function takes from its contextual type and reads as its own; this is excluded from this language profile."
        ),
        vec![REPAIR.to_string()],
    )
}

/// The fail-safe's finding at `at`, past the program's budget.
fn undecided(at: &str, parameter: &str) -> Found {
    (
        at.to_string(),
        format!(
            "'{at}' may hold (its type is too large to decide) a value of the enclosing function's type parameter '{parameter}', which this function takes from its contextual type and reads as its own; this is excluded from this language profile."
        ),
        vec![REPAIR.to_string()],
    )
}

/// The rule's findings of `source`.
fn rules(source: &str) -> Vec<Found> {
    found(source)
        .into_iter()
        .filter(|(_, message, _)| {
            message.contains("which this function takes from its contextual type")
        })
        .collect()
}

const ID: &str = "function id<T>(x: T): T {\n  return x;\n}\n";

#[test]
fn a_literal_reading_an_enclosing_literals_value_is_rejected() {
    // I-231's program: `b` returns `a`'s `x` as its own `T`, so `s` is
    // typed `string` and holds `3`.
    let source = format!(
        "{ID}function main(): number {{\n  const a: typeof id = (x) => {{\n    const b: typeof id = (y) => x;\n    const s: string = b(\"s\");\n    return s.length === undefined ? x : x;\n  }};\n  return a(3);\n}}\nconsole.log(main());\n"
    );
    assert_eq!(found(&source), [shared("x", "T")]);
}

#[test]
fn a_literal_inside_the_function_whose_type_it_takes_is_rejected() {
    for (body, at) in [
        // Read.
        ("const b: typeof id = (y) => x;\n  b(\"s\");", "x"),
        // In a function nested in the literal.
        (
            "const b: typeof id = (y) => {\n    const k = () => x;\n    return k();\n  };\n  b(1);",
            "x",
        ),
        // In a parameter's default.
        ("const b: typeof id = (y = x) => y;\n  b(1);", "x"),
        // A shorthand property.
        ("const b: typeof id = (y) => ({ x }).x;\n  b(1);", "x"),
        // A local of the function that holds it (an object, a function
        // that returns it, one that takes it).
        (
            "const o = { v: x };\n  const b: typeof id = (y) => o.v;\n  b(1);",
            "o",
        ),
        (
            "function g(): T {\n    return x;\n  }\n  const b: typeof id = (y) => g();\n  b(1);",
            "g",
        ),
        (
            "function h(t: T): void {}\n  const b: typeof id = (y) => {\n    h(y);\n    return y;\n  };\n  b(1);",
            "h",
        ),
        // A method of an object literal.
        (
            "const o: { m: typeof id } = { m(y) { return x; } };\n  o.m(1);",
            "x",
        ),
        // `this` of a method whose object holds it.
        (
            "const o = { v: x, m() {\n    const b: typeof id = (y) => this.v;\n    return b(1);\n  } };\n  o.m();",
            "this",
        ),
    ] {
        let source =
            format!("function id<T>(x: T): T {{\n  {body}\n  return x;\n}}\nconsole.log(id(3));\n");
        assert_eq!(rules(&source), [shared(at, "T")], "{body}");
    }
}

#[test]
fn a_literal_writing_an_enclosing_literals_value_is_rejected() {
    // The pin's `compiler/genericFunctionHasFreshTypeArgs.ts`: `x = y`
    // hands the inner literal's value to the outer one's `x`.
    let source = "function f(p: <T>(x: T) => void): void {}\nf((x) => f((y) => {\n  x = y;\n}));\n";
    assert_eq!(found(source), [shared("x", "T")]);
}

#[test]
fn values_of_a_literals_own_instance_are_typescripts() {
    for source in [
        // The generic function read in a literal it types, whose own
        // type parameters each call instantiates.
        format!("{ID}const a: typeof id = (x) => id(x);\nconsole.log(a(3));\n"),
        // A literal inside one that types it alike, reading its own
        // parameter and returning to the outer one.
        format!(
            "{ID}const c: typeof id = (x) => {{\n  const b: typeof id = (y) => {{\n    const k = () => y;\n    return k();\n  }};\n  return b(x);\n}};\nconsole.log(c(4));\n"
        ),
        // A local of the generic type, read in a literal.
        "function id<T>(x: T): T {\n  const c: typeof id = (z) => z;\n  const b: typeof id = (y) => c(y);\n  return b(x);\n}\nconsole.log(id(3));\n".to_string(),
        // A value of the enclosing function's other type parameter, which
        // the literal does not share.
        format!(
            "{ID}function outer<U>(u: U): U {{\n  const b: typeof id = (y) => {{\n    const z = u;\n    return y;\n  }};\n  return b(u);\n}}\nconsole.log(outer(1));\n"
        ),
        // An object of the enclosing function's that holds the generic
        // function, which binds its own `T`.
        "function id<T>(x: T): T {\n  return x;\n}\nfunction outer<T>(x: T): T {\n  const o = { f: id };\n  const b: typeof id = (y) => o.f(y);\n  return b(x);\n}\nconsole.log(outer(1));\n".to_string(),
    ] {
        assert_eq!(found(&source), [], "{source}");
    }
    // A literal of its own type parameters: the enclosing function's value
    // is TypeScript's error there.
    let source = "function id<T>(x: T): T {\n  const b: typeof id = <U,>(y: U): U => x;\n  return x;\n}\nconsole.log(id(3));\n";
    assert_eq!(rules(source), []);
    assert!(
        found(source)
            .iter()
            .any(|(_, message, _)| message.contains("is not assignable to type 'U'"))
    );
}

#[test]
fn a_reference_with_an_error_at_it_is_still_the_rules() {
    // The pin's TS18048 at `o`: fixed (`o!.v`), the value is still of the
    // enclosing function's `T`.
    let source = "function id<T>(x: T): T {\n  const o: { v: T } | undefined = Math.random() > 2 ? undefined : { v: x };\n  const b: typeof id = (y) => o.v;\n  return b(x);\n}\nconsole.log(id(3));\n";
    let found: Vec<(String, String)> = found(source)
        .into_iter()
        .map(|(at, message, _)| (at, message))
        .collect();
    let (at, message, _) = shared("o", "T");
    assert_eq!(
        found,
        [
            ("o".to_string(), "'o' is possibly 'undefined'.".to_string()),
            (at, message)
        ]
    );
}

#[test]
fn a_value_of_a_large_type_is_decided_by_what_it_holds() {
    // An object of 600 members: holding the enclosing function's `x`, a
    // finding of a value declared outside the literal, none of the
    // literal's own local; of 600 numbers, none (each part is walked once
    // in the program, with no bound per type). A union of 601 string
    // literals, none.
    let mut members = String::new();
    for index in 0..600 {
        write!(members, "p{index}: x, ").unwrap();
    }
    let source = format!(
        "function id<T>(x: T): T {{\n  const o = {{ {members}}};\n  const b: typeof id = (y) => o.p0;\n  return b(x);\n}}\nconsole.log(id(3));\n"
    );
    assert_eq!(rules(&source), [shared("o", "T")]);
    let numbers = members.replace(": x", ": 0");
    let source = format!(
        "function id<T>(x: T): T {{\n  const b: typeof id = (y) => {{\n    const o = {{ {numbers} }};\n    return o.p0 === 0 ? y : y;\n  }};\n  return b(x);\n}}\nconsole.log(id(3));\n"
    );
    assert_eq!(rules(&source), []);
    let source = format!(
        "function id<T>(x: T): T {{\n  const o = {{ {numbers}}};\n  const b: typeof id = (y) => {{\n    const n = o.p0;\n    return y;\n  }};\n  return b(x);\n}}\nconsole.log(id(3));\n"
    );
    assert_eq!(rules(&source), []);
    let keys: Vec<String> = (0..601).map(|index| format!("\"k{index}\"")).collect();
    let source = format!(
        "type K = {};\nconst key = \"k0\" as K;\n{ID}const b: typeof id = (y) => {{\n  const k = key;\n  return y;\n}};\nconsole.log(b(1));\n",
        keys.join(" | ")
    );
    assert_eq!(rules(&source), []);
}

#[test]
fn a_type_predicate_holds_its_type() {
    // A predicate's type is the signature's as its return type is: `v is
    // T`, `asserts v is T`, and a predicate held in an object's member.
    for (declaration, at) in [
        ("const isT = (v: unknown): v is T => true;", "isT"),
        ("const isT = (v: unknown): asserts v is T => {};", "isT"),
        ("const o = { isT: (v: unknown): v is T => true };", "o"),
    ] {
        let source = format!(
            "function id<T>(x: T): T {{\n  {declaration}\n  const b: typeof id = (y) => {{\n    const r = {at};\n    return y;\n  }};\n  return b(x);\n}}\nconsole.log(id(3));\n"
        );
        assert_eq!(rules(&source), [shared(at, "T")], "{declaration}");
    }
    // A predicate of the signature's own type parameter binds it.
    let source = format!(
        "{ID}const isU = <U,>(v: unknown, u: U): v is U => true;\nconst b: typeof id = (y) => {{\n  const r = isU;\n  return y;\n}};\nconsole.log(b(1));\n"
    );
    assert_eq!(rules(&source), []);
}

#[test]
fn a_name_in_a_type_query_is_no_reference() {
    // `typeof x` in a type reads no value; `typeof x` as an expression
    // does.
    for body in [
        "const z: typeof x | undefined = undefined;",
        "type Z = typeof x;",
        "const z = y as unknown as typeof x;",
    ] {
        let source = format!(
            "function id<T>(x: T): T {{\n  const b: typeof id = (y) => {{\n    {body}\n    return y;\n  }};\n  return b(x);\n}}\nconsole.log(id(3));\n"
        );
        assert_eq!(rules(&source), [], "{body}");
    }
    let source = "function id<T>(x: T): T {\n  const b: typeof id = (y) => {\n    const s = typeof x;\n    return y;\n  };\n  return b(x);\n}\nconsole.log(id(3));\n";
    assert_eq!(rules(source), [shared("x", "T")]);
    // `typeof this.v` in a type, of an object literal's method.
    let source = "function id<T>(x: T): T {\n  const o = { v: x, m() {\n    const b: typeof id = (y) => {\n      const z: typeof this.v | undefined = undefined;\n      return y;\n    };\n    return b(1);\n  } };\n  o.m();\n  return x;\n}\nconsole.log(id(3));\n";
    assert_eq!(rules(source), []);
}

#[test]
fn a_recursive_generic_function_type_binds_its_own_type_parameters() {
    // `R`'s `P` is bound in each of its signatures, its return type `R`
    // itself: a value of it holds no type parameter free.
    let source = format!(
        "{ID}type R = <P>(p: P) => R;\nconst r: R = (p) => r;\nconst b: typeof id = (y) => {{\n  const c = r;\n  return y;\n}};\nconsole.log(b(1));\n"
    );
    assert_eq!(rules(&source), []);
    // Holding the enclosing function's `T` beside it: a finding.
    let source = "function id<T>(x: T): T {\n  type R = <P>(p: P) => [R, T];\n  const r = x as unknown as R;\n  const b: typeof id = (y) => {\n    const c = r;\n    return y;\n  };\n  return b(x);\n}\nconsole.log(id(3));\n";
    assert_eq!(rules(source), [shared("r", "T")]);
}

#[test]
fn past_the_programs_budget_a_value_is_taken_to_hold_the_shared_type_parameters() {
    // The fail-safe (D-899): values of distinct types each joining two
    // tuples of 4,000 type parameters of another function, read in a
    // literal, take the program's budget of walks; the values read past it
    // are rejected, those read before are not.
    let mut parameters = String::new();
    let mut tuple = String::new();
    let mut other = String::new();
    for index in 0..4_000 {
        write!(parameters, "P{index}, Q{index}, ").unwrap();
        write!(tuple, "P{index}, ").unwrap();
        write!(other, "Q{index}, ").unwrap();
    }
    // (The lowering writes the type of each value out at its uses, some 2 GB: the
    // comment is the text that the program's memory grows with, D-2112.)
    let text = "/".repeat(48 << 10);
    let mut source = format!(
        "{ID}//{text}\nfunction outer<{parameters}>(t: [{tuple}], u: [{other}]): number {{\n"
    );
    for index in 0..133 {
        writeln!(source, "  const v{index} = {{ a: t, b: u, n{index}: 1 }};").unwrap();
    }
    source.push_str("  const b: typeof id = (y) => {\n");
    for index in 0..133 {
        writeln!(source, "    v{index};").unwrap();
    }
    // A value declared inside the literal, read past the budget: its own
    // instance's, no finding.
    source.push_str("    const loc = { q: 1, w: 2 };\n    const r2 = loc;\n");
    source.push_str("    return y;\n  };\n  return b(1);\n}\n");
    let found = rules(&source);
    assert!(!found.is_empty());
    assert!(!found.iter().any(|(at, _, _)| at == "loc"), "{found:?}");
    assert!(!found.iter().any(|(at, _, _)| at == "v0"), "{found:?}");
    assert!(found.contains(&undecided("v132", "T")), "{found:?}");
    assert!(
        found.iter().all(|finding| finding.1.contains("may hold")),
        "{found:?}"
    );
}

#[test]
fn an_instantiated_type_is_decided_by_its_type_arguments() {
    // A recursive generic alias whose members instantiate it anew at each
    // step (a builder): the walk reads the arguments of each instantiation,
    // making no type, so it ends at once, and values of no type parameter
    // are TypeScript's.
    let time = |source: &str| {
        let start = Instant::now();
        let found = rules(source);
        (found, start.elapsed())
    };
    let builder = format!(
        "type Builder<T> = {{ add<K extends string>(k: K): Builder<T & Record<K, string>>; build(): T }};\nconst q = null as unknown as Builder<{{}}>;\nconst z = [1];\n{ID}function main(): number {{\n  const b: typeof id = (y) => {{\n    const c = q;\n    const d = z;\n    return y;\n  }};\n  return b(1);\n}}\nconsole.log(main());\n"
    );
    let (found, elapsed) = time(&builder);
    assert_eq!(found, []);
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    let nested = format!(
        "type F<T> = {{ v: T; f(): F<[T]> }};\nconst z = [1];\n{ID}function use(q: F<number>): number {{\n  const b: typeof id = (y) => {{\n    const c = q;\n    const d = z;\n    return y;\n  }};\n  return b(q.v);\n}}\nconsole.log(1);\n"
    );
    let (found, elapsed) = time(&nested);
    assert_eq!(found, []);
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    // An instantiation holding the enclosing function's `T`: a finding.
    let source = "type F<T> = { v: T; f(): F<[T]> };\nfunction id<T>(x: T): T {\n  const q = null as unknown as F<T>;\n  const b: typeof id = (y) => {\n    const c = q;\n    return y;\n  };\n  return b(x);\n}\nconsole.log(id(3));\n";
    assert_eq!(rules(source), [shared("q", "T")]);
}

/// A ladder of `rungs` pairs of object types, each of whose members
/// reaches both of the next pair, the last back to the first: a cycle
/// reached along exponentially many paths.
fn ladder(rungs: usize) -> String {
    let mut source = String::from("type R = { x: X1 };\n");
    for rung in 1..rungs {
        let next = rung + 1;
        writeln!(source, "type X{rung} = {{ p: X{next}; q: Y{next} }};").unwrap();
        writeln!(source, "type Y{rung} = {{ p: X{next}; q: Y{next} }};").unwrap();
    }
    writeln!(
        source,
        "type X{rungs} = {{ r: R }};\ntype Y{rungs} = {{ r: R }};"
    )
    .unwrap();
    source.push_str("const big = null as unknown as R;\nconst z = [1];\n");
    source.push_str(ID);
    source.push_str("function main(): number {\n  const b: typeof id = (y) => {\n    const c = big;\n    const d = z;\n    return y;\n  };\n  return b(1);\n}\nconsole.log(main());\n");
    source
}

#[test]
fn a_cycle_reached_along_many_paths_is_walked_once() {
    // Each part of the cycle waits for its root, and a part reached again
    // meanwhile is not walked again.
    let time = |rungs: usize| {
        let source = ladder(rungs);
        let start = Instant::now();
        let found = rules(&source);
        let elapsed = start.elapsed();
        assert_eq!(found, [], "{rungs}");
        elapsed
    };
    let small = time(40);
    let large = time(320);
    assert!(
        large <= small * 16 + Duration::from_millis(100),
        "40: {small:?}, 320: {large:?}"
    );
}

#[test]
fn a_part_left_makes_room_for_no_false_cycle_root() {
    // `vp`'s walk leaves `W` and `F` waiting for their cycle's root `P`;
    // `X`, entered after `F` was left, reaches `W`: it is no root of its
    // own, so its set is final with `P`'s and holds `T` (through
    // `X → W → F → P → y`). Read after `vp`, `vx` is a finding still.
    let source = "function id<T>(x: T): T {\n  type P = { f: F; x: X; y: T };\n  type F = { w: W; p: P };\n  type W = { f: F };\n  type X = { w: W };\n  function inner(vp: P, vx: X): T {\n    const b: typeof id = (y) => {\n      const c0 = vp;\n      return vx.w.f.p.y;\n    };\n    const s: string = b(\"s\");\n    return x;\n  }\n  return x;\n}\nconsole.log(id(3));\n";
    assert_eq!(rules(source), [shared("vp", "T"), shared("vx", "T")]);
}

#[test]
fn a_cycle_through_a_binding_signature_is_closed_exactly() {
    // `x`'s type `X = { t: T; m: M; r: typeof id }`, `M = { p: X }`: one
    // cycle through `typeof id`, which binds `T`. `M` holds `T` through
    // `X` (a path past no binder), whichever reference is walked first.
    let program = |first: &str| {
        format!(
            "function id<T>(x: {{ t: T; m: {{ p: typeof x }}; r: typeof id }}): T {{\n  const mm = x.m;\n  const b: typeof id = (y) => {{\n    {first}const c1 = mm;\n    return y.t;\n  }};\n  return b(x);\n}}\n"
        )
    };
    assert_eq!(rules(&program("")), [shared("mm", "T")]);
    assert_eq!(rules(&program("const c0 = id;\n    ")), [shared("mm", "T")]);
    // `typeof id` binds its `T`: it holds none, even walked after `X`
    // was (by another literal's reference).
    let source = "function g<U>(u: U): U {\n  return u;\n}\nfunction id<T>(x: { t: T; r: typeof id }): T {\n  const e: typeof g = (u) => {\n    const c0 = x;\n    return u;\n  };\n  const b: typeof id = (y) => {\n    const c1 = id;\n    return y.t;\n  };\n  return b(x);\n}\n";
    assert_eq!(rules(source), []);
}

/// A ring of `size` object types holding the enclosing function's `T`,
/// closed through a generic signature: one cycle with a binder.
fn ring_through_a_binder(size: usize) -> String {
    let mut source = String::from("function id<T>(x: T): T {\n");
    for member in 0..size {
        let next = member + 1;
        writeln!(source, "  type A{member} = {{ a: A{next}; t: T }};").unwrap();
    }
    writeln!(source, "  type A{size} = {{ f: <Q>(q: Q) => A0 }};").unwrap();
    source.push_str("  const v = null as unknown as A0;\n  const b: typeof id = (y) => {\n    const c = v;\n    return y;\n  };\n  return b(x);\n}\nconsole.log(id(3));\n");
    source
}

#[test]
fn a_cycle_through_a_binding_signature_is_closed_in_linear_time() {
    let time = |size: usize| {
        let source = ring_through_a_binder(size);
        let start = Instant::now();
        let found = rules(&source);
        let elapsed = start.elapsed();
        assert_eq!(found, [shared("v", "T")], "{size}");
        elapsed
    };
    let small = time(125);
    let large = time(1_000);
    assert!(
        large <= small * 16 + Duration::from_millis(100),
        "125: {small:?}, 1000: {large:?}"
    );
}

/// A ring of `size` parameters of a function of `size` type parameters,
/// each holding the next and its own type parameter, closed through a
/// generic signature: one cycle with a binder, holding `size` type
/// parameters no member binds.
fn ring_of_distinct_type_parameters(size: usize) -> String {
    let parameters: Vec<String> = (0..size).map(|index| format!("P{index}")).collect();
    let mut source = format!("{ID}function outer<{}>(\n", parameters.join(", "));
    for member in 0..size {
        let next = member + 1;
        writeln!(
            source,
            "  x{member}: {{ a: typeof x{next}; t: P{member} }},"
        )
        .unwrap();
    }
    writeln!(source, "  x{size}: {{ f: <Q>(q: Q) => typeof x0 }},").unwrap();
    source.push_str("): number {\n  const z = 1;\n  const b: typeof id = (y) => {\n    const c = x0;\n    const d = z;\n    return y;\n  };\n  return b(1);\n}\n");
    source
}

#[test]
fn a_cycle_through_a_binding_signature_shares_what_no_part_binds() {
    // Each part holds every `P` (each reaches each, past no binder of
    // them), one set shared: the program's budget is not reached.
    let time = |size: usize| {
        let source = ring_of_distinct_type_parameters(size);
        let start = Instant::now();
        let found = rules(&source);
        let elapsed = start.elapsed();
        assert_eq!(found, [], "{size}");
        elapsed
    };
    let small = time(150);
    let large = time(1_200);
    assert!(
        large <= small * 16 + Duration::from_millis(100),
        "150: {small:?}, 1200: {large:?}"
    );
}

#[test]
fn a_type_parameter_a_cycle_binds_and_no_part_holds_is_not_searched() {
    // A cycle of 1,001 parts through a signature binding 1,000 type
    // parameters none of its parts holds: no search, no budget reached.
    let size = 1_000;
    let binders: Vec<String> = (0..size).map(|index| format!("Q{index}")).collect();
    let mut source = format!("{ID}function outer(\n");
    for member in 0..size {
        let next = member + 1;
        writeln!(source, "  x{member}: {{ a: typeof x{next} }},").unwrap();
    }
    writeln!(
        source,
        "  x{size}: {{ f: <{}>(q: Q0) => typeof x0 }},",
        binders.join(", ")
    )
    .unwrap();
    source.push_str("): number {\n  const z = 1;\n  const b: typeof id = (y) => {\n    const c = x0;\n    const d = z;\n    return y;\n  };\n  return b(1);\n}\n");
    assert_eq!(rules(&source), []);
}

#[test]
fn an_answer_is_kept_for_the_literals_around_it_only() {
    // `v` is read in a literal sharing `id`'s `T` (no finding: `v` holds
    // `V`), then in one sharing `outer`'s `V`: asked again, a finding.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction outer<V>(v: V): V {\n  const a: typeof id = (y) => {\n    const c = v;\n    return y;\n  };\n  const b: typeof outer = (w) => {\n    const d = v;\n    return w;\n  };\n  return b(v);\n}\n";
    assert_eq!(rules(source), [shared("v", "V")]);
}

#[test]
fn a_set_of_type_parameters_many_types_hold_is_shared() {
    // A thousand types each holding one tuple of 1,100 type parameters:
    // each takes the tuple's set as is, so the program's budget is not
    // reached and no value is undecided.
    let parameters: Vec<String> = (0..1100).map(|i| format!("P{i}")).collect();
    let mut source = format!(
        "{ID}function outer<{}>(t: [{}]): number {{\n",
        parameters.join(","),
        parameters.join(",")
    );
    for i in 0..1000 {
        writeln!(source, "  const v{i} = {{ a: t, n{i}: 1 }};").unwrap();
    }
    source.push_str("  const b: typeof id = (y) => {\n");
    for i in 0..1000 {
        writeln!(source, "    const c{i} = v{i};").unwrap();
    }
    source.push_str("    return y;\n  };\n  return b(1);\n}\nconsole.log(outer);\n");
    assert_eq!(rules(&source), []);
}

/// `body` in `id`, its value `r` read in a literal sharing `id`'s `T`.
fn reading_r(before: &str, body: &str) -> String {
    format!(
        "{before}function id<T>(x: T): T {{\n  {body}\n  const b: typeof id = (y) => {{\n    const c = r;\n    return y;\n  }};\n  return b(x);\n}}\nconsole.log(id(3));\n"
    )
}

#[test]
fn a_reverse_mapped_type_is_decided_by_its_parts() {
    let before = "type Box<V> = { v: V };\nfunction unbox<R>(o: { [K in keyof R]: Box<R[K]> }): R {\n  return null!;\n}\n";
    let source = reading_r(before, "const r = unbox({ a: { v: x } });");
    assert_eq!(rules(&source), [shared("r", "T")]);
    let source = reading_r(before, "const r = unbox({ a: { v: 1 } });");
    assert_eq!(rules(&source), []);
}

/// `id` whose body declares `declared`, holds a value `r` of the type `ty`
/// (`value`), and reads it by `read` in a literal that takes `id`'s own type
/// parameter.
fn reading_local(declared: &str, (ty, value): (&str, &str), read: &str) -> String {
    format!(
        "function id<T>(x: T): T {{\n  {declared}\n  const r: {ty} = {value};\n  const b: typeof id = (y) => {{\n    const c = {read};\n    return y;\n  }};\n  return b(x);\n}}\nconsole.log(id(3));\n"
    )
}

#[test]
fn a_type_declared_in_the_function_is_decided_by_what_it_declares() {
    // I-782: TypeScript maps each type parameter of the functions around a
    // local type to itself in its instances, whether the type names it or
    // not.
    for (declared, held, read) in [
        (
            "type Box<V> = { v: V };",
            ("Box<number>", "{ v: 1 }"),
            "r.v",
        ),
        (
            "type L<V> = { v: V; n: L<V> | null };",
            ("L<number>", "{ v: 1, n: null }"),
            "r.v",
        ),
        (
            "interface Box<V> { v: V }",
            ("Box<number>", "{ v: 1 }"),
            "r.v",
        ),
        (
            "interface N<V> { v: V; next?: N<V[]>; kids: N<V>[] }",
            ("N<number>", "{ v: 1, kids: [] }"),
            "r.v",
        ),
        (
            "type Pair<V> = [V, { v: V }];",
            ("Pair<number>", "[1, { v: 1 }]"),
            "r[1]",
        ),
        (
            "type F<V> = (v: V) => V;",
            ("F<number>", "(n) => n"),
            "r(1)",
        ),
        (
            "type F<V> = <U>(v: V, u: U) => U;",
            ("F<number>", "(n, u) => u"),
            "r(1, 2)",
        ),
        (
            "type P<A, B> = { a: A; b: B };",
            ("P<string, number>", "{ a: \"\", b: 1 }"),
            "r.b",
        ),
        (
            "type M<V> = { [K in \"a\" | \"b\"]: { v: V } };",
            ("M<number>", "{ a: { v: 1 }, b: { v: 2 } }"),
            "r.a",
        ),
        (
            "type C<V> = V extends string ? [V] : { v: V };",
            ("C<number>", "{ v: 1 }"),
            "r",
        ),
    ] {
        let source = reading_local(declared, held, read);
        assert_eq!(rules(&source), [], "{declared}");
    }
}

#[test]
fn a_type_declared_in_the_function_that_holds_its_type_parameter_is_rejected() {
    for (declared, held, read) in [
        // In its body, which its instance does not read.
        (
            "type Box<V> = { v: V; t: T };",
            ("Box<number>", "{ v: 1, t: x }"),
            "r.v",
        ),
        (
            "interface Box<V> { v: V; t: T }",
            ("Box<number>", "{ v: 1, t: x }"),
            "r.v",
        ),
        (
            "type L<V> = { v: V; n: L<V[]> | null; t?: T };",
            ("L<number>", "{ v: 1, n: null, t: x }"),
            "r.v",
        ),
        // By a base.
        (
            "interface A { t: T }\n  interface Box<V> extends A { v: V }",
            ("Box<number>", "{ v: 1, t: x }"),
            "r.v",
        ),
        // By a type argument.
        ("type Box<V> = { v: V };", ("Box<T>", "{ v: x }"), "r.v"),
        ("interface Box<V> { v: V }", ("Box<T>", "{ v: x }"), "r.v"),
        (
            "type P<A, B> = { a: A; b: B };",
            ("P<T, number>", "{ a: x, b: 1 }"),
            "r.b",
        ),
        (
            "type M<V> = { [K in \"a\" | \"b\"]: { v: V; t: T } };",
            ("M<number>", "{ a: { v: 1, t: x }, b: { v: 2, t: x } }"),
            "r.a",
        ),
        (
            "type C<V> = V extends string ? [V] : { v: V; t: T };",
            ("C<number>", "{ v: 1, t: x }"),
            "r",
        ),
    ] {
        let source = reading_local(declared, held, read);
        assert_eq!(rules(&source), [shared("r", "T")], "{declared}");
    }
}

#[test]
fn a_local_class_is_decided_by_its_members() {
    // (A local class is not lowered: the rule alone is asked.)
    for (members, expected) in [
        ("n = 1; get(): number { return this.n; }", vec![]),
        (
            "constructor(readonly t: T) {} get(): T { return this.t; }",
            vec![shared("r", "T")],
        ),
        (
            "constructor(private t: T) {} n(): number { return this.t === undefined ? 0 : 1; }",
            vec![shared("r", "T")],
        ),
    ] {
        let value = if members.contains("constructor") {
            "new Box(x)"
        } else {
            "new Box()"
        };
        let source = reading_local(&format!("class Box {{ {members} }}"), ("Box", value), "r");
        assert_eq!(rules(&source), expected, "{members}");
    }
}

#[test]
fn a_local_type_of_two_type_parameters_tells_the_one_it_holds() {
    // `id` has `T` and `S`; the type holds `S` alone, by its condition.
    let source = "function id<T, S>(x: T, s: S): T {\n  type C<V> = S extends string ? V : null;\n  const r = null as unknown as C<number>;\n  const b: typeof id = (y, z) => {\n    const c = r;\n    return y;\n  };\n  return b(x, s);\n}\nconsole.log(id(3, 4));\n";
    assert_eq!(rules(source), [shared("r", "S")]);
}

/// The type arguments of a local type, one for each type parameter of the
/// functions around it, are charged to the walk's budget: many of many end in
/// bounded time, decided or not.
#[test]
fn local_types_in_a_function_of_many_type_parameters_end() {
    let mut source = String::from("function id<T");
    for i in 0..1_000 {
        let _ = write!(source, ", P{i}");
    }
    source.push_str(">(x: T): T {\n  type Box<V> = { v: V };\n");
    for i in 0..2_000 {
        let _ = writeln!(source, "  const r{i} = null as unknown as Box<{i}>;");
    }
    source.push_str("  const b: typeof id = (y) => {\n");
    for i in 0..2_000 {
        let _ = writeln!(source, "    const c{i} = r{i};");
    }
    source.push_str("    return y;\n  };\n  return x;\n}\n");
    let started = Instant::now();
    let _ = rules(&source);
    let time = started.elapsed();
    assert!(time < Duration::from_secs(20), "{time:?}");
}

/// `count` local generic types, each holding the next one, the last the first
/// one where `ring`, and as many functions that each read a value of one.
fn local_types(count: usize, ring: bool) -> String {
    let mut source = String::from("function id<T>(x: T): T {\n");
    for i in 0..count {
        let next = match i + 1 {
            next if next < count => format!("n?: N{next}<V[]>"),
            _ if ring => String::from("n?: N0<V[]>"),
            _ => String::new(),
        };
        let _ = writeln!(source, "  interface N{i}<V> {{ v: V; {next} }}");
        let _ = writeln!(source, "  const r{i}: N{i}<number> = {{ v: {i} }};");
    }
    for i in 0..count {
        let _ = writeln!(
            source,
            "  const b{i}: typeof id = (y) => {{ const c = r{i}.v; return y; }};"
        );
    }
    source.push_str("  return b0(x);\n}\nconsole.log(id(3));\n");
    source
}

#[test]
fn many_local_types_are_decided_in_linear_time() {
    let started = Instant::now();
    assert_eq!(rules(&local_types(1_000, false)), []);
    let time = started.elapsed();
    assert!(time < Duration::from_secs(20), "{time:?}");
}

/// A cycle costs its parts by the type parameters it binds
/// (`FreeWalk::close`): one past the budget keeps the rule's error, in bounded
/// time.
#[test]
fn local_types_of_one_cycle_are_decided() {
    assert_eq!(rules(&local_types(100, true)), []);
    let started = Instant::now();
    assert_ne!(rules(&local_types(1_000, true)), []);
    let time = started.elapsed();
    assert!(time < Duration::from_secs(20), "{time:?}");
}

#[test]
fn an_instantiated_conditional_type_is_decided_by_its_type_arguments() {
    let before = "type C<U> = U extends string ? [U] : { u: U };\n";
    let source = reading_r(before, "const r = [x as unknown as C<T>];");
    assert_eq!(rules(&source), [shared("r", "T")]);
    let source = reading_r(before, "const r = [null as unknown as C<number>];");
    assert_eq!(rules(&source), []);
}

#[test]
fn a_mapped_type_of_no_type_parameter_is_decided_by_its_members() {
    let source = reading_r(
        "",
        "type M = { [K in 'a' | 'b']: { k: K; t: T } };\n  const r = {} as M;",
    );
    assert_eq!(rules(&source), [shared("r", "T")]);
    let source = reading_r(
        "type M = { [K in 'a' | 'b']: { k: K } };\n",
        "const r = {} as M;",
    );
    assert_eq!(rules(&source), []);
}

#[test]
fn a_type_parameters_constraint_is_walked() {
    // `U extends T`: a value of `U` holds the enclosing function's `T` in
    // its constraint, and a function of its own `U` holds it in `U`'s.
    let source = "function id<T>(x: T): T {\n  function g<U extends T>(u: U): number {\n    const b: typeof id = (y) => u;\n    const s: string = b(\"s\");\n    return s.length;\n  }\n  console.log(g(x));\n  return x;\n}\nid(3);\n";
    assert_eq!(rules(source), [shared("u", "T")]);
    let source = "function id<T>(x: T): T {\n  const arr: T[] = [x];\n  function h<U extends T>(u: U): void {\n    arr.push(u);\n  }\n  const b: typeof id = (y) => {\n    h(y);\n    return y;\n  };\n  b(\"s\");\n  return arr[0];\n}\nconst n: number = id(3);\n";
    assert_eq!(rules(source), [shared("h", "T")]);
    // A constraint of no shared type parameter: none.
    let source = format!(
        "{ID}function g<U extends string>(u: U): number {{\n  const b: typeof id = (y) => {{\n    const v = u;\n    return y;\n  }};\n  return b(1);\n}}\nconsole.log(g(\"a\"));\n"
    );
    assert_eq!(rules(&source), []);
}

#[test]
fn a_literal_annotated_with_the_shared_type_parameter_shares_it() {
    // Not context sensitive, the literal is related to its generic
    // contextual signature with that signature's `T` itself: it shares it.
    let source = "function id<T>(x: T): T {\n  const b: typeof id = (y: T): T => x;\n  const s: string = b(\"s\");\n  console.log(s.length);\n  return x;\n}\nid(3);\n";
    assert_eq!(rules(source), [shared("x", "T")]);
    // Its own parameter is its own instance's.
    let source = "function id<T>(x: T): T {\n  const b: typeof id = (y: T): T => y;\n  return b(x);\n}\nid(3);\n";
    assert_eq!(rules(source), []);
    // A function expression shares as an arrow function does.
    let source = "function id<T>(x: T): T {\n  const b: typeof id = function (y) {\n    return x;\n  };\n  return b(x);\n}\nid(3);\n";
    assert_eq!(rules(source), [shared("x", "T")]);
    // A class's method is no literal a contextual signature types.
    let source = "function id<T>(x: T): T {\n  class C {\n    m(y: T): T {\n      return x;\n    }\n  }\n  return new C().m(x);\n}\nid(3);\n";
    assert_eq!(rules(source), []);
}

#[test]
fn the_rule_is_submilli_modes_only() {
    let source = "function id<T>(x: T): T {\n  const b: typeof id = (y) => x;\n  return b(x);\n}\nconsole.log(id(3));\n";
    assert_eq!(rules(source), [shared("x", "T")]);
    // TypeScript accepts the program; the pin's check has no error.
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<_> = prelude.iter().collect();
    let host: Vec<_> = host.iter().collect();
    let stdlib: Vec<_> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    assert!(pin.is_empty(), "{pin:#?}");
}

#[test]
fn a_recursive_generic_function_type_of_many_type_parameters_is_walked_once() {
    // A self-returning generic function type of many type parameters, read
    // as values of distinct types: each part is walked once in the
    // program, so the work is linear in the source.
    let time = |parameters: usize, values: usize| {
        let list: Vec<String> = (0..parameters).map(|index| format!("P{index}")).collect();
        let mut source = format!(
            "{ID}function outer<X>(xv: X): X {{\n  type R = <{}>(x: X) => R;\n",
            list.join(", ")
        );
        for index in 0..values {
            writeln!(source, "  const r{index} = xv as unknown as R | {index};").unwrap();
        }
        source.push_str("  const b: typeof id = (y) => {\n");
        for index in 0..values {
            writeln!(source, "    const c{index} = r{index};").unwrap();
        }
        source.push_str("    return y;\n  };\n  return b(xv);\n}\nconsole.log(outer(1));\n");
        let start = Instant::now();
        let found = rules(&source);
        let elapsed = start.elapsed();
        assert_eq!(found, [], "{parameters} {values}");
        elapsed
    };
    let small = time(500, 50);
    let large = time(2_000, 200);
    assert!(
        large <= small * 20 + Duration::from_millis(100),
        "small: {small:?}, large: {large:?}"
    );
}

#[test]
fn the_types_a_value_holds_are_walked_for_its_free_type_parameters() {
    // A captured value whose type holds the shared `T` free in each form
    // of type: an array, a tuple, an indexed access, `keyof`, a conditional
    // type (in an array: a read of it alone is of its constraint, `1 | 2`,
    // where TypeScript substitutes it, `getNarrowableTypeForReference`, and
    // holds no `T`), a template literal, a string mapping, a generic mapped
    // type, a function type of its own type parameters, an index
    // signature, a construct signature.
    for (declaration, at) in [
        ("const v: T[] = [x];", "v"),
        ("const v: [T, number] = [x, 1];", "v"),
        ("const v = { a: x }; const w: { a: T }[\"a\"] = v.a;", "w"),
        ("const v = x as unknown as keyof T;", "v"),
        ("const v = [x as unknown as T extends string ? 1 : 2];", "v"),
        ("const v = x as unknown as `a${T & string}`;", "v"),
        ("const v = x as unknown as Uppercase<T & string>;", "v"),
        ("const v = x as unknown as { [K in keyof T]: T[K] };", "v"),
        ("const v = <U,>(u: U): [T, U] => [x, u];", "v"),
        ("const v: { [k: string]: T } = { a: x };", "v"),
        ("const v = x as unknown as new () => { t: T };", "v"),
    ] {
        let source = format!(
            "function id<T>(x: T): T {{\n  {declaration}\n  const b: typeof id = (y) => {{\n    const r = {at};\n    return y;\n  }};\n  return b(x);\n}}\nconsole.log(id(3));\n"
        );
        assert_eq!(rules(&source), [shared(at, "T")], "{declaration}");
    }
}

/// A generic function of `count` literals that read their own parameter,
/// `count` that read the function's, and literals nested `depth` deep, the
/// innermost reading the function's parameter.
fn many(count: usize, depth: usize) -> String {
    let mut source = String::from("function id<T>(x: T): T {\n");
    for index in 0..count {
        writeln!(source, "  const a{index}: typeof id = (y) => y;").unwrap();
        writeln!(source, "  const b{index}: typeof id = (y) => x;").unwrap();
    }
    for _ in 0..depth {
        source.push_str("  const n: typeof id = (y) => {\n");
    }
    source.push_str("  return x;\n");
    for level in (0..depth).rev() {
        let argument = if level == 0 { "x" } else { "y" };
        writeln!(source, "  }};\n  return n({argument});").unwrap();
    }
    source.push_str("}\nconsole.log(id(1));\n");
    source
}

#[test]
fn the_references_of_a_large_program_are_checked_in_linear_time() {
    let time = |count: usize| {
        let source = many(count, 40);
        let start = Instant::now();
        let found = rules(&source);
        let elapsed = start.elapsed();
        assert_eq!(found.len(), count + 1, "{count}");
        elapsed
    };
    let small = time(500);
    let large = time(4_000);
    assert!(
        large <= small * 14 + Duration::from_millis(50),
        "500: {small:?}, 4000: {large:?}"
    );
}
