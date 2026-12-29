//! Row `no-function-type` (the operator's O-18; PRF-017, `function_type_rules`):
//! this language profile has no `Function` type, so a `typeof x ===
//! "function"` test narrows a value of no function type to nothing. STC0072
//! at each read TypeScript narrows to a type that holds its `Function` (an
//! `unknown`'s, a `{}`'s, an `object`'s, a type parameter's `T &
//! Function`), with the repair of a type that names the value's function
//! types. A union's narrowing to its function types is TypeScript's; what
//! holds a narrowed read is its error's, with no refusal of the lowering's
//! (the type `Function`, INT-053, D-355) and no `any` of row `any-ban`'s.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const REPAIR: &str = "declare the value with a type that names the function types it may hold (`number | ((n: number) => number)`), which the test then narrows to; a value of no function type cannot be called";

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

/// The rule's finding at the read `read`, narrowed to `ty`.
fn narrowed(read: &str, ty: &str) -> Found {
    (
        read.to_string(),
        format!(
            "TypeScript narrows '{read}' here to '{ty}', and this language profile has no 'Function' type: a 'typeof' test of \"function\" narrows a value of no function type to nothing."
        ),
        vec![REPAIR.to_string()],
    )
}

/// TypeScript's own error at `const n: number` of a `Function`.
fn not_a_number() -> Found {
    (
        "n".to_string(),
        "Type 'Function' is not assignable to type 'number'.".to_string(),
        vec![
            "give a value of the type `number`, or declare the place to take `Function` too"
                .to_string(),
        ],
    )
}

/// `body`, of a parameter `x` of type `ty`, in a function that returns a
/// number, with a caller.
fn program(ty: &str, body: &str) -> String {
    format!(
        "function g(y: unknown): number {{\n  return 0;\n}}\nfunction f(x: {ty}): number {{\n  {body}\n  return 1;\n}}\nconsole.log(f(() => 1), g(0));\n"
    )
}

#[test]
fn a_read_narrowed_to_function_is_rejected() {
    // Of an `unknown`, a `{}` and an `object`, TypeScript narrows to
    // `Function`: whatever reads it, an argument of `unknown` too (the
    // value has a type the language has not).
    for (ty, body) in [
        ("unknown", "if (typeof x === \"function\") { return g(x); }"),
        (
            "unknown",
            "if (typeof x === \"function\") { return x.length; }",
        ),
        ("{}", "if (typeof x === \"function\") { const y = x; }"),
        ("object", "if (typeof x === \"function\") { g(x); }"),
        // Of the other branch of a test of the other tag.
        (
            "unknown",
            "if (typeof x !== \"function\") { return 0; } g(x);",
        ),
        // A `switch` on the tag narrows its clause.
        ("unknown", "switch (typeof x) { case \"function\": g(x); }"),
    ] {
        assert_eq!(
            found(&program(ty, body)),
            [narrowed("x", "Function")],
            "{ty}: {body}"
        );
    }
    // A type parameter's value, to its intersection with `Function`.
    let source = "function f<T>(x: T): T {\n  if (typeof x === \"function\") {\n    const y = x;\n    return y;\n  }\n  return x;\n}\nconsole.log(f(1));\n";
    assert_eq!(found(source), [narrowed("x", "T & Function")]);
    // A union with a member TypeScript narrows to `Function`.
    let source = program(
        "string | {} | ((n: number) => number)",
        "if (typeof x === \"function\") { g(x); }",
    );
    assert_eq!(
        found(&source),
        [narrowed("x", "Function | ((n: number) => number)")]
    );
    // A union of type parameters' values, each member to its intersection
    // with `Function`.
    let source = "function f<T, U>(x: T | U): number {\n  if (typeof x === \"function\") {\n    const y = x;\n  }\n  return 1;\n}\nconsole.log(f(1));\n";
    assert_eq!(
        found(source),
        [narrowed("x", "(T & Function) | (U & Function)")]
    );
}

