//! Row `missing-read-storage` (INT-141, O-137, D-278): a read that may
//! find no value stored into a place TypeScript narrows by the store whose
//! declared type names `undefined` (a module-level binding, a parameter, its
//! written default, a local a closure captures, a property or an element
//! TypeScript narrows) is stored as `undefined`; a later read of the place
//! the store reaches, narrowed by TypeScript to `T`, is checked (`??`,
//! `===`, a test, a place whose type names `undefined`) or the rule's error
//! (STC0041): "expected `T`, got `T | undefined`". The parity crate runs
//! the accepted forms through upstream's back end (`tests/lowering/958_*.ts`,
//! `959_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(3);

/// The rule's errors of `source`: each one's text, message and help.
fn errors(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    rule_errors(source, &diagnostics)
}

fn rule_errors(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String, Vec<String>)> {
    diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.message.starts_with("expected `")
                && diagnostic.message.contains("may hold the missing value")
        })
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

/// The texts of the reads the rule rejects in `source`.
fn rejected(source: &str) -> Vec<String> {
    errors(source)
        .into_iter()
        .map(|(text, _, _)| text)
        .collect()
}

/// The texts of the reads `source` refuses as not lowered (STC0025): held
/// where TypeScript types what holds them by them, past the last check of
/// the program (INT-147).
fn refused(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    texts(source, &diagnostics, |message| {
        message.starts_with("this compiler cannot lower")
            && message.contains("may hold the missing value")
    })
}

/// The texts of `source`'s errors where a value is used at `T` whose type
/// TypeScript infers from a read of the rule (INT-147, D-1238). `source`
/// has no other diagnostic.
fn rejected_as_inferred(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found = texts(source, &diagnostics, |message| {
        message.contains("and TypeScript infers the type here with its `undefined`: ")
    });
    assert_eq!(found.len(), diagnostics.len(), "{source}\n{diagnostics:#?}");
    found
}

/// The texts of the diagnostics whose message `is_one` takes.
fn texts(source: &str, diagnostics: &[Diagnostic], is_one: impl Fn(&str) -> bool) -> Vec<String> {
    diagnostics
        .iter()
        .filter(|diagnostic| is_one(&diagnostic.message))
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            source[start..end].to_string()
        })
        .collect()
}

/// `source` lowers with no diagnostic at all.
fn accepted(source: &str) {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    assert!(!typed_ast.functions.is_empty() || !typed_ast.top_level_statements.is_empty());
}

/// Per place kind: a read at `T` after the store is the rule's error (the
/// negative), the same read checked is accepted (the positive).
#[test]
fn each_place_kind_rejects_a_read_at_its_type_and_accepts_a_checked_one() {
    for (place, unchecked, checked) in [
        (
            "a field",
            "class H { v: number | undefined = 0; }\nfunction f(xs: number[]): number { const h = new H(); h.v = xs[5]; return h.v + 1; }",
            "class H { v: number | undefined = 0; }\nfunction f(xs: number[]): number { const h = new H(); h.v = xs[5]; return h.v ?? 1; }",
        ),
        (
            "a module-level binding",
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G + 1; }",
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G === undefined ? 1 : G; }",
        ),
        (
            "a module-level binding's initializer",
            "const XS: number[] = [];\nconst G: number | undefined = XS[5];\nconst R: number = G;",
            "const XS: number[] = [];\nconst G: number | undefined = XS[5];\nconst R: number = G ?? 4;",
        ),
        (
            "a parameter",
            "function f(xs: number[], p: number | undefined): number { p = xs[5]; return p * 2; }",
            "function f(xs: number[], p: number | undefined): number { p = xs[5]; return p !== undefined ? p * 2 : 0; }",
        ),
        (
            "a parameter's default",
            "function f(xs: number[], p: number | undefined = xs[5]): number { return p + 1; }",
            "function f(xs: number[], p: number | undefined = xs[5]): number { return (p ?? 0) + 1; }",
        ),
        (
            "a captured local",
            "function f(xs: number[]): number { let n: number | undefined = 0; const g = (): number | undefined => n; n = xs[5]; return n + (g() ?? 0); }",
            "function f(xs: number[]): number { let n: number | undefined = 0; const g = (): number | undefined => n; n = xs[5]; return (n ?? 1) + (g() ?? 0); }",
        ),
        (
            "an element",
            "function f(xs: number[]): number { const a: (number | undefined)[] = [0]; a[0] = xs[5]; return a[0] + 1; }",
            "function f(xs: number[]): number { const a: (number | undefined)[] = [0]; a[0] = xs[5]; return a[0] ?? 3; }",
        ),
    ] {
        assert_eq!(rejected(unchecked).len(), 1, "{place}: {unchecked}");
        accepted(checked);
    }
}

/// The message names the narrowed type and the read, and the help gives
/// the repair: check the place before using it (D-127).
#[test]
fn the_message_names_the_type_and_the_read_and_the_help_the_repair() {
    let source = "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G + 1; }";
    let found = errors(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    let (text, message, help) = &found[0];
    assert_eq!(text, "G");
    assert_eq!(
        message,
        "expected `number`, got `number | undefined`: `G` may hold the missing value of a read stored into it"
    );
    assert_eq!(help.len(), 1);
    assert!(
        help[0].contains("check `G` before using it here"),
        "{help:?}"
    );
    assert!(help[0].contains("`?? …`"), "{help:?}");
    // A note names the store the read is reached from.
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let notes = &diagnostics[0].notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    let (span, note) = &notes[0];
    let start = usize::try_from(span.start).unwrap();
    let end = usize::try_from(span.end).unwrap();
    assert_eq!(&source[start..end], "xs[5]");
    assert!(note.starts_with("stored here"), "{note}");
    // A read too long to quote is named as the place.
    let long = format!(
        "class H {{ {name}: number | undefined = 0; }}\nfunction f(xs: number[]): number {{ const h = new H(); h.{name} = xs[5]; return h.{name} + 1; }}",
        name = "v".repeat(80)
    );
    let found = errors(&long);
    assert_eq!(found.len(), 1);
    assert!(found[0].1.contains("the place may hold"), "{}", found[0].1);
}

/// Each check of row `missing-value` accepts the read, and a place whose
/// type names `undefined` that TypeScript does not narrow by it.
#[test]
fn every_check_and_undefined_place_accepts_the_read() {
    let prefix = "let G: number | undefined = 0;\nfunction take(v?: number): number { return v ?? 0; }\nfunction f(xs: number[]): number | undefined {\n  G = xs[5];\n";
    for body in [
        "return G ?? 1;",
        "return G || 1;",
        "return !G ? 1 : 2;",
        "return typeof G === \"number\" ? G : 1;",
        "return G === undefined ? 1 : G;",
        "return G !== undefined ? G : 1;",
        "if (G) { return 1; } return 2;",
        "while (G) { return 1; } return 2;",
        "return G && G > 0 ? 1 : 2;",
        "switch (G) { case 1: return 1; default: return 2; }",
        "return take(G);",
        "return G;",
        "return (G as number | undefined) ?? 3;",
        "const v = G; return v ?? 4;",
        "let w: number | undefined; w = G; return w ?? 5;",
    ] {
        accepted(&format!("{prefix}  {body}\n}}"));
    }
}

/// The reads the store does not reach, or that TypeScript does not narrow
/// to a type with no `undefined`, are no error.
#[test]
fn reads_the_store_does_not_reach_are_not_decided() {
    for source in [
        // Another store after it.
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; G = 1; return G + 1; }",
        // A check that takes `undefined` out before the read.
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; if (G === undefined) return 0; return G + 1; }",
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; if (G === undefined) throw new Error(\"no\"); return G + 1; }",
        // A value that is no read that may miss.
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs.length; return G + 1; }",
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5] ?? 0; return G + 1; }",
        // A place whose type has no `undefined`: the read throws at the
        // store (row `missing-value`), no later read is decided.
        "let G: number = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G + 1; }",
        // A function's own local holds the read (row `missing-value`).
        "function f(xs: number[]): number { let n: number | undefined = 0; n = xs[5]; return n ?? 1; }",
        // Another function's read of a global is TypeScript's own check.
        "let G: number | undefined = 0;\nfunction set(xs: number[]): void { G = xs[5]; }\nfunction get(): number { return G ?? 1; }",
    ] {
        accepted(source);
    }
}

/// A `switch` clause, an assertion and a call that returns `never` end
/// the path where they take `undefined` out, as the checker's own walk
/// does; where they keep it, the read is reached.
#[test]
fn clauses_assertions_and_never_calls_end_the_path_where_they_take_undefined_out() {
    let prefix = "let G: number | undefined = 0;\nfunction fail(): never { throw new Error(\"no\"); }\nfunction defined(v: number | undefined): asserts v is number { if (v === undefined) fail(); }\nfunction truthy(v: number | undefined): asserts v { if (!v) fail(); }\nfunction log(v: number | undefined): void {}\nfunction f(xs: number[]): number {\n  G = xs[5];\n";
    for body in [
        "switch (G) { case undefined: return 0; default: return G + 1; }",
        "switch (typeof G) { case \"number\": return G + 1; default: return 0; }",
        "switch (true) { case G !== undefined: return G + 1; default: return 0; }",
        "defined(G); return G + 1;",
        "truthy(G); return G + 1;",
        "if (G === undefined) fail(); return G + 1;",
    ] {
        accepted(&format!("{prefix}  {body}\n}}"));
    }
    for body in [
        "switch (G) { case 1: return G + 1; default: return 0; }",
        "switch (typeof G) { case \"undefined\": return 0; } return G + 1;",
        "switch (G) { case 1: return 1; } return 0;",
    ] {
        accepted(&format!("{prefix}  {body}\n}}"));
    }
    for body in [
        "switch (xs.length) { case 1: return G + 1; default: return 0; }",
        "log(G); return G + 1;",
    ] {
        let source = format!("{prefix}  {body}\n}}");
        assert!(!rejected(&source).is_empty(), "{source}");
    }
}

/// The way of a falsy left operand that is there (rows
/// `optional-chain-condition-narrowing`, `coalesce-assignment-narrowing`):
/// the missing value goes on it where the operand's test lets it, and not
/// where the operand is the value, which a missing one's member is never
/// read of.
#[test]
fn a_left_operands_way_keeps_the_missing_value_where_its_test_does() {
    let program = |body: &str| {
        format!(
            "function f(xs: string[], os: {{ a: string }}[], p: string | undefined, o: {{ a: string }} | undefined, q: string, k: boolean | null): string {{\n  p = xs[5];\n  o = os[5];\n  {body}\n  return q;\n}}\n"
        )
    };
    for body in [
        "if ((typeof p === \"string\" && q)?.toString()) { const s: string = p; return s; }",
        "if ((q && typeof p === \"string\" && q)?.toString()) { const s: string = p; return s; }",
    ] {
        assert_eq!(rejected(&program(body)), ["p"], "{body}");
    }
    for body in [
        "if ((p && q)?.length) { const s: string = p; return s; }",
        "if ((o && o.a)?.length) { const s: string = o.a; return s; }",
        "if (typeof p === \"string\" && q) { const s: string = p; return s; }",
        "if (!(p ??= q)) { const s: string = p; return s; }",
    ] {
        accepted(&program(body));
    }
}

/// A call ends the path to the read only where its effects signature
/// takes `undefined` out (`call_keeps_undefined`): an assertion of the
/// argument or of `this` with a type, an assertion of an argument, a
/// result of `never`; not a type guard's plain predicate, an assertion
/// with no argument or of `this` with no type, nor a call with no effects
/// signature (one with no written type).
#[test]
fn a_call_ends_the_path_only_where_its_effects_signature_takes_undefined_out() {
    let prefix = "let G: number | undefined = 0;\nfunction isNum(v: unknown): v is number { return typeof v === \"number\"; }\nfunction defined(v: number | undefined): asserts v is number { if (v === undefined) throw new Error(\"no\"); }\nfunction truthy(v?: number | undefined): asserts v { if (!v) throw new Error(\"no\"); }\nclass A {\n  x: number | undefined = 1;\n  check(): asserts this is { x: number } { if (this.x === undefined) throw new Error(\"y\"); }\n  touch(): asserts this { }\n}\nfunction f(xs: number[], a: A): number {\n";
    for body in [
        "G = xs[5]; defined(G); return G + 1;",
        "G = xs[5]; truthy(G); return G + 1;",
        "a.x = xs[5]; a.check(); return a.x + 1;",
        "const fail: () => never = () => { throw new Error(\"no\"); };\n  G = xs[5]; if (G === undefined) fail(); return G + 1;",
    ] {
        accepted(&format!("{prefix}  {body}\n}}"));
    }
    for (body, read) in [
        // A type guard narrows only where it is tested.
        ("G = xs[5]; isNum(G); return G + 1;", "G"),
        // An assertion with no argument asserts nothing of the place.
        (
            "G = xs[5]; if (G === undefined) truthy(); return G + 1;",
            "G",
        ),
        // A call with no effects signature keeps the path.
        (
            "const k = () => { throw new Error(\"no\"); };\n  G = xs[5]; if (G === undefined) k(); return G + 1;",
            "G",
        ),
    ] {
        let source = format!("{prefix}  {body}\n}}");
        assert_eq!(rejected(&source), [read], "{source}");
    }
    // An assertion of `this` with no type takes no `undefined` out: the
    // read keeps the store's narrowing past the call (row
    // `path-narrowing-across-calls`, O-136, D-1021).
    let source = format!("{prefix}  a.x = xs[5]; a.touch(); return a.x + 1;\n}}");
    assert_eq!(rejected(&source), ["a.x"], "{source}");
}

/// A read TypeScript narrows to `never` by a check of the place after the
/// store (`G === undefined`) is `undefined` there under the row: at `T`
/// the rule's error, naming the place's type; at a check or where `T |
/// undefined` is taken, the place's plain read (INT-145, I-704); held by a
/// function's own local, whose type TypeScript infers from it (`never`),
/// it is taken as the place's (INT-147, D-1238). A read no store of a
/// missing value reaches is not decided.
#[test]
fn a_read_narrowed_to_never_after_the_store_is_decided() {
    let program = |body: &str| {
        format!(
            "let G: number | undefined = 0;\nfunction g(n: number): number {{ return n; }}\nfunction f(xs: number[]): number {{ {body} }}"
        )
    };
    for body in [
        "G = xs[5]; if (G === undefined) { const n: number = G; return n; } return 0;",
        "G = xs[5]; return typeof G !== \"number\" ? G : 1;",
        "G = xs[5]; if (G === undefined) return g(G); return 0;",
    ] {
        assert_eq!(rejected(&program(body)), ["G"], "{body}");
    }
    let diagnostics = errors(&program(
        "G = xs[5]; if (G === undefined) { const n: number = G; return n; } return 0;",
    ));
    assert!(
        diagnostics
            .iter()
            .all(|(_, message, _)| message
                .starts_with("expected `number`, got `number | undefined`")),
        "{diagnostics:?}"
    );
    for body in [
        "G = xs[5]; if (G === undefined) { switch (G) { default: return 1; } } return 0;",
        "G = xs[5]; if (G === undefined) { console.log(G); } return 0;",
        "G = xs[5]; if (G === undefined) { return G ?? 3; } return 0;",
        "G = xs[5]; return G ?? (G ?? 1);",
        "G = xs[5]; if (G === undefined) { return `${G}`.length; } return 0;",
        "G = xs[5]; if (G === undefined) { const v = G; return v ?? 1; } return 0;",
        "G = xs[5]; if (G === undefined) { let v; v = G; return v ?? 1; } return 0;",
    ] {
        accepted(&program(body));
    }
    accepted(&program(
        "G = 1; if (G === undefined) { const n: number = G; return n; } return xs.length;",
    ));
    // A parameter's default.
    assert_eq!(
        rejected(
            "function f(xs: number[], p: number | undefined = xs[5]): number { if (p === undefined) { const n: number = p; return n; } return 0; }"
        ),
        ["p"]
    );
}

/// The uses that are no check, where TypeScript would not take the value
/// as `T | undefined` either: a value at `T`, an initializer of type `T`,
/// a template's span into a `number` (`!`'s assertion tests the value at
/// run time, O-42: accepted, INT-144, I-692); the uses where it would (an
/// argument of an `unknown` parameter, a store into another place
/// TypeScript narrows, a captured local's initializer of a type with
/// `undefined`, a template's span, a string's `+`) take the value as
/// `undefined` (INT-145, I-693); a closure's result TypeScript infers from
/// the read is of `T | undefined`, at `T` the rule's error (INT-147).
#[test]
fn uses_that_are_no_check_are_the_rules_error() {
    let prefix = "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nfunction show(v: unknown): void {}\nfunction f(xs: number[]): number {\n  G = xs[5];\n";
    for (body, read) in [
        ("return G;", "G"),
        ("const n: number = G; return n;", "G"),
        ("return G * 2;", "G"),
    ] {
        let source = format!("{prefix}  {body}\n}}");
        assert_eq!(rejected(&source), [read], "{source}");
        assert!(refused(&source).is_empty(), "{source}");
    }
    for body in [
        "show(G); return 0;",
        "console.log(G); return 0;",
        "return String(G).length;",
        "H = G; return 0;",
        "let c: number | undefined = G; const g = (): number | undefined => c; return 0;",
        "const s: string = `${G}`; return s.length;",
        "return (\"v=\" + G).length;",
        "return (xs.length ? G : 0) === 0 ? 1 : (\"\" + (xs.length ? 0 : G)).length;",
    ] {
        let source = format!("{prefix}  {body}\n}}");
        accepted(&source);
    }
    let source =
        format!("{prefix}  let c: number | undefined = G; const g = () => c; return g();\n}}");
    assert_eq!(rejected_as_inferred(&source), ["return"], "{source}");
    accepted(&source.replace("return g();", "return g() ?? 6;"));
    // A `for` loop's condition and a `do` loop's are tests.
    accepted(&format!(
        "{prefix}  for (; G;) {{ return 1; }}\n  do {{ G = 0; }} while (G);\n  return 0;\n}}"
    ));
}

/// Past the walk's step budget the program is a limit failure, not a
/// hang: many places stored at the top of one function and read at its
/// end walk back over each other's stores.
#[test]
fn walks_past_the_step_budget_are_a_limit_failure() {
    let n = 2200;
    let mut source = String::new();
    for i in 0..n {
        writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
    }
    source.push_str("function f(xs: number[]): number {\n  let s = 0;\n");
    for i in 0..n {
        writeln!(source, "  G{i} = xs[{i}];").unwrap();
    }
    for i in 0..n {
        writeln!(source, "  s += G{i} ?? 0;").unwrap();
    }
    source.push_str("  return s;\n}\n");
    let start = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        start.elapsed() < Duration::from_secs(60),
        "{:?}",
        start.elapsed()
    );
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("steps of the control flow")),
        "{:#?}",
        diagnostics.iter().take(3).collect::<Vec<_>>()
    );
}

