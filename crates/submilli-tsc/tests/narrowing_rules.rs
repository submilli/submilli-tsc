//! The `strict` narrowing rows (PRF-028, `narrowing_rules`; D-989): what
//! this language profile does not narrow and TypeScript does, an error at a
//! read whose use needs the narrowed type and none where the use takes the
//! type before it. STC0079 of rows `getter-narrowing` (O-38),
//! `stable-predicate-reference` (O-37) and `closure-assignment-extent`
//! (O-39), STC0080 of `declared-never-calls` and `self-referencing-iife`
//! (O-39), STC0081 of `narrowed-this-member-write` (O-173). Each table
//! holds the programs a rule rejects and, beside them, the ones it does
//! not.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{
    Diagnostic, FileId, FrontEnd, GenericParameters, PackageDeclaration, Param, PredicateKind,
    PredicateSubject, ScriptRequest, Span, Type, TypePredicate, ValueKind, ValueSymbol,
};
use submilli_tsc::{FeaturedFrontEnd, Features};

const FILE: FileId = FileId(0);

/// What the programs of the tables share.
const HEAD: &str = "type Box = { v: string | number };
type Maybe = { v: string | null };
function isNum(x: unknown): x is number { return typeof x === \"number\"; }
function assert(c: boolean): asserts c { if (!c) { throw new Error(\"no\"); } }
function assertNum(x: unknown): asserts x is number { if (typeof x !== \"number\") { throw new Error(\"no\"); } }
function touch(o: Box): void { o.v = \"s\"; }
function take(x: string | null): void {}
function len(x: string): number { return x.length; }
";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::ALL, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// The row a message is of, by the words only it has.
fn row(message: &str) -> &'static str {
    for (words, row) in [
        ("reads the getter", "getter"),
        ("reads an element, which", "element"),
        (
            "reads a property that the call which tested it",
            "predicate",
        ),
        ("is read in a function that an assignment of", "closure"),
        ("ends the code after it, but it may call", "never"),
        ("names the function it is in, which is called", "iife"),
        (
            "to a member of a narrowed 'this' that the class",
            "this write",
        ),
        (
            "removes a member of a narrowed 'this' that the class",
            "this delete",
        ),
        ("this compiler cannot lower", "not lowered"),
    ] {
        if message.contains(words) {
            return row;
        }
    }
    "other"
}

/// The errors of `source`: the text each spans, and its row (the message
/// of an error of no narrowing row).
fn found(source: &str) -> Vec<(String, String)> {
    located(source, &diagnostics(source))
}

/// [`found`] of the errors `diagnostics` of `source`.
fn located(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            let row = match row(&diagnostic.message) {
                "other" => diagnostic.message.clone(),
                row => row.to_string(),
            };
            (source[start..end].to_string(), row)
        })
        .collect()
}

/// Each program (after [`HEAD`]) gives exactly the errors beside it.
#[track_caller]
fn holds(rows: &[(&str, &[(&str, &str)])]) {
    let mut wrong = String::new();
    for (program, expected) in rows {
        let found = found(&format!("{HEAD}{program}\n"));
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(text, row)| ((*text).to_string(), (*row).to_string()))
            .collect();
        if found != expected {
            let _ = writeln!(
                wrong,
                "{program}\n  expected {expected:?}\n  found    {found:?}"
            );
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// The one error of `source`, whole.
#[track_caller]
fn one(source: &str) -> (String, Vec<String>) {
    let mut found = diagnostics(source);
    assert_eq!(found.len(), 1, "{found:?}");
    let error = found.remove(0);
    (error.message, error.help)
}

/// Whether the check of `source` ends within the bound the suite's other
/// large programs have.
#[track_caller]
fn in_bounded_time(what: &str, source: &str) -> Vec<Diagnostic> {
    let started = Instant::now();
    let found = diagnostics(source);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(30), "{what}: {took:?}");
    found
}

// ---- the messages and their repairs ----

#[test]
fn each_row_says_what_it_rejects_and_how_to_repair_it() {
    let (message, help) = one(
        "class C { get g(): string | null { return \"a\"; } }\nfunction f(c: C): number {\n  if (c.g !== null) { return c.g.length; }\n  return 0;\n}\n",
    );
    assert_eq!(
        message,
        "'c.g' reads the getter 'g', which may give another value at each read, so no test or write narrows it: TypeScript types it 'string' here, this language profile 'string | null'."
    );
    assert_eq!(
        help,
        [
            "read it once into a `const` before the test (`const value = c.g;`), then test and use `value`"
        ]
    );

    let (message, help) = one(
        "function f(xs: (string | null)[]): number {\n  if (xs[0] !== null) { return xs[0].length; }\n  return 0;\n}\n",
    );
    assert_eq!(
        message,
        "'xs[0]' reads an element, which no test or write narrows: TypeScript types it 'string' here, this language profile 'string | null'."
    );
    assert_eq!(
        help,
        [
            "read it once into a `const` before the test (`const value = xs[0];`), then test and use `value`"
        ]
    );

    let (message, help) = one(
        "type Box = { v: string | number };\nfunction isNum(x: unknown): x is number { return typeof x === \"number\"; }\nfunction f(o: Box): number {\n  if (isNum(o.v)) { return o.v + 1; }\n  return 0;\n}\n",
    );
    assert_eq!(
        message,
        "'o.v' reads a property that the call which tested it, or code after the test, may have changed, so the test does not narrow it: TypeScript types it 'number' here, this language profile 'string | number'."
    );
    assert_eq!(
        help,
        [
            "read it once into a `const` before the test (`const value = o.v;`), then test and use `value`"
        ]
    );

    let (message, help) = one(
        "function f(): string {\n  let x: string | number = \"a\", h = (): string => \"\", z = (x = (h = () => x, 2));\n  return h();\n}\n",
    );
    assert_eq!(
        message,
        "'x' is read in a function that an assignment of 'x' creates, and the function runs after the assignment, so no test before it narrows 'x': TypeScript types it 'string' here, this language profile 'string | number'."
    );
    assert_eq!(
        help,
        [
            "create the function after the assignment, in a statement of its own, or test the variable in the function before using it"
        ]
    );

    let (message, help) = one(
        "function fail(): never { throw new Error(\"no\"); }\nconst loop = () => { while (true) {} };\nfunction f(b: boolean): number {\n  const g = b ? fail : loop;\n  (g(), 0);\n}\n",
    );
    assert_eq!(
        message,
        "The call of 'g' ends the code after it, but it may call 'loop', whose return type 'never' is inferred: in this language profile only a call of functions declared ': never' does."
    );
    assert_eq!(
        help,
        [
            "annotate the function's return type (`: never`), or call it in a statement of its own, which does not end the code after it"
        ]
    );

    let (message, help) = one(
        "function f(): void {\n  let x: string | undefined = \"a\";\n  (function r(k: number): void {\n    const y: string = x;\n    x = undefined;\n    if (k > 0) { r(k - 1); }\n  })(1);\n}\n",
    );
    assert_eq!(
        message,
        "'r' names the function it is in, which is called where it is written and uses 'x' of the code around it: TypeScript reads such a body as run once, so what it narrows 'x' to does not hold when 'r' runs again."
    );
    assert_eq!(
        help,
        [
            "declare the function in a statement of its own (`function visit() { … }`) and call it: TypeScript then reads its body as code that runs at each call"
        ]
    );

    let (message, help) = one(
        "class C { m(): void { if (\"z\" in this) { this.z = 5; } } }\nclass D extends C { z: string = \"\"; }\n",
    );
    assert_eq!(
        message,
        "'this.z' writes a value of the type '5' to a member of a narrowed 'this' that the class 'D', which 'this' may be an instance of, declares as 'string'."
    );
    assert_eq!(
        help,
        [
            "write through the class's own instance after `this instanceof D`, or write a value of the declared type (`string`)"
        ]
    );
}

#[test]
fn each_repair_is_accepted() {
    holds(&[
        (
            "class C { get g(): string | null { return \"a\"; } }
function f(c: C): number { const value = c.g; if (value !== null) { return value.length; } return 0; }",
            &[],
        ),
        (
            "function f(xs: (string | null)[]): number { const value = xs[0]; if (value !== null) { return value.length; } return 0; }",
            &[],
        ),
        (
            "function f(o: Box): number { const value = o.v; if (isNum(value)) { return value + 1; } return 0; }",
            &[],
        ),
        (
            "function f(): string { let x: string | number = \"a\"; let h = (): string => \"\"; x = 2; h = () => typeof x === \"string\" ? x : \"\"; return h(); }",
            &[],
        ),
        (
            "function f(): string { let x: string | number = \"a\", h = (): string => \"\", z = (x = (h = () => typeof x === \"string\" ? x : \"\", 2)); return h(); }",
            &[],
        ),
        (
            "function fail(): never { throw new Error(\"no\"); }
const loop = (): never => { while (true) {} };
function f(b: boolean): number { const g = b ? fail : loop; (g(), 0); }",
            &[],
        ),
        (
            "function fail(): never { throw new Error(\"no\"); }
const loop = () => { while (true) {} };
function f(b: boolean): number { const g = b ? fail : loop; g(); return 0; }",
            &[],
        ),
        (
            "class C { m(): void { if (\"z\" in this) { this.z = \"a\"; } } }
class D extends C { z: string = \"\"; }",
            &[],
        ),
        (
            "class C { m(): void { if (this instanceof D) { this.z = \"b\"; } } }
class D extends C { z: string = \"\"; }",
            &[],
        ),
    ]);
}

// ---- getters ----

/// `body` after two classes with getters.
fn beside_getters(body: &str) -> String {
    const C: &str = "class C { get g(): string | null { return \"a\"; } static get s(): string | null { return \"a\"; } o: C2 = new C2(); }
class C2 { get g(): Maybe { return { v: \"a\" }; } accessor a: string | null = null; p: string | null = null; }
";
    format!("{C}{body}")
}

#[test]
fn a_read_through_a_getter_is_not_narrowed() {
    let program = beside_getters;
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        // By a name, a string key, a parenthesized receiver, a `!`.
        (
            program(
                "function f(c: C): number { if (c[\"g\"] !== null) { return c[\"g\"].length; } return 0; }",
            ),
            vec![("c[\"g\"]", "getter")],
        ),
        (
            program(
                "function f(c: C): number { if ((c).g !== null) { return (c).g.length; } return 0; }",
            ),
            vec![("(c).g", "getter")],
        ),
        // A getter below the read: the path reads it again.
        (
            program(
                "function f(c: C2): number { if (c.g.v !== null) { return c.g.v.length; } return 0; }",
            ),
            vec![("c.g.v", "getter")],
        ),
        (
            program(
                "function f(c: C): number { if (c.o.g.v !== null) { return c.o.g.v.length; } return 0; }",
            ),
            vec![("c.o.g.v", "getter")],
        ),
        // A static getter, an auto-accessor, an interface's, a literal's.
        (
            program("function f(): number { if (C.s !== null) { return C.s.length; } return 0; }"),
            vec![("C.s", "getter")],
        ),
        (
            program(
                "function f(c: C2): number { if (c.a !== null) { return c.a.length; } return 0; }",
            ),
            vec![("c.a", "getter")],
        ),
        (
            program(
                "interface I { get g(): string | null; p: string | null }\nfunction f(i: I): number { if (i.g !== null) { return i.g.length; } return 0; }",
            ),
            vec![
                ("i.g", "getter"),
                ("get g(): string | null;", "not lowered"),
            ],
        ),
        (
            program(
                "const l = { get g(): string | null { return null; } };\nif (l.g !== null) { len(l.g); }",
            ),
            vec![
                ("l.g", "getter"),
                ("get g(): string | null { return null; }", "not lowered"),
            ],
        ),
        // One member of a union, and an intersection's part.
        (
            program(
                "interface I { get g(): string | null; p: string | null }\nfunction f(i: I | { g: string | null }): number { if (i.g !== null) { return i.g.length; } return 0; }",
            ),
            vec![
                ("i.g", "getter"),
                ("get g(): string | null;", "not lowered"),
            ],
        ),
        (
            program(
                "interface I { get g(): string | null; p: string | null }\nfunction f(i: I & { h: number }): number { if (i.g !== null) { return i.g.length; } return 0; }",
            ),
            vec![
                ("i.g", "getter"),
                ("get g(): string | null;", "not lowered"),
            ],
        ),
        // A type parameter's constraint, and a subclass.
        (
            program(
                "function f<T extends C>(c: T): number { if (c.g !== null) { return c.g.length; } return 0; }",
            ),
            vec![("c.g", "getter")],
        ),
        (
            program(
                "class E extends C { m(): number { if (this.g !== null) { return this.g.length; } return 0; } }",
            ),
            vec![("this.g", "getter")],
        ),
    ];
    check(&rows);
}

#[test]
fn a_getters_value_is_taken_apart_or_copied() {
    let program = beside_getters;
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        // A pattern takes the getter's value again.
        (
            program(
                "function f(c: C): number { if (c.g !== null) { const { g } = c; return g.length; } return 0; }",
            ),
            vec![("g", "getter")],
        ),
        (
            program(
                "function f(c: C2): number { if (c.g.v !== null) { const { v } = c.g; return v.length; } return 0; }",
            ),
            vec![("v", "getter")],
        ),
        (
            program(
                "function f(c: C2): number { if (c.g.v !== null) { const { g: { v } } = c; return v.length; } return 0; }",
            ),
            vec![("v", "getter")],
        ),
        // The longest path alone is reported.
        (
            program(
                "class N { get n(): { v: string } | null { return null; } }\nfunction f(k: N): number { if (k.n !== null && k.n.v === \"a\") { return k.n.v.length; } return 0; }",
            ),
            vec![("k.n", "getter"), ("k.n", "getter")],
        ),
        // A field and an interface's property are paths (O-136); a spread
        // copies the value; a method's own test of a `const` is narrowed.
        (
            program(
                "function f(c: C2): number { if (c.p !== null) { return c.p.length; } return 0; }",
            ),
            vec![],
        ),
        (
            program(
                "interface I { get g(): string | null; p: string | null }\nfunction f(i: I): number { if (i.p !== null) { return i.p.length; } return 0; }",
            ),
            vec![("get g(): string | null;", "not lowered")],
        ),
        (
            program(
                "const l = { get g(): string | null { return null; } };\nconst c = { ...l };\nif (c.g !== null) { len(c.g); }",
            ),
            vec![("get g(): string | null { return null; }", "not lowered")],
        ),
        (
            program(
                "function f(c: C): number { const { g } = c; if (g !== null) { return g.length; } return 0; }",
            ),
            vec![],
        ),
        // A built-in's getter runs no code of the program, and gives
        // another value past a call alone (O-136).
        (
            program(
                "function f(m: Map<string, number>): number { if (m.size === 2) { const n: 2 = m.size; return n; } return 0; }",
            ),
            vec![],
        ),
        // Not narrowed: a read past no test.
        (
            program("function f(c: C): string | null { return c.g; }"),
            vec![],
        ),
    ];
    check(&rows);
}

/// [`holds`] of programs built in the test.
#[track_caller]
fn check(rows: &[(String, Vec<(&str, &str)>)]) {
    let rows: Vec<(&str, &[(&str, &str)])> = rows
        .iter()
        .map(|(program, expected)| (program.as_str(), expected.as_slice()))
        .collect();
    holds(&rows);
}

#[test]
fn a_write_of_an_accessor_narrows_no_read_of_it() {
    // I-359: the getter gives what it gives, whatever the setter took.
    holds(&[
        (
            "class C { static get s(): string | number { return 1; } static set s(v: string | number) {} }
function f(): number { C.s = \"a\"; return C.s.length; }",
            &[("C.s", "getter")],
        ),
        (
            "class C { get s(): string | number { return 1; } set s(v: string | number) {} }
function f(c: C): number { c.s = \"a\"; return c.s.length; }",
            &[("c.s", "getter")],
        ),
        (
            "class C { get s(): string | number { return 1; } set s(v: string | number) {} }
function f(c: C): void { c.s = \"a\"; c.s = 1; }",
            &[],
        ),
    ]);
}

// ---- elements, and the uses that take the type before the test ----

#[test]
fn an_element_is_not_narrowed() {
    holds(&[
        (
            "function f(xs: (string | null)[], i: number): number { if (xs[i] !== null) { return xs[i].length; } return 0; }",
            &[("xs[i]", "element")],
        ),
        (
            "function f(xs: readonly (string | null)[]): number { if (xs[0] !== null) { return xs[0].length; } return 0; }",
            &[("xs[0]", "element")],
        ),
        (
            "function f(xs: [string | null, number]): number { if (xs[0] !== null) { return xs[0].length; } return 0; }",
            &[("xs[0]", "element")],
        ),
        (
            "function f(xs: [string | null, number]): number { if (xs[\"0\"] !== null) { return xs[\"0\"].length; } return 0; }",
            &[("xs[\"0\"]", "element")],
        ),
        (
            "function f(xs: (string | null)[] | [string | null]): number { if (xs[0] !== null) { return xs[0].length; } return 0; }",
            &[("xs[0]", "element")],
        ),
        (
            "function f(o: { xs: (string | null)[] }): number { if (o.xs[0] !== null) { return o.xs[0].length; } return 0; }",
            &[("o.xs[0]", "element")],
        ),
        (
            "function f<T extends (string | null)[]>(xs: T): number { if (xs[0] !== null) { return xs[0]!.length; } return 0; }",
            &[],
        ),
        // By a write of it.
        (
            "function f(xs: (string | number)[]): number { xs[0] = \"a\"; return xs[0].length; }",
            &[("xs[0]", "element")],
        ),
        // By a pattern.
        (
            "function f(xs: (string | null)[]): number { if (xs[0] !== null) { const [x] = xs; return x.length; } return 0; }",
            &[("x", "element")],
        ),
        // A property of an element is a path (O-136), as a record's key.
        (
            "function f(xs: Maybe[]): number { const x = xs[0]!; if (x.v !== null) { return x.v.length; } return 0; }",
            &[],
        ),
        (
            "function f(r: Record<string, string | null>, k: string): number { if (r[k] !== null) { return r[k]!.length; } return 0; }",
            &[],
        ),
        (
            "function f(o: Maybe): number { if (o[\"v\"] !== null) { return o[\"v\"].length; } return 0; }",
            &[],
        ),
    ]);
}

/// Uses of `xs[0]`, a `(string | null)[]`'s past a test of it, that take the
/// type before the test.
const TAKEN: &[&str] = &[
    "if (xs[0]) {}",
    "if (!xs[0]) {}",
    "while (xs[0]) { break; }",
    "do { break; } while (xs[0]);",
    "for (; xs[0];) { break; }",
    "if ((xs[0])) {}",
    "if (xs[0] && b) {}",
    "if (b || xs[0]) {}",
    "if (!(xs[0] && b)) {}",
    "if ((b && xs[0]) || b) {}",
    "const t: number = xs[0] ? 1 : 0;",
    "const t: boolean = xs[0] === xs[1];",
    "const t: boolean = ys[0] === xs[0];",
    "const t: boolean = xs[0] === (box.g);",
    "const t: boolean = xs[0] === \"a\";",
    "const t: boolean = xs[0] === null;",
    "const t: boolean = xs[0] === undefined;",
    "const t: boolean = xs[0] === String(1);",
    "const t: boolean = xs[0] === typeof y;",
    "const t: boolean = !xs[0];",
    "const t: boolean = s !== xs[0];",
    "const t: string = typeof xs[0];",
    "const t: string = `${xs[0]}`;",
    "const t: string = s + xs[0];",
    "const t: string = xs[0] + s;",
    "s += xs[0];",
    "xs[0];",
    "take(xs[0]);",
    "take((xs[0]));",
    "take(b ? xs[0] : null);",
    "take(xs[0] ?? null);",
    "take(xs[0] || null);",
    "take(b ? null : xs[0]);",
    "take((s += \"x\", xs[0]));",
    "len(xs[0]!);",
    "len(xs[0] ?? s);",
    "len(xs[0] || s);",
    "take(xs[0] as string | null);",
    "const t: number = xs[0]!.length;",
    "const t: Maybe = { v: xs[0] };",
    "const t: (string | null)[] = [xs[0]];",
    "const t: Maybe[] = [{ v: xs[0] }];",
    "ys = [xs[0]];",
    "xs.push(xs[0]);",
    "switch (xs[0]) { case \"a\": break; default: }",
    "switch (s) { case xs[0]: break; }",
    "switch (xs[1]) { case xs[0]: break; default: }",
    // (A string's cases exhaust nothing.)
    "switch (xs[0]) { case \"a\": break; }",
    "const g = (): string | null => xs[0] === s ? xs[0] : null; g();",
    "if (b) { return xs[0]; }",
    "(xs[0], 1);",
    "void xs[0];",
];

/// Those that need the type the test gives.
const NEEDED: &[&str] = &[
    "len(xs[0]);",
    // A cast that the narrowed type proves.
    "len(xs[0] as string);",
    "len(<string>xs[0]);",
    // An equality that narrows another value by the read's type.
    "if (y === xs[0]) {}",
    "if (xs[0] !== y) {}",
    "if (xs[0] === (y = ys[1])) {}",
    "switch (y) { case xs[0]: break; }",
    // A type that holds the value's.
    "const t: `k-${string}` = `k-${xs[0]}`;",
    "const t: Maybe | { w: number } = { v: xs[0] };",
    "const t = b || xs[0];",
    "take(y = xs[0]);",
    "const g = () => xs[0] === s ? xs[0] : s; g();",
    "xs[0].toUpperCase();",
    "len(b ? xs[0] : s);",
    "len((s += \"x\", xs[0]));",
    "const t: string = xs[0];",
    "const t = xs[0];",
    "const t: string[] = [xs[0]];",
    "const t: { v: string } = { v: xs[0] };",
    "const t = [xs[0]];",
    "const t = { v: xs[0] };",
    "const t: number = xs[0].length;",
    "const g = (): string => xs[0] === s ? xs[0] : s; g();",
    "s = xs[0];",
    "s = b ? xs[0] : s;",
    "for (const c of xs[0]) {}",
    "const t = b && xs[0];",
    "const t: string = xs[0] satisfies string;",
    "const t: string | null = xs[0];",
    "let u: string | null = null; u = xs[0];",
    "if (b) { throw new Error(xs[0]); }",
];

#[test]
fn a_use_that_takes_the_type_before_the_test_is_accepted() {
    let program = |statement: &str| {
        format!(
            "class G {{ get g(): string | null {{ return null; }} }}\nfunction f(xs: (string | null)[], ys: (string | null)[], b: boolean, s: string, y: string | null, box: G): string | null {{\n  if (xs[0] === null) {{ return null; }}\n  {statement}\n  return null;\n}}"
        )
    };
    let mut rows: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    for statement in TAKEN {
        rows.push((program(statement), vec![]));
    }
    for statement in NEEDED {
        rows.push((program(statement), vec![("xs[0]", "element")]));
    }
    // Of an object the test narrowed to what is always truthy, and of a
    // function.
    for (statement, accepted) in [
        ("flag(!os[0]);", true),
        ("if (!os[0]) {}", true),
        ("any(os[0] || n);", true),
        ("any(os[0] && n);", true),
        ("const t: false = !os[0];", false),
        // (`t` is narrowed to what is written.)
        ("const t: boolean = !os[0];", false),
        ("const t: O = os[0] || n;", false),
        ("const t: O = os[0] ?? n;", false),
        ("const t: number = os[0] && n;", false),
        ("fs[0]();", false),
    ] {
        let read = if statement.starts_with("fs") {
            "fs[0]"
        } else {
            "os[0]"
        };
        rows.push((
            format!(
                "type O = {{ a: number }};\nfunction flag(x: boolean): void {{}}\nfunction any(x: O | number | null): void {{}}\nfunction f(os: (O | null)[], fs: ((() => void) | null)[], n: number): void {{\n  if (os[0] === null || fs[0] === null) {{ return; }}\n  {statement}\n}}"
            ),
            if accepted {
                vec![]
            } else {
                vec![(read, "element")]
            },
        ));
    }
    // A `return` of a function whose return type is inferred.
    rows.push((
        "function f(xs: (string | null)[]) { if (xs[0] !== null) { return xs[0]; } return \"\"; }"
            .to_string(),
        vec![("xs[0]", "element")],
    ));
    check(&rows);
}

#[test]
fn an_operator_on_one_kind_of_number_takes_a_literals_kind() {
    // `ns[0]` is narrowed to the literal `1`; an operator's result is a
    // `number` either way. What holds the literal needs it.
    let program = |statement: &str| {
        format!(
            "function f(ns: number[], ss: string[], ms: (number | null)[]): void {{\n  if (ns[0] !== 1 || ss[0] !== \"a\" || ms[0] === null) {{ return; }}\n  let n = 0;\n  {statement}\n}}"
        )
    };
    let mut rows: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    for statement in [
        "n = ns[0] + 1;",
        "n = 2 - ns[0];",
        "n = ns[0] * ns[0];",
        "n = ns[0] ** 2;",
        "n = 2 / ns[0];",
        "n = ns[0] % 2;",
        "n += ns[0];",
        "n -= ns[0];",
        "n *= ns[0];",
        "n /= ns[0];",
        "ns[0] += 1;",
        "ns[0]++;",
        "n = -ns[0];",
        "const t: boolean = ns[0] < 2;",
        "const t: boolean = 2 <= ns[0];",
        "const t: boolean = ns[0] > 2;",
        "const t: boolean = ns[0] >= 2;",
        "const t: boolean = ss[0] < \"b\";",
        "n = ss[0].length;",
        "n = ns[0];",
    ] {
        rows.push((program(statement), vec![]));
    }
    for (statement, read) in [
        ("const t = ns[0];", "ns[0]"),
        ("const t: 1 = ns[0];", "ns[0]"),
        ("n = ms[0] + 1;", "ms[0]"),
        ("n = -ms[0];", "ms[0]"),
        ("n += ms[0];", "ms[0]"),
        ("const t: boolean = ms[0] < 2;", "ms[0]"),
        ("ms[0]++;", "ms[0]"),
    ] {
        rows.push((program(statement), vec![(read, "element")]));
    }
    check(&rows);
}

#[test]
fn a_member_of_an_element_is_read_where_each_type_has_it_alike() {
    holds(&[
        // The same property of one type in both, and of two.
        (
            "type S = { k: \"s\"; n: number }; type T = { k: \"t\"; n: number };
function f(xs: (S | T)[]): number { if (xs[0]!.k === \"s\") { return xs[0]!.n; } return 0; }",
            &[],
        ),
        (
            "type S = { k: \"s\"; n: number }; type T = { k: \"t\"; n: string };
function f(xs: (S | T)[]): number { if (xs[0]!.k === \"s\") { return xs[0]!.n; } return 0; }",
            &[("xs[0]", "element")],
        ),
    ]);
}

// ---- predicates ----

#[test]
fn a_users_predicate_or_assertion_narrows_no_property_path() {
    holds(&[
        (
            "function f(o: Box): number { if (!isNum(o.v)) { return 0; } return o.v + 1; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { return isNum(o.v) ? o.v + 1 : 0; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { return isNum(o.v) && o.v > 1 ? 1 : 0; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { assertNum(o.v); return o.v + 1; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { assert(typeof o.v === \"number\"); return o.v + 1; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { assert(isNum(o.v)); return o.v + 1; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: { b: Box }): number { if (isNum(o.b.v)) { return o.b.v + 1; } return 0; }",
            &[("o.b.v", "predicate")],
        ),
        (
            "function f(o: Box): number { switch (true) { case isNum(o.v): return o.v + 1; default: return 0; } }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { while (isNum(o.v)) { return o.v + 1; } return 0; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { if (isNum(o.v)) { const { v } = o; return v + 1; } return 0; }",
            &[("v", "predicate")],
        ),
        (
            "class C { v: string | number = 1; m(): number { if (isNum(this.v)) { return this.v + 1; } return 0; } }",
            &[("this.v", "predicate")],
        ),
        // The path's receiver, narrowed by the call.
        (
            "type S = { k: \"s\"; v: number }; type T = { k: \"t\"; v: string };
function isS(x: S | T): x is S { return x.k === \"s\"; }
function f(o: { u: S | T }): number { if (isS(o.u)) { return o.u.v + 1; } return 0; }",
            &[("o.u", "predicate")],
        ),
        // A test after the call narrows; one before it does not.
        (
            "function f(o: Box): number { if (isNum(o.v) && typeof o.v === \"number\") { return o.v + 1; } return 0; }",
            &[],
        ),
        (
            "function f(o: { v: string | number | null }): number { assert(o.v !== null); if (typeof o.v === \"number\") { return o.v + 1; } return 0; }",
            &[],
        ),
        (
            "function f(o: { v: string | number | null }): void { assert(o.v !== null); if (typeof o.v !== \"number\") { len(o.v); } }",
            &[("o.v", "predicate")],
        ),
        // A name is a stable reference.
        (
            "function f(x: string | number): number { if (isNum(x)) { return x + 1; } return 0; }",
            &[],
        ),
        (
            "function f(x: string | number): number { assert(typeof x === \"number\"); return x + 1; }",
            &[],
        ),
        // The use takes the declared type.
        (
            "function f(o: Box): string | number { if (isNum(o.v)) { return o.v; } return 0; }",
            &[],
        ),
        // A predicate of another value.
        (
            "function f(o: Box, x: unknown): number { if (typeof o.v === \"number\" && isNum(x)) { return x; } return 0; }",
            &[],
        ),
        // Past a write of the path.
        (
            "function f(o: Box): number { if (isNum(o.v)) { o.v = 2; return o.v + 1; } return 0; }",
            &[],
        ),
        // The library's own, which run no code of the program.
        (
            "function f(o: { v: string | string[] }): number { if (Array.isArray(o.v)) { return o.v.push(\"a\"); } return 0; }",
            &[],
        ),
    ]);
}

#[test]
fn a_condition_kept_in_a_const_narrows_a_path_nothing_changed_since() {
    const RO: &str = "type Ro = { readonly v: string | number };\n";
    let program = |body: &str| format!("{RO}{body}");
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program(
                "function f(o: Ro): number { const ok = typeof o.v === \"number\"; if (ok) { return o.v + 1; } return 0; }",
            ),
            vec![],
        ),
        (
            program(
                "function f(w: Box): number { const o: Ro = w; const ok = typeof o.v === \"number\"; touch(w); if (ok) { return o.v + 1; } return 0; }",
            ),
            vec![("o.v", "predicate")],
        ),
        (
            program(
                "function f(w: Box): number { const o: Ro = w; const ok = typeof o.v === \"number\"; touch(w); if (!ok) { return 0; } return o.v + 1; }",
            ),
            vec![("o.v", "predicate")],
        ),
        // One condition in another.
        (
            program(
                "function f(w: Box, b: boolean): number { const o: Ro = w; const ok = typeof o.v === \"number\"; const both = ok && b; touch(w); if (both) { return o.v + 1; } return 0; }",
            ),
            vec![("o.v", "predicate")],
        ),
        // A predicate's call in it.
        (
            program(
                "function f(o: Ro): number { const ok = isNum(o.v); if (ok) { return o.v + 1; } return 0; }",
            ),
            vec![("o.v", "predicate")],
        ),
        // The call before the condition.
        (
            program(
                "function f(w: Box): number { const o: Ro = w; touch(w); const ok = typeof o.v === \"number\"; if (ok) { return o.v + 1; } return 0; }",
            ),
            vec![],
        ),
        // A name.
        (
            program(
                "function f(x: string | number, w: Box): number { const ok = typeof x === \"number\"; touch(w); if (ok) { return x + 1; } return 0; }",
            ),
            vec![],
        ),
    ];
    check(&rows);
}

/// A discriminant of the path kept in a `const`, which narrows a path that
/// may be written too.
#[test]
fn a_discriminant_kept_in_a_const_narrows_a_path_nothing_changed_since() {
    const TYPES: &str = "type S = { kind: \"a\"; r: number } | { kind: \"b\"; w: string };
type O = { s: S };
type Ro = { readonly s: S };
function run(): void {}
";
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        ("const kind = o.s.kind; if (kind === \"a\") { return o.s.r; }", 0),
        ("const { kind } = o.s; switch (kind) { case \"a\": return o.s.r; }", 0),
        ("run(); const kind = o.s.kind; if (kind === \"a\") { return o.s.r; }", 0),
        // A call, a write of the path's, or of its root, between.
        ("const kind = o.s.kind; run(); if (kind === \"a\") { return o.s.r; }", 1),
        ("const { kind } = o.s; run(); if (kind === \"a\") { return o.s.r; }", 1),
        ("const { kind: k } = o.s; run(); if (k === \"a\") { return o.s.r; }", 1),
        ("const kind = o.s.kind; p.s = q.s; if (kind === \"a\") { return o.s.r; }", 1),
        ("const kind = o.s.kind; o = p; if (kind === \"a\") { return o.s.r; }", 1),
        ("const kind = o.s.kind; run(); switch (kind) { case \"a\": return o.s.r; }", 1),
        (
            "const kind = o.s.kind; run(); switch (true) { case kind === \"a\": return o.s.r; }",
            1,
        ),
        // In a condition kept in a `const` itself, of a constant path.
        (
            "const kind = q.s.kind; const ok = kind === \"a\"; run(); if (ok) { return q.s.r; }",
            1,
        ),
        ("const kind = q.s.kind; const ok = kind === \"a\"; if (ok) { return q.s.r; }", 0),
        // The assertion's own call may change it.
        ("const kind = o.s.kind; assert(kind === \"a\"); return o.s.r;", 1),
        ("const { kind } = o.s; assert(kind === \"a\"); return o.s.r;", 1),
        // In a function that runs later.
        (
            "const kind = o.s.kind; const g = (): number => kind === \"a\" ? o.s.r : 0; return g();",
            1,
        ),
        // Of another path, or no `const`.
        (
            "const kind = p.s.kind; run(); if (o.s.kind === \"a\" && kind === \"a\") { return o.s.r; }",
            0,
        ),
        ("let kind = o.s.kind; run(); if (kind === \"b\") { kind = \"a\"; }", 0),
    ]
    .into_iter()
    .map(|(body, errors)| {
        let read = if body.contains("q.s.r") { "q.s" } else { "o.s" };
        (
            format!(
                "{TYPES}function f(o: O, p: O, q: Ro): number {{ {body}{} }}",
                if body.ends_with("return o.s.r;") || body.ends_with("g();") { "" } else { " return 0;" }
            ),
            vec![(read, "predicate"); errors],
        )
    })
    .collect();
    check(&rows);
}

/// The errors of `source` where the global scope declares `probes(v:
/// unknown, <second>): v is number` too: a predicate of the library's.
fn found_with_a_library_predicate(second: Type, source: &str) -> Vec<(String, String)> {
    // A host package whose functions are global.
    const PACKAGE: &str = "submilli:number";
    let symbol = ValueSymbol {
        name: "probes".to_string(),
        mangled_name: submilli_front_end::mangle::package_symbol(PACKAGE, "probes"),
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params: vec![Param::new("v", Type::Unknown), Param::new("second", second)],
            ret: Type::Boolean,
            type_predicate: Some(TypePredicate {
                parameter_index: 0,
                asserted_type: Type::Number,
                kind: PredicateKind::default(),
                subject: PredicateSubject::default(),
            }),
            doc: None,
        },
    };
    let [prelude, mut host, stdlib] = common::runtime_groups();
    host.iter_mut()
        .find(|package| package.package_name == PACKAGE)
        .unwrap()
        .values
        .insert("probes".to_string(), symbol);
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let checked = FeaturedFrontEnd(Features::ALL)
        .parse_script(source.to_string(), FILE)
        .check(&request);
    let diagnostics = match checked {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    };
    located(source, &diagnostics)
}

#[test]
fn a_librarys_predicate_narrows_a_path_unless_it_takes_a_function_to_call() {
    let source = "function f(o: { v: string | number }): number { if (probes(o.v, SECOND)) { return o.v + 1; } return 0; }\n";
    let callback = Type::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(Type::Boolean),
        predicate: None,
        has_rest: false,
    };
    assert_eq!(
        found_with_a_library_predicate(Type::Number, &source.replace("SECOND", "1")),
        []
    );
    assert_eq!(
        found_with_a_library_predicate(callback, &source.replace("SECOND", "() => true")),
        [("o.v".to_string(), "predicate".to_string())]
    );
    // The runtime's own, of a path that holds a function too.
    holds(&[(
        "function f(o: { v: string[] | (() => number) }): number { if (Array.isArray(o.v)) { return o.v.push(\"a\"); } return 0; }",
        &[],
    )]);
}

// ---- closures ----

#[test]
fn a_function_an_assignment_creates_reads_the_declared_type() {
    // (In the variable's own declaration list, where TypeScript takes the
    // assignment to end at its target; past it the declared type is
    // TypeScript's own.)
    let program = |value: &str| {
        format!(
            "function f(): void {{ let x: string | number = \"a\", h = (): string => \"\", n = 0, z: unknown = {value}; h(); }}"
        )
    };
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program("(x = (h = function (): string { return x; }, 2))"),
            vec![("x", "closure")],
        ),
        (
            program("([x] = [(h = () => x, 2)])"),
            vec![("x", "closure")],
        ),
        (
            program("(x = (h = () => { const g = (): string => x; return g(); }, 2))"),
            vec![("x", "closure")],
        ),
        // A use that takes the declared type.
        (program("(x = (h = () => `${x}`, 2))"), vec![]),
        // The function is not the assignment's, or runs in it.
        (program("(n = (h = () => \"\", 2))"), vec![]),
        (program("(x = ((): string => x)())"), vec![]),
        (program("(x = x + \"b\")"), vec![]),
        (
            program("(x = (h = () => { const x = \"b\"; return x; }, 2))"),
            vec![],
        ),
    ];
    check(&rows);
}

// ---- calls that end the flow ----

#[test]
fn a_call_ends_the_flow_by_declared_nevers_alone() {
    const FNS: &str = "function fail(): never { throw new Error(\"no\"); }
const loop = () => { while (true) {} };
const arrow = (): never => { throw new Error(\"no\"); };
";
    let program = |body: &str| format!("{FNS}{body}");
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program("function f(): void { const g = loop; (g(), 0); }"),
            vec![],
        ),
        (
            program("function f(b: boolean): number { const g = b ? fail : loop; (g(), 0); }"),
            vec![("g()", "never")],
        ),
        (
            program(
                "function f(b: boolean): number { const g = b ? fail : (() => { while (true) {} }); (g(), 0); }",
            ),
            vec![("g()", "never")],
        ),
        (
            program(
                "function pick(b: boolean) { return b ? fail : loop; }\nfunction f(b: boolean): number { const g = pick(b); (g(), 0); }",
            ),
            vec![("g()", "never")],
        ),
        (
            program(
                "function f(b: boolean): number { const o = { g: b ? fail : loop }; (o.g(), 0); }",
            ),
            vec![("o.g()", "never")],
        ),
        (
            program(
                "function f(b: boolean): number { const g = b ? fail : loop; const o = { g }; (o.g(), 0); }",
            ),
            vec![("o.g()", "never")],
        ),
        // Every function is declared `never`.
        (
            program("function f(b: boolean): number { const g = b ? fail : arrow; (g(), 0); }"),
            vec![],
        ),
        (program("function f(): number { (fail(), 0); }"), vec![]),
        // A statement's callee is written; a written type is declared.
        (program("function f(): number { fail(); }"), vec![]),
        (
            program(
                "function f(b: boolean): number { const g: () => never = b ? fail : loop; (g(), 0); }",
            ),
            vec![],
        ),
    ];
    check(&rows);
}

// ---- functions called where they are written ----

#[test]
fn a_function_called_where_it_is_written_that_runs_again_changes_nothing_narrowed() {
    holds(&[
        // It reads a path narrowed before it.
        (
            "function f(o: Box): void { if (typeof o.v === \"number\") { (function r(k: number): void { const n: number = o.v; if (k > 0) { o.v = \"s\"; r(k - 1); } })(1); } }",
            &[("r", "iife")],
        ),
        // It assigns a variable of a union, a boolean, an unknown.
        (
            "function f(): void { let done = false; (function r(k: number): void { done = k === 0; if (!done) { r(k - 1); } })(1); }",
            &[("r", "iife")],
        ),
        (
            "function f(): void { let x: unknown = 1; (function r(k: number): void { x = k; if (k > 0) { r(k - 1); } })(1); }",
            &[("r", "iife")],
        ),
        // Nothing of the code around it is narrowed.
        (
            "function f(): number { return (function fact(k: number): number { return k <= 1 ? 1 : k * fact(k - 1); })(5); }",
            &[],
        ),
        (
            "function f(): number { let total = 0; (function r(k: number): void { total = total + k; if (k > 0) { r(k - 1); } })(3); return total; }",
            &[],
        ),
        (
            "function f(): void { (function r(k: number): void { let x: string | null = null; x = \"a\"; if (k > 0) { r(k - x.length); } })(3); }",
            &[],
        ),
        (
            "function f(xs: number[]): void { (function r(k: number): void { xs.push(k); if (k > 0) { r(k - 1); } })(3); }",
            &[],
        ),
        (
            "function f(o: Box): void { (function r(k: number): void { if (typeof o.v === \"number\") { const n: number = o.v; } if (k > 0) { r(k - 1); } })(3); }",
            &[],
        ),
        // It does not name itself; it has a parameter of its name.
        (
            "function f(): void { let x: string | undefined = \"a\"; (function r(k: number): void { const y: string = x; x = undefined; })(1); }",
            &[],
        ),
        (
            "function f(): void { let x: string | undefined = \"a\"; (function r(r: number): void { const y: string = x; x = undefined; r; })(1); }",
            &[],
        ),
        // Its own function's writes run later.
        (
            "function f(): void { (function r(k: number): void { const t = k; if (t > 0) { r(t - 1); } })(1); let x: string | undefined = \"a\"; x = undefined; }",
            &[],
        ),
    ]);
}

// ---- writes of a narrowed `this` ----

#[test]
fn a_narrowed_this_writes_what_every_subclass_declares() {
    let program = |body: &str, member: &str| {
        format!(
            "class C {{ own: number = 0; m(): void {{ {body} }} }}\nclass D extends C {{ {member} }}"
        )
    };
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program("if (\"z\" in this) { this.z = 5; }", "z: string = \"\";"),
            vec![("this.z", "this write")],
        ),
        (
            program(
                "if (\"z\" in this) { this[\"z\"] = 5; }",
                "z: string = \"\";",
            ),
            vec![("this[\"z\"]", "this write")],
        ),
        (
            program("if (\"z\" in this) { (this).z = 5; }", "z: string = \"\";"),
            vec![("(this).z", "this write")],
        ),
        (
            program(
                "if (\"z\" in this) { [this.z] = [5]; }",
                "z: string = \"\";",
            ),
            vec![("this.z", "this write")],
        ),
        (
            program(
                "if (\"z\" in this) { ({ a: this.z } = { a: 5 }); }",
                "z: string = \"\";",
            ),
            vec![("this.z", "this write")],
        ),
        (
            program(
                "if (\"z\" in this) { for (this.z of [5]) {} }",
                "z: string = \"\";",
            ),
            vec![("this.z", "this write")],
        ),
        (
            program("if (\"z\" in this) { this.z ??= 5; }", "z: string = \"\";"),
            vec![("this.z", "this write")],
        ),
        // The value is the declaration's; the subclass declares no such
        // member; the class's own.
        (
            program(
                "if (\"z\" in this) { this.z = \"a\"; }",
                "z: string = \"\";",
            ),
            vec![],
        ),
        (
            program("if (\"z\" in this) { this.z = 5; }", "y: string = \"\";"),
            vec![],
        ),
        (
            program(
                "if (\"own\" in this) { this.own = 5; }",
                "z: string = \"\";",
            ),
            vec![],
        ),
        // Narrowed to the subclass.
        (
            program(
                "if (this instanceof D) { this.z = \"a\"; }",
                "z: string = \"\";",
            ),
            vec![],
        ),
        // A function's own `this`-less body, an arrow's `this`.
        (
            program(
                "if (\"z\" in this) { const g = (): void => { if (\"z\" in this) { this.z = 5; } }; g(); }",
                "z: string = \"\";",
            ),
            vec![("this.z", "this write")],
        ),
    ];
    check(&rows);
}

#[test]
fn a_this_narrowed_to_an_interface_writes_or_deletes_what_every_subclass_declares() {
    holds(&[
        // A guard to an interface; a generic class whose parameter the
        // subclass passes on.
        (
            "interface Z { z: number }
function isZ(x: unknown): x is Z { return true; }
class C { m(): void { if (isZ(this)) { this.z = 5; } } }
class D extends C { z: string = \"\"; }",
            &[("this.z", "this write")],
        ),
        (
            "class C<T> { constructor(protected v: T) {} m(): void { if (\"z\" in this) { this.z = this.v; } } }
class D<U> extends C<U> { constructor(public z: U) { super(z); } }",
            &[],
        ),
        // A `delete` of what the subclass declares required, or optional.
        (
            "interface Z { z?: string }
function isZ(x: unknown): x is Z { return true; }
class C { m(): void { if (isZ(this)) { delete this.z; } } }
class D extends C { z: string = \"\"; }",
            &[("this.z", "this delete")],
        ),
        (
            "interface Z { z?: string }
function isZ(x: unknown): x is Z { return true; }
class C { m(): void { if (isZ(this)) { delete this.z; } } }
class D extends C { z?: string; }",
            &[],
        ),
    ]);
}

#[test]
fn one_error_is_reported_where_typescript_has_one() {
    // The pin's error at the read, narrowed to less than its use takes.
    holds(&[(
        "function f(xs: (string | number | null)[]): number { if (xs[0] !== null) { return len(xs[0]); } return 0; }",
        &[(
            "xs[0]",
            "Argument of type 'string | number' is not assignable to parameter of type 'string'.",
        )],
    )]);
}

// ---- the edges of each guard ----

#[test]
fn getters_of_a_super_a_compound_write_and_a_pattern_of_an_assignment() {
    holds(&[
        (
            "class C { get g(): string | null { return \"a\"; } }
class D extends C { m(): number { if (super.g !== null) { return super.g.length; } return 0; } }",
            &[("super.g", "getter")],
        ),
        (
            "class C { get n(): number | null { return 1; } set n(v: number | null) {} }
function f(c: C): void { if (c.n !== null) { c.n += 1; c.n++; } }",
            &[("c.n", "getter"), ("c.n", "getter")],
        ),
        (
            "class C { get g(): string | null { return \"a\"; } }
function f(c: C): number { let g = \"\"; if (c.g !== null) { ({ g } = c); } return g.length; }",
            &[("g", "getter")],
        ),
        // The declared type is one an error gives.
        (
            "class C { get g(): Missing { return 1; } }
function f(c: C): void { if (c.g !== null) { c.g.length; } }",
            &[("Missing", "Cannot find name 'Missing'.")],
        ),
    ]);
}

#[test]
fn an_index_is_an_elements_by_the_receiver_and_the_key() {
    holds(&[
        // A key that a `const` names, and one that names a property of the
        // array.
        (
            "function f(xs: (string | null)[]): number { const k = 0; if (xs[k] !== null) { return xs[k].length; } return 0; }",
            &[("xs[k]", "element")],
        ),
        (
            "function f(xs: string[]): 2 { if (xs[\"length\"] === 2) { return xs[\"length\"]; } return 2; }",
            &[],
        ),
        // Of a string, whose characters nothing changes.
        (
            "function f(s: string): \"a\" { if (s[0] === \"a\") { return s[0]; } return \"a\"; }",
            &[],
        ),
        // Of an array beside another type.
        (
            "function f(x: (string | null)[] | { 0: string | null }): number { if (x[0] !== null) { return x[0].length; } return 0; }",
            &[("x[0]", "element")],
        ),
    ]);
}

#[test]
fn a_literal_that_holds_a_read_needs_the_type_of_its_place() {
    let program = |statement: &str| {
        format!(
            "class K {{ constructor(x: string | null) {{}} }}\nfunction all(xs: Maybe[]): void {{}}\nfunction f(xs: (string | null)[], b: boolean): void {{\n  if (xs[0] === null) {{ return; }}\n  {statement}\n}}"
        )
    };
    let mut rows: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    for statement in [
        "new K(xs[0]);",
        "all([{ v: xs[0] }]);",
        "if (b ? xs[0] : b) {}",
    ] {
        rows.push((program(statement), vec![]));
    }
    for statement in [
        // (A nesting the rule does not follow: an over-refusal.)
        "all(b ? [{ v: xs[0] }] : []);",
        "for (const c = xs[0]; b;) {}",
        "const t = { v: xs[0] } as const;",
        "const { length } = xs[0];",
    ] {
        rows.push((program(statement), vec![("xs[0]", "element")]));
    }
    check(&rows);
}

#[test]
fn the_walk_from_a_read_to_a_predicates_call_follows_the_flow() {
    let long = format!("o{}.v", ".n".repeat(40));
    let of_long = format!(
        "type N = {{ n: N; v: string | number }};\nfunction f(o: N): number {{ if (isNum({long})) {{ return {long} + 1; }} return 0; }}"
    );
    check(&[
        // A join after the test ends it; a test after the join narrows.
        (
            "function f(o: Box): number { if (isNum(o.v)) { len(\"\"); } if (typeof o.v === \"number\") { return o.v + 1; } return 0; }".to_string(),
            vec![],
        ),
        // Each way to the read is of a predicate, or one is.
        (
            "function f(o: Box, b: boolean): number { if (b) { assertNum(o.v); } else { assertNum(o.v); } return o.v + 1; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        (
            "function f(o: Box, b: boolean): number { if (b) { assertNum(o.v); } else { if (typeof o.v !== \"number\") { return 0; } } return o.v + 1; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        // Through a `finally`, and a loop.
        (
            "function f(o: Box): number { try { assertNum(o.v); } finally {} return o.v + 1; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { let n = 0; while (n < 3) { assertNum(o.v); n += o.v; } return n; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        // The path's receiver assigned after the call.
        (
            "function f(o: Box): number { if (isNum(o.v)) { o = { v: 2 }; if (typeof o.v === \"number\") { return o.v + 1; } } return 0; }".to_string(),
            vec![],
        ),
        // A receiver narrowed by a member that tells it apart, where it is
        // an argument too (`hasMatchingArgument`).
        (
            "type S = { k: \"s\"; v: number }; type T = { k: \"t\"; v: string };
function isS(x: unknown, y: unknown): x is \"s\" { return x === \"s\"; }
function f(o: { u: S | T }): number { if (isS(o.u.k, o.u)) { return o.u.v + 1; } return 0; }".to_string(),
            vec![("o.u", "predicate")],
        ),
        // A predicate of `this`.
        (
            "class Tree { size = 0; isLeaf(): this is Leaf { return false; } }
class Leaf extends Tree { value = 1; }
function f(h: { t: Tree }): number { if (h.t.isLeaf()) { return h.t.value; } return 0; }".to_string(),
            vec![("h.t", "predicate")],
        ),
        // Longer than the paths whose walks share answers.
        (of_long, vec![(long.as_str(), "predicate")]),
        // Of a type the predicate alone tells.
        (
            "function f(o: { v: unknown }): number { if (isNum(o.v)) { return o.v + 1; } return 0; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        // The call of a predicate as an optional member, and a negation of a
        // comparison to `true`.
        (
            "function f(o: Box): number { if (isNum(o.v) === true) { return o.v + 1; } return 0; }".to_string(),
            vec![("o.v", "predicate")],
        ),
    ]);
}

#[test]
fn an_aliased_condition_is_one_of_a_const_and_a_constant_path() {
    const RO: &str = "type Ro = { readonly v: string | number };\n";
    let program = |body: &str| format!("{RO}{body}");
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        // Used in a function that runs later.
        (
            program(
                "function f(o: Ro): number { const ok = typeof o.v === \"number\"; const g = (): number => ok ? o.v + 1 : 0; return g(); }",
            ),
            vec![("o.v", "predicate")],
        ),
        // A test of the path itself beside it narrows.
        (
            program(
                "function f(w: Box): number { const o: Ro = w; const ok = typeof o.v === \"number\"; touch(w); if (ok && typeof o.v === \"number\") { return o.v + 1; } return 0; }",
            ),
            vec![],
        ),
        // The path may be written: the condition narrows nothing.
        (
            program(
                "function f(o: Box): number { const ok = typeof o.v === \"number\"; touch(o); if (typeof o.v === \"number\" && ok) { return o.v + 1; } return 0; }",
            ),
            vec![],
        ),
        // A condition of another path.
        (
            program(
                "function f(o: Ro, w: Box, p: Ro): number { const ok = typeof p.v === \"number\"; touch(w); if (typeof o.v === \"number\" && ok) { return o.v + 1; } return 0; }",
            ),
            vec![],
        ),
    ];
    check(&rows);
}

#[test]
fn a_class_an_assignment_creates_reads_the_declared_type() {
    // (In a field's initializer it is TypeScript's own.)
    let program = |member: &str| {
        format!(
            "function f(): void {{ let x: string | number = \"a\", k: unknown = 0, z: unknown = (x = (k = class {{ {member} }}, 2)); }}"
        )
    };
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program("p: string = x;"),
            vec![
                (
                    "p",
                    "Type 'string | number' is not assignable to type 'string'.",
                ),
                ("class { p: string = x; }", "not lowered"),
            ],
        ),
        (
            program("m(): string { return x; }"),
            vec![
                ("x", "closure"),
                ("class { m(): string { return x; } }", "not lowered"),
            ],
        ),
    ];
    check(&rows);
}

#[test]
fn a_callee_holds_the_functions_its_declarations_show() {
    const FNS: &str = "function fail(): never { throw new Error(\"no\"); }
const loop = () => { while (true) {} };
const b = Math.random() > 2;
";
    let program = |body: &str| format!("{FNS}{body}");
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program(
                "const m = b ? fail : undefined;\nfunction f(): number { const g = m ?? loop; (g(), 0); }",
            ),
            vec![("g()", "never")],
        ),
        (
            program(
                "class K { static g = b ? fail : loop; }\nfunction f(): number { (K.g(), 0); }",
            ),
            vec![("K.g()", "never")],
        ),
        (
            program(
                "function f(): number { const o = { g: b ? fail : loop }; const g = o[\"g\"]; (g(), 0); }",
            ),
            vec![("g()", "never")],
        ),
        // A call that asserts, and one that returns.
        (
            program(
                "function f(x: string | null): number { (assert(x !== null), 0); return x.length; }",
            ),
            vec![],
        ),
        (
            program("function f(): number { (len(\"\"), 0); return 1; }"),
            vec![],
        ),
    ];
    check(&rows);
}

#[test]
fn what_a_function_that_runs_again_changes_is_its_flows() {
    holds(&[
        // A variable of one type, narrowed by a test.
        (
            "function f(): void { let n: number = 1; (function r(k: number): void { if (n === 1) { const t: 1 = n; n = 2; } if (k > 0) { r(k - 1); } })(1); }",
            &[("r", "iife")],
        ),
        // Named in a function of its body.
        (
            "function f(): void { let x: string | undefined = \"a\"; (function r(k: number): void { const y: string = x; x = undefined; const g = (): void => r(k - 1); if (k > 0) { g(); } })(1); }",
            &[("r", "iife")],
        ),
        // A path of its own variable.
        (
            "function f(): void { (function r(k: number): void { const q: Box = { v: k }; if (typeof q.v === \"number\") { const t: number = q.v; } if (k > 0) { r(k - 1); } })(1); }",
            &[],
        ),
        // The path is written in the body before its read.
        (
            "function f(o: Box): void { if (typeof o.v === \"number\") { (function r(k: number): void { o.v = k; const t: number = o.v; if (k > 0) { r(k - 1); } })(1); } }",
            &[],
        ),
        // In another function called where it is written.
        (
            "function f(): void { let x: string | undefined = \"a\"; (function r(k: number): void { (() => { x = undefined; })(); if (k > 0) { r(k - 1); } })(1); }",
            &[("r", "iife")],
        ),
    ]);
}

#[test]
fn each_write_and_class_of_a_narrowed_this() {
    const OF_STRING: &str = "class D extends C { z: string = \"\"; }";
    let program = |body: &str, classes: &str| {
        format!("class C {{ own: number = 0; m(): void {{ {body} }} }}\n{classes}")
    };
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program("if (\"z\" in this) { (String(1), this).z = 5; }", OF_STRING),
            vec![("(String(1), this).z", "this write")],
        ),
        // One error for the first of the classes, one that inherits it none.
        (
            program(
                "if (\"z\" in this) { this.z = 5; }",
                "class D extends C { z: string = \"\"; } class E extends D {} class F extends C { z: boolean = true; }",
            ),
            vec![("this.z", "this write")],
        ),
        // A class that extends one that extends it.
        (
            program(
                "if (\"z\" in this) { this.z = 5; }",
                "class D extends C { y: string = \"\"; } class E extends D { z: string = \"\"; }",
            ),
            vec![("this.z", "this write")],
        ),
        // Classes that extend no such class.
        (
            program(
                "if (\"z\" in this) { this.z = 5; }",
                "class D { z: string = \"\"; }",
            ),
            vec![],
        ),
        // The `this` of an object literal's method.
        (
            program(
                "const o = { z: 1, m(): void { this.z = 5; } }; o.m();",
                OF_STRING,
            ),
            vec![("this", "not lowered")],
        ),
    ];
    check(&rows);
    // A `delete` of what the subclass declares an accessor.
    holds(&[(
        "interface Z { z?: string }
function isZ(x: unknown): x is Z { return true; }
class C { m(): void { if (isZ(this)) { delete this.z; } } }
class D extends C { get z(): string { return \"\"; } }",
        &[],
    )]);
}

#[test]
fn each_element_of_a_pattern_is_the_read_it_takes() {
    const V: &str = "!isNum(o.v)";
    const W: &str = "!isNum(q.b.v)";
    const X: &str = "xs[1] === null";
    let program = |test: &str, statement: &str| {
        format!(
            "function f(o: Box, xs: (string | null)[], q: {{ b: Box; w: number }}): void {{\n  let t: number = 0; let s = \"\";\n  if ({test}) {{ return; }}\n  {statement}\n}}"
        )
    };
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (program(V, "({ v: t } = o);"), vec![("v: t", "predicate")]),
        (
            program(V, "const { [\"v\"]: a } = o;"),
            vec![("[\"v\"]: a", "predicate")],
        ),
        (
            program(W, "const { b: { v } } = q;"),
            vec![("v", "predicate")],
        ),
        (program(X, "[, s] = xs;"), vec![("s", "element")]),
        (program(X, "const [, a] = xs;"), vec![("a", "element")]),
        // One not narrowed, a rest, another member.
        (program(X, "const [a] = xs;"), vec![]),
        (program(V, "const { ...r } = o;"), vec![]),
        (program(W, "const { w } = q;"), vec![]),
        // Of a value that is no reference.
        (program(V, "const { v } = { v: 1 };"), vec![]),
    ];
    check(&rows);
}

// ---- uses whose types after them come from the narrowed read ----

/// `body` after classes whose getters give another value at the second
/// read, and a predicate that writes what it tests.
fn beside_changing_getters(body: &str) -> String {
    const CLASSES: &str = "class C { get g(): string | number { return 1; } }
class N { get g(): string | null { return null; } }
class L { get g(): \"a\" | \"b\" { return \"b\"; } }
class B { get g(): boolean { return false; } }
class O { get g(): { a: number } | null { return null; } }
class DS { get k(): \"a\" { return \"a\"; } v: number = 1; }
class DT { get k(): \"b\" { return \"b\"; } v: string = \"\"; }
";
    format!("{CLASSES}{body}")
}

/// Each program gives the errors at the reads `c.g` beside it, in number.
#[track_caller]
fn reads_c_g(programs: &[(&str, usize)]) {
    let rows: Vec<(String, Vec<(&str, &str)>)> = programs
        .iter()
        .map(|(program, errors)| {
            (
                beside_changing_getters(program),
                vec![("c.g", "getter"); *errors],
            )
        })
        .collect();
    check(&rows);
}

#[test]
fn a_string_joined_to_a_read_is_one_without_the_other_reads() {
    reads_c_g(&[
        (
            "function f(c: C): string { if (typeof c.g === \"string\") { return c.g + c.g; } return \"\"; }",
            2,
        ),
        (
            "function f(c: C, b: boolean): string { if (typeof c.g === \"string\") { return c.g + (b ? c.g : \"\"); } return \"\"; }",
            2,
        ),
        (
            "function f(c: C, s: string): string { if (typeof c.g === \"string\") { return s + c.g + c.g + `${c.g}` + (c.g + \"a\") + (c.g + typeof c.g) + (c.g + String(1)); } return \"\"; }",
            0,
        ),
        (
            "function f(c: C, s: string | number): string { if (typeof c.g === \"string\" && typeof s === \"string\") { return c.g + s; } return \"\"; }",
            1,
        ),
    ]);
}

#[test]
fn a_read_exhausts_no_switch() {
    reads_c_g(&[
        (
            "function f(c: N): number { if (c.g === null) { return 0; } switch (typeof c.g) { case \"string\": return 1; } }",
            1,
        ),
        (
            "function f(c: N): number { if (c.g === null) { return 0; } switch (typeof c.g) { case \"string\": return 1; default: return 2; } }",
            0,
        ),
        (
            "function f(c: B): number { if (!c.g) { return 0; } switch (true) { case c.g: return 1; } }",
            1,
        ),
        (
            "function f(c: B): number { if (!c.g) { return 0; } switch (true) { case c.g: return 1; default: return 2; } }",
            0,
        ),
        (
            "function f(c: L, y: \"a\"): number { if (c.g !== \"a\") { return 0; } switch (y) { case c.g: return 1; } }",
            1,
        ),
        (
            "function f(c: L): number { if (c.g !== \"a\") { return 0; } switch (c.g) { case \"a\": return 1; } }",
            1,
        ),
        // A `switch` that no cases exhaust.
        (
            "function f(c: N): number { if (c.g === null) { return 0; } switch (c.g) { case \"a\": return 1; } return 2; }",
            0,
        ),
    ]);
}

#[test]
fn an_equality_with_a_read_narrows_the_other_side_no_more() {
    reads_c_g(&[
        // The other side's receiver, told apart by its member.
        (
            "function f(c: L, t: [\"a\", number] | [\"b\", string]): number { if (c.g === \"a\") { if (t[0] === c.g) { return t[1]; } } return 0; }",
            1,
        ),
        (
            "function f(c: L, d: DS | DT): number { if (c.g === \"a\") { if (d.k === c.g) { return d.v; } } return 0; }",
            1,
        ),
        // Of one value, which a failed equality leaves nothing of.
        (
            "function f(y: \"a\", c: L): number { if (c.g === \"a\") { if (y !== c.g) { return y; } } return 1; }",
            1,
        ),
        (
            "function f(y: string, xs: string[], c: N): boolean { if (c.g !== null) { return y === c.g || xs[0] === c.g; } return false; }",
            0,
        ),
        (
            "function f(o: { p?: N }, c: N): boolean { if (c.g !== null) { return o.p?.g === c.g; } return false; }",
            1,
        ),
    ]);
}

#[test]
fn a_negation_is_a_boolean_where_its_value_is_kept() {
    reads_c_g(&[
        (
            "function f(c: O, y: boolean): false { if (c.g !== null) { return !(c.g || y); } return false; }",
            1,
        ),
        (
            "function f(c: O, y: boolean): true { if (c.g === null) { return !(c.g && y); } return true; }",
            1,
        ),
        (
            "function f(c: N, y: boolean): boolean { if (c.g !== null) { return !(c.g || y); } return false; }",
            0,
        ),
        (
            "function f(c: O, y: boolean): number { if (c.g !== null) { if (!!(c.g && y)) { return 1; } } return 0; }",
            0,
        ),
    ]);
}

#[test]
fn an_operator_that_the_narrowed_type_decides_needs_it() {
    reads_c_g(&[
        (
            "function f(c: N): string { if (c.g !== null) { return c.g ?? \"d\"; } return \"\"; }",
            1,
        ),
        // (A string may be empty.)
        (
            "function f(c: N): string { if (c.g !== null) { return c.g || \"d\"; } return \"\"; }",
            0,
        ),
        (
            "function f(c: O): number { if (c.g !== null) { return (c.g || { a: 2 }).a; } return 0; }",
            1,
        ),
        (
            "function f(c: N): string | number | null { if (c.g === null) { return c.g && 1; } return 0; }",
            1,
        ),
        (
            "function f(c: N, s: string): number { if (c.g !== null) { if (c.g ?? s) { return 1; } } return 0; }",
            1,
        ),
        // Through a negation, and one operator in another.
        (
            "function f(c: O, y: boolean): number { if (c.g !== null) { if (!c.g && y) { return 1; } } return 0; }",
            1,
        ),
        (
            "function f(c: O, y: boolean): number { if (c.g !== null) { if (!c.g || y) { return 1; } } return 0; }",
            0,
        ),
        (
            "function f(c: O, y: boolean): number { if (c.g === null) { if ((c.g && y) || y) { return 1; } } return 0; }",
            1,
        ),
    ]);
    check(&[(
        "function f(b: Box): string { if (isNum(b.v)) { return \"\"; } return b.v || \"d\"; }"
            .to_string(),
        vec![("b.v", "predicate")],
    )]);
    // Of an element, which only the test's own call may have changed.
    let element = |test: &str| {
        format!(
            "function isNull(x: unknown): x is null {{ return x === null; }}\nfunction f(xs: (string | null)[], s: string): string | null {{ if ({test}) {{ return xs[0] && s; }} return s; }}"
        )
    };
    check(&[
        (element("xs[0] === null"), vec![]),
        (element("isNull(xs[0])"), vec![("xs[0]", "element")]),
    ]);
}

/// An `async` function or a generator called where it is written runs in a
/// flow of its own, which starts at the declared types.
#[test]
fn an_async_function_called_where_it_is_written_is_none_of_the_flow_around_it() {
    for (function, errors) in [("function", 1), ("async function", 0), ("function*", 0)] {
        let found = diagnostics(&format!(
            "function f(): number {{ let last: string | null = null; ({function} poll(n: number) {{ last = \"x\"; if (n > 0) {{ poll(n - 1); }} }})(3); return last === null ? 0 : 1; }}"
        ));
        let named = found
            .iter()
            .filter(|diagnostic| diagnostic.message.contains("names the function it is in"))
            .count();
        assert_eq!(named, errors, "{function}: {found:#?}");
    }
}

#[test]
fn a_read_of_never_or_a_cast_the_narrowed_type_proves_is_no_wider_ones() {
    reads_c_g(&[
        (
            "function f(c: L): number { if (c.g !== \"a\") { if (c.g !== \"b\") { const n = c.g + 1; return n; } } return 0; }",
            1,
        ),
        (
            "function f(c: C): number { if (typeof c.g === \"string\") { return 0; } if (typeof c.g === \"number\") { return 1; } let t = 0; t += c.g; return t; }",
            1,
        ),
        // (A string whatever the value is.)
        (
            "function f(c: L): string { if (c.g !== \"a\") { if (c.g !== \"b\") { return \"bad \" + c.g; } } return \"\"; }",
            0,
        ),
        (
            "function f(c: N): string { if (c.g !== null) { return c.g as string; } return \"\"; }",
            1,
        ),
        (
            "function f(c: N): unknown { if (c.g !== null) { return c.g as unknown; } return \"\"; }",
            0,
        ),
    ]);
}

/// The profile's own relations, which the strict check asked of the
/// narrowed type alone.
#[test]
fn a_use_takes_the_wider_type_by_the_profiles_relation() {
    const TYPES: &str = "interface A { k: \"a\"; n: number; a?: string }
interface B { k: \"b\"; n: number }
interface T { n: number; a?: string }
interface N1 { n: number }
class P { v: number = 1; who(): string { return \"P\"; } }
class Q { v: number = 2; who(): string { return \"Q\"; } }
class R { get g(): A | B { return { k: \"a\", n: 1 }; } }
class S { get g(): P | Q { return new P(); } }
class U { get g(): N1 { return { n: 1 }; } }
class V { get g(): unknown { return 1; } }
class W { get g(): { k: \"a\"; xs: (number | string)[] } | { k: \"b\"; xs: number[] } { return { k: \"b\", xs: [1] }; } }
enum E { X = 1, Y = 2 }
class F { get g(): number { return 7; } }
function isT(x: N1): x is T { return true; }
function isE(x: number): x is E { return true; }
function takeT(t: T): string { return t.a ?? \"none\"; }
function push(x: { xs: (number | string)[] }): void { x.xs.push(\"s\"); }
";
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        // (O-33, at each place of a value.)
        (
            "function f(c: R): string { if (c.g.k === \"a\") { return takeT(c.g); } return \"\"; }",
            1,
        ),
        (
            "function f(c: R): T | null { if (c.g.k === \"a\") { return c.g; } return null; }",
            1,
        ),
        (
            "function f(c: R): void { if (c.g.k === \"a\") { const t: T = c.g; void t; } }",
            1,
        ),
        (
            "function f(c: R): void { if (c.g.k === \"a\") { const t: T[] = [c.g]; void t; } }",
            1,
        ),
        (
            "function f(c: R): void { if (c.g.k === \"a\") { const t: { v: T } = { v: c.g }; void t; } }",
            1,
        ),
        // A narrowing the pin's relation calls none (O-30, O-33, O-31).
        (
            "function f(c: S): P | null { if (c.g instanceof P) { const p = c.g; return p; } return null; }",
            1,
        ),
        (
            "function f(c: S): number { if (c.g instanceof P) { return c.g.v; } return 0; }",
            1,
        ),
        (
            "function f(c: U): string { if (isT(c.g)) { return c.g.a ?? \"\"; } return \"\"; }",
            1,
        ),
        (
            "function f(c: F): E { if (isE(c.g)) { const e = c.g; return e; } return E.X; }",
            1,
        ),
        // (O-20.)
        (
            "function f(c: W): void { if (c.g.k === \"a\") { push(c.g); } }",
            1,
        ),
        // An equality.
        (
            "function f(c: V, y: {}): string { if (typeof c.g === \"object\" && c.g !== null) { if (y === c.g) { const o: object = y; return typeof o; } } return \"\"; }",
            1,
        ),
        (
            "function f(c: R): number { if (c.g.k === \"a\") { const t: N1 = c.g; return t.n; } return 0; }",
            0,
        ),
        (
            "function f(c: R): number { if (c.g.k === \"a\") { return c.g.n; } return 0; }",
            0,
        ),
    ]
    .into_iter()
    .map(|(program, errors)| (format!("{TYPES}{program}"), vec![("c.g", "getter"); errors]))
    .collect();
    check(&rows);
}

#[test]
fn a_write_through_a_narrowed_receiver_needs_its_type() {
    const TYPES: &str = "interface A { k: \"a\"; v: number }
interface B { k: \"b\"; readonly v: number }
interface D { k: \"a\"; v?: number }
class R { get g(): A | B { return { k: \"a\", v: 1 }; } }
class O2 { get g(): D | B { return { k: \"b\", v: 1 }; } }
";
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        ("c.g.v = 5;", 1),
        ("c.g.v += 5;", 1),
        ("c.g.v++;", 1),
        ("(c.g.v) = 5;", 1),
        ("[c.g.v] = [5];", 1),
        ("void c.g.v;", 0),
    ]
    .into_iter()
    .map(|(statement, errors)| {
        (
            format!("{TYPES}function f(c: R): void {{ if (c.g.k === \"a\") {{ {statement} }} }}"),
            vec![("c.g", "getter"); errors],
        )
    })
    .chain([(
        format!("{TYPES}function f(c: O2): void {{ if (c.g.k === \"a\") {{ delete c.g.v; }} }}"),
        vec![("c.g", "getter")],
    )])
    .collect();
    check(&rows);
}

#[test]
fn a_switch_over_a_type_parameters_value_is_exhausted_by_its_constraint() {
    const CLASS: &str = "class G<T extends \"a\" | \"b\" | null> { one: T; constructor(one: T) { this.one = one; } get g(): T { return this.one; } }\n";
    let program = |rest: &str| {
        format!(
            "{CLASS}function f<T extends \"a\" | \"b\" | null>(c: G<T>): number {{ if (c.g !== null) {{ switch (c.g) {{ case \"a\": return 1; case \"b\": return 2;{rest} }} }} return 0; }}"
        )
    };
    check(&[
        (program(""), vec![("c.g", "getter")]),
        (program(" default: return 3;"), vec![]),
    ]);
}

#[test]
fn a_pattern_takes_the_parts_of_what_holds_a_read() {
    reads_c_g(&[
        (
            "function f(c: N): number { if (c.g !== null) { const { a }: { a: string | null } = { a: c.g }; return a.length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { if (c.g !== null) { const [a]: [string | null] = [c.g]; return a.length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { if (c.g !== null) { const { o: { a } }: { o: { a: string | null } } = { o: { a: c.g } }; return a.length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { let a: string | null = null; if (c.g !== null) { [a] = [c.g]; return a.length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { let a: string | null = null; if (c.g !== null) { ({ a } = { a: c.g }); return a.length; } return 0; }",
            1,
        ),
    ]);
}

#[test]
fn a_variable_or_an_array_typed_by_what_it_is_given_keeps_the_narrowed_type() {
    reads_c_g(&[
        (
            "function f(c: N): number { let x; if (c.g !== null) { x = c.g; return x.length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { let x = null; if (c.g !== null) { x = [c.g]; return x[0].length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { const a = []; if (c.g !== null) { a.push(c.g); return a[0].length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { const a = []; if (c.g !== null) { a.unshift(c.g); return a[0].length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { const a = []; if (c.g !== null) { a[0] = c.g; return a[0].length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): number { let a = []; if (c.g !== null) { a = [c.g]; return a[0].length; } return 0; }",
            1,
        ),
        // Type arguments inferred from the read, through a literal too.
        (
            "function id<T>(x: T): T { return x; }\nfunction f(c: N): number { if (c.g !== null) { return id(c.g).length; } return 0; }",
            1,
        ),
        (
            "function id<T>(x: T): T { return x; }\nfunction f(c: N): number { if (c.g !== null) { return id({ v: c.g }).v.length; } return 0; }",
            1,
        ),
        (
            "function id<T extends { readonly v: string | null }>(x: T): T { return x; }\nfunction f(c: N): number { if (c.g !== null) { return id({ v: c.g }).v.length; } return 0; }",
            1,
        ),
        (
            "function f(c: N): Set<string> { if (c.g !== null) { return new Set([c.g]); } return new Set(); }",
            1,
        ),
        (
            "function tag(s: readonly string[], x: string): string { return x; }\nfunction f(c: N): string { if (c.g !== null) { return tag`a${c.g}`; } return \"\"; }",
            1,
        ),
        // A parameter that takes anything.
        (
            "function f(c: N): void { if (c.g !== null) { console.log(c.g); console.log(JSON.stringify(c.g)); } }",
            0,
        ),
    ]);
}

#[test]
fn a_deleted_path_needs_no_type() {
    holds(&[(
        "function f(o: { v?: string | number }): void { if (isNum(o.v)) { delete o.v; } }",
        &[],
    )]);
}

#[test]
fn an_error_names_the_type_the_read_is_held_at() {
    let (message, _) = one(
        "function assert(c: boolean): asserts c { if (!c) { throw new Error(\"no\"); } }\nfunction f(o: { v: string | number | null }): number {\n  assert(typeof o.v === \"number\" || o.v === null);\n  if (o.v !== null) { return o.v + 1; }\n  return 0;\n}\n",
    );
    assert!(
        message.ends_with(
            "TypeScript types it 'number' here, this language profile 'string | number'."
        ),
        "{message}"
    );
}

// ---- `switch` statements and calls beside a path ----

#[test]
fn a_switch_narrows_by_its_own_tests() {
    const RO: &str = "type Ro = { readonly v: string | number };\n";
    const HOLD: &str = "type S = { k: \"s\"; r: number } | { k: \"t\"; w: string };\n";
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        // Calls in a clause's body.
        (
            "function f(o: { v: string | null }): number { switch (typeof o.v) { case \"string\": { const n = o.v.length; assert(n > 0); return n; } default: return 0; } }".to_string(),
            vec![],
        ),
        (
            "function f(o: { v: string | number }): number { switch (typeof o.v) { case \"string\": return o.v.length; default: return isNum(o.v) ? 1 : 0; } }".to_string(),
            vec![],
        ),
        (
            format!("{HOLD}function f(o: {{ s: S }}): number {{ switch (o.s.k) {{ case \"s\": {{ const r = o.s.r; assert(r > 0); return r; }} case \"t\": return o.s.w.length; }} }}"),
            vec![],
        ),
        (
            "function f(o: { v: string | number }): number { switch (true) { case typeof o.v === \"string\": { const n = o.v.length; assert(n > 0); return n; } default: return 0; } }".to_string(),
            vec![],
        ),
        // A predicate in an earlier case (the later case's own test beside
        // it is not followed: an over-refusal), in a later one past a
        // `default`.
        (
            "function f(o: Box): number { switch (true) { case isNum(o.v): return 0; case o.v === \"a\": return o.v.length; default: return o.v.length; } }".to_string(),
            vec![("o.v", "predicate"), ("o.v", "predicate")],
        ),
        (
            "function f(o: Box): number { switch (true) { default: return o.v.length; case isNum(o.v): return 0; } }".to_string(),
            vec![("o.v", "predicate")],
        ),
        // An aliased condition.
        (
            format!("{RO}function f(o: Ro, w: Box): number {{ const ok = typeof o.v === \"number\"; touch(w); switch (true) {{ case ok: return o.v + 1; default: return 0; }} }}"),
            vec![("o.v", "predicate")],
        ),
        (
            format!("{RO}function f(o: Ro, w: Box): number {{ touch(w); const ok = typeof o.v === \"number\"; switch (true) {{ case ok: return o.v + 1; default: return 0; }} }}"),
            vec![],
        ),
        (
            format!("{RO}function f(o: Ro): number {{ const ok = typeof o.v === \"number\"; assert(ok); return o.v + 1; }}"),
            vec![("o.v", "predicate")],
        ),
    ];
    check(&rows);
}

#[test]
fn a_callee_the_syntax_does_not_show_may_hold_any_function() {
    const FNS: &str = "function fail(): never { throw new Error(\"no\"); }
const loop = () => { while (true) {} };
const b = Math.random() > 2;
function id<T>(x: T): T { return x; }
type Ends = { g: () => never; m(): never };
";
    let program = |body: &str| format!("{FNS}{body}");
    let rows: Vec<(String, Vec<(&str, &str)>)> = vec![
        (
            program("function f(): number { const { g } = { g: b ? fail : loop }; (g(), 0); }"),
            vec![("g()", "never")],
        ),
        (
            program("function f(): number { const gs = [fail, loop]; const g = gs[0]; (g(), 0); }"),
            vec![("g()", "never")],
        ),
        (
            program("function f(): number { const g = id(b ? fail : loop); (g(), 0); }"),
            vec![("g()", "never")],
        ),
        (
            program("function f(o: Ends): number { if (b) { (o.g(), 0); } (o.m(), 0); }"),
            vec![],
        ),
        (
            program("function f(g: () => never): number { (g(), 0); }"),
            vec![],
        ),
    ];
    check(&rows);
}

// ---- large programs ----

#[test]
fn many_reads_of_getters_elements_and_predicates_are_checked_in_bounded_time() {
    let mut source = String::from(HEAD);
    source.push_str("class C { get g(): string | null { return \"a\"; } }\n");
    // (TypeScript's flow analysis gives up on a body of 2,000 nodes.)
    for n in 0..10 {
        let _ = writeln!(
            source,
            "function f{n}(c: C, xs: (string | null)[], o: Box): number {{\n  let n = 0;"
        );
        for _ in 0..100 {
            source.push_str("  if (c.g !== null) { n += c.g.length; }\n  if (xs[0] !== null) { n += xs[0].length; }\n  if (isNum(o.v)) { n += o.v; }\n");
        }
        source.push_str("  return n;\n}\n");
    }
    assert_eq!(in_bounded_time("reads", &source).len(), 3000);
}

#[test]
fn a_long_path_through_a_getter_is_checked_in_bounded_time() {
    let mut source = String::from(
        "class N { get n(): N | null { return null; } m: N = this; }\nfunction f(a: N): void {\n  const p: N | null = a",
    );
    for _ in 0..1500 {
        source.push_str(".n!.m");
    }
    source.push_str(".n;\n}\n");
    in_bounded_time("a path", &source);
}

#[test]
fn many_functions_and_assignments_in_one_another_are_checked_in_bounded_time() {
    let mut nested = String::from("function f(o: Box): void {\n  let x: string | number = 1;\n");
    for depth in 0..60 {
        let _ = writeln!(
            nested,
            "(function r{depth}(k: number): void {{ const n = o.v; x = k;"
        );
    }
    for depth in (0..60).rev() {
        let _ = writeln!(nested, "if (k > 0) {{ r{depth}(k - 1); }} }})(1);");
    }
    nested.push_str("}\n");
    let found = in_bounded_time("functions", &format!("{HEAD}{nested}"));
    assert_eq!(found.len(), 60);

    let mut assigned = String::from(
        "function g(): void {\n  let x: string | number = \"a\"; let h = (): string => \"\";\n",
    );
    for _ in 0..100 {
        assigned.push_str("x = (h = () => ");
    }
    assigned.push('x');
    for _ in 0..100 {
        assigned.push_str(", 2)");
    }
    assigned.push_str(";\n}\n");
    in_bounded_time("assignments", &assigned);
}

#[test]
fn many_classes_and_writes_of_a_narrowed_this_are_checked_in_bounded_time() {
    let mut source = String::from("class C { m(): void { if (\"z\" in this) {\n");
    for _ in 0..500 {
        source.push_str("this.z = \"a\";\n");
    }
    source.push_str("} } }\n");
    for n in 0..500 {
        let _ = writeln!(source, "class D{n} extends C {{ z: string = \"\"; }}");
    }
    assert!(in_bounded_time("classes", &source).is_empty());
}

#[test]
fn many_tests_kept_in_consts_are_checked_in_bounded_time() {
    let mut source = format!(
        "{HEAD}type Ro = {{ readonly v: string | number }};\nfunction f(w: Box): number {{\n  const o: Ro = w;\n  let n = 0;\n"
    );
    for i in 0..500 {
        let _ = writeln!(
            source,
            "  const ok{i} = typeof o.v === \"number\"; touch(w); if (ok{i}) {{ n += o.v; }}"
        );
    }
    source.push_str("  return n;\n}\n");
    assert_eq!(in_bounded_time("tests", &source).len(), 500);
    // One condition of many paths' discriminants, tested many times.
    let mut members = String::new();
    for i in 0..150 {
        let _ = write!(members, "readonly s{i}: S; ");
    }
    let mut source = format!(
        "type S = {{ kind: \"a\"; r: number }} | {{ kind: \"b\"; w: string }};\nfunction f(o: {{ {members}}}): number {{\n  let n = 0;\n"
    );
    for i in 0..150 {
        let _ = writeln!(source, "  const k{i} = o.s{i}.kind;");
    }
    let all: Vec<String> = (0..150).map(|i| format!("k{i} === \"a\"")).collect();
    let _ = writeln!(source, "  const all = {};", all.join(" && "));
    for i in 0..150 {
        let _ = writeln!(source, "  if (all) {{ n++; n += o.s{i}.r; }}");
    }
    source.push_str("  return n;\n}\n");
    assert_eq!(in_bounded_time("paths of one condition", &source).len(), 0);
}

#[test]
fn a_program_past_the_rules_flow_queries_is_over_refused_and_no_more() {
    // Each function asks a query at each of its joins: the path is named by
    // a predicate's call before the test that narrows it. Past the budget
    // of the program the call is taken as the narrowing one (I-858).
    let program = |functions: usize| {
        let mut source = String::from(HEAD);
        for n in 0..functions {
            let _ = writeln!(
                source,
                "function f{n}(o: Box, b: boolean): number {{\n  let t = 0;\n  if (isNum(o.v)) {{ t++; }}\n  if (typeof o.v !== \"number\") {{ return 0; }}"
            );
            for _ in 0..60 {
                source.push_str("  if (b) { t++; }\n");
            }
            source.push_str("  return o.v + 1;\n}\n");
        }
        source
    };
    assert!(in_bounded_time("within", &program(200)).is_empty());
    let source = program(400);
    let past = in_bounded_time("past", &source);
    assert!(
        !past.is_empty() && past.len() < 200,
        "{} errors",
        past.len()
    );
    assert!(
        located(&source, &past)
            .iter()
            .all(|(text, row)| text == "o.v" && row == "predicate")
    );
}

#[test]
fn many_paths_past_many_joins_and_clauses_are_checked_in_bounded_time() {
    let names: Vec<usize> = (0..300).collect();
    let mut source = String::from(HEAD);
    source.push_str("type P = {");
    for n in &names {
        let _ = write!(source, " p{n}: string | null;");
    }
    source.push_str(" };\nfunction f(o: P, z: number, b: Box): number {\n  let t = 0;\n");
    for n in &names {
        let _ = writeln!(source, "  if (o.p{n} === null) {{ return 0; }}");
    }
    source.push_str("  switch (z) {\n");
    for n in &names {
        let _ = writeln!(
            source,
            "    case {n}: if (z > {n}) {{ return isNum(b.v) ? 1 : 0; }} t++; break;"
        );
    }
    source.push_str("  }\n");
    for n in &names {
        let _ = writeln!(source, "  t += o.p{n}.length;");
    }
    source.push_str("  return t;\n}\n");
    assert!(in_bounded_time("paths", &source).is_empty());
}