#[test]
fn a_member_an_element_or_this_narrowed_to_function_is_rejected() {
    let source = program(
        "unknown",
        "const o: { p: unknown } = { p: x };\n  if (typeof o.p === \"function\") { g(o.p); }",
    );
    assert_eq!(found(&source), [narrowed("o.p", "Function")]);
    // An element access by a key that names no member (an index
    // signature's).
    let source = "function g(y: unknown): number {\n  return 0;\n}\nfunction f(o: Record<string, unknown>): number {\n  if (typeof o[\"p\"] === \"function\") {\n    return g(o[\"p\"]);\n  }\n  return 1;\n}\nconsole.log(f({}));\n";
    assert_eq!(found(source), [narrowed("o[\"p\"]", "Function")]);
    // An element access whose key names a member, narrowed inside the
    // indexed access and again as a whole, which keeps the first
    // narrowing's `Function` (I-778). Of a tuple's element too.
    let source = "function f(o: { p: unknown }): number {\n  if (typeof o[\"p\"] === \"function\") {\n    const n: number = o[\"p\"];\n    return n;\n  }\n  return 0;\n}\nconsole.log(f({ p: 1 }));\n";
    assert_eq!(
        found(source),
        [not_a_number(), narrowed("o[\"p\"]", "Function")]
    );
    let source = "function f(t: [unknown]): number {\n  if (typeof t[0] === \"function\") {\n    const n: number = t[0];\n    return n;\n  }\n  return 0;\n}\nconsole.log(f([1]));\n";
    assert_eq!(
        found(source),
        [not_a_number(), narrowed("t[0]", "Function")]
    );
    // Narrowed inside to a function type it declares: TypeScript's.
    let source = "function f(o: { p: number | (() => number) }): number {\n  if (typeof o[\"p\"] === \"function\") {\n    return o[\"p\"]();\n  }\n  return 0;\n}\nconsole.log(f({ p: 1 }));\n";
    assert_eq!(found(source), []);
    // `this` of a function's `this` parameter (whose own refusal of the
    // lowering stays beside it).
    let source = "function f(this: unknown): number {\n  if (typeof this === \"function\") {\n    const y = this;\n  }\n  return 1;\n}\nconsole.log(f.call(1));\n";
    let rules: Vec<Found> = found(source)
        .into_iter()
        .filter(|(_, message, _)| message.contains("no 'Function' type"))
        .collect();
    assert_eq!(rules, [narrowed("this", "Function")]);
}