/// The budget is each function's, as the checker's own limit (TS2563)
/// is: many functions, each under it, that together walk past it are
/// decided.
#[test]
fn the_step_budget_is_each_functions() {
    let (globals, functions) = (150, 120);
    let mut source = String::new();
    for i in 0..globals {
        writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
    }
    for f in 0..functions {
        writeln!(
            source,
            "function f{f}(xs: number[]): number {{\n  let s = 0;"
        )
        .unwrap();
        for i in 0..globals {
            writeln!(source, "  G{i} = xs[{i}];").unwrap();
        }
        for i in 0..globals {
            writeln!(source, "  s += G{i} ?? 0;").unwrap();
        }
        source.push_str("  return s;\n}\n");
    }
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        diagnostics.is_empty(),
        "{:#?}",
        diagnostics.iter().take(3).collect::<Vec<_>>()
    );
}

/// The guards of the walk, each with a program it decides: a `switch` on
/// an optional chain of the place (its `?.` arm and its `typeof` arm take
/// `undefined` out of a `case` that names a value), the reads grouped by
/// the reference they match (a block's own `G` is not the global's), and
/// a store the rule does not take (a `for…of` target, a pattern's
/// element, a compound assignment) ends the path.
#[test]
fn the_walks_guards_decide_their_programs() {
    let p = "interface P { k: number }\nlet O: P | undefined = { k: 0 };\n";
    for (body, accepted_body) in [
        (
            "switch (O?.k) { case undefined: return O.k + 1; default: return 0; }",
            "switch (O?.k) { case 1: return O.k + 1; default: return 0; }",
        ),
        (
            "switch (typeof O?.k) { case \"undefined\": return O.k + 1; default: return 3; }",
            "switch (typeof O?.k) { case \"number\": return O.k + 1; default: return 3; }",
        ),
    ] {
        let source = format!("{p}function f(ps: P[]): number {{ O = ps[5]; {body} }}");
        assert_eq!(rejected(&source), ["O"], "{source}");
        accepted(&format!(
            "{p}function f(ps: P[]): number {{ O = ps[5]; {accepted_body} }}"
        ));
    }
    let g = "let G: number | undefined = 0;\n";
    // A block's own `G` is another reference: its reads are not reached.
    accepted(&format!(
        "{g}function f(xs: number[]): number {{ G = xs[5]; const a = G ?? 0; {{ let G: number | undefined = 1; const g = (): number | undefined => G; G = 2; return a + G + (g() ?? 0); }} }}"
    ));
    // The global's own read after the block is.
    assert_eq!(
        rejected(&format!(
            "{g}function f(xs: number[]): number {{ G = xs[5]; {{ let G: number | undefined = 1; const g = (): number | undefined => G; G = 2; }} return G + 1; }}"
        )),
        ["G"]
    );
    for body in [
        "let s = 0; for (G of [1, 2]) { s += G; } return s;",
        "[G] = [4]; return G + 1;",
        "G = 1; G += 1; return G + 1;",
    ] {
        accepted(&format!(
            "{g}function f(xs: number[]): number {{ G = xs[5]; {body} }}"
        ));
    }
    // A plain store there instead reaches the read.
    assert_eq!(
        rejected(&format!(
            "{g}function f(xs: number[]): number {{ G = xs[5]; let s = 0; for (const v of [1, 2]) {{ s += v; }} return s + G; }}"
        )),
        ["G"]
    );
}

/// A closure's read of a parameter with a default of the function around
/// it, which TypeScript types without `undefined` at the closure's start
/// whatever the parameter holds then, is reached from any store of a
/// missing value into it: the default, or an assignment.
#[test]
fn a_closures_read_of_an_outer_parameter_is_reached_from_its_stores() {
    for source in [
        "function f(xs: number[], p: number | undefined = xs[5]): number { const g = (): number => p; const r = g(); p = 3; return r; }",
        "function f(xs: number[], p: number | undefined = 0): number { const g = (): number => p + 1; p = xs[6]; return g(); }",
    ] {
        assert_eq!(rejected(source), ["p"], "{source}");
    }
    // A shorthand member reads the parameter, its default reached.
    for source in [
        "function f(xs: number[], p: number | undefined = xs[5]): number { const o: { p: number } = { p }; return o.p + 1; }",
        "function f(xs: number[], p: number | undefined = xs[5]): number { const g = (): { p: number } => ({ p }); return g().p + 1; }",
    ] {
        assert_eq!(rejected(source), ["p"], "{source}");
    }
    accepted(
        "function f(xs: number[], p: number | undefined = 0): number { const g = (): number => p ?? 7; p = xs[6]; return g(); }",
    );
    // No store of a missing value into it: TypeScript's type alone.
    accepted(
        "function f(xs: number[], p: number | undefined = 0): number { const g = (): number => p + 1; p = 2; return g(); }",
    );
}

/// The store reaches a read through a branch's join and a loop's back
/// edge, and `&&=` keeps the value it held before.
#[test]
fn the_store_reaches_through_joins_loops_and_logical_assignments() {
    for source in [
        "let G: number | undefined = 0;\nfunction f(xs: number[], c: boolean): number { if (c) G = xs[5]; else G = 1; return G + 1; }",
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { let s = 0; for (let i = 0; i < 3; i++) { G = 1; s += G; G = xs[i]; s += G; } return s; }",
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; G &&= 2; return G + 1; }",
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = 0; G ||= xs[5]; return G + 1; }",
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = undefined; G ??= xs[5]; return G + 1; }",
    ] {
        assert!(!rejected(source).is_empty(), "{source}");
    }
    // `=` after `&&=`'s old value: the plain store ends the path.
    accepted(
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; G = 2; G &&= 3; return G + 1; }",
    );
}

/// A closure's read of a parameter or a constant TypeScript narrows from
/// the function around it is reached through the closure's start.
#[test]
fn a_closures_read_is_reached_through_the_function_around_it() {
    assert_eq!(
        rejected(
            "function f(xs: number[], p: number | undefined = xs[5]): () => number { return () => p + 1; }"
        ),
        ["p"]
    );
    accepted(
        "function f(xs: number[], p: number | undefined = xs[5]): () => number { return () => p ?? 1; }",
    );
}

/// A read an error reported before the lowering covers is that error's
/// alone (one root, INT-026).
#[test]
fn a_read_under_another_error_is_that_errors() {
    // TS2349 at `G` itself.
    let source = "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G(); }";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        rule_errors(source, &diagnostics).is_empty(),
        "{diagnostics:#?}"
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    // An error elsewhere in the statement covers no read of its own: the
    // read is the rule's too.
    let beside = "let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; const s: string = G + 1; return 0; }";
    let (_, diagnostics) = typecheck_to_typed_ast(beside, FILE);
    assert_eq!(
        rule_errors(beside, &diagnostics).len(),
        1,
        "{diagnostics:#?}"
    );
}

/// I-689: a check of an annotated local written only by an assignment
/// keeps its missing path (`?.` tests it, `??` keeps its right operand).
#[test]
fn an_annotated_local_written_only_by_assignment_keeps_its_check() {
    for source in [
        "interface P { x: number }\nfunction f(xs: P[]): boolean { let a: P; a = xs[5]; return a?.x === undefined; }",
        "interface P { x: number }\nfunction f(xs: P[], d: P): number { let a: P; a = xs[5]; return (a ?? d).x; }",
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        assert!(!typed_ast.maybe_missing_locals.is_empty(), "{source}");
        assert!(!typed_ast.widened_missing_reads.is_empty(), "{source}");
    }
}

/// I-690: a widening cast carries its operand's missing value to a check;
/// one that is not checked leaves the read to throw.
#[test]
fn a_widening_cast_carries_the_missing_value_to_its_check() {
    let base = "interface P { x: number }\ninterface Q extends P { y: number }\n";
    for (body, widens) in [
        (
            "function f(xs: Q[]): boolean { return (xs[3] as P) === undefined; }",
            true,
        ),
        (
            "function f(xs: Q[]): boolean { return (xs[3] as P)?.x === undefined; }",
            true,
        ),
        (
            "function f(xs: Q[]): number { return ((xs[3] as P) ?? { x: 4 }).x; }",
            true,
        ),
        (
            "function f(xs: Q[]): number { return (xs[3] as P).x; }",
            false,
        ),
        // A downcast keeps its check: it carries nothing, and its operand
        // throws at its read (row `missing-value`).
        (
            "function f(ps: P[]): boolean { return (ps[3] as Q) === undefined; }",
            false,
        ),
        (
            "function f(ps: P[], d: Q): number { return ((ps[3] as Q) ?? d).y; }",
            false,
        ),
    ] {
        let source = format!("{base}{body}");
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        assert_eq!(
            !typed_ast.widened_missing_reads.is_empty(),
            widens,
            "{source}"
        );
    }
}

/// I-669: a read or a chain TypeScript narrows to `never` by a check of
/// the same reference takes its own check's missing path.
#[test]
fn a_read_narrowed_to_never_at_a_check_takes_its_missing_path() {
    for source in [
        "function f(xs: number[]): number { return xs[0] ?? (xs[0] ?? 1); }",
        "function f(xs: number[]): number { if (xs[0] === undefined && xs[0] === undefined) return 1; return 0; }",
        "interface P { x: number }\nfunction f(xs: P[], i: number): boolean { return xs[i]?.x === undefined && (xs[i]?.x ?? 7) === 7; }",
        "interface P { x: number }\nfunction f(xs: P[], i: number): boolean { const v = xs[i]; return v?.x === undefined && (v?.x ?? 7) === 7; }",
        // A `switch` with a `default` on such a read states the plain
        // read's type (was an internal failure).
        "function f(xs: number[]): number { if (xs[0] === undefined) { switch (xs[0]) { default: return 11; } } return 0; }",
        "function f(xs: number[]): number { if (xs[0] === undefined) { switch (xs[0]) { case undefined: return 13; default: return 130; } } return 0; }",
        "interface P { x: number }\nfunction f(ps: P[]): number { if (ps[0] === undefined) { switch (ps[0]) { default: return 34; } } return 0; }",
        "function f(xs: number[], i: number): number { if (xs[i] === undefined) { switch (xs[i]) { case 1: return 1; default: return 35; } } return 0; }",
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
        assert!(
            typed_ast.widened_missing_reads.len() >= 2
                || !typed_ast.maybe_missing_locals.is_empty(),
            "{source}"
        );
    }
}

/// Many stored places and reads are decided in time linear in the
/// program: each read's walk is shared by the reads of its reference in
/// its function.
#[test]
fn many_stores_and_reads_are_decided_in_linear_time() {
    // (Functions of 200 pairs each: the pin's own limit of a function's
    // control flow, TS2563, is past about 1,000.)
    fn program(n: usize) -> String {
        let mut source = String::from("let G: number | undefined = 0;\n");
        for function in 0..n / 200 {
            writeln!(
                source,
                "function f{function}(xs: number[]): number {{\n  let s = 0;"
            )
            .unwrap();
            for i in 0..200 {
                writeln!(source, "  G = xs[{i}];\n  s += G ?? {i};").unwrap();
            }
            source.push_str("  return s;\n}\n");
        }
        source
    }
    let small = program(500);
    let start = Instant::now();
    accepted(&small);
    let small_time = start.elapsed();
    let large = program(4000);
    let start = Instant::now();
    accepted(&large);
    let large_time = start.elapsed();
    assert!(
        large_time < small_time * 24 + Duration::from_secs(2),
        "{small_time:?} for 500, {large_time:?} for 4000"
    );
}

/// A shorthand member reads the variable, and TypeScript types the member by
/// the read (INT-147).
#[test]
fn a_shorthand_member_reads_the_variable() {
    let program = |last: &str| {
        format!(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number {{ G = xs[5]; const o = {{ G }}; return {last}; }}"
        )
    };
    accepted(&program("o.G ?? 1"));
    assert_eq!(rejected_as_inferred(&program("o.G + 1")), ["o.G"]);
}

/// The reads and the targets around wrappers and other routes: a read in parentheses is the
/// read, a target through `!` stores into the variable of its declared
/// type, a local annotated with a type that has no `undefined` is no
/// holding local, and a chain's `?.` on the place tests it.
#[test]
fn reads_and_targets_through_wrappers_and_other_routes() {
    let g = "let G: number | undefined = 0;\nlet A: number[] | undefined = [];\n";
    for (body, read) in [
        // An annotated local whose type has no `undefined` is a use at `T`.
        (
            "function f(xs: number[]): number { G = xs[5]; const v: number = G; return v; }",
            "G",
        ),
        // A store through `!` is a store into `G`.
        (
            "function f(xs: number[]): number { G! = xs[5]; return G + 1; }",
            "G",
        ),
        (
            "function f(xs: number[]): number { (G)! = xs[5]; return G + 1; }",
            "G",
        ),
        // A cast to `T` is no check.
        (
            "function f(xs: number[]): number { G = xs[5]; return (G as number) + 1; }",
            "G",
        ),
        // A member use, the right operand of `??` at `T`, a branch of `?:`.
        (
            "function f(xs: number[]): string { G = xs[5]; return G.toFixed(); }",
            "G",
        ),
        (
            "function f(xs: number[], h: number | undefined): number { G = xs[5]; return h ?? G; }",
            "G",
        ),
        (
            "function f(xs: number[]): number { G = xs[5]; return xs.length ? G : 2; }",
            "G",
        ),
        (
            "function f(xs: number[]): number { G = xs[5]; return (xs.length ? G : 0) + 1; }",
            "G",
        ),
        (
            "function f(xs: number[]): number { G = xs[5]; return (G satisfies number) + 1; }",
            "G",
        ),
        (
            "function f(xs: number[]): number { G = xs[5]; const v: number = xs.length ? G : 0; return v; }",
            "G",
        ),
        // A `for` loop's initializer of a type with no `undefined`.
        (
            "function f(xs: number[]): number { G = xs[5]; let s = 0; for (let v: number = G; s < 1; ) { s += v; } return s; }",
            "G",
        ),
        // A compound assignment's and an update's target reads it.
        (
            "function f(xs: number[]): number { G = xs[5]; G += 1; return 0; }",
            "G",
        ),
        (
            "function f(xs: number[]): number { G = xs[5]; G++; return 0; }",
            "G",
        ),
        // A store into a local whose type has no `undefined`.
        (
            "function f(xs: number[]): number { G = xs[5]; let n: number = 0; n = G; return n; }",
            "G",
        ),
        // A pattern's source.
        (
            "function f(xss: number[][]): number { A = xss[5]; const [a] = A; return a ?? 0; }",
            "A",
        ),
        // The walk passes an evolving array's mutation and a `finally`.
        (
            "function f(xs: number[]): number { G = xs[5]; const o = []; o.push(1); return G + o.length; }",
            "G",
        ),
        (
            "function f(xs: number[]): number { try { G = xs[5]; } finally { xs.pop(); } return G + 1; }",
            "G",
        ),
    ] {
        let source = format!("{g}{body}");
        assert_eq!(rejected(&source), [read], "{source}");
    }
    for body in [
        "function f(xs: number[]): number { G = xs[5]; return (G) ?? 1; }",
        "function f(xs: number[]): number { G = xs[5]; if ((G)) return 2; const v = (G); return v ?? 3; }",
        "function f(xs: number[]): number { G! = xs[5]; return G ?? 4; }",
        "function f(xss: number[][]): number { A = xss[5]; return A?.length ?? 6; }",
        "function f(xs: number[]): string { G = xs[5]; return G?.toFixed() ?? \"none\"; }",
        "function f(xs: number[]): number { G = xs[5]; const v: number | undefined = G; return v ?? 11; }",
        // A `for` loop's initializer holds it as a statement's does.
        "function f(xs: number[]): number { G = xs[5]; let s = 0; for (let v = G; v !== undefined && s < 1; ) { s++; } return s; }",
        "function f(xs: number[]): string { G = xs[5]; return typeof G; }",
        "function f(xs: number[]): number { G = xs[5]; return G ? 1 : 2; }",
        // A branch of `?:` and a `satisfies` are checked where their value
        // is.
        "function f(xs: number[]): number { G = xs[5]; return (xs.length ? G : 0) ?? 1; }",
        "function f(xs: number[]): number { G = xs[5]; return (xs.length ? 0 : xs.length ? 5 : G) ?? 3; }",
        "function f(xs: number[]): number { G = xs[5]; if (xs.length ? G : 1) return 9; return 4; }",
        "function f(xs: number[]): number { G = xs[5]; return (G satisfies number | undefined) ?? 2; }",
        // A place whose type names `undefined` that TypeScript does not
        // narrow by the value.
        "function f(xs: number[]): number { G = xs[5]; const o: { a?: number } = { a: G }; return o.a ?? 0; }",
        "function f(xs: number[]): number { G = xs[5]; const ys: (number | undefined)[] = [G]; return ys[0] ?? 0; }",
        "function f(xs: number[]): number | undefined { G = xs[5]; const g = (): number | undefined => G; return g(); }",
    ] {
        accepted(&format!("{g}{body}"));
    }
}

/// A branch of `?:` goes where the conditional's value goes: into a local
/// that holds it, a place whose type names `undefined`; into a place at
/// `T`, it is the rule's error.
#[test]
fn a_branch_of_a_conditional_goes_where_its_value_goes() {
    let g = "let G: number | undefined = 0;\n";
    for body in [
        "function f(xs: number[]): number { G = xs[5]; const v = xs.length ? G : 0; return v ?? 1; }",
        "function f(xs: number[]): number { G = xs[5]; const v: number | undefined = xs.length ? G : 0; return v ?? 1; }",
        "function f(xs: number[]): number | undefined { G = xs[5]; return xs.length ? G : 0; }",
    ] {
        accepted(&format!("{g}{body}"));
    }
    assert_eq!(
        rejected(&format!(
            "{g}function f(xs: number[]): number {{ G = xs[5]; return xs.length ? G : 0; }}"
        )),
        ["G"]
    );
}

