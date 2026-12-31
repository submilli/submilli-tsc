//! The reads of row `missing-read-storage` (O-137) by which TypeScript
//! infers a type (INT-147, D-1238): the program is checked again with each
//! of the type `T | undefined`, so what TypeScript infers from one names the
//! missing value, a use at `T` of it is the rule's error (STC0041), and a
//! check takes it. And the reads beside them: a function's own local that
//! holds a stored read (D-1239), and the stores of a `JSON.stringify` that
//! gives no text (D-1240). The parity crate runs the accepted forms
//! (`tests/lowering/1200_*.ts` and on).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, ExprId, FileId, Type};

const FILE: FileId = FileId(3);

/// `G` holds what `xs[5]` finds, and helpers whose types TypeScript infers.
const PREFIX: &str = "let G: number | undefined = 0;
let H: number | undefined = 0;
function id<T>(x: T): T { return x; }
function rest<T>(...xs: T[]): T[] { return xs; }
function show(v: unknown): number { return v === undefined ? 41 : 0; }
function f(xs: number[], o: { G?: number }): number {
  G = xs[5];
  ";

fn text(source: &str, diagnostic: &Diagnostic) -> String {
    let start = usize::try_from(diagnostic.span.start).unwrap();
    let end = usize::try_from(diagnostic.span.end).unwrap();
    source[start..end].to_string()
}

/// `source`'s diagnostics, each its text and message.
fn found(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| (text(source, diagnostic), diagnostic.message.clone()))
        .collect()
}

fn accepted(source: &str) {
    let found = found(source);
    assert!(found.is_empty(), "{source}\n{found:#?}");
}