#[test]
fn an_element_of_a_pattern_narrowed_to_function_is_rejected() {
    // I-780: TypeScript narrows the binding as the read of the member it
    // takes. The error covers the refusals of what holds the binding.
    for (source, at) in [
        (
            "function f(o: { p: unknown }): number {\n  if (typeof o.p === \"function\") {\n    const { p } = o;\n    const q = [p];\n    return q.length;\n  }\n  return 0;\n}\nconsole.log(f({ p: 1 }));\n",
            "p",
        ),
        (
            "function f(o: { p: unknown }): number {\n  if (typeof o.p === \"function\") {\n    const { p: q } = o;\n  }\n  return 0;\n}\nconsole.log(f({ p: 1 }));\n",
            "p: q",
        ),
        (
            "function f(t: [unknown]): number {\n  if (typeof t[0] === \"function\") {\n    const [a] = t;\n  }\n  return 0;\n}\nconsole.log(f([1]));\n",
            "a",
        ),
    ] {
        assert_eq!(found(source), [narrowed(at, "Function")], "{source}");
    }
    // A function type the member declares, and a member no test narrowed.
    for source in [
        "function f(o: { p: number | (() => number) }): number {\n  if (typeof o.p === \"function\") {\n    const { p } = o;\n    return p();\n  }\n  return 0;\n}\nconsole.log(f({ p: 1 }));\n",
        "function f(o: { p: unknown }): number {\n  const { p } = o;\n  return typeof p === \"string\" ? 1 : 0;\n}\nconsole.log(f({ p: 1 }));\n",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn what_holds_a_narrowed_read_is_its_error() {
    // The read is the one finding: what holds its value (an array, a
    // returned value and the calls of its function, a call of it, whose
    // `any` row `any-ban` leaves to it) is its error's, with no refusal of
    // the type `Function` of the lowering's.
    for (body, read) in [
        (
            "if (typeof x === \"function\") { const y = [x]; return y.length; }",
            "x",
        ),
        ("if (typeof x === \"function\") { x(); }", "x"),
        (
            "if (typeof x === \"function\") { const r: number = x(); return r; }",
            "x",
        ),
        ("const y = typeof x === \"function\" ? x : 0;\n  g(y);", "x"),
    ] {
        assert_eq!(
            found(&program("unknown", body)),
            [narrowed(read, "Function")],
            "{body}"
        );
    }
    let source = "function pick(x: unknown) {\n  if (typeof x === \"function\") {\n    return x;\n  }\n  return undefined;\n}\nfunction main(): number {\n  const p = pick(1);\n  return p === undefined ? 0 : 1;\n}\nconsole.log(main());\n";
    assert_eq!(found(source), [narrowed("x", "Function")]);
}

#[test]
fn a_wrapper_of_a_narrowed_read_is_no_read() {
    // A parenthesized, a non-null asserted or a cast read: the finding is
    // at the name within, not at its wrapper.
    let body = "if (typeof x === \"function\") { return g((x)) + g(x!) + g((x as unknown)); }";
    assert_eq!(
        found(&program("unknown", body)),
        [
            narrowed("x", "Function"),
            narrowed("x", "Function"),
            narrowed("x", "Function")
        ]
    );
}

#[test]
fn typescripts_narrowing_to_function_types_is_kept() {
    // A union narrows to its function types, which hold no `Function`; the
    // test with no read of the value, and a value of a function type, are
    // TypeScript's.
    for (ty, body) in [
        (
            "number | ((n: number) => number)",
            "if (typeof x === \"function\") { return x(1); }",
        ),
        (
            "{ a: number } | ((n: number) => number)",
            "if (typeof x === \"function\") { return x(1); } g(x.a);",
        ),
        ("unknown", "if (typeof x === \"function\") { return 2; }"),
        (
            "unknown",
            "const tag = typeof x === \"function\"; if (tag) { return 2; }",
        ),
        (
            "() => number",
            "if (typeof x === \"function\") { return x(); }",
        ),
    ] {
        assert_eq!(found(&program(ty, body)), [], "{ty}: {body}");
    }
}

#[test]
fn the_written_name_is_the_checkers() {
    // The name `Function` is the checker's alone (STC0027, row
    // `absent-globals`): a value declared so is no narrowed read, and that
    // error covers its uses.
    let source =
        "function f(x: Function): number {\n  return x.length;\n}\nconsole.log(f(() => 1));\n";
    assert_eq!(
        found(source)
            .into_iter()
            .map(|(at, message, _)| (at, message))
            .collect::<Vec<_>>(),
        [(
            "Function".to_string(),
            "`Function` is not available in Submilli".to_string()
        )]
    );
}

#[test]
fn a_read_with_an_error_within_is_still_the_rules() {
    // A member read of a receiver that may be `undefined`: the pin's
    // TS18048 is the receiver's, and the read, narrowed to `Function`
    // whatever the receiver, is the rule's finding too (its type stays once
    // the receiver is fixed), so no refusal of the lowering's is left.
    let source = "function g(y: unknown): number {\n  return 0;\n}\nfunction f(o: { p: unknown } | undefined): number {\n  if (typeof o.p === \"function\") {\n    return g(o.p);\n  }\n  return 1;\n}\nconsole.log(f(undefined));\n";
    let found: Vec<(String, String)> = found(source)
        .into_iter()
        .map(|(at, message, _)| (at, message))
        .collect();
    let undefined = ("o".to_string(), "'o' is possibly 'undefined'.".to_string());
    let (at, message, _) = narrowed("o.p", "Function");
    assert_eq!(found, [undefined.clone(), undefined, (at, message)]);
}

#[test]
fn the_rule_is_submilli_modes_only() {
    // TypeScript accepts the program; the pin's check has no error.
    let source = program("unknown", "if (typeof x === \"function\") { return g(x); }");
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<_> = prelude.iter().collect();
    let host: Vec<_> = host.iter().collect();
    let stdlib: Vec<_> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    let pin = submilli_tsc::oracle::check_pin_structured(&source, &request).unwrap();
    assert!(pin.is_empty(), "{pin:#?}");
}

/// A program of `count` functions, each reading two narrowed values: an
/// `unknown`, and a union of 200 function types and `{}`, which TypeScript
/// narrows to them and `Function` (a type whose members are walked once).
fn many(count: usize) -> String {
    let mut source = String::from("function g(y: unknown): number {\n  return 0;\n}\ntype U = {}");
    for index in 0..200 {
        write!(source, " | ((k: \"k{index}\") => void)").unwrap();
    }
    source.push_str(";\n");
    for index in 0..count {
        writeln!(
            source,
            "function f{index}(x: U, y: unknown): number {{\n  if (typeof x === \"function\" && typeof y === \"function\") {{\n    return g(x) + g(y);\n  }}\n  return 0;\n}}"
        )
        .unwrap();
    }
    source
}

#[test]
fn the_reads_of_a_large_program_are_checked_in_linear_time() {
    let time = |count: usize| {
        let source = many(count);
        let start = Instant::now();
        let found = diagnostics(&source);
        let elapsed = start.elapsed();
        assert_eq!(found.len(), count * 2, "{count}");
        elapsed
    };
    let small = time(500);
    let large = time(4_000);
    assert!(
        large <= small * 14 + Duration::from_millis(50),
        "500: {small:?}, 4000: {large:?}"
    );
}