/// An element is a place TypeScript narrows where `isMatchingReference`
/// matches its key: a literal, a literal-typed constant's name, or a name
/// of a constant, or of a parameter or local never assigned; by another
/// key (a `let` assigned somewhere) it is a place whose type names
/// `undefined`, which takes the value as it is.
#[test]
fn an_element_is_a_place_by_the_keys_typescript_matches() {
    for (body, read) in [
        ("ys[0] = xs[5]; return ys[0] + 1;", "ys[0]"),
        ("const k = 0; ys[k] = xs[5]; return ys[k] + 1;", "ys[k]"),
        ("ys[i] = xs[5]; return ys[i] + 1;", "ys[i]"),
        ("const j = i * 1; ys[j] = xs[5]; return ys[j] + 1;", "ys[j]"),
        ("let j = 1; ys[j] = xs[5]; return ys[j] + 1;", "ys[j]"),
        (
            "const bs = [{ v: 0 as number | undefined }]; bs[i].v = xs[5]; return bs[i].v + 1;",
            "bs[i].v",
        ),
    ] {
        let source = format!(
            "function f(xs: number[], ys: (number | undefined)[], i: number): number {{ {body} }}"
        );
        assert_eq!(rejected(&source), [read], "{source}");
        accepted(&source.replace(" + 1;", " ?? 1;"));
    }
    // A key TypeScript does not match: the store takes the value as
    // `undefined` (a place whose type names it), and the read is no
    // narrowed one.
    accepted(
        "function f(xs: number[], ys: (number | undefined)[]): number { let j = 1; j = 1; ys[j] = xs[5]; return ys[j] ?? 4; }",
    );
}

/// An exported module-level binding is a place as any other (its local
/// symbol has no declaration of its own: the export's).
#[test]
fn an_exported_binding_is_a_place() {
    assert_eq!(
        rejected(
            "export let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G + 1; }"
        ),
        ["G"]
    );
    accepted(
        "export let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return G ?? 76; }",
    );
    accepted(
        "export let G: number | undefined = 0;\nfunction f(xs: number[]): number { G = xs[5]; return 1; }",
    );
}

/// A function's own local that holds a read is one no closure reads, by
/// its symbol: a closure elsewhere that reads another local of its name,
/// or a library's value of its name, leaves it one (I-699); where a
/// closure reads it, it is a place, typed by the read (INT-147).
#[test]
fn a_holding_local_is_one_no_closure_reads_by_its_symbol() {
    let a = "let G: number | undefined = 0;\nconst XS: number[] = [1];\nfunction a(): number { G = XS[5]; let v = G; return v ?? 1; }\n";
    accepted(a);
    accepted(&format!(
        "{a}function b(): number {{ let v = 0; const g = () => v; return g(); }}"
    ));
    accepted(&format!(
        "{a}function b(): number {{ let v = 0; function h(): number {{ return v; }} return h(); }}"
    ));
    accepted(
        "let G: number | undefined = 0;\nconst XS: number[] = [1];\nfunction a(): number { G = XS[5]; let Math = G; return Math ?? 1; }\nfunction b(): number { const g = () => Math.abs(-2); return g(); }",
    );
    let captured = "let G: number | undefined = 0;\nconst XS: number[] = [1];\nfunction a(): number { G = XS[5]; let v = G; const g = () => v; return g() ?? 1; }";
    accepted(captured);
    assert_eq!(
        rejected_as_inferred(&captured.replace("g() ?? 1", "g()")),
        ["return"]
    );
}

/// Many blocks of one function that each declare the same name are
/// grouped by their own variable, in time linear in the program.
#[test]
fn same_named_locals_of_many_blocks_are_grouped_in_linear_time() {
    let time = |n: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nconst XS: number[] = [1];\nfunction s(): void { G = XS[5]; }\nfunction f(fs: (() => number)[]): void {\n",
        );
        for _ in 0..n {
            source
                .push_str("  { const G: number | undefined = 1; fs.push(() => (G ?? 0) + 1); }\n");
        }
        source.push_str("}\n");
        let start = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(diagnostics.is_empty(), "{:#?}", diagnostics.first());
        start.elapsed()
    };
    let small = time(2_000);
    let large = time(8_000);
    assert!(
        large < small * 12 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

/// A literal under a written cast of its own type, whose member or
/// element takes a read that may find no value as `undefined`, is the
/// literal in the cast's place (was an internal failure: the validator
/// rejects a cast of a value of its own type).
#[test]
fn a_literal_under_a_cast_of_its_own_type_holds_the_read() {
    for body in [
        "G = xs[5]; const o = { v: G } as { v: number | undefined }; return o.v ?? 17;",
        "G = xs[5]; const ys = [G] as (number | undefined)[]; return ys[0] ?? 18;",
        "return ({ v: xs[5] } as { v: number | undefined }).v ?? 17;",
        "return ([xs[6]] as (number | undefined)[])[0] ?? 2;",
        "G = xs[5]; return ({ v: G, w: 3 } as { v: number | undefined; w?: number }).v ?? 4;",
    ] {
        accepted(&format!(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number {{ {body} }}"
        ));
    }
}

/// A type query of a place (`typeof G`) reads nothing at run time: no
/// read of the rule; the run-time read beside it still is.
#[test]
fn a_type_query_of_a_place_is_no_read() {
    let program = |body: &str| {
        format!(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number {{ G = xs[5]; {body} }}"
        )
    };
    accepted(&program("let t: typeof G = 1; return t;"));
    accepted(&program(
        "type T = typeof G; const t: T = 2; return t ?? 0;",
    ));
    assert_eq!(
        rejected(&program("let t: typeof G = 1; return t + G;")),
        ["G"]
    );
}

/// A class's `extends` expression is read at run time, though the syntax
/// walk skips types: a place read there is decided.
#[test]
fn a_read_in_a_class_extends_expression_is_decided() {
    let program = |argument: &str| {
        format!(
            "let G: number | undefined = 0;\nconst xs: number[] = [];\nclass A {{}}\nfunction make(n: number): typeof A {{ return A; }}\nG = xs[5];\nclass K extends make({argument}) {{}}\n"
        )
    };
    assert_eq!(rejected(&program("G")), ["G"]);
    let checked = program("G ?? 0");
    assert!(rejected(&checked).is_empty(), "{checked}");
    assert!(refused(&checked).is_empty(), "{checked}");
}

/// An element read by a key of a union of literals (`o[k]`, `k: "a" |
/// "b"`), which TypeScript narrows inside the indexed access with no one
/// member, is decided by the receiver's type indexed by the key's.
#[test]
fn an_element_by_a_key_of_literals_is_decided() {
    let program = |body: &str| {
        format!(
            "const xs: number[] = [];\ninterface O {{ a: number | undefined; b: number | undefined }}\nfunction f(o: O, k: \"a\" | \"b\"): number {{ o[k] = xs[5]; {body} }}"
        )
    };
    assert_eq!(rejected(&program("return o[k] + 1;")), ["o[k]"]);
    assert_eq!(
        rejected(&program("const n: number = o[k]; return n;")),
        ["o[k]"]
    );
    accepted(&program("return o[k] ?? 5;"));
}

/// Many element reads by enum members' keys, each matched by the name
/// TypeScript gives it, are grouped at no cost beyond the checker's: the
/// program with the store takes about the time of the same program with
/// none, whose rule does no work (the checker's own time grows faster
/// than the program here).
#[test]
fn reads_by_enum_member_keys_are_grouped_at_the_checkers_cost() {
    let time = |n: usize, store: &str| {
        let mut source = String::from("enum N {\n");
        for index in 0..n {
            writeln!(source, "  k{index} = \"k{index}\",").unwrap();
        }
        write!(source, "}}\nconst xs: number[] = [];\nconst a: {{ [k: string]: number | undefined }} = {{}};\nfunction f(): number {{\n  let s = 0;\n  a[N.k0] = {store};\n").unwrap();
        for index in 1..n {
            writeln!(source, "  a[N.k{index}] = 1; s = s + a[N.k{index}];").unwrap();
        }
        source.push_str("  return s;\n}\n");
        let start = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(diagnostics.is_empty(), "{:#?}", diagnostics.first());
        start.elapsed()
    };
    let without = time(8_000, "0");
    let with = time(8_000, "xs[5]");
    assert!(
        with < without * 2 + Duration::from_millis(500),
        "{without:?} {with:?}"
    );
}

/// A module-level constant a closure reads is reached through the
/// closure's start (TypeScript narrows a constant there).
#[test]
fn a_closures_read_of_a_module_level_constant_is_reached() {
    let prefix = "const XS: number[] = [];\nconst C: number | undefined = XS[5];\n";
    assert_eq!(
        rejected(&format!("{prefix}const g = (): number => C + 1;")),
        ["C"]
    );
    accepted(&format!("{prefix}const g = (): number => C ?? 1;"));
}

/// A read whose text spans lines is named as the place.
#[test]
fn a_read_over_lines_is_named_as_the_place() {
    let source = "class H { v: number | undefined = 0; }\nfunction f(xs: number[]): number { const h = new H(); h.v = xs[5]; return h\n  .v + 1; }";
    let found = errors(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].1.contains("the place may hold"), "{}", found[0].1);
}

/// A destructuring store (INT-144, I-691, I-705): a pattern's element
/// that may find no value, into each place kind, takes `undefined`; a
/// checked read after it is accepted, a read at `T` is the rule's error.
#[test]
fn a_patterns_element_into_each_place_kind_is_a_store() {
    let prefix = "let G: number | undefined = 0;\nclass H { v: number | undefined = 0; }\n";
    for (parameters, store, read) in [
        ("xs: number[]", "[G] = xs;", "G"),
        ("r: Record<string, number>", "({ k: G } = r);", "G"),
        ("xs: number[], p: number | undefined", "[p] = xs;", "p"),
        ("xs: number[], h: H", "[h.v] = xs;", "h.v"),
        (
            "xs: number[], a: (number | undefined)[]",
            "[a[0]] = xs;",
            "a[0]",
        ),
        (
            "xs: number[]",
            "let c: number | undefined = 0; const g = () => c; [c] = xs;",
            "c",
        ),
        ("xss: number[][]", "[[G]] = xss;", "G"),
        ("xss: Record<string, number>[]", "[{ k: G }] = xss;", "G"),
        ("xs: number[]", "[, G] = xs;", "G"),
        (
            "o: { G?: number }, xs: number[]",
            "({ G = xs[5] } = o);",
            "G",
        ),
        ("r: Record<string, number>", "({ G } = r);", "G"),
        ("o: { a: number[] }", "({ a: [G] } = o);", "G"),
        (
            "u: { a: number } | Record<string, number>",
            "({ a: G } = u);",
            "G",
        ),
        // A nested pattern under a default, of the read or the default.
        (
            "o: { a?: number[] }, xs: number[]",
            "({ a: [G] = xs } = o);",
            "G",
        ),
        (
            "a: (number[] | undefined)[], xs: number[]",
            "[[G] = xs] = a;",
            "G",
        ),
    ] {
        let function =
            |body: &str| format!("{prefix}function f({parameters}): number {{ {store} {body} }}");
        accepted(&function(&format!("return {read} ?? 1;")));
        assert_eq!(
            rejected(&function(&format!("return {read} + 1;"))),
            [read],
            "{store}"
        );
    }
    // A `for…of` head's pattern, of the iterated type.
    for (parameter, head) in [
        ("number[][]", "[G]"),
        ("Record<string, number>[]", "{ k: G }"),
        ("number[][][]", "[[G]]"),
    ] {
        let function = |body: &str| {
            format!(
                "{prefix}function f(vs: {parameter}): number {{ for ({head} of vs) {{ {body} }} return 0; }}"
            )
        };
        accepted(&function("return G ?? 1;"));
        assert_eq!(rejected(&function("return G + 1;")), ["G"], "{head}");
    }
    // An element present by its type, one with a default, a pattern's
    // rest, a union whose members all have the property, and a nested
    // pattern's element present in the read and the default: no store.
    for (parameters, store) in [
        ("t: [number, number]", "[G] = t;"),
        ("xs: number[]", "[G = 13] = xs;"),
        (
            "o: { a: number } | { a: number; b: string }",
            "({ a: G } = o);",
        ),
        // (A nested pattern under a default whose values, the read's and
        // the default's, are both tuples with the element.)
        (
            "ts: ([number] | undefined)[], t: [number]",
            "[[G] = t] = ts;",
        ),
    ] {
        accepted(&format!(
            "{prefix}function f({parameters}): number {{ {store} return G + 1; }}"
        ));
    }
    // A computed key's element, and a nested pattern's under one
    // (TypeScript narrows nothing by them: the store's check only).
    accepted(&format!(
        "{prefix}function f(r: Record<string, number>, k: string): number {{ ({{ [k]: G }} = r); return G ?? 1; }}"
    ));
    accepted(&format!(
        "{prefix}function f(r: Record<string, number[]>, k: string): number {{ ({{ [k]: [G] }} = r); return G ?? 1; }}"
    ));
    // A pattern's rest is no element that may miss.
    accepted(
        "let L: number[] | undefined = [];\nfunction f(xs: number[]): number { const [...r] = xs; L = r; return L.length; }",
    );
    // A place whose type has no `undefined` is no place of the rule: the
    // store throws (row `missing-value`), no error of the rule.
    assert!(
        rejected("let N = 0;\nfunction f(xs: number[]): number { [N] = xs; return N; }").is_empty()
    );
    // A pattern declaring locals takes nothing into a place.
    accepted(&format!(
        "{prefix}function f(xs: number[]): number {{ const [a] = xs; return a ?? 1; }}"
    ));
}

/// A binding element is its declarator's or its parameter's kind of place
/// (I-698): a parameter's, a module-level declarator's and a captured
/// local's are places; a function's own local's holds the read itself.
#[test]
fn a_binding_element_is_its_declarations_kind_of_place() {
    let o = "const O: { a?: number } = {};\n";
    for (declaration, read) in [
        (
            "function f({ a }: { a?: number }, xs: number[]): number { a = xs[5]; return a@; }",
            "a",
        ),
        (
            "let { a } = O;\nfunction f(xs: number[]): number { a = xs[5]; return a@; }",
            "a",
        ),
        (
            "function f(xs: number[]): number { let { a } = O; const g = () => a; a = xs[5]; return a@; }",
            "a",
        ),
    ] {
        accepted(&format!("{o}{}", declaration.replace('@', " ?? 4")));
        assert_eq!(
            rejected(&format!("{o}{}", declaration.replace('@', " + 1"))),
            [read],
            "{declaration}"
        );
    }
    // A function's own local holds it: no error of the rule.
    let local = "function f(xs: number[]): number { let { a } = O; a = xs[5]; return a + 1; }";
    assert!(rejected(&format!("{o}{local}")).is_empty());
    // A default written as a literal holding the read (the parameter is
    // written with a type naming `undefined`).
    accepted(
        "function f(xs: number[], { a }: { a: number | undefined } = { a: xs[5] }): number { return a ?? 111; }",
    );
}

/// A parameter's default is a store whatever types the parameter: its
/// written type or its contextual one (I-707).
#[test]
fn a_contextually_typed_parameters_default_is_a_store() {
    let arr = "const arr: number[] = [1];\n";
    accepted(&format!(
        "{arr}const g: (p?: number) => number = (p = arr[5]) => p ?? 2;"
    ));
    accepted(&format!(
        "{arr}function h(cb: (p?: number) => number): number {{ return cb(); }}\nconst n = h((p = arr[5]) => (p === undefined ? 4 : p));"
    ));
    assert_eq!(
        rejected(&format!(
            "{arr}const g: (p?: number) => number = (p = arr[5]) => p + 1;"
        )),
        ["p"]
    );
}

/// The uses that discard the value, test it or read no value (I-692,
/// I-702): a statement, `void`, `delete`'s operand, `instanceof`'s left
/// operand, `!` (which throws at run time, O-42), a cast to `unknown`
/// (I-695); and the carriers whose value goes to a check (I-696,
/// I-701): `||`'s and `??`'s right operand, `&&`'s operands, an effect
/// before a value, a conditional's branch, `satisfies`, a widening cast.
#[test]
fn discarding_testing_and_carrying_uses_accept_the_read() {
    let prefix = "let G: number | undefined = 0;\nclass K { v: number = 7; }\nlet O: K | undefined = new K();\nfunction effect(): number { return 1; }\nfunction f(xs: number[], ks: K[], c: boolean, o: { a?: number }): number {\n  G = xs[5]; O = ks[5]; o.a = xs[6];\n  ";
    let function = |body: &str| format!("{prefix}{body}\n}}");
    for body in [
        "G; return 1;",
        "void G; return 1;",
        "delete o.a; return 1;",
        "return O instanceof K ? O.v : 70;",
        "return G! ?? 18;",
        "return G!;",
        "return (G as unknown) === undefined ? 1 : 2;",
        "return (G || G) ?? 20;",
        "const r = (c && G) ?? 19; return r === false ? 0 : r;",
        "return (G && 1) ?? 19;",
        "return (effect(), G) ?? 21;",
        "return (c ? G : 1) ?? 6;",
        "return (G satisfies number | undefined) ?? 6;",
        "const r = (G as number | string) ?? 1; return typeof r === \"number\" ? r : 0;",
        "let H: number | undefined = 0; return (H ?? G) ?? 1;",
        "G = xs[5] || 1; return G + 1;",
    ] {
        accepted(&function(body));
    }
    for (body, read) in [
        ("return O.v;", "O"),
        ("return (G as number) + 1;", "G"),
        ("return (G && 1) + 2;", "G"),
        ("return (5 || G) + 1;", "G"),
        ("return (effect(), G) + 1;", "G"),
        ("return (c ? G : 1) + 1;", "G"),
        ("let H: number | undefined = 0; return (H ?? G) + 1;", "G"),
    ] {
        assert_eq!(rejected(&function(body)), [read], "{body}");
    }
    // `instanceof`'s right operand is no check; a cast to `any` is one
    // (the lowering refuses `any` itself, STC0025, not the rule).
    assert_eq!(
        rejected(
            "class K { v: number = 7; }\nlet C: typeof K | undefined = K;\nfunction f(cs: (typeof K)[], o: object): boolean { C = cs[5]; return o instanceof C; }"
        ),
        ["C"]
    );
    assert!(rejected(&function("return (G as any) + 1;")).is_empty());
}