/// `source`'s one diagnostic is the rule's, at `at`.
fn rejected(source: &str, at: &str) {
    let found = found(source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert_eq!(found[0].0, at, "{source}\n{found:#?}");
    assert!(
        found[0].1.contains("may hold the missing value of a read"),
        "{source}\n{found:#?}"
    );
}

/// Each form by which TypeScript infers a type from the read: checked, it is
/// taken, and at `T` the rule's error where it is used (I-724, I-730).
#[test]
fn each_inferred_form_takes_a_check_and_rejects_a_use_at_its_type() {
    for (bind, read) in [
        ("", "id(G)"),
        ("", "id(id(G))"),
        ("", "((x) => x)(G)"),
        ("", "(function (x) { return x; })(G)"),
        ("const a = [...[G]]; const [r] = a;", "r"),
        ("const q = { ...{ a: G } };", "q.a"),
        ("const [r] = rest(...[G]);", "r"),
        ("const [r] = [G];", "r"),
        ("const { a: r } = { a: G };", "r"),
        ("const r = G; const g = () => r;", "g()"),
        ("H = (() => G)();", "H"),
        ("({ G: H } = { G });", "H"),
        ("({ G = H } = o);", "G"),
        (
            "class K { v; constructor() { this.v = G; } } const k = new K();",
            "k.v",
        ),
    ] {
        let at_type = format!("{PREFIX}{bind} return {read} + 1;\n}}");
        let checked = format!("{PREFIX}{bind} return {read} ?? 2;\n}}");
        if bind == "({ G = H } = o);" {
            // (`H` holds the read, and `G` its default.)
            let stores = |source: &str| source.replace("({ G", "H = xs[5]; ({ G");
            accepted(&stores(&checked));
            rejected(&stores(&at_type), read);
        } else if bind.starts_with("class K") {
            // (A class below the top level is not lowered, for its own
            // reason.)
            let messages = found(&checked);
            assert!(
                messages
                    .iter()
                    .all(|(_, message)| message.contains("declared below the top level")),
                "{messages:#?}"
            );
        } else {
            accepted(&checked);
            rejected(&at_type, read);
        }
    }
}

/// The rule's error at a value TypeScript infers from a read names the read,
/// keeps TypeScript's message, and points at the read and at the store.
#[test]
fn an_inferred_uses_error_names_the_read_its_store_and_the_repair() {
    let source = format!("{PREFIX}const r = id(G);\n  return r + 1;\n}}");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let error = &diagnostics[0];
    assert_eq!(
        error.message,
        "`G` may hold the missing value of a read stored into it, and TypeScript infers the type here with its `undefined`: 'r' is possibly 'undefined'."
    );
    assert!(
        error.help.iter().any(|help| help.contains(
            "check the value here, or `G` where it is read (`?? …`, or `!== undefined` first)"
        )),
        "{:#?}",
        error.help
    );
    let related: Vec<(String, &str)> = error
        .notes
        .iter()
        .map(|(span, note)| {
            let start = usize::try_from(span.start).unwrap();
            let end = usize::try_from(span.end).unwrap();
            (source[start..end].to_string(), note.as_str())
        })
        .collect();
    assert_eq!(
        related,
        [
            ("G".to_string(), "`G` is read here"),
            (
                "xs[5]".to_string(),
                "stored here: a value that may be a read that found no value"
            ),
        ]
    );
}

/// TypeScript's own errors, which it finds with the read at `T`, are
/// reported as it reports them where the later check's wider type leaves
/// them out or words them otherwise.
#[test]
fn an_error_the_later_check_leaves_out_is_reported() {
    for (body, message) in [
        (
            "let r = id(G); r = undefined; return r ?? 1;",
            "Type 'undefined' is not assignable to type 'number'.",
        ),
        (
            "const a = [...[G]]; a.push(undefined); return a.length;",
            "Argument of type 'undefined' is not assignable to parameter of type 'number'.",
        ),
        (
            "const q = { ...{ a: G } }; q.a = undefined; return 1;",
            "Type 'undefined' is not assignable to type 'number'.",
        ),
        (
            "const t: string = id(G); return t.length;",
            "Type 'number' is not assignable to type 'string'.",
        ),
    ] {
        let source = format!("{PREFIX}{body}\n}}");
        let messages: Vec<String> = found(&source)
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert_eq!(messages, [message], "{source}");
    }
}

/// So is an error that only the narrower type gives: a conditional type's
/// (TS2345), and a test of a function that is always there (TS2774).
#[test]
fn an_error_of_the_narrower_type_is_reported() {
    let tag = "type Tag<T> = undefined extends T ? \"u\" : \"d\";
class B<T> { constructor(public t: T, public tag: Tag<T>) {} }
let G: number | undefined = 0;
function f(xs: number[]): string { G = xs[5]; const z = new B(G, \"u\"); return z.tag; }
";
    let test = "let F: (() => number) | undefined = undefined;
function id<T>(x: T): T { return x; }
function f(fs: (() => number)[]): number { F = fs[5]; const r = id(F); if (r) { return 1; } return 2; }
";
    for (source, at, message) in [
        (
            tag,
            "\"u\"",
            "Argument of type '\"u\"' is not assignable to parameter of type '\"d\"'.",
        ),
        (
            test,
            "r",
            "This condition will always return true since this function is always defined.",
        ),
    ] {
        let found = found(source);
        assert!(
            found
                .iter()
                .any(|(text, found)| text == at && found.starts_with(message)),
            "{source}\n{found:#?}"
        );
    }
}

/// Where the reads are of several names, the message says that the type
/// comes from one of them.
#[test]
fn an_error_beside_reads_of_several_names_says_one_of_them() {
    let found = found(&format!(
        "{PREFIX}H = xs[6]; const a = id(G); const b = id(H) ?? 1; return a + b;\n}}"
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "a");
    assert!(
        found[0]
            .1
            .starts_with("one of `H`, `G` may hold the missing value of a read stored into it"),
        "{found:#?}"
    );
}

/// A stored read put into an array declared empty, or into a literal stored
/// into a variable of no type, is taken as it is (I-1558): it is no reason to
/// check the program again, or to reject it.
#[test]
fn an_array_declared_empty_takes_the_read() {
    for value in [
        "G",
        "[G]",
        "w ?? G",
        "(w && 3) ?? G",
        "o.G ?? G",
        "(H || xs[3]) ?? G",
    ] {
        for body in [
            format!("const a = []; a.push({value}); return a.length;"),
            format!("const a = []; a[0] = {value}; return show(a[0]);"),
            format!("K = [{value}]; return K.length;"),
        ] {
            accepted(&format!(
                "let K;\n{PREFIX}H = xs[4]; const w = xs[6]; {body}\n}}"
            ));
        }
    }
    accepted(&format!(
        "{PREFIX}const a = []; a.push(G); if (a[0] !== undefined) {{ return a[0] + 1; }} return 2;\n}}"
    ));
}

/// What an array declared empty holds, read at `T` with nothing that tests it, is
/// the rule's error, which names the read put into it (I-1558).
#[test]
fn a_use_at_its_type_of_what_an_empty_array_holds_is_rejected() {
    for (body, at) in [
        ("const a = []; a.push(G); return a[0] + 1;", "a[0]"),
        ("const a = []; a[0] = G; return a[0] + 1;", "a[0]"),
        ("const a = []; a.push([G]); return a[0][0] + 1;", "a[0][0]"),
        ("K = [G]; return K[0] + 1;", "K[0]"),
        // (A local's read there throws at the run, whatever is beside it.)
        ("const v = G; id(v); K = [G]; return K[0] + 1;", "K[0]"),
    ] {
        rejected(&format!("let K;\n{PREFIX}{body}\n}}"), at);
    }
    for body in [
        "const a = []; a.push(G); return a[0] ?? 1;",
        "const a = []; a.push(xs.length); return a[0] + 1;",
        "const a = []; const v = G; a.push(v ?? 3); return a[0] + 1;",
    ] {
        accepted(&format!("{PREFIX}{body}\n}}"));
    }
}

/// The types of the expressions of `source` whose text is `text`.
fn types_of(source: &str, text: &str) -> Vec<Type> {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    let place = |at: u32| usize::try_from(at).unwrap();
    (0..typed_ast.exprs_len())
        .map(|index| typed_ast.try_expr(ExprId(u32::try_from(index).unwrap())))
        .map(Result::unwrap)
        .filter(|expr| source.get(place(expr.span.start)..place(expr.span.end)) == Some(text))
        .map(|expr| expr.ty.clone())
        .collect()
}

/// A use whose type TypeScript infers from a local that holds a stored read is
/// typed with the read's `undefined` (I-1555), in each function that has no error
/// at those types: another's keeps its local's read, which throws at the run.
#[test]
fn a_use_inferred_from_a_holding_local_is_typed_by_the_read_in_each_function() {
    let maybe = Type::union(vec![Type::Number, Type::Undefined]);
    let taken = "function a(xs: number[]): number { G = xs[5]; const v = G; return id(v) ?? 2; }";
    // (`+ 1` is an error at `number | undefined`, and `a[0].toFixed(1)` one of the
    // profile's: neither program has an error as TypeScript types it.)
    let at_type = "function b(xs: number[]): number { G = xs[5]; const w = G; return id(w) + 1; }";
    let tested = "function c(xs: number[]): string { G = xs[5]; const a = []; a.push(G); if (a[0] !== undefined) { return a[0].toFixed(1); } return \"\"; }";
    let nested = "function d(xs: number[]): number { const g = (): number => { G = xs[5]; const z = G; return id(z) + 1; }; return g(); }";
    let prefix = "let G: number | undefined = 0;\nfunction id<T>(x: T): T { return x; }\n";
    for others in [
        vec![],
        vec![at_type],
        vec![tested],
        vec![nested],
        vec![at_type, tested, nested],
    ] {
        for is_first in [true, false] {
            let mut functions = others.clone();
            functions.insert(if is_first { 0 } else { others.len() }, taken);
            let source = format!("{prefix}{}\n", functions.join("\n"));
            assert_eq!(
                types_of(&source, "id(v)"),
                std::slice::from_ref(&maybe),
                "{source}"
            );
            for (other, call) in [(at_type, "id(w)"), (nested, "id(z)")] {
                if others.contains(&other) {
                    assert_eq!(types_of(&source, call), [Type::Number], "{source}");
                }
            }
        }
    }
    // An array's is an error of the program's, whatever is beside it.
    let stored =
        "function e(xs: number[]): number { G = xs[5]; const a = []; a.push(G); return a[0] + 1; }";
    for others in [
        vec![taken],
        vec![taken, at_type],
        vec![at_type],
        vec![taken, tested],
    ] {
        let source = format!("{prefix}{}\n{stored}\n", others.join("\n"));
        rejected(&source, "a[0]");
    }
}

/// `source` with the prelude of the trials' tests.
fn tried(functions: &str) -> String {
    format!(
        "let G: number | undefined = 0;\nlet H: number | undefined = 0;\nconst xs: number[] = [];\nfunction id<T>(x: T): T {{ return x; }}\n{functions}\n"
    )
}

/// An error in a function that holds none of the reads leaves only those that
/// give it as they were (I-1675), by whatever way the type comes there: a
/// result TypeScript infers, a method's, one through others, a nested
/// function's, or a property typed by its constructor.
#[test]
fn an_error_elsewhere_leaves_only_the_reads_that_give_it() {
    let maybe = Type::union(vec![Type::Number, Type::Undefined]);
    let taken = "function k(): number { G = xs[5]; const v = G; return id(v) ?? 2; }";
    let store = "G = xs[5]; const w = G;";
    for others in [
        format!(
            "function g() {{ {store} return id(w); }}\nfunction h(): number {{ return g() + 1; }}"
        ),
        format!(
            "const g = () => {{ {store} return {{ a: id(w) }}; }};\nfunction h(): number {{ return g().a + 1; }}"
        ),
        format!(
            "class C {{ m() {{ {store} return id(w); }} }}\nfunction h(): number {{ return new C().m() + 1; }}"
        ),
        format!(
            "class C {{ p; constructor() {{ {store} this.p = id(w); }} }}\nfunction h(): number {{ return new C().p + 1; }}"
        ),
        format!(
            "function g() {{ {store} return id(w); }}\nfunction j() {{ return g(); }}\nconst made = j();\nfunction h(): number {{ return made + 1; }}"
        ),
        format!(
            "function h(): number {{ const g = () => {{ {store} return id(w); }}; return g() + 1; }}"
        ),
    ] {
        for source in [format!("{taken}\n{others}"), format!("{others}\n{taken}")] {
            let source = tried(&source);
            assert_eq!(
                types_of(&source, "id(v)"),
                std::slice::from_ref(&maybe),
                "{source}"
            );
            assert_eq!(types_of(&source, "id(w)"), [Type::Number], "{source}");
        }
    }
}

/// A read whose result is another type at a trial, in a function that is not the
/// one that gives the error, is set aside with it and then taken: only the one
/// that fails alone is left out. So is one of a function that holds both.
#[test]
fn the_reads_set_aside_are_tried_by_halves() {
    let maybe = Type::union(vec![Type::Number, Type::Undefined]);
    // (Six functions of another result, whose callers test it, and the one whose
    // caller does not, at each place among them.)
    for bad in 0..7 {
        let mut source = String::new();
        for function in 0..7 {
            let last = if function == bad { "+ 1" } else { "?? 1" };
            writeln!(
                source,
                "function g{function}() {{ G = xs[5]; const v{function} = G; return id(v{function}); }}\nfunction h{function}(): number {{ return g{function}() {last}; }}"
            )
            .unwrap();
        }
        let source = tried(&source);
        for function in 0..7 {
            let expected = if function == bad {
                &Type::Number
            } else {
                &maybe
            };
            assert_eq!(
                types_of(&source, &format!("id(v{function})")),
                std::slice::from_ref(expected),
                "{function} of {source}"
            );
        }
    }
    let one = tried(
        "function f(): number { G = xs[5]; H = xs[6]; const v = G; const w = H; return (id(v) ?? 2) + id(w) + 1; }",
    );
    assert_eq!(types_of(&one, "id(v)"), std::slice::from_ref(&maybe));
    assert_eq!(types_of(&one, "id(w)"), [Type::Number]);
}

/// Many reads that give an error, more than the trials tell apart one by one, cost
/// no other its type, wherever it is written: beside them in one function, shared by
/// their functions, or one more result where theirs are used.
#[test]
fn many_reads_that_give_an_error_cost_no_other_its_type() {
    let maybe = Type::union(vec![Type::Number, Type::Undefined]);
    let shared = "function k() { G = xs[5]; const v = G; return id(v); }".to_owned();
    for count in [5, 20] {
        let each = |line: &dyn Fn(usize) -> String| -> String {
            (0..count).map(line).collect::<Vec<_>>().join("\n")
        };
        let bad = |n: usize| format!("G = xs[0]; const w{n} = G;");
        let one = format!(
            "function f(): number {{ let s = 0; {} return s + (k() ?? 1); }}",
            each(&|n| format!("{} s += id(w{n}) + 1;", bad(n)))
        );
        let apart = each(&|n| {
            format!(
                "function f{n}(): number {{ {} return id(w{n}) + 1 + (k() ?? 1); }}",
                bad(n)
            )
        });
        let results = format!(
            "{}\nfunction f(): number {{ return {} + (k() ?? 1); }}",
            each(&|n| format!("function g{n}() {{ {} return id(w{n}); }}", bad(n))),
            (0..count)
                .map(|n| format!("(g{n}() + 1)"))
                .collect::<Vec<_>>()
                .join(" + ")
        );
        // (The error is of the call, which starts in the function and ends past it.)
        let called = format!(
            "function s(x: number[]) {{ return x.length; }}\nfunction f() {{ return s(function () {{ {} return [{}k() ?? 1]; }}()); }}",
            each(&bad),
            (0..count)
                .map(|n| format!("id(w{n}), "))
                .collect::<Vec<_>>()
                .concat()
        );
        for others in [one, apart, results, called] {
            for functions in [[&others, &shared], [&shared, &others]] {
                let source = tried(&format!("{}\n{}", functions[0], functions[1]));
                assert_eq!(
                    types_of(&source, "id(v)"),
                    std::slice::from_ref(&maybe),
                    "{source}"
                );
                assert_eq!(types_of(&source, "id(w0)"), [Type::Number], "{source}");
            }
        }
    }
}

/// The array's reads are tried apart from the locals' where all give an error, and
/// those that give one of the profile's stay as they were, not every array's.
#[test]
fn an_arrays_reads_stay_as_they_were_only_where_they_give_the_error() {
    let maybe = Type::union(vec![Type::Number, Type::Undefined]);
    let source = tried(
        "function a(): number { G = xs[5]; const b = []; b.push(G); return b[0] ?? 1; }
function g() { G = xs[5]; const c = []; c.push(G); return c; }
function t(): string { const d = g(); if (d[0] !== undefined) { return d[0].toFixed(1); } return \"\"; }
function k(): number { G = xs[5]; const v = G; return id(v) ?? 2; }",
    );
    assert_eq!(types_of(&source, "b[0]"), std::slice::from_ref(&maybe));
    assert_eq!(types_of(&source, "id(v)"), std::slice::from_ref(&maybe));
    let numbers = Type::Array(Box::new(Type::Number));
    assert_eq!(types_of(&source, "g()"), [numbers], "{source}");
}

/// The strict comparison of a first check that a read's own type satisfies is no
/// error of the program's (I-1559); TypeScript's own is, and so is one the wider
/// type does not satisfy.
#[test]
fn a_strict_comparison_is_made_at_the_types_of_the_last_check() {
    for body in [
        "const a = [G]; const b: (number | undefined)[] = a; return b[0] ?? 1;",
        "const a = { x: G }; const b: { x?: number } = a; return b.x ?? 1;",
        "const a = new Map([[\"a\", G]]); const b: Map<string, number | undefined> = a; return b.get(\"a\") ?? 1;",
        "const wide = (y: (number | undefined)[]): number => y.length; const a = [G]; return wide(a);",
    ] {
        accepted(&format!("{PREFIX}{body}\n}}"));
    }
    for (body, at) in [
        (
            "const b: (number | undefined)[] = xs; id(G); return b.length;",
            "b",
        ),
        (
            "const a = [G]; const b: string[] = a; return b.length;",
            "b",
        ),
    ] {
        let source = format!("{PREFIX}{body}\n}}");
        let found = found(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].0, at, "{source}\n{found:#?}");
    }
}

/// A read found by the last check of a program that would need another is a
/// planned refusal (STC0025): each link of this chain is found by one check more.
#[test]
fn a_read_past_the_last_check_is_refused() {
    let program = |links: usize| {
        let mut source = String::from(
            "let G: number | undefined = 1;\nconst xs: number[] = [];\nfunction id<T>(x: T): T { return x; }\nG = xs[5];\nlet v0 = id(G); v0 = xs[5];\n",
        );
        for link in 1..links {
            writeln!(source, "let v{link} = id(v{}); v{link} = xs[5];", link - 1).unwrap();
        }
        writeln!(source, "let last; last = v{};", links - 1).unwrap();
        source
    };
    for links in [1, 2] {
        accepted(&program(links));
    }
    let found = found(&program(3));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "v2", "{found:#?}");
    assert!(
        found[0].1.starts_with("this compiler cannot lower `v2`"),
        "{found:#?}"
    );
}

/// A program whose tree meets a limit only at the types of a trial (`id(v)?.n`
/// tests a value that TypeScript types as always there, a level more) compiles as
/// it did before the trial.
#[test]
fn a_limit_a_trial_meets_leaves_the_program_as_it_was() {
    let program = |additions: usize| {
        format!(
            "let G: {{ n: number }} | undefined = {{ n: 1 }};\nfunction id<T>(x: T): T {{ return x; }}\nfunction f(xs: {{ n: number }}[]): number {{ G = xs[5]; const v = G; return {}(id(v)?.n ?? 2){}; }}\n",
            "0 + (".repeat(additions),
            ")".repeat(additions)
        )
    };
    let source = program(1017);
    accepted(&source);
    let found = found(&program(1019));
    assert_eq!(found.len(), 1, "{found:#?}");
}

/// Many functions whose locals hold a stored read by which TypeScript infers a
/// type, each with an error at the read's type or none, take time linear in them.
#[test]
fn many_holding_locals_checked_again_take_linear_time() {
    let program = |functions: usize| {
        let mut source =
            String::from("let G: number | undefined = 0;\nfunction id<T>(x: T): T { return x; }\n");
        for function in 0..functions {
            let last = ["?? 1", "+ 1"][function % 2];
            writeln!(
                source,
                "function f{function}(xs: number[]): number {{ G = xs[5]; const v = G; const w = v; const a = []; a.push(G); return (id(w) {last}) + (a[0] ?? 1); }}"
            )
            .unwrap();
        }
        source
    };
    let time = |functions: usize| {
        let source = program(functions);
        let start = Instant::now();
        accepted(&source);
        start.elapsed()
    };
    let small = time(250);
    let large = time(2_000);
    assert!(
        large < small * 24 + Duration::from_secs(2),
        "{small:?} for 250, {large:?} for 2000"
    );
}

/// Many reads that give an error in another function, among many that give none,
/// take a number of checks that does not grow with them.
#[test]
fn many_reads_with_errors_elsewhere_take_linear_time() {
    let program = |functions: usize| {
        let mut source = String::new();
        for function in 0..functions {
            let last = ["?? 1", "+ 1", "?? 3"][function % 3];
            writeln!(
                source,
                "function g{function}() {{ G = xs[5]; const v = G; H = G ?? xs[6]; const w = H; return id(v ?? w); }}\nfunction h{function}(): number {{ return g{function}() {last}; }}"
            )
            .unwrap();
        }
        tried(&source)
    };
    let time = |functions: usize| {
        let source = program(functions);
        let start = Instant::now();
        accepted(&source);
        start.elapsed()
    };
    let small = time(125);
    let large = time(1_000);
    assert!(
        large < small * 24 + Duration::from_secs(2),
        "{small:?} for 125, {large:?} for 1000"
    );
}

/// TypeScript's own errors stay TypeScript's in a program checked again,
/// once each; and what a store that is always there reaches keeps its type.
#[test]
fn a_program_checked_again_keeps_typescripts_errors() {
    let source =
        format!("{PREFIX}const n: string = xs.length;\n  const r = id(G);\n  return r + nope;\n}}");
    let messages: Vec<String> = found(&source)
        .into_iter()
        .map(|(_, message)| message)
        .collect();
    assert!(
        messages.contains(&"Type 'number' is not assignable to type 'string'.".to_string()),
        "{messages:#?}"
    );
    assert_eq!(
        messages
            .iter()
            .filter(|message| message.starts_with("Cannot find name 'nope'"))
            .count(),
        1,
        "{messages:#?}"
    );
    accepted(&format!(
        "{PREFIX}H = 4; const r = id(H); return r + (id(G) ?? 1);\n}}"
    ));
}

/// A chain in which each inferred value is stored into the next place is
/// taken whole, however long: the second check infers every link's type from
/// the first link's read.
#[test]
fn a_chain_of_inferred_stores_is_taken_whole() {
    let program = |links: usize| {
        let mut source = String::from(
            "function id<T>(x: T): T { return x; }\nlet P0: number | undefined = 0;\n",
        );
        for link in 1..=links {
            writeln!(source, "let P{link}: number | undefined = 0;").unwrap();
        }
        source.push_str("function f(xs: number[]): number {\n  P0 = xs[5];\n");
        for link in 1..=links {
            writeln!(source, "  P{link} = id(P{});", link - 1).unwrap();
        }
        writeln!(source, "  return P{links} ?? 1;\n}}").unwrap();
        source
    };
    for links in [1, 2, 3, 12, 40] {
        accepted(&program(links));
    }
}

/// A `??` or a `||` whose operands both may be missing gives the right one's
/// `undefined`, though TypeScript, which types the left one with none, leaves
/// it out of the operator's type: under each inferring form it is taken at a
/// check, and at `T` it is the rule's error.
#[test]
fn an_operator_of_two_stored_reads_is_typed_by_both() {
    let program = |stored: &str, operator: &str, form: &str, last: &str| {
        let value = form.replace('E', operator);
        format!(
            "interface O {{ k: number }}
let G: O | undefined = {{ k: 1 }}; let H: O | undefined = {{ k: 1 }}; let N: number | undefined = 0;
const q: {{ v: O | undefined }} = {{ v: undefined }};
function id<T>(x: T): T {{ return x; }}
function use(v: unknown): void {{}}
function f(xs: O[], ns: number[]): void {{
  G = xs[5]; H = xs[6]; N = ns[5]; q.v = xs[7];{stored}
  const r = {value}; {last}
}}"
        )
    };
    let forms = [
        "id(E)",
        "[E][0]",
        "({ a: E }).a",
        "(() => E)()",
        "id([E])[0]",
        "new Map([[\"k\", E]]).get(\"k\")!",
        "[...[E]][0]",
        "((x) => x)(E)",
    ];
    for (operator, ty) in [
        ("(G ?? H)", "O"),
        ("(G || H)", "O"),
        ("(q.v ?? H)", "O"),
        ("((G ?? q.v) ?? H)", "O"),
        ("(G ?? (q.v ?? H))", "O"),
        ("((ns.length ? G : q.v) ?? H)", "O"),
        ("(G?.k ?? N)", "number"),
        ("((G ?? H)?.k ?? N)", "number"),
    ] {
        for form in forms {
            // (`!` is a check, which takes the operator's missing value.)
            if !form.ends_with('!') {
                let at_type = program("", operator, form, &format!("const n: {ty} = r; use(n);"));
                let found = found(&at_type);
                assert_eq!(found.len(), 1, "{at_type}\n{found:#?}");
                assert_eq!(found[0].0, "n", "{at_type}\n{found:#?}");
                assert!(
                    found[0]
                        .1
                        .contains("may hold the missing value of a read stored into it"),
                    "{at_type}\n{found:#?}"
                );
            }
            accepted(&program(
                "",
                operator,
                form,
                "if (r === undefined) { return; } use(r);",
            ));
        }
    }
    // A left operand that is always there: the value is `T`.
    accepted(&program(
        " const here: O = { k: 3 };",
        "(here ?? H)",
        "id(E)",
        "const n: O = r; use(n);",
    ));
    // An element's read (whatever its key), a local that holds a read, a cast
    // of a read, and a text, beside a stored read: the check that types both
    // with their `undefined` takes them where the use does (I-1555).
    for operand in [
        "xs[7]",
        "xs[ns.length]",
        "xs[ns.length + 1]",
        "xs[-1]",
        "l",
        "(G as O)",
        "(G || xs[2])",
        "[xs[3]][0]",
        "(xs[7] ?? G)",
    ] {
        for form in ["id(E)", "[E]", "({ a: E }).a"] {
            accepted(&program(
                " const l = G;",
                &format!("({operand} ?? H)"),
                form,
                "use(r);",
            ));
        }
    }
    accepted(&program("", "(xs[7]?.k ?? N)", "id(E)", "use(r);"));
    accepted(
        "let S: string | undefined = \"\";
function id<T>(x: T): T { return x; }
function f(u: unknown, ss: string[]): void { S = ss[5]; const r = id(JSON.stringify(u) ?? S); }",
    );
}

/// The checks of a program each have the program's allowances: one that
/// checks within a limit is not past it when it is checked again.
#[test]
fn each_check_has_the_programs_allowances() {
    let states = 240_usize;
    let steps: Vec<String> = (0..states)
        .map(|state| format!("{state}: {}", (state + 1) % states))
        .collect();
    let program = |stored: &str| {
        format!(
            "let G: number | undefined = 0;
function id<T>(x: T): T {{ return x; }}
function c(): boolean {{ return false; }}
const t = {{ {} }} as const;
type S = keyof typeof t;
function g(xs: number[]): number {{ {stored} }}
function f(): S {{ let s: S = 0; while (c()) {{ s = t[s]; }} s = 0; while (c()) {{ s = t[s]; }} return s; }}
",
            steps.join(", ")
        )
    };
    accepted(&program("G = xs[5]; return id(G) ?? 1;"));
    let messages: Vec<String> = found(&program(
        "const q: string = 1; G = xs[5]; return id(G) ?? 1;",
    ))
    .into_iter()
    .map(|(_, message)| message)
    .collect();
    assert_eq!(
        messages,
        ["Type 'number' is not assignable to type 'string'."]
    );
}

/// A function's own local that holds a stored read is taken as that read is
/// where its use has room for `undefined` (I-729), and is checked at `T`; a
/// local that holds only a read that may find no value stays row
/// `missing-value`'s.
#[test]
fn a_holding_local_takes_the_read_where_its_use_has_room() {
    for declared in [
        "let v; v = G;",
        "let v: number | undefined; v = G;",
        "const v = G;",
    ] {
        for last in [
            "show(v)",
            "`${v}`.length",
            "(\"\" + v).length",
            "(v ?? 3)",
            "show(xs.length ? v : 1)",
        ] {
            accepted(&format!("{PREFIX}{declared} return {last};\n}}"));
        }
    }
    accepted(&format!("{PREFIX}const v = xs[5]; return show(v);\n}}"));
}

/// A stored read assigned to a local TypeScript types by an initializer that
/// is one (`let r = G; r = G`), itself or through another local: both type it
/// (`T | undefined`). One typed by anything else has no room for the read.
#[test]
fn a_local_typed_by_a_stored_read_takes_another() {
    for bind in [
        "let r = G; r = G;",
        "let r = G; r = 1; r = G;",
        "let a = G; let r = a; r = G;",
        "let r = xs.length ? G : 5; r = G;",
        "let r = G; for (const x of xs) { if (r === undefined || x > r) { r = G; } }",
    ] {
        accepted(&format!("{PREFIX}{bind} return r ?? 2;\n}}"));
        accepted(&format!("{PREFIX}{bind} return show(r);\n}}"));
    }
    rejected(&format!("{PREFIX}let r = G; r = G; return r + 1;\n}}"), "r");
    for bind in [
        "let r = 5; r = G;",
        "let r = xs[0]; r = G;",
        "let r = xs.length; r = G;",
    ] {
        rejected(&format!("{PREFIX}{bind} return r;\n}}"), "G");
    }
}

/// The stores of a `JSON.stringify` that gives no text (I-1017): O-126
/// accepts every program, so a text the rule cannot take where it is read is
/// no store of the rule, and never the reason of an error.
#[test]
fn a_texts_store_is_never_the_reason_of_an_error() {
    let prefix = "let S: string | undefined = \"\";\nfunction id<T>(x: T): T { return x; }\nfunction f(v: unknown, ys: string[]): number {\n  S = JSON.stringify(v);\n  ";
    for body in [
        "return S === undefined ? 1 : 0;",
        "return (S ?? \"\").length;",
        "return S.length;",
        "return id(S).length;",
        "const [t] = [S]; return t.length;",
        "const t = S; return t.length;",
    ] {
        accepted(&format!("{prefix}{body}\n}}"));
    }
    // Beside a read that may find no value, which is the rule's.
    let found = found(&format!(
        "{prefix}if (ys.length) {{ S = ys[5]; }} return S.length;\n}}"
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "S", "{found:#?}");
}

/// Many locals typed by a stored read, by one another, each assigned one,
/// take time linear in them.
#[test]
fn many_locals_typed_by_stored_reads_take_linear_time() {
    let time = |links: usize| {
        let mut source = String::from(
            "let G: number | undefined = 0;\nfunction f(xs: number[]): number {\n  G = xs[5];\n  let a0 = G;\n",
        );
        for link in 1..=links {
            writeln!(source, "  let a{link} = a{}; a{link} = G;", link - 1).unwrap();
        }
        source.push_str("  return a0 ?? 1;\n}\n");
        let start = Instant::now();
        let messages = found(&source);
        let elapsed = start.elapsed();
        assert!(
            messages
                .iter()
                .all(|(_, message)| message.contains("may hold the missing value of a read")),
            "{:#?}",
            messages.first()
        );
        elapsed
    };
    let small = time(200);
    let large = time(1_600);
    assert!(
        large < small * 24 + Duration::from_secs(3),
        "{small:?} for 200, {large:?} for 1600"
    );
}

/// Many reads checked again, each with its error, take time linear in them.
#[test]
fn many_reads_checked_again_take_linear_time() {
    let program = |functions: usize, last: &str| {
        let mut source =
            String::from("let G: number | undefined = 0;\nfunction id<T>(x: T): T { return x; }\n");
        for function in 0..functions {
            writeln!(
                source,
                "function f{function}(xs: number[]): number {{ G = xs[5]; const r = id(G); return r {last}; }}"
            )
            .unwrap();
        }
        source
    };
    for (last, errors) in [("?? 1", false), ("+ 1", true)] {
        let time = |functions: usize| {
            let source = program(functions, last);
            let start = Instant::now();
            let found = found(&source);
            let elapsed = start.elapsed();
            assert_eq!(!found.is_empty(), errors, "{last}: {:#?}", found.first());
            elapsed
        };
        let small = time(500);
        let large = time(4_000);
        assert!(
            large < small * 24 + Duration::from_secs(2),
            "{last}: {small:?} for 500, {large:?} for 4000"
        );
    }
}
