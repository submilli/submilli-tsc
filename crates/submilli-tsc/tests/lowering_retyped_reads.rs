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
use submilli_front_end::{Diagnostic, FileId};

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
    // of a read, and a text, which no check types so: the rule's error at the
    // read.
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
        let source = program(
            " const l = G;",
            &format!("({operand} ?? H)"),
            "id(E)",
            "use(r);",
        );
        let found = found(&source);
        assert!(
            found.iter().any(|(at, message)| at == "H"
                && message.contains("may hold the missing value of a read stored into it")),
            "{source}\n{found:#?}"
        );
    }
    rejected(&program("", "(xs[7]?.k ?? N)", "id(E)", "use(r);"), "N");
    rejected(
        "let S: string | undefined = \"\";
function id<T>(x: T): T { return x; }
function f(u: unknown, ss: string[]): void { S = ss[5]; const r = id(JSON.stringify(u) ?? S); }",
        "S",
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