/// A store reaches the reads past a `finally` block only by its normal
/// completion's paths, as `getTypeAtFlowReduceLabel` walks them (I-700):
/// a store the `try` overwrites on every normal path is not reached; a
/// read in the `finally` block itself is, from the `try`'s exceptions.
#[test]
fn a_finally_blocks_normal_completion_reaches_only_its_normal_paths() {
    let prefix = "let G: number | undefined = 0;\nconst XS: number[] = [1];\n";
    for body in [
        "G = XS[5]; try { G = 1; } finally { XS.length; } return G + 1;",
        "G = XS[5]; try { G = 1; } catch { G = 2; } finally { XS.length; } return G + 1;",
        "G = XS[5]; try { if (XS.length > 3) { return 9; } G = 1; } finally { XS.length; } return G + 1;",
        "G = XS[5]; try { try { G = 1; } finally { XS.length; } } finally { XS.length; } return G + 1;",
        "G = 1; for (let i = 0; i < 2; i++) { G = XS[5]; try { G = 1; } finally { XS.length; } } return G + 1;",
    ] {
        accepted(&format!("{prefix}function f(): number {{ {body} }}"));
    }
    for body in [
        "G = 1; try { if (XS.length > 3) { throw new Error(\"x\"); } G = XS[5]; } finally { XS.length; } return G + 1;",
        "G = XS[5]; let n = 0; try { G = 1; } finally { n = G + 1; } return n;",
        "G = 1; try { try { G = XS[5]; } finally { XS.length; } } finally { XS.length; } return G + 1;",
        // A label inside the `finally` block, below its reduce label, is no
        // target of it.
        "G = 1; try { G = 2; } finally { G = XS[5]; if (XS.length > 2) { XS.length; } } return G + 1;",
    ] {
        assert_eq!(
            rejected(&format!("{prefix}function f(): number {{ {body} }}")),
            ["G"],
            "{body}"
        );
    }
}

/// A function's own local holding a read before the store (I-694), and a
/// store's value through `||` and `&&` (I-696): the read into the place.
#[test]
fn a_holding_local_and_logical_operands_carry_the_read_to_the_store() {
    let prefix = "let G: number | undefined = 0;\nfunction f(xs: number[], xss: number[][], c: boolean, ok: true): number {\n  ";
    for store in [
        "const v = xs[5]; G = v;",
        "const [v] = xs; G = v;",
        "const [[w]] = xss; G = w;",
        "G = (c && xs[5]) || xs[7];",
        "G = ok && xs[5];",
    ] {
        accepted(&format!("{prefix}{store} return G ?? 4;\n}}"));
        assert_eq!(
            rejected(&format!("{prefix}{store} return G + 1;\n}}")),
            ["G"],
            "{store}"
        );
    }
    // A tuple's element, and a local of a present value: no store.
    accepted(&format!(
        "{prefix}const t: [number] = [1]; const [v] = t; G = v; return G + 1;\n}}"
    ));
    accepted(&format!(
        "{prefix}const v = xs.length; G = v; return G + 1;\n}}"
    ));
}

/// Many destructuring stores, patterns nested deep, and `finally` blocks
/// in a row and nested, are decided in time linear in the program (each
/// pattern noted once, each flow node walked once per stack of reduce
/// labels it is below).
#[test]
fn patterns_and_finally_blocks_are_decided_in_linear_time() {
    fn program(n: usize) -> String {
        let mut source =
            String::from("let G: number | undefined = 0;\nconst XS: number[] = [1];\n");
        for function in 0..n / 100 {
            writeln!(
                source,
                "function f{function}(xs: number[], r: Record<string, number>): number {{\n  let s = 0;"
            )
            .unwrap();
            for i in 0..100 {
                let store = match i % 4 {
                    0 => "[G] = xs;".to_string(),
                    1 => format!("({{ k{i}: G }} = r);"),
                    2 => "try { G = xs[1]; } finally { XS.length; }".to_string(),
                    _ => format!(
                        "{}G{} = {}xs{};",
                        "[".repeat(8),
                        "]".repeat(8),
                        "[".repeat(7),
                        "]".repeat(7)
                    ),
                };
                writeln!(source, "  {store}\n  s += G ?? {i};").unwrap();
            }
            source.push_str("  return s;\n}\n");
        }
        source
    }
    let small = program(400);
    let start = Instant::now();
    accepted(&small);
    let small_time = start.elapsed();
    let large = program(3200);
    let start = Instant::now();
    accepted(&large);
    let large_time = start.elapsed();
    assert!(
        large_time < small_time * 24 + Duration::from_secs(2),
        "{small_time:?} for 400, {large_time:?} for 3200"
    );
    // `finally` blocks nested deep around a store, read after them.
    let nested = |depth: usize| {
        format!(
            "let G: number | undefined = 0;\nconst XS: number[] = [1];\nfunction f(): number {{ G = XS[5]; {} G = 1; {} return G + 1; }}",
            "try { ".repeat(depth),
            "} finally { XS.length; } ".repeat(depth)
        )
    };
    let start = Instant::now();
    accepted(&nested(25));
    let small_time = start.elapsed();
    let start = Instant::now();
    accepted(&nested(200));
    let large_time = start.elapsed();
    assert!(
        large_time < small_time * 64 + Duration::from_secs(2),
        "{small_time:?} for 25, {large_time:?} for 200"
    );
}

/// A comma's operand is decided where its value goes (I-692, I-701): its
/// left operand goes nowhere, its right one where the comma's value goes.
/// (The pin reports a left operand with no effect, TS2695: no error of
/// the rule joins it.)
#[test]
fn a_comma_operand_is_decided_where_its_value_goes() {
    let prefix =
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number {\n  G = xs[5];\n  ";
    for body in ["return (0, G) ?? 1;", "return (G, 0);"] {
        let source = format!("{prefix}{body}\n}}");
        assert!(rejected(&source).is_empty(), "{source}");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .starts_with("Left side of comma operator")),
            "{diagnostics:?}"
        );
    }
    assert_eq!(rejected(&format!("{prefix}return (0, G) + 1;\n}}")), ["G"]);
    // (A left operand of an effect, which the pin takes as no error: its
    // value is discarded, `is_discarded`, and the store is accepted.)
    let prefix = "let G: number | undefined = 0;\nfunction effect(): number { return 1; }\nfunction f(xs: number[], c: boolean): number {\n  G = xs[5];\n  ";
    for body in [
        "((effect(), G), 0); return 1;",
        "(c ? G : effect(), 0); return 2;",
        "const r = ((effect(), G), 3); return r;",
    ] {
        accepted(&format!("{prefix}{body}\n}}"));
    }
}

/// Every carrier the rule climbs (`value_use`: a conditional's branch, a
/// comma's result, `??`'s and `||`'s right operand, `&&`'s operands, a
/// widening cast) into every consumer that discards, tests or asserts the
/// value: what the rule accepts, the post-pass decides, so no program
/// fails inside the lowering (INT-144's review, round 1); the guard idioms
/// `O && O.v;` and `O && (O.v = 2);` are accepted.
#[test]
fn every_carrier_into_each_consumer_is_decided_by_both_passes() {
    let prefix = "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nclass K { v: number = 7; }\nlet O: K | undefined = new K();\nfunction effect(): number { return 1; }\ntype P = number | string | K | undefined;\nfunction take(v: P): number { return v === undefined ? 1 : 2; }\nclass T { n = 1; constructor(v: P) {} }\nfunction f(xs: number[], ks: K[], c: boolean, s: string, h: number | undefined, u: unknown, w: void, hd: { v: P }[], i: number): number {\n  G = xs[5]; O = ks[5];\n  ";
    // (With carriers whose other operand's type has room for `undefined`:
    // `number | undefined`, `unknown`, `void`; and `satisfies` under a
    // widening cast, I-702.)
    let carriers = [
        "G",
        "(c ? G : 0)",
        "(effect(), G)",
        "(G && 1)",
        "(H ?? G)",
        "(H || G)",
        "(G as number | string)",
        "(<number | string>G)",
        "(c ? (G as number | string) : 1)",
        "(G && h)",
        "(u && G)",
        "(c ? G : u)",
        "(c ? w : G)",
        "(effect(), c ? G : u)",
        "(G satisfies number)",
        "((G satisfies number) as number | string)",
        "(c ? G : G)",
        "(effect(), (effect(), G))",
        "(G ?? G)",
    ];
    let consumers = [
        "{v}; return 1;",
        "void {v}; return 1;",
        "{v} && s; return 1;",
        "c ? {v} : 0; return 1;",
        "({v}, effect()); return 1;",
        "{v}!; return 1;",
        "return ({v})! as number;",
        "return ({v} as unknown) === undefined ? 1 : 2;",
        "return typeof {v} === \"number\" ? 1 : 2;",
        "return ({v}) ?? 1;",
        "return ({v}) === undefined ? 1 : 2;",
        "switch ({v}) { default: return 1; }",
        "if ({v}) { return 1; } return 2;",
        // (Into a place whose type names `undefined`, which the post-pass
        // absorbs the carrier into: an argument, a constructor's, a
        // contextual literal's member and element, a member TypeScript
        // narrows nothing of, a `satisfies` literal's member.)
        "return take({v});",
        "return new T({v}).n;",
        "const o: { a?: P } = { a: {v} }; return o.a === undefined ? 1 : 2;",
        "const a: P[] = [{v}]; return a.length;",
        "hd[i + 0].v = {v}; return 1;",
        "const o = { a: {v} } satisfies { a?: P }; return o.a === undefined ? 1 : 2;",
        // (Where TypeScript takes the value as `T | undefined`, INT-145: a
        // template, a string's `+` and `+=`, a store into another place
        // and its read, an auto-typed `let`, an annotated local, a `case`
        // label; and each under a check that narrows the place to `never`.)
        "return `${{v}}`.length;",
        "return (s + {v}).length;",
        "let t = s; t += {v}; return t.length;",
        "H = {v}; return H ?? 1;",
        "H = {v}; return H + 1;",
        "let x; x = {v}; return x ?? 1;",
        "const x: P = {v}; return x === undefined ? 1 : 2;",
        "switch (u) { case {v}: return 1; default: return 2; }",
        "if (G === undefined) { return take({v}); } return 2;",
        "if (G === undefined) { H = {v}; return H ?? 1; } return 2;",
        "if (G === undefined) { switch ({v}) { case undefined: return 1; } } return 2;",
    ];
    for carrier in carriers {
        for consumer in consumers {
            let source = format!("{prefix}{}\n}}", consumer.replace("{v}", carrier));
            let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
            assert!(
                diagnostics
                    .iter()
                    .all(|diagnostic| !diagnostic.message.contains("internal compiler failure")),
                "{source}\n{diagnostics:#?}"
            );
        }
    }
    for body in [
        "O && O.v; return 1;",
        "O && (O.v = 2); return 1;",
        "G && s; return 1;",
        "(G as number | string); return 1;",
        "let v: number | undefined = (c ? G : 1)!; return v ?? 1;",
        "return (G && 1)!;",
        "const r = G && h; return r ?? 2;",
        "return (c ? G : u) === undefined ? 1 : 2;",
        "return typeof (G && u) === \"undefined\" ? 1 : 2;",
        "const r = ((G satisfies number) as number | string) ?? 1; return r === 1 ? 1 : 0;",
        "(G satisfies number) as number | string; return 1;",
        "return take((G && 1));",
        "return take((H || G));",
        "return take((G as number | string));",
        "return new T((G && 1)).n;",
        "const o: { a?: P } = { a: (G && 1) }; return o.a === undefined ? 1 : 2;",
        "const a: P[] = [(G as number | string)]; return a.length;",
        "hd[i + 0].v = (G && 1); return 1;",
    ] {
        accepted(&format!("{prefix}{body}\n}}"));
    }
}

/// A function's own local that may hold a read that may find no value is
/// followed by its flow to a store of it (I-694): a check of it on the
/// way (`=== undefined`, `??=`), or another value stored into it, decides
/// it present, and the store is no store of the rule; with no check on
/// some path, the store is one.
#[test]
fn a_holding_local_checked_or_overwritten_before_a_store_is_present() {
    let prefix = "let G: number | undefined = 0;\nclass Acc { total: number | undefined = 0; }\n";
    for body in [
        "const v = xs[5]; if (v === undefined) { return 0; } G = v; return G + 1;",
        "const v = xs[5]; if (v === undefined) { return 0; } a.total = v; return a.total + 1;",
        "const v = xs[5]; if (v === undefined) { return 0; } p = v; return p + 1;",
        "const [v] = xs; if (v === undefined) { return 0; } G = v; return G + 1;",
        "let v = xs[5]; v ??= 0; G = v; return G + 1;",
        "let v = xs[5]; v = 3; G = v; return G + 1;",
        "let [v] = xs; v = 3; G = v; return G + 1;",
        "const v = xs[5]; if (typeof v !== \"number\") { return 0; } G = v; return G + 1;",
    ] {
        accepted(&format!(
            "{prefix}function f(xs: number[], a: Acc, p: number | undefined): number {{ {body} }}"
        ));
    }
    for (body, read) in [
        ("const v = xs[5]; G = v; return G + 1;", "G"),
        (
            "const v = xs[5]; if (c) { if (v === undefined) { return 0; } } G = v; return G + 1;",
            "G",
        ),
        ("let v = xs[1]; v = xs[5]; G = v; return G + 1;", "G"),
        (
            "const [v] = xs; a.total = v; return a.total + 1;",
            "a.total",
        ),
        (
            "let v = 0; if (c) { v = 1; } const w: number = v; G = w; return G + 1;",
            "",
        ),
    ] {
        let source =
            format!("{prefix}function f(xs: number[], a: Acc, c: boolean): number {{ {body} }}");
        if read.is_empty() {
            accepted(&source);
        } else {
            assert_eq!(rejected(&source), [read], "{body}");
        }
    }
}

/// Each kind of store into a function's own local the rule's walk of it
/// takes (I-694, D-806), a positive (the store reaches the read stored
/// into `G`: the rule's error at `G`'s read at `T`) and a negative (no
/// value that may miss reaches it: accepted) each: a binding element's
/// default, a shorthand member's default, a pattern's element with no
/// default, a `&&=` (which keeps the value before it); a local whose
/// value is another local checked before it; past the walks' depth (a
/// chain of nine locals), in a local's own walk (`v = v`) and inside its
/// own declaration (a sibling element's default, which the binder's flow
/// reads before the pattern's assignments), a binding element is decided
/// by its values, its default's among them; a `for`'s
/// expression initializer and incrementor, which discard their values.
#[test]
fn each_store_into_a_holding_local_is_decided_by_its_flow() {
    let prefix = "let G: number | undefined = 0;\nfunction f(xs: number[], ys: number[], t: [number], o: { v?: number }, o2: { v?: number; w?: number }): number { ";
    let chain = |default: &str| {
        let mut body = format!("const {{ v: v0 = {default} }} = o; ");
        for i in 1..=9 {
            write!(body, "const v{i} = v{}; ", i - 1).unwrap();
        }
        body + "G = v9; return G + 1;"
    };
    for (rejected_body, accepted_body) in [
        (
            "const { v = xs[5] } = o; G = v; return G + 1;",
            "const { v = xs[5] } = o; if (v === undefined) { return 0; } G = v; return G + 1;",
        ),
        (
            "let v = xs[5]; ({ v = xs[6] } = o); G = v; return G + 1;",
            "let v = xs[5]; ({ v = 1 } = o); G = v; return G + 1;",
        ),
        (
            "let v = xs[5]; [v] = ys; G = v; return G + 1;",
            "let v = xs[5]; [v] = t; G = v; return G + 1;",
        ),
        (
            "let v = xs[5]; v &&= 1; G = v; return G + 1;",
            "let v = xs[5]; v ||= 1; G = v; return G + 1;",
        ),
        (
            "const v = xs[5]; const w = v; G = w; return G + 1;",
            "const v = xs[5]; if (v === undefined) { return 0; } const w = v; G = w; return G + 1;",
        ),
        (&chain("xs[5]"), &chain("1")),
        (
            "let { v = xs[5] } = o; v = v; G = v; return G + 1;",
            "let { v = 1 } = o; v = v; G = v; return G + 1;",
        ),
        (
            "const { v = xs[5], w = v } = o2; G = w; return G + 1;",
            "const { v = 1, w = v } = o2; G = w; return G + 1;",
        ),
        (
            "const [v = xs[5], w = v] = ys; G = w; return G + 1;",
            "const [v = 1, w = v] = ys; G = w; return G + 1;",
        ),
        (
            "const [v, w = v] = ys; G = w; return G + 1;",
            "const [v, w = v] = t; G = w; return G + 1;",
        ),
    ] {
        assert_eq!(
            rejected(&format!("{prefix}{rejected_body} }}")),
            ["G"],
            "{rejected_body}"
        );
        accepted(&format!("{prefix}{accepted_body} }}"));
    }
    accepted(&format!(
        "{prefix}G = xs[5]; for (let i = 0; i < 1; G) {{ i++; }} return 1; }}"
    ));
    accepted(&format!(
        "{prefix}G = xs[5]; let i = 0; for (G; i < 1; i++) {{}} return 1; }}"
    ));
}

/// The walks of a function's own locals run only where a store's value
/// reads one, each on a budget of its own: a function of thousands of
/// locals that may hold a read that may find no value, and no store of
/// the rule, or with stores of reads beside them, lowers (the walks of
/// every local beforehand took the place walks' budget: a limit failure).
#[test]
fn many_holding_locals_take_no_walk_unless_a_store_reads_them() {
    let locals = |n: usize, stores: bool| {
        let mut source = String::from(
            "let S: number | undefined = 0;\nfunction take(n: number): void {}\nfunction f(xs: number[]): number {\n  let s = 0;\n",
        );
        for i in 0..n {
            writeln!(source, "  const a{i} = xs[{i}];").unwrap();
        }
        for i in 0..n {
            writeln!(source, "  take(a{i} ?? 0);").unwrap();
            if stores {
                writeln!(source, "  S = xs[{i}]; s += S ?? 0;").unwrap();
            }
        }
        source.push_str("  return s;\n}\n");
        source
    };
    accepted(&locals(2600, false));
    accepted(&locals(1600, true));
}

/// The local walks nest at most 1,024 deep (a store's value asks of the
/// locals it reads, each walk of a store's local's reads; I-717 measured
/// the stack each takes): a chain of copies of a checked local is
/// followed to the check through 1,023 copies (1,024 locals walked), and
/// past them decided by the first local's values (D-806's fail-safe: the
/// rule's error); a chain of thousands lowers, with no recursion past the
/// bound.
#[test]
fn the_local_walks_nest_at_most_1024_deep() {
    let chain = |copies: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number {\n  const a0 = xs[5];\n  if (a0 === undefined) { return 0; }\n",
        );
        for i in 1..=copies {
            writeln!(source, "  const a{i} = a{};", i - 1).unwrap();
        }
        writeln!(source, "  G = a{copies};\n  return G + 1;\n}}").unwrap();
        source
    };
    accepted(&chain(7));
    accepted(&chain(1023));
    assert_eq!(rejected(&chain(1024)), ["G"]);
    assert_eq!(rejected(&chain(3000)), ["G"]);
}

