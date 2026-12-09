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
                diagnostic.help.clone(),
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

/// The texts of the reads `source` refuses as not lowered yet: used where
/// TypeScript takes them as `T | undefined` (STC0025, owner INT-144).
fn refused(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.message.starts_with("this compiler cannot lower")
                && diagnostic.message.contains("may hold the missing value")
        })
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
            "function f(xs: number[]): number { const a: (number | undefined)[] = [0]; a[0] = xs[5]; return typeof a[0] === \"number\" ? a[0] : 3; }",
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
    ] {
        accepted(&format!("{prefix}  {body}\n}}"));
    }
    for body in [
        "switch (xs.length) { case 1: return G + 1; default: return 0; }",
        "log(G); return G + 1;",
        "switch (G) { case 1: return 1; } return 0;",
    ] {
        let source = format!("{prefix}  {body}\n}}");
        assert!(!rejected(&source).is_empty(), "{source}");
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
        // An assertion of `this` with no type takes no `undefined` out.
        ("a.x = xs[5]; a.touch(); return a.x + 1;", "a.x"),
        // A call with no effects signature keeps the path.
        (
            "const k = () => { throw new Error(\"no\"); };\n  G = xs[5]; if (G === undefined) k(); return G + 1;",
            "G",
        ),
    ] {
        let source = format!("{prefix}  {body}\n}}");
        assert_eq!(rejected(&source), [read], "{source}");
    }
}

/// A read TypeScript narrows to `never` by a check of the place after the
/// store (`G === undefined`) is `undefined` there under the row: at `T`
/// the rule's error, naming the place's type; at a check or where `T |
/// undefined` is taken, a planned refusal (INT-144, I-704). A read no
/// store of a missing value reaches is not decided.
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
    ] {
        assert_eq!(refused(&program(body)), ["G"], "{body}");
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
/// as `T | undefined` either: a value at `T`, `!`'s assertion, an
/// initializer of type `T`, a template's span into a `number`; the uses
/// where it would (an argument of an `unknown` parameter, a store
/// into another place TypeScript narrows, a captured local's initializer
/// of a type with `undefined`, a template's span, a string's `+`) are a
/// planned refusal until the post-pass retypes them (INT-144, I-693).
#[test]
fn uses_that_are_no_check_are_the_rules_error() {
    let prefix = "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nfunction show(v: unknown): void {}\nfunction f(xs: number[]): number {\n  G = xs[5];\n";
    for (body, read) in [
        ("return G;", "G"),
        ("return G!;", "G"),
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
        "let c: number | undefined = G; const g = () => c; return 0;",
        "const s: string = `${G}`; return s.length;",
        "return (\"v=\" + G).length;",
        "return (xs.length ? G : 0) === 0 ? 1 : (\"\" + (xs.length ? 0 : G)).length;",
    ] {
        let source = format!("{prefix}  {body}\n}}");
        assert_eq!(refused(&source), ["G"], "{source}");
        assert!(rejected(&source).is_empty(), "{source}");
    }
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

/// The reads and the targets around wrappers and other routes: a
/// shorthand member reads the variable, a read in parentheses is the
/// read, a target through `!` stores into the variable of its declared
/// type, a local annotated with a type that has no `undefined` is no
/// holding local, and a chain's `?.` on the place tests it.
#[test]
fn reads_and_targets_through_wrappers_and_other_routes() {
    let g = "let G: number | undefined = 0;\nlet A: number[] | undefined = [];\n";
    for (body, read) in [
        // A shorthand member reads `G`.
        (
            "function f(xs: number[]): number { G = xs[5]; const o = { G }; return o.G + 1; }",
            "G",
        ),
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

/// A function's own local that holds a read is one no closure reads by
/// its name anywhere (the post-pass takes a local by name, `free_names`):
/// where one does, the read into it is the rule's error (I-699).
#[test]
fn a_holding_local_is_one_no_closure_reads_by_name() {
    let a = "let G: number | undefined = 0;\nconst XS: number[] = [1];\nfunction a(): number { G = XS[5]; let v = G; return v ?? 1; }\n";
    accepted(a);
    assert_eq!(
        rejected(&format!(
            "{a}function b(): number {{ let v = 0; const g = () => v; return g(); }}"
        )),
        ["G"]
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