/// One walk of a holding local answers each of its reads (the walk's
/// memo, `local_read_reached`): two stores of the same checked local are
/// both present (the second asked after the walk ran, which a fresh walk
/// could not take: decided by the values, the rule's error), and a store
/// before the check is the rule's error while one after it is not.
#[test]
fn one_walk_of_a_holding_local_answers_each_of_its_reads() {
    let prefix = "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nfunction f(xs: number[]): number { ";
    accepted(&format!(
        "{prefix}const v = xs[5]; if (v === undefined) {{ return 0; }} G = v; H = v; return G + H; }}"
    ));
    assert_eq!(
        rejected(&format!(
            "{prefix}const v = xs[5]; G = v; if (v === undefined) {{ return 0; }} H = v; return G + H; }}"
        )),
        ["G"]
    );
}

/// A nested pattern under a default takes apart the read's value with the
/// default's (the outer pattern's source, kept over the inner `=`'s own):
/// where the read may find no value and the default is a tuple, the
/// nested element is a store (of the read's element that may miss).
#[test]
fn a_nested_patterns_source_under_a_default_is_the_reads_with_the_defaults() {
    let prefix = "let G: number | undefined = 0;\n";
    for (parameters, store) in [
        ("a: (number[] | undefined)[], t: [number]", "[[G] = t] = a;"),
        ("o: { a?: number[] }, t: [number]", "({ a: [G] = t } = o);"),
    ] {
        let function =
            |body: &str| format!("{prefix}function f({parameters}): number {{ {store} {body} }}");
        accepted(&function("return G ?? 1;"));
        assert_eq!(rejected(&function("return G + 1;")), ["G"], "{store}");
    }
}

/// A shorthand member's default in a pattern nested under a rest is a
/// store of the rule by its value, as in any pattern (I-718): its read at
/// `T` after the store is the rule's error, its check accepted.
#[test]
fn a_shorthand_default_under_a_rest_is_a_store() {
    let prefix = "let G: number | undefined = 0;\nfunction f(os: { G?: number }[], xs: number[]): number { [...[{ G = xs[5] }]] = os; ";
    assert_eq!(rejected(&format!("{prefix}return G + 1; }}")), ["G"]);
    assert_eq!(
        rejected(&format!("{prefix}const n: number = G; return n; }}")),
        ["G"]
    );
    accepted(&format!("{prefix}return G ?? 9; }}"));
}

/// A stored read on `&&`'s left that the lowering steps through
/// (`sole_left_operand`, an `&&` of its left operand's type) is the
/// lowered read's, decided where its value goes (`stepped_read`): a check
/// after it is accepted.
#[test]
fn a_stored_read_on_ands_left_of_its_own_type_is_the_lowered_reads() {
    let prefix = "let Z: 0 | undefined = 0;\nfunction f(zs: 0[]): number { Z = zs[5]; ";
    accepted(&format!("{prefix}return (Z && 1) ?? 5; }}"));
    accepted(&format!(
        "{prefix}const r = Z && 1; return r === undefined ? 1 : 2; }}"
    ));
}

/// A program's own read on `&&`'s left is a value the `&&` may be (D-803,
/// `value_sources`): stored into a place, it is a store of the rule.
#[test]
fn a_reads_value_on_ands_left_is_a_store() {
    let prefix = "let G: number | undefined = 0;\nfunction f(xs: number[]): number { ";
    assert_eq!(
        rejected(&format!("{prefix}G = xs[5] && 1; return G + 1; }}")),
        ["G"]
    );
    accepted(&format!("{prefix}G = xs[5] && 1; return G ?? 2; }}"));
}

/// A binding element of a place (a module-level or a captured local,
/// I-698) whose read may find no value is a store of the rule at its
/// declaration: a read of it at `T` is the rule's error, a checked one
/// accepted. (The patterns' types are read-only: a mutable one relates
/// the value's elements invariantly, rows `index-variance`, O-47, and
/// `array-invariance`, O-20, PRF-020.)
#[test]
fn a_binding_element_of_a_place_is_a_store() {
    let module = "const R: Record<string, number> = {};\nconst XS: number[] = [];\n";
    for declaration in [
        "let { k: a }: Readonly<Record<string, number | undefined>> = R;",
        "let [a]: readonly (number | undefined)[] = XS;",
    ] {
        assert_eq!(
            rejected(&format!("{module}{declaration}\nconst n: number = a;\n")),
            ["a"],
            "{declaration}"
        );
        accepted(&format!(
            "{module}{declaration}\nconst n: number = a ?? 7;\n"
        ));
    }
    let captured = |use_: &str| {
        format!(
            "function f(r: Record<string, number>): number {{ let {{ k: a }}: Readonly<Record<string, number | undefined>> = r; const g = (): number | undefined => a; {use_} }}"
        )
    };
    assert_eq!(
        rejected(&captured("const n: number = a; return n + (g() ?? 0);")),
        ["a"]
    );
    accepted(&captured(
        "const n: number = a ?? 7; return n + (g() ?? 0);",
    ));
}

/// A pattern's key of a lone surrogate is the name its member is declared
/// by (`element_may_miss` reads the name as the checker's own encoding,
/// `port_text`): a member declared by it is present, no store; the same
/// key read through an index signature may find no value, a store; in an
/// assignment pattern and a declarator's.
#[test]
fn a_lone_surrogate_key_names_its_member() {
    let prefix = "let G: number | undefined = 0;\n";
    for (member, store) in [
        ("{ \"\\ud800\": number }", false),
        ("Record<string, number>", true),
    ] {
        for body in [
            "({ \"\\ud800\": G } = o); return G + 1;",
            "const { \"\\ud800\": a } = o; G = a; return G + 1;",
        ] {
            let source = format!("{prefix}function f(o: {member}): number {{ {body} }}");
            if store {
                assert_eq!(rejected(&source), ["G"], "{source}");
            } else {
                accepted(&source);
            }
        }
    }
}

/// A value that reads a local that is no function's own (a module-level
/// binding, a parameter's pattern's element) is no holding local's: such a
/// local's missing value throws at its binding (its type has no
/// `undefined`), so the store of it is no stored read; a function's own
/// local, the same pattern, holds the read and the store is one.
#[test]
fn a_store_of_a_local_no_function_holds_is_no_stored_read() {
    for source in [
        "let G: number | undefined = 0;\nconst XS: number[] = [];\nconst [b] = XS;\nfunction f(): number { G = b; return G + 1; }",
        "let G: number | undefined = 0;\nfunction f(xs: number[], { a = xs[5] }: { a?: number }): number { G = a; return G + 1; }",
        "let G: number | undefined = 0;\nconst XS: number[] = [];\nconst O: { a?: number } = {};\nlet { a = XS[5] } = O;\nfunction f(): number { G = a; return G + 1; }",
    ] {
        accepted(source);
    }
    assert_eq!(
        rejected(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number { const [b] = xs; G = b; return G + 1; }"
        ),
        ["G"]
    );
}

/// Patterns of error programs lower with the pin's errors alone: a nested
/// pattern of a property the source has not (TS2339, no type to take
/// apart), a shorthand member that names no binding (TS18004, no symbol)
/// beside stores of the rule.
#[test]
fn patterns_of_error_programs_lower_with_the_pins_errors_alone() {
    for (source, error) in [
        (
            "let G: number | undefined = 0;\nfunction f(o: { a: number[] }): number { ({ b: [G] } = o); return G + 1; }",
            "Property 'b' does not exist",
        ),
        (
            "let G: number | undefined = 0;\nfunction f(o: { zz?: number }, xs: number[]): number { let q: number | undefined = 0; ({ zz = xs[5], q } = o); G = q; return G ?? 1; }",
            "No value exists in scope for the shorthand property 'zz'",
        ),
        (
            "let G: number | undefined = 0;\nfunction f(o: { zz?: number; q?: number }, xs: number[]): number { let q: number | undefined = 0; ({ zz, q } = o); G = q; return G ?? xs[0]; }",
            "No value exists in scope for the shorthand property 'zz'",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(error)),
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| !diagnostic.message.contains("internal compiler failure")),
            "{source}\n{diagnostics:#?}"
        );
    }
}

/// Only an `=`'s left operand is a destructuring pattern
/// (`note_pattern`): an array literal under another operator (`[p] +
/// ""`) stores nothing into its element, so a read of the parameter is no
/// stored read's; the same literal under `=` is a store.
/// A shorthand member's default in a literal that is no pattern (the
/// pin's TS1312) stores nothing either.
#[test]
fn only_a_destructuring_target_stores_into_its_elements() {
    let function = |body: &str| {
        format!(
            "function f(xs: number[], p: number | undefined = 1): number {{ const g = () => p + 1; {body} p = 2; return g(); }}"
        )
    };
    assert!(rejected(&function("const s = [p] + \"\"; s;")).is_empty());
    let own = |body: &str| {
        format!(
            "function f(xs: number[], p: number | undefined = 1): number {{ {body} return p + 1; }}"
        )
    };
    assert!(rejected(&own("const s = [p] + \"\"; s;")).is_empty());
    assert_eq!(rejected(&own("[p] = xs;")), ["p"]);
    for body in [
        "const o = { p = xs[5] }; o;",
        "// @ts-ignore\n  const o = { p = xs[5] }; o;",
    ] {
        let source = function(body);
        assert!(rejected(&source).is_empty(), "{source}");
    }
}

/// A cast decides a stored read by whether it widens (`is_widening_cast`):
/// a cast that narrows has a run-time check (O-40), which tests the value
/// as `!` does (`is_checked_cast`, I-723, D-810); a cast to a type with `undefined` carries
/// the read to where its value goes (a narrowing cast after it, to a
/// place of no `undefined`, keeps the store's check there: accepted, as
/// D-803's climb past a proven cast); a cast to `unknown` is a check.
#[test]
fn each_cast_is_decided_by_whether_it_widens() {
    let prefix = "let G: number | undefined = 0;\nfunction h(u: unknown): number { return typeof u === \"number\" ? u : 0; }\nfunction f(xs: number[]): number { G = xs[5]; ";
    // (A cast with a run-time check, O-40, tests the value: a missing one
    // fails it with `TypeError`, as `!` does, I-723.)
    accepted(&format!("{prefix}return (G as 5) ?? 1; }}"));
    accepted(&format!("{prefix}(G as never); return 1; }}"));
    accepted(&format!("{prefix}const n: 5 = <5>G; return n; }}"));
    accepted(&format!(
        "{prefix}const n: number = (G as number | undefined) as number; return n; }}"
    ));
    accepted(&format!("{prefix}return h(G as unknown); }}"));
    // (An angle-bracket cast widens as `as` does.)
    accepted(&format!(
        "{prefix}const r = (<number | string>G) ?? 1; return typeof r === \"number\" ? r : 0; }}"
    ));
    // (A const assertion of a read is TypeScript's error at the read,
    // under a suppression directive too, which hides nothing (row
    // `suppression-directives`, PRF-002): the error covers the read, which
    // the rule does not report again.)
    for cast in ["(G as const)", "<const>G"] {
        let source = format!("{prefix}// @ts-ignore\n  return {cast} ?? 1; }}");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let found: Vec<(&str, &str)> = diagnostics
            .iter()
            .map(|diagnostic| {
                let start = usize::try_from(diagnostic.span.start).unwrap();
                let end = usize::try_from(diagnostic.span.end).unwrap();
                (&source[start..end], diagnostic.message.as_str())
            })
            .collect();
        assert_eq!(
            found,
            [
                (
                    "G",
                    "A 'const' assertion can only be applied to references to enum members, or string, number, boolean, array, or object literals."
                ),
                (
                    "// @ts-ignore",
                    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                ),
            ],
            "{cast}"
        );
    }
}

/// A pattern's source of `any` or `unknown` (or of the error type) takes
/// nothing apart (`note_pattern`'s filter): its elements are no reads
/// that may find no value, so a local they write is no holding local and
/// its store into a place is no stored read (the `any` is refused, the
/// `unknown` an error the program ignores).
#[test]
fn a_pattern_of_an_open_source_notes_no_missing_element() {
    let prefix = "let G: number | undefined = 0;\n";
    for body in [
        "function f(a: any): number { let v: number; [v] = a; G = v; return G + 1; }",
        "function f(a: any): number { let v: number; ({ k: v } = a); G = v; return G + 1; }",
        "function f(u: unknown): number { let v: number; // @ts-ignore\n  ({ k: v } = u); G = v; return G + 1; }",
        "function f(u: unknown): number { let v: number; // @ts-ignore\n  [v] = u; G = v; return G + 1; }",
    ] {
        let source = format!("{prefix}{body}");
        assert!(rejected(&source).is_empty(), "{source}");
    }
    assert_eq!(
        rejected(&format!(
            "{prefix}function f(xs: number[]): number {{ let v: number; [v] = xs; G = v; return G + 1; }}"
        )),
        ["G"]
    );
}

/// A local whose values by its declaration hold no read that may find no
/// value takes no walk (`walk_local`'s gate), as the post-pass holds no
/// such read in it (an unannotated local's slot names no `undefined`: a
/// later store of a missing read into it throws there, `can_hold`): its
/// store into a place is no stored read; so too a binding element whose
/// pattern's read is present. A local whose slot names `undefined` holds
/// the store's read, and its walk finds the store.
#[test]
fn a_local_that_holds_no_missing_read_by_its_declaration_takes_no_walk() {
    let prefix = "let G: number | undefined = 0;\nfunction f(xs: number[], p: number, t: [number], ys: number[]): number { ";
    for body in [
        "let a = p; a = xs[5]; G = a; return G + 1; }",
        "let a = p; [a] = xs; G = a; return G + 1; }",
        // (A binding element holding no such read by its pattern.)
        "let [v] = t; v = xs[5]; G = v; return G + 1; }",
        "let [v] = t; [v] = ys; G = v; return G + 1; }",
    ] {
        accepted(&format!("{prefix}{body}"));
    }
    assert_eq!(
        rejected(&format!(
            "{prefix}let a: number | undefined = p; a = xs[5]; G = a; return G + 1; }}"
        )),
        ["G"]
    );
}

/// Pattern defaults that read each other (one declaration's, or two
/// `var`s') end: the walk of a binding element's default into the other
/// element's meets each node once (`value_sources`' `from`), and the
/// program has the pin's errors and no internal failure.
#[test]
fn pattern_defaults_that_read_each_other_end_with_the_pins_errors() {
    for source in [
        "let G: number | undefined = 0;\nexport function f(o: { a?: number; b?: number }): number {\n  const { a = b, b = a } = o;\n  G = a;\n  return G + 1;\n}\n",
        "let G: number | undefined = 0;\nexport function f(o: { a?: number }, o2: { b?: number }): number {\n  var { a = b }: { a?: number } = o;\n  var { b = a }: { b?: number } = o2;\n  G = a;\n  return G + 1;\n}\n",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("in its own initializer")),
            "{source}\n{diagnostics:#?}"
        );
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| !diagnostic.message.contains("internal compiler failure")),
            "{source}\n{diagnostics:#?}"
        );
    }
}

/// A local a closure reads holds no read that may find no value (its
/// store throws, the post-pass's `can_hold`), so a store of it is no
/// stored read: accepted, as the base accepted it; the same local with no
/// closure is the rule's error.
#[test]
fn a_local_a_closure_reads_is_no_stored_read() {
    let prefix = "let G: number | undefined = 0;\nfunction f(xs: number[]): number { ";
    for declaration in ["let a = xs[5];", "const [a] = xs;"] {
        accepted(&format!(
            "{prefix}{declaration} const g = () => a; G = a; return G + 1 + g(); }}"
        ));
        assert_eq!(
            rejected(&format!("{prefix}{declaration} G = a; return G + 1; }}")),
            ["G"],
            "{declaration}"
        );
    }
}

/// The local walks of a flow container share a step budget of their own
/// (`MAX_FLOW_STEPS`): past it a local is decided by its values (D-806's
/// fail-safe: the rule's error), no limit failure. Each local walk below
/// crosses a loop of 5,000 statements: 600 locals stay within the budget
/// (each overwritten before its store, accepted), 1,000 go past it.
#[test]
fn the_local_walks_past_their_budget_decide_by_the_values() {
    let program = |locals: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nfunction f(xs: number[], c: boolean): number {\n  let s = 0;\n  let x = 0;\n",
        );
        for i in 0..locals {
            writeln!(source, "  let a{i} = xs[{i}];\n  a{i} = 1;").unwrap();
        }
        source.push_str("  while (c) {\n");
        for _ in 0..5000 {
            source.push_str("    x = 1;\n");
        }
        source.push_str("  }\n  G = a0;\n  s += G + 1;\n");
        for i in 1..locals {
            writeln!(source, "  G = a{i};\n  s += G ?? 0;").unwrap();
        }
        source.push_str("  return s + x;\n}\n");
        source
    };
    accepted(&program(600));
    assert_eq!(rejected(&program(1000)), ["G"]);
}

/// A declarator's binding pattern takes apart a value of its written type
/// where it has one: an element of `number[]` may find no value though
/// the initializer is a tuple, an element of `[number]` cannot though the
/// initializer is an array.
#[test]
fn a_typed_binding_patterns_written_type_decides_its_elements() {
    let prefix = "let G: number | undefined = 0;\n";
    assert_eq!(
        rejected(&format!(
            "{prefix}function f(t: [number]): number {{ const [a]: number[] = t; G = a; return G + 1; }}"
        )),
        ["G"]
    );
    accepted(&format!(
        "{prefix}function f(t: number[]): number {{ const [a]: [number] = t as [number]; G = a; return G + 1; }}"
    ));
}

/// Labeled jumps out of `finally` blocks nested deep (each a subset of the
/// reduce labels around a node) are walked in time linear in the depth:
/// past a few stacks at a node, the node is walked below none.
#[test]
fn labeled_jumps_out_of_nested_finally_blocks_are_walked_in_linear_time() {
    let program = |depth: usize, functions: usize| {
        let mut source =
            String::from("let G: number | undefined = 0;\nconst XS: number[] = [1];\n");
        for function in 0..functions {
            let mut open = String::new();
            let mut breaks = String::new();
            for level in 1..=depth {
                write!(
                    open,
                    "L{level}: for (;;) {{ try {{ XS.length; }} finally {{ "
                )
                .unwrap();
                write!(breaks, "if (c) {{ break L{level}; }} ").unwrap();
            }
            writeln!(
                source,
                "function f{function}(c: boolean): number {{ G = XS[5]; {open}{breaks}{} return G ?? 1; }}",
                "} } ".repeat(depth)
            )
            .unwrap();
        }
        source
    };
    // (Past the stacks a node keeps, the walk still reaches each path:
    // the stored read's use at `T` after the loops is the rule's error.)
    let unchecked = program(24, 1).replace("return G ?? 1;", "return G + 1;");
    assert_eq!(rejected(&unchecked), ["G"]);
    // (At the bound, a node's stacks each walked as their own: a store in
    // the `try` before a `finally` of three labeled levels decides `G`
    // present; past it, four, the node is walked below none and the store
    // before the `try` reaches: the fail-safe error, I-719.)
    let overwritten = |depth: usize| {
        let mut open = String::new();
        let mut breaks = String::new();
        for level in 1..=depth {
            write!(
                open,
                "M{level}: for (;;) {{ try {{ XS.length; }} finally {{ "
            )
            .unwrap();
            write!(breaks, "if (c) {{ break M{level}; }} ").unwrap();
        }
        format!(
            "let G: number | undefined = 0;\nconst XS: number[] = [1];\nfunction f(c: boolean): number {{ G = XS[5]; try {{ G = 1; }} finally {{ {open}{breaks}{} }} return G + 1; }}",
            "} break; } ".repeat(depth)
        )
    };
    accepted(&overwritten(3));
    assert_eq!(rejected(&overwritten(4)), ["G"]);
    // (A node's stacks counted without its copy below none: inside an
    // outer labeled block that the innermost `finally` breaks out of, the
    // three levels still keep each stack, and the store in the `try`
    // decides `G` present at the block's end.)
    accepted(
        &overwritten(3)
            .replace("G = XS[5]; try", "let r = 0; O: { G = XS[5]; try")
            .replace(
                "if (c) { break M1; }",
                "if (c) { break O; } if (c) { break M1; }",
            )
            .replace(" return G + 1; }", " r = G + 1; } return r + (G ?? 0); }"),
    );
    let start = Instant::now();
    accepted(&program(6, 4));
    let small_time = start.elapsed();
    let start = Instant::now();
    accepted(&program(24, 16));
    let large_time = start.elapsed();
    assert!(
        large_time < small_time * 64 + Duration::from_secs(2),
        "{small_time:?} for 4 of depth 6, {large_time:?} for 16 of depth 24"
    );
}

/// The INT-145 prefix: two narrowed places, a consumer of each kind.
const TAKEN_PREFIX: &str = "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nfunction show(v: unknown): void {}\nfunction maybe(v: number | undefined): number { return v ?? 0; }\nfunction f(xs: number[]): number {\n  G = xs[5];\n";

/// Each use where TypeScript takes the read as `T | undefined` (an
/// argument of a parameter whose type has `undefined`, a template's span,
/// a string's `+` or `+=`, a store into a place whose declared type has
/// `undefined`, an annotated local's initializer, a `return` of a
/// function whose type has `undefined`, an auto-typed `let`'s
/// assignment) takes the value as it is (I-693, D-805); the same use at
/// `T` (a parameter of `number`, an arithmetic operand) is the rule's
/// error.
#[test]
fn each_use_that_takes_undefined_takes_the_read() {
    for body in [
        "show(G); return 0;",
        "return maybe(G);",
        "return `${G}`.length;",
        "let s = \"v\"; s += G; return s.length;",
        "return (G + \"!\").length;",
        "H = G; return H ?? 3;",
        "const o: { v: number | undefined } = { v: 0 }; o.v = G; return o.v ?? 6;",
        "const a: (number | undefined)[] = [G]; return a[0] ?? 7;",
        "const o: { a?: number | undefined } = { a: G }; return o.a ?? 5;",
        "const v: number | undefined = G; return v ?? 4;",
        "const g = (): number | undefined => G; return g() ?? 2;",
        "let v; v = G; return v ?? 4;",
    ] {
        accepted(&format!("{TAKEN_PREFIX}  {body}\n}}"));
    }
    for body in [
        "return G + 1;",
        "const n: number = G; return n;",
        "return Math.abs(G);",
        "const a: number[] = [G]; return a.length;",
        "return `${G * 2}`.length;",
    ] {
        let source = format!("{TAKEN_PREFIX}  {body}\n}}");
        assert_eq!(rejected(&source), ["G"], "{source}");
    }
}

/// A read taken into another place is a store of a missing value into it:
/// that place's reads are decided in a later round, at `T` the rule's
/// error, checked accepted; a chain of places is followed to its end, and
/// a place overwritten after the store holds a value.
#[test]
fn a_read_taken_into_a_place_stores_into_it() {
    assert_eq!(
        rejected(&format!("{TAKEN_PREFIX}  H = G; return H + 1;\n}}")),
        ["H"]
    );
    accepted(&format!(
        "{TAKEN_PREFIX}  H = G; G = 1; return H ?? 20;\n}}"
    ));
    accepted(&format!("{TAKEN_PREFIX}  H = G; H = 2; return H + 1;\n}}"));
    let chain = |n: usize, last: &str| {
        let mut source = String::from("let G0: number | undefined = 0;\n");
        for i in 1..=n {
            writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
        }
        source.push_str("function f(xs: number[]): number {\n  G0 = xs[5];\n");
        for i in 1..=n {
            writeln!(source, "  G{i} = G{};", i - 1).unwrap();
        }
        writeln!(source, "  return {last};\n}}").unwrap();
        source
    };
    accepted(&chain(5, "G5 ?? 1"));
    assert_eq!(rejected(&chain(5, "G5 + 1")), ["G5"]);
    // (Through a function's own local that holds the read: its value,
    // found to hold none in the round before `H`'s reads were decided, is
    // asked again, so `K = v` is a store in the next round.)
    let held = |last: &str| {
        format!(
            "let K: number | undefined = 0;\n{TAKEN_PREFIX}  H = G; const v = H; K = v; return {last};\n}}"
        )
    };
    assert_eq!(rejected(&held("K + 1")), ["K"]);
    accepted(&held("K ?? 1"));
    // (A chain whose each link is a round: each round asks the rule's
    // stores again, a step of its budget, in time that grows with it.)
    let start = Instant::now();
    accepted(&chain(100, "G100 ?? 1"));
    let small_time = start.elapsed();
    let start = Instant::now();
    accepted(&chain(400, "G400 ?? 1"));
    let large_time = start.elapsed();
    assert!(
        large_time < small_time * 64 + Duration::from_secs(5),
        "{small_time:?} for 100, {large_time:?} for 400"
    );
}

/// Each round after the first asks the rule's stores again, charged
/// the work it does: past the program's budget (a chain whose rounds take
/// more than 4,194,304 such steps) a limit failure, in bounded time.
#[test]
fn rounds_past_the_budget_of_asks_are_a_limit_failure() {
    let chain = |n: usize| {
        let mut source = String::from("let G0: number | undefined = 0;\n");
        for i in 1..=n {
            writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
        }
        source.push_str("function f(xs: number[]): number {\n  G0 = xs[5];\n");
        for i in 1..=n {
            writeln!(source, "  G{i} = G{};", i - 1).unwrap();
        }
        writeln!(source, "  return G{n} ?? 1;\n}}").unwrap();
        source
    };
    // (A chain of `n` links takes `n + 2` rounds, each after the first
    // charged its asks of the `n` stores again and their value walks, some
    // `4n`: 500 links are under the 4,194,304 steps, 2,000 past them.)
    accepted(&chain(500));
    let source = chain(2000);
    let start = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        start.elapsed() < Duration::from_secs(120),
        "{:?}",
        start.elapsed()
    );
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("steps of the program's rounds")),
        "{:#?}",
        diagnostics.iter().take(3).collect::<Vec<_>>()
    );
}

/// A `let` with no type and no initializer (TypeScript's auto-typed local,
/// declared `any` and narrowed by each assignment) holds the read an
/// assignment stores into it: checked accepted, at `T` the missing
/// value's run-time failure of row `missing-value`, as a function's own
/// local with a type is (neither is a place the rule decides).
#[test]
fn an_auto_typed_local_holds_the_read_assigned_to_it() {
    accepted(&format!("{TAKEN_PREFIX}  let v; v = G; return v ?? 4;\n}}"));
    accepted(&format!(
        "{TAKEN_PREFIX}  let v; v = G; return v === undefined ? 1 : v;\n}}"
    ));
    accepted("function f(xs: number[]): number { let v; v = xs[5]; return v ?? 4; }");
    accepted(&format!("{TAKEN_PREFIX}  let v; v = G; return v + 1;\n}}"));
    accepted(&format!(
        "{TAKEN_PREFIX}  let v: number | undefined; v = G; return v ?? 16;\n}}"
    ));
    accepted(&format!(
        "{TAKEN_PREFIX}  let v: number | undefined; v = G; return v + 1;\n}}"
    ));
    // (A variable of the checker's auto type that holds no read, a
    // module-level `let v;` or one whose initializer is `undefined` or
    // `null`, is narrowed by TypeScript to the read's type by the store:
    // `T | undefined`, INT-147. A `for…of` head's `let`, of the loop's
    // type, is no such variable: the store is at `T`.)
    for (declared, body) in [
        ("let v;\n", "v = G; return v ?? 8;"),
        ("let v = undefined;\n", "v = G; return v ?? 8;"),
        ("", "let v = undefined; v = G; return v ?? 8;"),
        ("", "let v = null; v = G; return v ?? 8;"),
    ] {
        let source = format!("{declared}{TAKEN_PREFIX}  {body}\n}}");
        accepted(&source);
        assert_eq!(
            rejected_as_inferred(&source.replace("v ?? 8", "v + 8")),
            ["v"],
            "{source}"
        );
    }
    let source =
        format!("{TAKEN_PREFIX}  for (let v of xs) {{ v = G; return v ?? 7; }} return 0;\n}}");
    assert_eq!(rejected(&source), ["G"], "{source}");
    assert!(refused(&source).is_empty(), "{source}");
}

/// A `case` label is compared with `===`, a check: the read is accepted
/// at a label, as at a discriminant.
#[test]
fn a_case_label_is_a_check() {
    for body in [
        "switch (1) { case G: return 1; default: return 8; }",
        "switch (G) { case 1: return 1; default: return 8; }",
        "switch (G) { case undefined: return 15; default: return 8; }",
        "const n: number = xs.length; switch (n) { case 2: return 2; case G: return 1; default: return 8; }",
    ] {
        accepted(&format!("{TAKEN_PREFIX}  {body}\n}}"));
    }
    assert_eq!(
        rejected(&format!(
            "{TAKEN_PREFIX}  switch (1) {{ case G + 1: return 1; default: return 8; }}\n}}"
        )),
        ["G"]
    );
}

/// Locals that copy each other in a loop (a cycle of the walks of their
/// reads, I-717) are decided as a least fixed point: their values
/// checked before the loop are present after it; one of them a missing
/// read before the loop holds it after the loop, where the loop may not
/// run, and a copy of it in the loop does not (the read it copies, at
/// `T`, fails at run time when missing, row `missing-value`).
#[test]
fn locals_that_copy_each_other_in_a_loop_are_decided_together() {
    let program = |init: &str, last: &str| {
        format!(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number {{ {init} for (let i = 0; i < 3; i++) {{ const t = a; a = b; b = t; }} G = a; return {last}; }}"
        )
    };
    accepted(&program(
        "let a = xs[0]; let b = xs[1]; if (a === undefined || b === undefined) { return 0; }",
        "G + 1",
    ));
    accepted(&program(
        "let a = xs[0]; let b = xs[1]; if (a === undefined || b === undefined) { return 0; }",
        "G ?? 1",
    ));
    accepted(
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { let a = xs[0]; let b = xs[1]; if (a === undefined || b === undefined) { return 0; } for (let i = 0; i < 3; i++) { a = b; b = a; } G = a; return G + 1; }",
    );
    // (`a` may hold the missing read of `xs[0]` after the loop: the store
    // `G = a` holds it, at `T` the rule's error.)
    assert_eq!(
        rejected(&program("let a = xs[0]; let b = 2;", "G + 1")),
        ["G"]
    );
    accepted(&program("let a = xs[0]; let b = 2;", "G ?? 1"));
    // (Three locals in a ring, the assumption of each walk re-walked.)
    accepted(
        "let G: number | undefined = 0;\nfunction f(xs: number[]): number { let a = 1; let b = 2; let c = 3; for (let i = 0; i < 3; i++) { const t = a; a = b; b = c; c = t; } G = c; return G + 1; }",
    );
    // (A walk whose own read, assumed reached by none while it runs, is
    // reached: walked again, `x` then holding the read through `y`, each
    // of a type with `undefined`, which holds a read assigned to it.)
    let again = |last: &str| {
        format!(
            "let G: number | undefined = 0;\nfunction f(xs: number[], c: boolean): number {{ let x: number | undefined = xs[9]; let y: number | undefined = 1; do {{ y = x; x = 1; x = y; }} while (c); G = x; return {last}; }}"
        )
    };
    assert_eq!(rejected(&again("G + 1")), ["G"]);
    accepted(&again("G ?? 1"));
    let ring = |stored: &str| {
        format!(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number {{ let a = 1; let b = 2; let c = xs[9]; for (let i = 0; i < 3; i++) {{ const t = a; a = b; b = c; c = t; }} G = {stored}; return G + 1; }}"
        )
    };
    assert_eq!(rejected(&ring("c")), ["G"]);
    accepted(&ring("a"));
    accepted(&ring("b"));
}

/// The pattern sources TypeScript types by iteration: a rest's nested
/// pattern (a slice of the source), a `for…of` declaration's pattern (the
/// iterated type), an array pattern over a set (I-718, I-720, I-722): a
/// read of the store at `T` is the rule's error, checked accepted.
#[test]
fn iterated_and_rest_pattern_sources_are_stores() {
    let prefix =
        "let G: number | undefined = 0;\nfunction f(xs: number[], xss: number[][]): number {\n";
    for (store, unchecked, checked) in [
        ("[...[G]] = xs;", "return G + 1;", "return G ?? 9;"),
        (
            "const [...[a]] = xs; G = a;",
            "return G + 1;",
            "return G ?? 22;",
        ),
        (
            "for (const [v] of xss) { G = v; ",
            "return G + 1; } return 0;",
            "return G ?? 10; } return 0;",
        ),
        (
            "for (const { 0: v } of xss) { G = v; ",
            "return G + 1; } return 0;",
            "return G ?? 23; } return 0;",
        ),
        (
            "const ss = new Set<number[]>([[]]); [[G]] = ss;",
            "return G + 1;",
            "return G ?? 12;",
        ),
    ] {
        let source = format!("{prefix}  {store} {unchecked}\n}}");
        assert_eq!(rejected(&source), ["G"], "{source}");
        accepted(&format!("{prefix}  {store} {checked}\n}}"));
    }
    // (A tuple's rest past its last element is empty; one within it holds
    // a value.)
    accepted(&format!(
        "{prefix}  const t: [number, number] = [1, 2]; [, ...[G]] = t; return G + 1;\n}}"
    ));
}

/// A read TypeScript narrows to `never` at a use that takes `T |
/// undefined` is the place's plain read, at its declared type: a `switch`
/// discriminant, an argument, a template, a `??` operand.
#[test]
fn a_never_read_at_a_use_that_takes_undefined_reads_the_place() {
    for body in [
        "if (G === undefined) { switch (G) { case undefined: return 1; default: return 2; } } return 0;",
        "if (G === undefined) { show(G); } return 0;",
        "if (G === undefined) { return maybe(G); } return 0;",
        "if (G === undefined) { H = G; return H ?? 1; } return 0;",
    ] {
        accepted(&format!("{TAKEN_PREFIX}  {body}\n}}"));
    }
}

/// A store a later round finds (a read taken into a place) reaches the
/// reads of its flow container and of the closures nested in it; the
/// reads of other functions' are not walked again for it: chains of
/// copies into places that other functions read after a long flow are
/// decided under the budget.
#[test]
fn a_later_rounds_store_walks_only_the_reads_it_may_reach() {
    let prefix = "let G: number | undefined = 0;\nlet K: number | undefined = 0;\n";
    for body in [
        "export function f(xs: number[]): () => number { let v: number | undefined = 0; G = xs[5]; v = G; return () => v + 1; }",
        "export function f(xs: number[]): () => number { let v: number | undefined = 0; G = xs[5]; v = G; const g = () => { const h = () => v + 1; return h(); }; return g; }",
    ] {
        assert_eq!(rejected(&format!("{prefix}{body}")), ["v"], "{body}");
    }
    // A store into a parameter a later round finds, in one closure, and
    // a read of it in another, narrowed by the default (row
    // `narrowing-across-calls`, O-127, D-1021).
    let parameter = |read: &str| {
        format!(
            "{prefix}const xs: number[] = [];\nexport function f(p: number | undefined = 1): number {{\n  const set = () => {{ G = xs[5]; p = G; }};\n  const get = (): number => {read};\n  set();\n  return get();\n}}\n"
        )
    };
    assert_eq!(rejected(&parameter("p + 1")), ["p"]);
    accepted(&parameter("p ?? 2"));
    // A store into the parameter in its own function, after the closure,
    // reaches the closure's read too (`outer_parameter_store`).
    let own = |read: &str| {
        format!(
            "{prefix}const xs: number[] = [];\nexport function f(p: number | undefined = 1): number {{\n  const get = (): number => {read};\n  G = xs[5]; p = G;\n  return get();\n}}\n"
        )
    };
    assert_eq!(rejected(&own("p + 1")), ["p"]);
    accepted(&own("p ?? 2"));
    assert_eq!(
        rejected(&own("p + 1").replace("p = G;", "p = xs[5];")),
        ["p"]
    );
    accepted(&format!(
        "{prefix}export function f(xs: number[]): () => number {{ let v: number | undefined = 0; G = xs[5]; v = G; return () => v ?? 2; }}"
    ));
    // A store into a global another function assigns: `g`'s read is
    // narrowed by its own store (row `narrowing-across-calls`, O-127,
    // D-1021), and no store of `f` is the rule's there.
    accepted(&format!(
        "{prefix}export function f(xs: number[]): number {{ G = xs[5]; K = G; return 0; }} export function g(): number {{ K = 1; return K + 1; }}"
    ));
    // (Two hundred chains of twelve copies, each copy a round's store
    // into a place another function reads after four hundred branches.)
    let (roots, depth, branches) = (200, 12, 400);
    let mut source = String::new();
    for j in 0..roots {
        writeln!(source, "let R{j}: number | undefined = 0;").unwrap();
        for i in 0..=depth {
            writeln!(source, "let P{j}_{i}: number | undefined = 0;").unwrap();
        }
    }
    source.push_str("function chains(xs: number[]): number {\n");
    for j in 0..roots {
        writeln!(source, "  P{j}_0 = xs[5];").unwrap();
        for i in 1..=depth {
            writeln!(source, "  P{j}_{i} = P{j}_{};", i - 1).unwrap();
        }
        for i in 0..=depth {
            writeln!(source, "  R{j} = P{j}_{i};").unwrap();
        }
    }
    source.push_str("  return 0;\n}\nfunction big(c: boolean): number {\n  let s = 0;\n");
    for j in 0..roots {
        writeln!(source, "  R{j} = 1;").unwrap();
    }
    for i in 0..branches {
        writeln!(source, "  if (c) {{ s += {i}; }}").unwrap();
    }
    for j in 0..roots {
        writeln!(source, "  s += R{j} ?? 0;").unwrap();
    }
    source.push_str("  return s;\n}\n");
    accepted(&source);
}

/// A round is charged the work it does (the stores it asks again, the
/// reads it may decide, its value walks), not the program's size: a short
/// chain of copies in a large program is decided, and a later round asks
/// again only the stores into a place of the rule, not every initialized
/// variable (60,000 of them asked in each of a 100-link chain's rounds
/// would be past the budget).
#[test]
fn a_short_chain_in_a_large_program_is_decided_under_the_rounds_budget() {
    let mut source = String::from("let G0: number | undefined = 0;\n");
    for i in 1..=100 {
        writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
    }
    for i in 0..60_000 {
        writeln!(source, "const c{i} = {i};").unwrap();
    }
    source.push_str("export function main(xs: number[]): number {\n  G0 = xs[5];\n");
    for i in 1..=100 {
        writeln!(source, "  G{i} = G{};", i - 1).unwrap();
    }
    source.push_str("  return (G100 ?? 1) + c0;\n}\n");
    accepted(&source);

    let mut source = String::from("let G0: number | undefined = 0;\n");
    for i in 1..=30 {
        writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
    }
    for i in 0..20_000 {
        writeln!(
            source,
            "export function f{i}(a: number): number {{ return a + {i}; }}"
        )
        .unwrap();
    }
    source.push_str("export function main(xs: number[]): number {\n  G0 = xs[5];\n");
    for i in 1..=30 {
        writeln!(source, "  G{i} = G{};", i - 1).unwrap();
    }
    source.push_str("  return G30 ?? 1;\n}\n");
    accepted(&source);
}

/// The first round's walks are not the later rounds' to charge: reads
/// whose walks take more steps than the rounds' budget in all (each flow
/// container's under its own), followed by a second round, are decided.
#[test]
fn the_first_rounds_walks_are_not_charged_to_the_later_rounds() {
    // (Each call is two nodes of the flow in `submilli` mode, O-132.)
    let (globals, calls) = (600, 2_000);
    let mut source = String::from("let H: number | undefined = 0;\nfunction a(): void {}\n");
    for i in 0..globals {
        writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
    }
    for f in 0..2 {
        writeln!(source, "export function f{f}(xs: number[]): number {{").unwrap();
        for i in 0..globals {
            writeln!(source, "  G{i} = xs[5];").unwrap();
        }
        for _ in 0..calls {
            source.push_str("  a();\n");
        }
        source.push_str("  let s = 0;\n");
        for i in 0..globals {
            writeln!(source, "  s += G{i} ?? 1;").unwrap();
        }
        source.push_str("  H = G0;\n  return s + (H ?? 1);\n}\n");
    }
    accepted(&source);
}

/// A local walk that fails (its function's step budget spent) forgets
/// only the answers given under it, not every answer of the memos: many
/// groups failing after the budget is spent take time linear in them
/// (the program with the budget spent as long, within a margin, as the
/// one without).
#[test]
fn walks_failing_past_the_budget_forget_in_the_work_of_their_own_answers() {
    let program = |locals: usize, burner: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nfunction arr(): number[] { return []; }\nexport function main(xs: number[], c: boolean, n: number): number {\n",
        );
        for j in 0..locals {
            writeln!(source, "  let [b{j}] = arr(); G = b{j};").unwrap();
        }
        if burner > 0 {
            for i in 0..burner {
                writeln!(source, "  let [a{i}] = arr();").unwrap();
            }
            source.push_str("  let [v0] = arr(); let v: number | undefined = v0; let w: number | undefined = 1;\n  do {\n    switch (n) {\n");
            for i in 0..burner {
                writeln!(source, "      case {}: v = a{i}; break;", i + 1).unwrap();
            }
            source.push_str("      case 0: v = w; break;\n    }\n    switch (n) { case 0: w = v; break; default: break; }\n  } while (c);\n  H = w;\n");
        }
        source.push_str("  return 0;\n}\n");
        source
    };
    let start = Instant::now();
    accepted(&program(120_000, 0));
    let plain = start.elapsed();
    let start = Instant::now();
    accepted(&program(120_000, 1_500));
    let failing = start.elapsed();
    assert!(
        failing < plain * 2 + Duration::from_secs(2),
        "{plain:?} with no walk failing, {failing:?} with the budget spent"
    );
}

/// A later round finds a store through a parameter's default and through
/// a shorthand member's default (each value a storage slot that holds a
/// missing read only once the first round took a read): the reads of its
/// place are decided, at `T` the rule's error, checked accepted.
#[test]
fn a_later_round_finds_stores_through_parameter_and_shorthand_defaults() {
    let prefix = "let G: number | undefined = 1;\nlet H: number | undefined = 1;\nconst xs: number[] = [];\n";
    let parameter = |last: &str| {
        format!(
            "{prefix}export function main(): number {{ H = xs[5]; return ((p: number | undefined = H) => {last})(); }}\n"
        )
    };
    assert_eq!(rejected(&parameter("p + 1")), ["p"]);
    accepted(&parameter("p ?? 1"));
    let shorthand = |last: &str| {
        format!(
            "{prefix}export function main(o: {{ G?: number }}): number {{ H = xs[5]; let v; v = H; ({{ G = v }} = o); return {last}; }}\n"
        )
    };
    assert_eq!(rejected(&shorthand("G + 1")), ["G"]);
    accepted(&shorthand("G ?? 3"));
}

/// A local walk past its function's spent step budget fails before it
/// answers anything, so no work of it is thrown away: groups that each
/// would ask a shared chain of locals holding no read, decided after the
/// budget is spent, take time linear in them.
#[test]
fn walks_past_a_spent_budget_fail_before_asking_a_shared_chain() {
    let program = |burner: usize| {
        let (chain, groups) = (40_000, 1_000);
        let mut source = String::from(
            "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nfunction arr(): number[] { return []; }\nexport function main(xs: number[], c: boolean, n: number): number {\n  let c0: number | undefined = 1;\n",
        );
        for k in 1..chain {
            writeln!(source, "  let c{k}: number | undefined = c{};", k - 1).unwrap();
        }
        for i in 0..groups {
            writeln!(
                source,
                "  let d{i}: number | undefined = c{}; const z{i} = arr(); d{i} = z{i}[5]; G = d{i};",
                chain - 1
            )
            .unwrap();
        }
        if burner > 0 {
            for i in 0..burner {
                writeln!(source, "  let [a{i}] = arr();").unwrap();
            }
            source.push_str("  let [v0] = arr(); let v: number | undefined = v0; let w: number | undefined = 1;\n  do {\n    switch (n) {\n");
            for i in 0..burner {
                writeln!(source, "      case {}: v = a{i}; break;", i + 1).unwrap();
            }
            source.push_str("      case 0: v = w; break;\n    }\n    switch (n) { case 0: w = v; break; default: break; }\n  } while (c);\n  H = w;\n");
        }
        source.push_str("  return 0;\n}\n");
        source
    };
    let start = Instant::now();
    accepted(&program(0));
    let plain = start.elapsed();
    let start = Instant::now();
    accepted(&program(1_500));
    let failing = start.elapsed();
    assert!(
        failing < plain * 2 + Duration::from_secs(2),
        "{plain:?} with no walk failing, {failing:?} with the budget spent"
    );
}

/// A stored read as a `switch`'s discriminant whose labels are not all
/// literals is held for their comparisons (`#switch_n`): the hold takes
/// the checked read, and the `switch` states its type with `undefined`
/// (an internal failure before, "a checked read … was not decided"); so
/// does a parameter's store, and a program with an error at a label.
#[test]
fn a_held_discriminant_takes_the_checked_read() {
    let prefix = "let G: number | undefined = 0;\n";
    for body in [
        "function f(xs: number[], k: number): number { G = xs[5]; switch (G) { case k: return 1; default: return 2; } }",
        "function f(xs: number[], k: number): number { G = xs[5]; switch (G) { case 1: return 5; case k: return 1; default: return 2; } }",
        "function f(xs: number[], k: number, p: number | undefined = 1): number { p = xs[5]; switch (p) { case k: return 1; default: return 2; } }",
    ] {
        accepted(&format!(
            "{prefix}{body}\nexport function main(): number {{ return f([1], 3); }}\n"
        ));
    }
    let (_, diagnostics) = typecheck_to_typed_ast(
        &format!(
            "{prefix}function f(xs: number[]): number {{ G = xs[5]; switch (G) {{ case nope: return 1; default: return 2; }} }}\n"
        ),
        FILE,
    );
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(messages, ["Cannot find name 'nope'."]);
    // (An exhaustive `switch` with no `default` takes no stored read as a
    // check: the rule's error at `T`. Any other goes on past its cases, as one
    // with a `default` does, I-727, and so does a read of row `missing-value`
    // held there, I-731.)
    let exhaustive = "type K = 1 | 2;\nconst one: 1 = 1;\n";
    assert_eq!(
        rejected(&format!(
            "{prefix}{exhaustive}let H: K | undefined = 1;\nfunction f(ks: K[]): number {{ H = ks[5]; switch (H) {{ case one: return 1; case 2: return 2; }} }}\n"
        )),
        ["H"]
    );
    accepted(&format!(
        "{prefix}function f(xs: number[], k: number): number {{ G = xs[5]; switch (G) {{ case k: return 1; }} return 9; }}\n"
    ));
    accepted(&format!(
        "{prefix}{exhaustive}function f(ks: K[]): number {{ const v = ks[5]; switch (v) {{ case one: return 1; case 2: return 2; }} }}\n"
    ));
    accepted(&format!(
        "{prefix}function f(xs: number[], k: number): number {{ const v = xs[5]; switch (v) {{ case k: return 1; }} return 9; }}\n"
    ));
    accepted(&format!(
        "{prefix}function f(xs: number[], k: number): number {{ const v = xs[5]; switch (v) {{ case k: return 1; default: return 2; }} }}\n"
    ));
}

/// A local that holds no read answers its reads in O(1) each time a round
/// asks it again: a local of many reads stored into a place each round
/// asks takes no time per read and round (the program as long, within a
/// margin, as the one whose store reads no local).
#[test]
fn a_local_holding_no_read_is_answered_once_per_round() {
    let program = |stored: &str| {
        let (links, reads) = (1_000, 400_000);
        let mut source = String::new();
        for i in 0..=links {
            writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
        }
        source.push_str("let H: number | undefined = 0;\nexport function f(xs: number[]): number {\n  let v = 0;\n");
        for _ in 0..reads {
            source.push_str("  v;\n");
        }
        writeln!(source, "  H = {stored};\n  G0 = xs[5];").unwrap();
        for i in 1..=links {
            writeln!(source, "  G{i} = G{};", i - 1).unwrap();
        }
        writeln!(source, "  return G{links} ?? 1;\n}}").unwrap();
        source
    };
    let start = Instant::now();
    accepted(&program("1"));
    let plain = start.elapsed();
    let start = Instant::now();
    accepted(&program("v"));
    let local = start.elapsed();
    assert!(
        local < plain + plain / 2 + Duration::from_millis(500),
        "{plain:?} with no local stored, {local:?} with one"
    );
}

/// `+` beside an operand TypeScript takes as a string by its own criterion
/// (`isTypeAssignableToKind`: a union of string literals, a branded
/// string, a type parameter constrained to `string`) takes the read; beside
/// a union of number literals it is the rule's error.
#[test]
fn plus_beside_a_string_like_union_takes_the_read() {
    let prefix = "let G: number | undefined = 0;\ntype Id = string & { readonly __id: true };\n";
    for body in [
        "function f(xs: number[], s: \"a\" | \"b\"): string { G = xs[5]; return s + G; }",
        "function f(xs: number[], s: Id): string { G = xs[5]; return G + s; }",
        "function f<T extends string>(xs: number[], s: T): string { G = xs[5]; return s + G; }",
    ] {
        accepted(&format!("{prefix}{body}\n"));
    }
    assert_eq!(
        rejected(&format!(
            "{prefix}function f(xs: number[], n: 1 | 2): number {{ G = xs[5]; return n + G; }}\n"
        )),
        ["G"]
    );
}

/// A local that holds a read, checked before its reads, is walked again
/// by each round that asks it, charged its reads: a chain of rounds over
/// a local of many reads past the rounds' budget is a limit failure, a
/// short one is decided.
#[test]
fn a_local_walked_again_each_round_is_charged_its_reads() {
    let program = |links: usize| {
        let mut source = String::new();
        for i in 0..=links {
            writeln!(source, "let G{i}: number | undefined = 0;").unwrap();
        }
        source.push_str("let H: number | undefined = 0;\nexport function f(xs: number[]): number {\n  const v = xs[9];\n  if (v === undefined) { return 0; }\n");
        for _ in 0..20_000 {
            source.push_str("  v;\n");
        }
        source.push_str("  H = v;\n  G0 = xs[5];\n");
        for i in 1..=links {
            writeln!(source, "  G{i} = G{};", i - 1).unwrap();
        }
        writeln!(source, "  return G{links} ?? 1;\n}}").unwrap();
        source
    };
    accepted(&program(10));
    let (_, diagnostics) = typecheck_to_typed_ast(&program(300), FILE);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("steps of the program's rounds")),
        "{:#?}",
        diagnostics.iter().take(3).collect::<Vec<_>>()
    );
}

/// A loop head's own variable is neither a place of the rule nor a local
/// that holds a read: TypeScript narrows it to `T | undefined` by the
/// store of a stored read (INT-147); a pattern's element there is a held
/// local, and the locals of a loop's body, of a `for` head and of a clause
/// take it.
#[test]
fn a_loop_heads_variable_and_other_locals_take_the_read() {
    let prefix = "let G: number | undefined = 0; const us: (number | undefined)[] = [1]; const uss: (number | undefined)[][] = [[1]]; const o: Record<string, number> = { a: 1 };\nexport function main(xs: number[]): number { G = xs[5]; ";
    assert_eq!(
        rejected_as_inferred(&format!(
            "{prefix}for (let v of us) {{ v = G; const s: number = v; return s; }} return 0; }}"
        )),
        ["s"]
    );
    for body in [
        "for (let v of us) { v = G; return v ?? 4; }",
        "for (let v of us) { v = G; console.log(v); return 12; }",
        "for (let [v] of uss) { v = G; return v ?? 7; }",
        "for (let k in o) { let w: number | undefined = 1; w = G; return w ?? 5; }",
        "for (let i: number | undefined = 0; i !== 3; i = 3) { i = G; return i ?? 6; }",
        "switch (xs.length) { case 0: let w: number | undefined = 1; w = G; return w ?? 8; }",
        "for (const u of us) { let w: number | undefined = 1; w = G; return w ?? 11; }",
        // (A head of `unknown`, which TypeScript does not narrow by the
        // store: its reads are checked at `unknown`.)
        "const ks: unknown[] = [1]; for (let v of ks) { v = G; return v === undefined ? 13 : 0; }",
    ] {
        accepted(&format!("{prefix}{body} return 0; }}"));
    }
    // (A head of `any`, which TypeScript does not narrow by the store
    // either: no refusal of the read, whatever the lowering makes of
    // `any`.)
    assert!(
        refused(&format!(
            "{prefix}const ks: any[] = [1]; for (let v of ks) {{ v = G; return v === undefined ? 14 : 0; }} return 0; }}"
        ))
        .is_empty()
    );
}

/// A template TypeScript types as a template literal type (a const or a
/// template-literal context) is a value typed by the read: with its
/// `undefined`, which a type of `number` alone does not take (INT-147); one
/// typed `string` takes it. An assignment's value used beyond a check is
/// typed by the read too; a dispatched call's argument held for its
/// branches takes it.
#[test]
fn template_literal_types_used_assignments_and_held_arguments_take_the_read() {
    let prefix = "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nfunction k(x: `${number}` | `id-${string}`): number { return x.length; }\nfunction show(v: unknown): number { return v === undefined ? 3 : 0; }\nclass A { m(v: unknown): number { return v === undefined ? 1 : 0; } }\nclass B { m(v: unknown): number { return v === undefined ? 2 : 0; } }\nexport function f(xs: number[], o: A | B, key: \"m\"): number {\n  G = xs[5];\n  ";
    for (body, at) in [
        ("const t: `${number}` = `${G}`; return t.length;", "t"),
        ("const s: `v=${number}` = `v=${G}`; return s.length;", "s"),
        ("return k(`${G}`);", "`${G}`"),
    ] {
        assert_eq!(
            rejected_as_inferred(&format!("{prefix}{body}\n}}")),
            [at],
            "{body}"
        );
    }
    for body in [
        "const c = `${G}` as const; return c.length;",
        "const t: `${number | undefined}` = `${G}`; return t.length;",
        "return show(H = G);",
        "return (H = G) === undefined ? show(H) : 0;",
        "return `${G}`.length;",
        "return o.m(G);",
        "return o.m(G) + o.m(G);",
        "return o[key](G);",
        "H = G; return H ?? 2;",
        "return (H = G) ?? 4;",
    ] {
        accepted(&format!("{prefix}{body}\n}}"));
    }
}

/// A `case` clause's `let` of no type and no initializer holds a stored read
/// assigned to it, though the lowering may declare it around the `switch`
/// (I-728): a use at `T` throws, as one of any other local does.
#[test]
fn a_case_clauses_let_takes_the_read() {
    // (Past a `switch` with a `default` that returns, a `return` is
    // unreachable, TS7027.)
    let program = |clause: &str, declared: &str, tail: &str| {
        let after = if clause == "default" {
            ""
        } else {
            "  return 0;\n"
        };
        format!(
            "let G: number | undefined = 1;\nconst xs: number[] = [];\nexport function main(): number {{\n  G = xs[5];\n  switch (xs.length) {{\n    {clause}:\n      let v{declared};\n      v = G;\n      return v ?? 21;\n{tail}  }}\n{after}}}\n"
        )
    };
    let hoisted = "    case 1:\n      v = 2;\n      return v;\n";
    for clause in ["case 0", "default"] {
        for tail in [hoisted, ""] {
            let source = program(clause, "", tail);
            accepted(&source);
            accepted(&source.replace("v ?? 21", "v"));
            accepted(&program(clause, ": number | undefined", tail));
        }
    }
}

/// The default of a parameter of a function called where it is written
/// (an immediately invoked one, whose flow is its caller's, so TypeScript
/// narrows the read there) takes the read where the parameter's type has
/// room for `undefined`, and is the rule's error at `T`.
#[test]
fn an_immediately_invoked_functions_default_takes_the_read() {
    for body in [
        "return ((p: number | undefined = G): number => p ?? 3)();",
        "return ((p: unknown = G): number => p === undefined ? 4 : 0)();",
        "return (function (p: number | undefined = G) { return p ?? 5; })();",
    ] {
        accepted(&format!("{TAKEN_PREFIX}  {body}\n}}"));
    }
    assert_eq!(
        rejected(&format!(
            "{TAKEN_PREFIX}  return ((p: number = G): number => p + 1)();\n}}"
        )),
        ["G"]
    );
}

/// A field's initializer that stores a read and gives it (`(G = xs[5],
/// G)`) takes it where the field's type holds `undefined` without naming
/// it (`unknown`), and is the rule's error at `T`.
#[test]
fn a_fields_initializer_takes_the_read_where_its_type_holds_undefined() {
    let prefix = "let G: number | undefined = 1;\nconst xs: number[] = [];\n";
    accepted(&format!(
        "{prefix}class C {{ f: unknown = (G = xs[5], G); }}\nexport function main(): number {{ return new C().f === undefined ? 7 : 0; }}\n"
    ));
    assert_eq!(
        rejected(&format!(
            "{prefix}class C {{ f: number = (G = xs[5], G); }}\nexport function main(): number {{ return new C().f + 1; }}\n"
        )),
        ["G"]
    );
}

/// A `return` and an arrow's body take the read where the function's
/// result is written with room for `undefined` (`unknown`), and where it is
/// inferred from the read, `T | undefined` then (INT-147, I-724), which a
/// use at `T` does not take.
#[test]
fn a_written_result_and_an_inferred_one_take_the_read() {
    let prefix = "let G: number | undefined = 1;\n";
    accepted(&format!(
        "{prefix}function r(xs: number[]): unknown {{ G = xs[5]; return G; }}\nexport function main(): number {{ return r([]) === undefined ? 1 : 0; }}\n"
    ));
    accepted(&format!(
        "{prefix}export function main(): number {{ const xs: number[] = []; G = xs[5]; return ((): unknown => G)() === undefined ? 2 : 0; }}\n"
    ));
    for (declared, call) in [
        (
            "function r(xs: number[]) { G = xs[5]; return G; }\n",
            "r([])",
        ),
        ("", "(() => G)()"),
    ] {
        let program = |last: &str| {
            format!(
                "{prefix}{declared}export function main(): number {{ const xs: number[] = []; G = xs[5]; return {last}; }}\n"
            )
        };
        accepted(&program(&format!("{call} ?? 3")));
        assert_eq!(
            rejected_as_inferred(&program(&format!("{call} * 3"))),
            [call]
        );
    }
}

/// A later round walks only the reads of a new store's own flow container
/// (and of the parameter it writes): a chain of copies at the module's
/// level, or of a function's parameters, does not walk again the reads of
/// the same names in other functions.
#[test]
fn a_later_round_walks_no_read_of_another_container() {
    let program = |links: usize, parameters: bool| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nconst xs: number[] = [];\nfunction noop(): void {}\n",
        );
        for k in 0..links {
            writeln!(source, "let A{k}: number | undefined = 0;").unwrap();
        }
        for i in 0..100 {
            if parameters {
                writeln!(source, "export function f{i}(c: boolean, p: number | undefined = 1): number {{\n  if (p === undefined) {{ return 0; }}").unwrap();
            } else {
                writeln!(source, "export function f{i}(c: boolean): number {{\n  if (G === undefined) {{ return 0; }}").unwrap();
            }
            for _ in 0..100 {
                source.push_str("  if (c) { noop(); }\n");
            }
            source.push_str(if parameters {
                "  return p;\n}\n"
            } else {
                "  return G;\n}\n"
            });
        }
        if parameters {
            let arguments: Vec<String> = (0..links)
                .map(|k| format!("a{k}: number | undefined = 1"))
                .collect();
            writeln!(
                source,
                "export function chain(p: number | undefined = 1, {}): number {{\n  p = xs[5];",
                arguments.join(", ")
            )
            .unwrap();
            for k in 0..links {
                writeln!(source, "  a{k} = p;\n  p = a{k};").unwrap();
            }
            source.push_str("  return 0;\n}\n");
        } else {
            source.push_str("G = xs[5];\n");
            for k in 0..links {
                writeln!(source, "A{k} = G;\nG = A{k};").unwrap();
            }
        }
        source
    };
    for parameters in [false, true] {
        let start = Instant::now();
        accepted(&program(1, parameters));
        let small_time = start.elapsed();
        let start = Instant::now();
        accepted(&program(400, parameters));
        let large_time = start.elapsed();
        assert!(
            large_time < small_time * 4 + Duration::from_secs(2),
            "{small_time:?} for 1 link, {large_time:?} for 400 ({parameters})"
        );
    }
}

/// A cast with no check of a read TypeScript narrowed to `never` is the
/// place's read in turn, typed with `undefined` (I-704): its consumers
/// take the missing value as they take the place's read; a cast that
/// typing so makes one to its operand's own type is left out.
#[test]
fn a_cast_of_a_read_narrowed_to_never_is_the_places_read() {
    for body in [
        "if (G === undefined) { return (G as number) ?? 5; } return 0;",
        "if (G === undefined) { return `${G as number}`.length; } return 0;",
        "if (G === undefined) { return ((G as number) as number) ?? 6; } return 0;",
        "if (G === undefined) { const c = xs.length === 0; return (c ? (G as number) : G) ?? 7; } return 0;",
        "if (G === undefined) { H = G as number; return H ?? 8; } return 0;",
        "if (G === undefined) { return ((G as string) ?? \"abc\").length; } return 0;",
        "if (G === undefined) { return (G as 5) ?? 3; } return 0;",
        "if (G === undefined) { return (<number>G) ?? 11; } return 0;",
        "if (G === undefined) { show(G as number); return 1; } return 0;",
        // (A read of row `missing-value` narrowed to `never` at its own
        // check, under a cast: the read in the cast's place, I-669.)
        "if (xs[0] === undefined) { return (xs[0] as number) ?? 5; } return 0;",
        "if (xs[0] === undefined) { return ((xs[0] as number) as number) ?? 5; } return 0;",
    ] {
        accepted(&format!("{TAKEN_PREFIX}  {body}\n}}"));
    }
    // (A use at a type with no room for `undefined` stays the rule's error.)
    for body in [
        "if (G === undefined) { return (G as number) + 1; } return 0;",
        "if (G === undefined) { const k: number = G as number; return k; } return 0;",
    ] {
        assert_eq!(
            rejected(&format!("{TAKEN_PREFIX}  {body}\n}}")),
            ["G"],
            "{body}"
        );
    }
}

/// Every cast form of a stored read (with a run-time check, O-40, a check;
/// proved by assignability, carried; a `const` assertion, at its type)
/// into each consumer: what the rule decides, the post-pass decides, so no
/// program fails inside the lowering (INT-145, I-723).
#[test]
fn every_cast_of_a_stored_read_into_each_consumer_is_decided_by_both_passes() {
    let prefix = "type Brand = number & { __b: true };\nenum E { A = 1, B = 2 }\nlet G: number | undefined = 0;\nfunction take(v: unknown): number { return v === undefined ? 1 : 2; }\nfunction f(xs: number[]): number {\n  G = xs[5];\n  ";
    let casts = [
        "(G as 5)",
        "(<5>G)",
        "(G as never)",
        "(G as Brand)",
        "(G as E)",
        "(G as E.A)",
        "(G as 0 | 1)",
        "(G as number & {})",
        "(G as {})",
        "(G as unknown as number)",
        "((G as number | string) as number)",
        "(G as number | undefined)",
        "(G satisfies number as 5)",
    ];
    let consumers = [
        "{v}; return 1;",
        "return {v} ?? 1;",
        "return take({v});",
        "const n = {v}; return 1;",
        "return `${{v}}`.length;",
        "return ({v}) === undefined ? 1 : 2;",
        "switch ({v}) { default: return 1; }",
        "if (G === undefined) { return take({v}); } return 2;",
        "if (G === undefined) { return {v} ?? 1; } return 2;",
        "if (G === undefined) { return `${{v}}`.length; } return 2;",
        "if (G === undefined) { const c = xs.length === 0; return take(c ? {v} : G); } return 2;",
    ];
    for cast in casts {
        for consumer in consumers {
            let source = format!("{prefix}{}\n}}", consumer.replace("{v}", cast));
            let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
            assert!(
                diagnostics
                    .iter()
                    .all(|diagnostic| !diagnostic.message.contains("internal compiler failure")),
                "{source}\n{diagnostics:#?}"
            );
        }
    }
}

/// Each walk walked again (a cycle whose assumption fails) asks the
/// program's values again, charged the program's nodes: many such cycles
/// are decided in bounded time, past the budget by the locals' values
/// (fail-safe: each `G ?? 0` here is a check, so either answer accepts).
#[test]
fn walks_walked_again_are_decided_in_bounded_time() {
    // (Sixteen cycles a function, under TypeScript's own limit of a
    // function's flow, TS2563.)
    let program = |n: usize| {
        let mut source = String::from("let G: number | undefined = 0;\n");
        for i in 0..n {
            if i % 16 == 0 {
                if i > 0 {
                    source.push_str("  return s;\n}\n");
                }
                writeln!(
                    source,
                    "function f{i}(xs: number[], c: boolean): number {{\n  let s = 0;"
                )
                .unwrap();
            }
            writeln!(
                source,
                "  let x{i}: number | undefined = xs[{i}]; let y{i}: number | undefined = 1; do {{ y{i} = x{i}; x{i} = 1; x{i} = y{i}; }} while (c); G = x{i}; s += G ?? 0;"
            )
            .unwrap();
        }
        source.push_str("  return s;\n}\n");
        source
    };
    let start = Instant::now();
    accepted(&program(100));
    let small_time = start.elapsed();
    let start = Instant::now();
    accepted(&program(1600));
    let large_time = start.elapsed();
    assert!(
        large_time < small_time * 400 + Duration::from_secs(10),
        "{small_time:?} for 100, {large_time:?} for 1,600"
    );
}

/// A walk that runs past the re-walk budget forgets the walks and the
/// answers of none given under it, so that a local copied from it is
/// decided by its values (fail-safe): `main`'s cycle, walked after the
/// budget is spent by the cycles before it in the rounds' order, keeps the
/// rule's error at `H`.
#[test]
fn a_walk_past_the_rewalk_budget_keeps_the_error_of_a_store_copied_from_it() {
    let program = |n: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nlet H: number | undefined = 0;\n\
             export function main(): number {\n  const xs: number[] = [];\n  const c = false;\n  \
             let x: number | undefined = xs[9]; let y: number | undefined = 1;\n  \
             do { y = x; x = 1; x = y; } while (c);\n  H = y; G = x; return H + 1;\n}\n",
        );
        for i in 0..n {
            if i % 16 == 0 {
                if i > 0 {
                    source.push_str("  return 0;\n}\n");
                }
                writeln!(source, "function f{i}(xs: number[], c: boolean): number {{").unwrap();
            }
            writeln!(
                source,
                "  let x{i}: number | undefined = xs[{i}]; let y{i}: number | undefined = 1; do {{ y{i} = x{i}; x{i} = 1; x{i} = y{i}; }} while (c); G = x{i};"
            )
            .unwrap();
        }
        if n > 0 {
            source.push_str("  return 0;\n}\n");
        }
        source
    };
    for n in [0, 16, 360, 400, 640] {
        assert_eq!(rejected(&program(n)), ["H"], "{n} cycles");
    }
}

/// Past the budget of the walks walked again and forgotten, no local walk
/// runs: a cycle of copies the walks accept (I-717's) is decided by its
/// locals' values after the cycles before it spent the budget (fail-safe,
/// the rule's error at the store's read), and accepted with none before.
#[test]
fn past_the_rewalk_budget_no_local_walk_runs() {
    let program = |n: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nlet H: number | undefined = 0;\n\
             export function main(xs: number[], k: number): number {\n  \
             let a = xs[0]; let b = xs[1];\n  if (a === undefined || b === undefined) { return 0; }\n  \
             for (let i = 0; i < k; i++) { const t = a; a = b; b = t; }\n  G = a; return G + 1;\n}\n",
        );
        for i in 0..n {
            if i % 16 == 0 {
                if i > 0 {
                    source.push_str("  return 0;\n}\n");
                }
                writeln!(source, "function f{i}(xs: number[], c: boolean): number {{").unwrap();
            }
            writeln!(
                source,
                "  let x{i}: number | undefined = xs[{i}]; let y{i}: number | undefined = 1; do {{ y{i} = x{i}; x{i} = 1; x{i} = y{i}; }} while (c); H = x{i};"
            )
            .unwrap();
        }
        if n > 0 {
            source.push_str("  return 0;\n}\n");
        }
        source
    };
    accepted(&program(0));
    assert_eq!(rejected(&program(640)), ["G"]);
}

/// A walk that runs past its function's step budget forgets the walks
/// that ended inside it under an assumption of its reads: `w`'s walk ends
/// inside `v`'s, assuming that `v` holds no missing read, before `v`'s
/// copies spend the budget; `w` is then decided by its values, and its
/// copy into `H` keeps the rule's error (fail-safe). Below the budget,
/// the walks decide the same.
#[test]
fn a_walk_past_its_step_budget_forgets_the_walks_that_assumed_its_reads() {
    let program = |k: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nlet H: number | undefined = 0;\n\
             export function main(xs: number[], c: boolean, n: number): number {\n",
        );
        for i in 0..k {
            writeln!(source, "  let a{i}: number | undefined = xs[{i}];").unwrap();
        }
        source.push_str(
            "  let v: number | undefined = xs[9]; let w: number | undefined = 1;\n  do {\n    switch (n) {\n",
        );
        for i in 0..k {
            writeln!(source, "      case {}: v = a{i}; break;", i + 1).unwrap();
        }
        source.push_str(
            "      case 0: v = w; break;\n    }\n    switch (n) { case 0: w = v; break; default: break; }\n  } while (c);\n  \
             H = w; const h = H + 1;\n  G = v; return h + G;\n}\n",
        );
        source
    };
    for k in [8, 1500] {
        assert_eq!(rejected(&program(k)), ["H", "G"], "{k} copies");
    }
}

/// A use at a slot with room for `undefined` whose value TypeScript types
/// by the read (a literal it does not hold at the slot's type: a
/// destructuring's source, a literal under `satisfies` of another type; an
/// arrow's body of no written type) is of `T | undefined`, at `T` the rule's
/// error there (INT-147); a literal held at its contextual type takes the
/// read. A tagged
/// template's span is an argument of its tag: taken where the parameter
/// has room for `undefined`, the rule's error where it has none. Beside
/// an operand of the error type, the checker's error is the only one.
#[test]
fn a_value_typed_by_the_read_and_a_held_one_take_it() {
    for (body, at) in [
        ("const [a] = [G]; return a.toFixed(1).length;", "a"),
        ("const { v } = { v: G }; return v.toFixed(1).length;", "v"),
        ("[H] = [G]; return H.toFixed(1).length;", "H"),
        ("({ v: H } = { v: G }); return H.toFixed(1).length;", "H"),
        (
            "const b = [G] satisfies unknown[]; return b[0].toFixed(1).length;",
            "b[0]",
        ),
        (
            "const o = { a: G } satisfies { a: unknown }; return o.a.toFixed(1).length;",
            "o.a",
        ),
        (
            "const o = { G } satisfies { G: unknown }; return o.G.toFixed(1).length;",
            "o.G",
        ),
        (
            "const c: number | undefined = G; const o = { f: () => c } satisfies { f: () => unknown }; return o.f().toFixed(1).length;",
            "o.f()",
        ),
    ] {
        let source = format!("{TAKEN_PREFIX}  {body}\n}}");
        assert_eq!(rejected_as_inferred(&source), [at], "{source}");
        accepted(&source.replace(".toFixed(1).length", " === undefined ? 1 : 0"));
    }
    for body in [
        "const o: { a?: number } = { a: G }; return o.a ?? 5;",
        "const a: (number | undefined)[] = [G]; return a[0] ?? 7;",
        "const o: { G?: number } = { G }; return o.G ?? 5;",
        "const g = (): number | undefined => G; return g() ?? 2;",
    ] {
        accepted(&format!("{TAKEN_PREFIX}  {body}\n}}"));
    }
    let tagged = |parameter: &str| {
        format!(
            "let G: string | undefined = \"\";\nfunction tag(s: readonly string[], v: {parameter}): number {{ return 1; }}\nfunction f(ps: string[]): number {{ G = ps[5]; return tag`x${{G}}y`; }}"
        )
    };
    accepted(&tagged("unknown"));
    accepted(&tagged("string | undefined"));
    assert_eq!(rejected(&tagged("string")), ["G"]);
    let source = format!("{TAKEN_PREFIX}  H = G + nope; return H ?? 3;\n}}");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        ["Cannot find name 'nope'."],
        "{source}"
    );
}

/// An operator whose right operand is `undefined` past a read that may find no value
/// is such a read (I-1556, D-1279): stored into a place TypeScript narrows, its
/// reads at `T` are the rule's error, as those of the read alone are.
#[test]
fn an_operator_that_gives_undefined_past_a_read_is_a_store_of_the_rule() {
    let program = |value: &str, used: &str| {
        format!(
            "let H: {{ n: number }} | undefined;\nfunction f(os: {{ n: number }}[]): number {{ H = {value}; return {used}; }}\n"
        )
    };
    for value in ["os[0]", "os[0] || undefined", "os[0] ?? undefined"] {
        assert_eq!(rejected(&program(value, "H.n")).len(), 1, "{value}");
        accepted(&program(value, "H?.n ?? 1"));
    }
}
