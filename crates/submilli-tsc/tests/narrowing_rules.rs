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
    Diagnostic, FileId, FrontEnd, GenericParameters, ModulePath, PackageDeclaration, PackageModule,
    PackageRequest, PackageSurface, Param, PredicateKind, PredicateSubject, ScriptRequest, Sources,
    Span, Type, TypePredicate, ValueKind, ValueSymbol,
};
use submilli_tsc::{FeaturedFrontEnd, Features, TscFrontEnd};

const FILE: FileId = FileId(0);

/// What the programs of the tables share.
const HEAD: &str = "type Box = { v: string | number };
type Maybe = { v: string | null };
type Job = { v: number | (() => number) };
function isNum(x: unknown): x is number { return typeof x === \"number\"; }
function assert(c: boolean): asserts c { if (!c) { throw new Error(\"no\"); } }
function assertNum(x: unknown): asserts x is number { if (typeof x !== \"number\") { throw new Error(\"no\"); } }
function touch(o: Box): void { o.v = \"s\"; }
function take(x: string | null): void {}
function len(x: string): number { return x.length; }
";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    let mut found = match common::check_script_with(Features::ALL, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    };
    // (Many programs narrow by a guard that need not keep its predicate: its
    // rows' errors are `predicate_rules.rs`'s.)
    found.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    found
}

/// The messages of the package of `modules`, whose root is `lib`.
fn package_messages(modules: &[(&str, &str)]) -> Vec<String> {
    let mut sources = Sources::new();
    let files: Vec<(ModulePath, FileId)> = modules
        .iter()
        .map(|(path, text)| (ModulePath::from(*path), sources.add(*path, *text).unwrap()))
        .collect();
    let modules: Vec<PackageModule<'_>> = files
        .iter()
        .map(|(path, file)| PackageModule { path, file: *file })
        .collect();
    let [prelude, host, stdlib] = common::runtime_groups();
    let checked = TscFrontEnd.check_package(&PackageRequest {
        name: "@acme/app",
        root_module: &ModulePath::from("lib"),
        modules: &modules,
        sources: &sources,
        prelude: &prelude.iter().collect::<Vec<_>>(),
        host: &host.iter().collect::<Vec<_>>(),
        stdlib: &stdlib.iter().collect::<Vec<_>>(),
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    });
    let diagnostics = match checked {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    };
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The row a message is of, by the words only it has.
fn row(message: &str) -> &'static str {
    // (Of any other value than a literal `this`.)
    if !message.contains("a narrowed 'this'") {
        if message.contains("to a member of a narrowed '") {
            return "view write";
        }
        if message.contains("removes a member of a narrowed '") {
            return "view delete";
        }
    }
    for (words, row) in [
        ("reads the getter", "getter"),
        ("reads an element, which", "element"),
        (
            "reads a property that the call which tested it",
            "predicate",
        ),
        ("takes the member that its type", "key"),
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
        ("a `this` parameter is not supported", "this parameter"),
        ("`this` is only valid inside a class", "this outside"),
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
fn a_key_says_what_it_rejects_and_how_to_repair_it() {
    let (message, help) = one(
        "class C { a = 1; b = 2; }\nfunction isA(x: unknown): x is \"a\" { return x === \"a\"; }\nfunction f(o: { v: \"a\" | \"b\" }, c: C): number {\n  if (isA(o.v)) { return c[o.v]; }\n  return 0;\n}\n",
    );
    assert_eq!(
        message,
        "'o.v' takes the member that its type '\"a\"' names, whatever its value, and this program reads a property of a literal's type that the call which tested it may have changed, so the value may name another member: this language profile takes none by it."
    );
    assert_eq!(
        help,
        [
            "test the key and name the member (`if (o.v === \"name\") { … value.name … }`), or keep the members in a plain object or a `Record` and read `record[key]`",
            "read it once: `const value = o.v;\n  if (isA(value)) { return c[value]; }`"
        ]
    );

    // (A variable is read once as it is.)
    let (_, help) = one(
        "class C { a = 1; b = 2; }\nfunction isA(x: unknown): x is \"a\" { return x === \"a\"; }\nfunction f(o: { v: \"a\" | \"b\" }, c: C): number {\n  if (!isA(o.v)) { return 0; }\n  const k = o.v;\n  return k === \"a\" ? c[k] : 0;\n}\n",
    );
    assert_eq!(help.len(), 1, "{help:?}");
}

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
            "read it once into a `const` before the test (`const value = c.g;`), then test and use `value`",
            "read it once: `const value = c.g;\n  if (value !== null) { return value.length; }`"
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
            "read it once into a `const` before the test (`const value = xs[0];`), then test and use `value`",
            "read it once: `const value = xs[0];\n  if (value !== null) { return value.length; }`"
        ]
    );

    let (message, help) = one(
        "type Job = { v: number | (() => number) };\nfunction isNum(x: unknown): x is number { return typeof x === \"number\"; }\nfunction f(o: Job): number {\n  if (isNum(o.v)) { return o.v + 1; }\n  return 0;\n}\n",
    );
    assert_eq!(
        message,
        "'o.v' reads a property that the call which tested it may have changed to a function, which no check at the read tells, so the test does not narrow it: TypeScript types it 'number' here, this language profile 'number | (() => number)'."
    );
    assert_eq!(
        help,
        [
            "read it once into a `const` before the test (`const value = o.v;`), then test and use `value`",
            "read it once: `const value = o.v;\n  if (isNum(value)) { return value + 1; }`"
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
            "declare the function in a statement of its own (`function visit() { … }`) and call it: TypeScript then reads its body as code that runs at each call",
            "declare the function, then call it: `function r(k: number): void {\n    const y: string = x;\n    x = undefined;\n    if (k > 0) { r(k - 1); }\n  }\n  r(1);`"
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
            "function f(o: Job): number { const value = o.v; if (isNum(value)) { return value + 1; } return 0; }",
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
    // A place of a union type that nothing reads after.
    "const t: string | null = xs[0];",
    "let u: string | null = null; u = xs[0];",
    // The type of a tested element that no code changed is its value's.
    "len(xs[0] as string);",
    "len(<string>xs[0]);",
    // A union that another property tells apart.
    "const t: { k: 1; v: string | null } | { k: 2; w: number } = { k: 1, v: xs[0] };",
    "take(xs[0] satisfies string | null);",
    "take((xs[0]) satisfies unknown);",
    "const t: unknown = [xs[0], 1];",
    "const t: unknown = { a: [{ v: (xs[0]) }] };",
];

/// Those that need the type the test gives.
const NEEDED: &[&str] = &[
    "len(xs[0]);",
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
    "if (b) { throw new Error(xs[0]); }",
    "len(xs[0] satisfies string | null);",
    "take(xs[0] satisfies string);",
    "const t = xs[0] satisfies string | null;",
    "len((b ? xs[0] : s) as string);",
    // A union told apart by the value's own property, or by none.
    "const t: { v: string } | { v: null; w: number } = { v: xs[0] };",
    "const t: { v: string | null } | { w: number } = { v: xs[0] };",
    "const t: { k: 1; v: string } | { k: 2; v: string | null } = { k: 1, v: xs[0] };",
    "const t: [string | null] | [number, number] = [xs[0]];",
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
        ("const t: boolean = !os[0];", true),
        // (`t` is narrowed to what is written.)
        ("const t: boolean = !os[0]; const z: false = t;", false),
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

/// Each program, of the class `C` with a getter `g: string | null`, gives as
/// many errors at `c.g`, and its other errors, by their texts.
#[track_caller]
fn beside_a_getter(programs: &[(&str, usize)]) {
    let rows: Vec<(String, Vec<(&str, &str)>)> = programs
        .iter()
        .map(|(program, errors)| {
            (
                format!("class C {{ get g(): string | null {{ return null; }} }}\n{program}"),
                vec![("c.g", "getter"); *errors],
            )
        })
        .collect();
    check(&rows);
}

#[test]
fn a_store_takes_the_type_before_the_test_where_each_read_after_it_does() {
    let f = |body: &str| {
        format!(
            "class H {{ last: string | null = null; }}\nfunction f(xs: (string | null)[], b: boolean, h: H, r: Record<string, string | null>, k: string): string | number | null {{ {body} return null; }}"
        )
    };
    let taken = |body: &str| (f(body), Vec::new());
    let needed = |body: &str| (f(body), vec![("xs[0]", "element")]);
    check(&[
        // A read that takes the declared type, and one that does not.
        taken("if (xs[0] !== null) { const t: string | null = xs[0]; take(t); return t; }"),
        // (The operator keeps its right operand, and its value may be it.)
        taken("if (xs[0] !== null) { const t: string | null = xs[0]; return t ?? 1; }"),
        needed("if (xs[0] !== null) { const t: string | null = xs[0]; return t.length; }"),
        needed(
            "if (xs[0] !== null) { const t: string | null = xs[0]; const s: string = t ?? 1; return s; }",
        ),
        needed("if (xs[0] !== null) { const t: string | null = xs[0]; const q = { t }; q; }"),
        needed(
            "if (xs[0] !== null) { const t: string | null = xs[0]; const q: typeof t = \"a\"; q; }",
        ),
        needed(
            "if (xs[0] !== null) { const t: string | null = xs[0]; const q: typeof t.length = 1; q; }",
        ),
        // Past a test of its own, whatever the store gave it.
        taken(
            "let u: string | null = null; if (xs[0] !== null) { u = xs[0]; } if (u !== null) { return u.length; }",
        ),
        taken(
            "let u: string | null = null; if (xs[0] !== null) { u = xs[0]; } if (u) { return u.length; }",
        ),
        taken(
            "let u: string | null = null; for (let i = 0; i < 2; i++) { if (u !== null) { len(u); } if (xs[0] !== null) { u = xs[0]; } }",
        ),
        // (A loop's later turn reads what the store gave.)
        needed(
            "let u: string | null = \"a\"; for (let i = 0; i < 2; i++) { len(u); if (xs[0] !== null) { u = xs[0]; } }",
        ),
        // Another assignment of the place, or of what holds it.
        taken("if (xs[0] !== null) { let t: string | null = xs[0]; t = \"b\"; return t.length; }"),
        needed(
            "if (xs[0] !== null) { let t: string | null = xs[0]; if (b) { t = \"b\"; } return t.length; }",
        ),
        // Stored on: in a place whose reads take it, or not.
        taken(
            "if (xs[0] !== null) { let t: string | null = xs[0]; let u: string | null = t; t = u; }",
        ),
        needed(
            "if (xs[0] !== null) { let t: string | null = xs[0]; let u: string | null = t; return u.length; }",
        ),
        // A function created past the store reads its type, but for a test.
        needed(
            "if (xs[0] !== null) { const t: string | null = xs[0]; const g = (): number => t.length; g(); }",
        ),
        taken(
            "if (xs[0] !== null) { const t: string | null = xs[0]; const g = (): number => t === null ? 0 : t.length; g(); }",
        ),
        taken(
            "if (xs[0] !== null) { const t: string | null = xs[0]; const g = (): string | null => t; g(); }",
        ),
        // A property, by a name, a string, and in parentheses.
        taken("if (xs[0] !== null) { h.last = xs[0]; return h.last; }"),
        needed("if (xs[0] !== null) { h.last = xs[0]; return h.last.length; }"),
        needed("if (xs[0] !== null) { (h.last) = xs[0]; return h[\"last\"].length; }"),
        // (Another object's.)
        taken(
            "const o = new H(); if (o.last !== null && xs[0] !== null) { h.last = xs[0]; } if (o.last !== null) { return o.last.length; }",
        ),
        // An element by a key of no known name.
        taken("if (xs[0] !== null) { r[k] = xs[0]; }"),
        needed("if (xs[0] !== null) { r[k] = xs[0]; return r[k].length; }"),
        // The value of the assignment itself.
        needed("let u: string | null = null; if (xs[0] !== null) { return (u = xs[0]); }"),
    ]);
    // A pattern takes the property's type.
    holds(&[
        (
            "class H { last: string | null = null; put(xs: (string | null)[]): number { if (xs[0] !== null) { this.last = xs[0]; const { last } = this; return last.length; } return 0; } }",
            &[("xs[0]", "element")],
        ),
        (
            "class H { last: string | null = null; put(xs: (string | null)[]): number { if (xs[0] !== null) { this.last = xs[0]; let z = \"\"; ({ last: z } = this); return z.length; } return 0; } }",
            &[("xs[0]", "element")],
        ),
        // A literal's property of the name takes nothing; another method's
        // read is not reached.
        (
            "class H { last: string | null = null; put(xs: (string | null)[]): { last: number } { if (xs[0] !== null) { this.last = xs[0]; return { last: 1 }; } return { last: 2 }; } len(): number { const { last } = this; if (this.last !== null) { return this.last.length; } return last === null ? 0 : last.length; } }",
            &[],
        ),
        // The script's own flow.
        (
            "const xs: (string | null)[] = [\"a\"]; let u: string | null = null; if (xs[0] !== null) { u = xs[0]; } function g(): number { return u === null ? 0 : u.length; }",
            &[],
        ),
        (
            "const xs: (string | null)[] = [\"a\"]; if (xs[0] !== null) { const t: string | null = xs[0]; len(t); }",
            &[("xs[0]", "element")],
        ),
        // A function called where it is written is in the flow around it.
        (
            "function f(xs: (string | null)[]): number { let u: string | null = \"\"; if (xs[0] !== null) { (() => { u = xs[0]; })(); } return u === null ? 0 : 1; }",
            &[],
        ),
    ]);
}

/// The names that a source's stores are read by: a hole of an array's
/// pattern has none.
#[test]
fn a_store_is_read_beside_patterns_with_holes() {
    let program = |body: &str| {
        format!(
            "type S = {{ last: string | null }};\nfunction f(xs: (string | null)[], ps: [number, string][], s: S): string | null {{\n  {body}\n  if (xs[0] !== null) {{ s.last = xs[0]; }}\n  return s.last;\n}}\n"
        )
    };
    for body in [
        "const [, second] = xs; second;",
        "const g = ([, b]: [number, string]): string => b; g;",
        "for (const [, b] of ps) { b; }",
        "const [, , ...rest] = xs; rest;",
        "let last: string | null; [, last] = xs; last;",
    ] {
        assert_eq!(found(&program(body)), [], "{body}");
    }
    // An element of the member's name is a read of any object's.
    for body in [
        "const { last } = s; last;",
        "const { last: [, b] } = { last: xs }; b;",
    ] {
        let source = program(body);
        let errors = found(&source);
        assert_eq!(errors.len(), 1, "{body} {errors:#?}");
    }
}

#[test]
fn a_function_of_no_return_type_takes_what_its_place_says_it_returns() {
    beside_a_getter(&[
        (
            "function f(c: C): string | null { const h: () => string | null = () => { if (c.g !== null) { return c.g; } return null; }; return h(); }",
            0,
        ),
        (
            "function f(c: C): string | null { const h: () => string | null = function () { if (c.g !== null) { return c.g; } return null; }; return h(); }",
            0,
        ),
        (
            "function f(c: C): void { const h: (() => string | null) | null = () => c.g !== null ? c.g : null; h(); }",
            0,
        ),
        (
            "function run(h: () => { v: string | null }): void { h(); }\nfunction f(c: C): void { run(() => { if (c.g !== null) { return { v: c.g }; } return { v: null }; }); }",
            0,
        ),
        // Its place says a narrower one, none, or one the value gives.
        (
            "function f(c: C): number { const h: () => string = () => { if (c.g !== null) { return c.g; } return \"\"; }; return h().length; }",
            1,
        ),
        (
            "function f(c: C): number { const h = () => { if (c.g !== null) { return c.g; } return \"\"; }; return h().length; }",
            1,
        ),
        (
            "function f(c: C, ns: number[]): number { return ns.map(() => { if (c.g !== null) { return c.g; } return \"\"; })[0].length; }",
            1,
        ),
        // Called where it is written.
        (
            "function f(c: C): number { return (() => { if (c.g !== null) { return c.g; } return \"\"; })().length; }",
            1,
        ),
        // A union of functions.
        (
            "function f(c: C): void { const h: (() => string | null) | ((x: number) => number) = () => { if (c.g !== null) { return c.g; } return null; }; h; }",
            1,
        ),
        // A method's and a getter's are no expression's.
        (
            "function f(c: C): void { const o: { m(): string | null } = { m() { if (c.g !== null) { return c.g; } return null; } }; o.m(); }",
            1,
        ),
    ]);
}

#[test]
fn a_pattern_of_an_assignment_takes_what_its_target_says() {
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        ("let u: unknown = 1; ({ g: u } = c); u;", None),
        ("let g: string | null = null; ({ g } = c); g;", None),
        ("let u: string | null = null; ({ g: (u) } = c); u;", None),
        ("({ g: h.last } = c);", None),
        ("let u = \"\"; ({ g: u } = c); u;", Some("g: u")),
        ("let u; ({ g: u } = c); u;", Some("g: u")),
        ("let u: unknown = 1; ({ g: u = 2 } = c); u;", Some("g: u = 2")),
        ("let g: unknown = 1; ({ g = 2 } = c); g;", Some("g = 2")),
        ("const { g } = c; g;", Some("g")),
    ]
    .into_iter()
    .map(|(body, error)| {
        (
            format!(
                "class C {{ get g(): string | null {{ return null; }} }}\nfunction f(c: C, h: {{ last: string | null }}): void {{ if (c.g !== null) {{ {body} }} }}"
            ),
            error.map(|text| (text, "getter")).into_iter().collect(),
        )
    })
    .collect();
    check(&rows);
}

#[test]
fn a_member_of_a_wider_receiver_is_held_at_its_own_type() {
    const TYPES: &str = "type S = { k: \"a\"; n: number } | { k: \"b\"; n: number };
class D { get s(): S { return { k: \"b\", n: 1 }; } }
class P { v: number = 1; } class Q { v: number = 2; w: string = \"\"; } class R { v: string = \"\"; }
class E { get p(): P | Q { return new Q(); } }
function run(): void {}
";
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        ("function f(d: D): boolean { if (d.s.k === \"a\") { return d.s.k === \"a\"; } return false; }", None),
        ("function f(d: D): \"a\" | \"b\" { if (d.s.k === \"a\") { return d.s.k; } return \"b\"; }", None),
        ("function f(d: D): \"a\" { if (d.s.k === \"a\") { return d.s.k; } return \"a\"; }", Some(("d.s", "getter"))),
        // A discriminant kept before a call.
        ("function f(o: { s: S }): boolean { const k = o.s.k; run(); return k === \"a\" && o.s.k === \"a\"; }", None),
        // A class's field: of an element no code changed, whose class is
        // the test's.
        ("function f(xs: (P | Q)[]): number { if (xs[0] instanceof P) { return xs[0].v; } return 0; }", None),
        ("function f(xs: (P | R)[]): number { if (xs[0] instanceof P) { return xs[0].v; } return 0; }", Some(("xs[0]", "element"))),
        ("function f(xs: (P | Q | null)[]): number { if (xs[0] instanceof P) { return xs[0].v; } return 0; }", Some(("xs[0]", "element"))),
        ("function f(e: E): number { if (e.p instanceof P) { return e.p.v; } return 0; }", None),
        ("function f(e: E): string { if (e.p instanceof Q) { return e.p.w; } return \"\"; }", Some(("e.p", "getter"))),
        ("class M { get p(): P | R { return new R(); } } function f(e: M): number { if (e.p instanceof P) { return e.p.v; } return 0; }", Some(("e.p", "getter"))),
        ("class M { get p(): P | null { return null; } } function f(e: M): number { if (e.p !== null) { return e.p.v; } return 0; }", Some(("e.p", "getter"))),
        ("function f(e: E): void { if (e.p instanceof P) { e.p.v = 3; } }", Some(("e.p", "getter"))),
    ]
    .into_iter()
    .map(|(program, error)| (format!("{TYPES}{program}"), error.into_iter().collect()))
    .collect();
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

/// What a predicate's or an assertion's call may have stored is checked at the
/// read (D-1976): a path is narrowed as TypeScript narrows it, by each form
/// of test, but where the call may have stored a value that the check does
/// not tell from one of the narrowed type (D-1998).
#[test]
fn a_users_predicate_or_assertion_narrows_a_property_path() {
    let forms = [
        (
            "function f(o: Box): number { if (!isNum(o.v)) { return 0; } return o.v + 1; }",
            "o.v",
        ),
        (
            "function f(o: Box): number { return isNum(o.v) ? o.v + 1 : 0; }",
            "o.v",
        ),
        (
            "function f(o: Box): number { return isNum(o.v) && o.v > 1 ? 1 : 0; }",
            "o.v",
        ),
        (
            "function f(o: Box): number { assertNum(o.v); return o.v + 1; }",
            "o.v",
        ),
        (
            "function f(o: Box): number { assert(typeof o.v === \"number\"); return o.v + 1; }",
            "o.v",
        ),
        (
            "function f(o: Box): number { assert(isNum(o.v)); return o.v + 1; }",
            "o.v",
        ),
        (
            "function f(o: { b: Box }): number { if (isNum(o.b.v)) { return o.b.v + 1; } return 0; }",
            "o.b.v",
        ),
        (
            "function f(o: Box): number { switch (true) { case isNum(o.v): return o.v + 1; default: return 0; } }",
            "o.v",
        ),
        (
            "function f(o: Box): number { while (isNum(o.v)) { return o.v + 1; } return 0; }",
            "o.v",
        ),
        (
            "function f(o: Box): number { if (isNum(o.v)) { const { v } = o; return v + 1; } return 0; }",
            "v",
        ),
        (
            "class C { v: string | number = 1; m(): number { if (isNum(this.v)) { return this.v + 1; } return 0; } }",
            "this.v",
        ),
    ];
    for (program, read) in forms {
        let told = program.replace("string | number", "string | number | null");
        holds(&[(program, &[]), (&told, &[])]);
        let untold = program
            .replace("Box", "Job")
            .replace("string | number", "number | (() => number)");
        holds(&[(&untold, &[(read, "predicate")])]);
    }
}

/// What a predicate's call narrows besides the path it tests, and the tests,
/// the uses and the writes around the call.
#[test]
fn a_users_predicate_narrows_what_its_call_tests_alone() {
    holds(&[
        // The path's receiver, narrowed by the call.
        (
            "type S = { k: \"s\"; v: number }; type T = { k: \"t\"; v: string };
function isS(x: S | T): x is S { return x.k === \"s\"; }
function f(o: { u: S | T }): number { if (isS(o.u)) { return o.u.v + 1; } return 0; }",
            &[],
        ),
        (
            "type S = { k: \"s\"; v: number }; type T = { k: \"t\"; v: () => number };
function isS(x: S | T): x is S { return x.k === \"s\"; }
function f(o: { u: S | T }): number { if (isS(o.u)) { return o.u.v + 1; } return 0; }",
            &[("o.u", "predicate")],
        ),
        // A test after the call narrows; one before it does not.
        (
            "function f(o: Job): number { if (isNum(o.v) && typeof o.v === \"number\") { return o.v + 1; } return 0; }",
            &[],
        ),
        (
            "function f(o: { v: string | number | (() => number) }): number { assert(typeof o.v !== \"string\"); if (typeof o.v === \"number\") { return o.v + 1; } return 0; }",
            &[],
        ),
        (
            "function f(o: { v: string | number | (() => number) }): void { assert(typeof o.v !== \"function\"); if (typeof o.v !== \"number\") { len(o.v); } }",
            &[("o.v", "predicate")],
        ),
        // What a test before the call ruled out, the call may store.
        (
            "function f(o: { v: string | number | (() => number) }): number { if (typeof o.v !== \"function\" && isNum(o.v)) { return o.v + 1; } return 0; }",
            &[("o.v", "predicate")],
        ),
        (
            "function f(o: { v: string | number | null }): number { if (o.v !== null && isNum(o.v)) { return o.v + 1; } return 0; }",
            &[],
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
            "function f(o: Job): number | (() => number) { if (isNum(o.v)) { return o.v; } return 0; }",
            &[],
        ),
        // A predicate of another value.
        (
            "function f(o: Job, x: unknown): number { if (typeof o.v === \"number\" && isNum(x)) { return x; } return 0; }",
            &[],
        ),
        // Past a write of the path.
        (
            "function f(o: Job): number { if (isNum(o.v)) { o.v = 2; return o.v + 1; } return 0; }",
            &[],
        ),
        // The library's own, which run no code of the program.
        (
            "function f(o: { v: string | string[] }): number { if (Array.isArray(o.v)) { return o.v.push(\"a\"); } return 0; }",
            &[],
        ),
    ]);
}

/// The types of the rows of [`TOLD`].
const TOLD_TYPES: &str = "class C { a = \"a\"; }
class D { b = \"b\"; m(): number { return 1; } }
class Sub extends C { c = 1; }
class Held<T> { constructor(readonly t: T) {} }
class Bad extends Error { code = 1; }
class Mapped extends Map<string, () => string> {}
interface HasA { a: string }
interface HasM { m(): number }
type Node = { n: Node | null; v: string };
type Leaf = { n: Leaf | null; v: number };
type Called = { n: Called | null; v: () => string };
";
const CLASS: Option<&str> = Some("an instance of another class");
const FUNCTION: Option<&str> = Some("a function");
const OF_CLASS: Option<&str> = Some("a value that holds an instance of another class");
const OF_FUNCTION: Option<&str> = Some("a value that holds a function");
const OTHER: Option<&str> = Some("a value of another type");

/// Each type a predicate narrows to, a type of the property beside it, and
/// what of the second the check of a read takes for the first, if anything.
const TOLD: &[(&str, &str, Option<&str>)] = &[
    // A primitive: a function alone is taken for one that has methods.
    ("string", "number", None),
    ("string", "null", None),
    ("string", "number[]", None),
    ("string", "{ a: string }", None),
    ("string", "C", None),
    ("string", "Map<string, string>", None),
    ("string", "() => string", FUNCTION),
    ("number", "() => string", FUNCTION),
    ("bigint", "(x: number) => void", FUNCTION),
    ("boolean", "() => string", FUNCTION),
    ("\"a\"", "() => string", FUNCTION),
    ("string", "unknown", FUNCTION),
    ("string", "object", FUNCTION),
    ("string", "typeof C", FUNCTION),
    // A place found to be empty has the type its use gives it.
    ("undefined", "string", None),
    ("undefined", "string[]", None),
    ("undefined", "C", CLASS),
    ("undefined", "HasA", CLASS),
    ("undefined", "{ a: string }", CLASS),
    ("null", "C[]", OF_CLASS),
    ("null", "Map<string, C>", OF_CLASS),
    ("undefined", "RegExp", None),
    ("undefined", "Record<string, number>", None),
    ("undefined", "() => string", FUNCTION),
    ("undefined", "unknown", FUNCTION),
    ("null", "(() => string)[]", OF_FUNCTION),
    ("null", "Record<string, () => string>", OF_FUNCTION),
    ("null", "Record<string, { a: () => string }>", OF_CLASS),
    ("string | null", "D", None),
    ("string | null", "() => string", FUNCTION),
    // A literal, of which the type says the member that a key names: the
    // key is refused, not the read.
    ("\"a\"", "\"b\"", None),
    ("\"a\"", "string", None),
    ("\"a\" | 1", "\"b\"", None),
    ("1", "2", None),
    ("\"a\"", "1", None),
    ("\"a\"", "null", None),
    ("{ k: \"a\" }", "{ k: \"b\" }", None),
    // A union: each part beside each.
    ("string | number", "boolean | null", None),
    ("string | null", "number | (() => string)", FUNCTION),
    ("C | null", "string | D", CLASS),
    // An instance of a class: any other object that is none of a kind of
    // its own.
    ("C", "string", None),
    ("C", "string[]", None),
    ("C", "RegExp", None),
    ("C", "() => string", None),
    ("C", "string & { b: () => string }", None),
    ("C", "D", CLASS),
    ("C", "Sub", None),
    ("Sub", "C", CLASS),
    ("C", "HasM", CLASS),
    ("C", "{ b: number }", CLASS),
    ("C", "Error", CLASS),
    ("Error", "C", CLASS),
    ("Bad", "Error", CLASS),
    ("C", "unknown", CLASS),
    ("Held<string>", "Held<number>", None),
    ("Held<string>", "Held<() => string>", OF_FUNCTION),
    ("Held<C>", "Held<D>", OF_CLASS),
    // What the back end holds as no other value.
    ("RegExp", "string", None),
    ("RegExp", "C", None),
    ("RegExp", "unknown", None),
    ("Uint8Array", "number[]", None),
    ("Uint8Array", "RegExp", None),
    ("RegExp", "Uint8Array", None),
    ("Map<string, string>", "Map<string, number>", None),
    (
        "Map<string, string>",
        "Map<string, () => string>",
        OF_FUNCTION,
    ),
    ("Map<string, string>", "Set<number>", None),
    ("Map<string, string>", "ReadonlyMap<string, number>", None),
    (
        "Map<string, string>",
        "ReadonlyMap<string, () => string>",
        OF_FUNCTION,
    ),
    (
        "ReadonlyMap<string, string>",
        "Map<string, () => string>",
        OF_FUNCTION,
    ),
    ("ReadonlySet<C>", "Set<D>", OF_CLASS),
    ("Set<string>", "(() => string)[]", OF_FUNCTION),
    ("string[]", "Set<() => string>", OF_FUNCTION),
    ("Iterable<string>", "(() => string)[]", OF_FUNCTION),
    ("Iterable<string>", "number[]", None),
    ("Iterable<C>", "D[]", OF_CLASS),
    ("Map<string, string>", "Mapped", OF_FUNCTION),
    ("Map<string, string>", "C", None),
    ("Map<string, string>", "unknown", OF_FUNCTION),
    ("Set<C>", "Set<D>", OF_CLASS),
    ("string[]", "number[]", None),
    ("string[]", "(() => string)[]", OF_FUNCTION),
    ("string[]", "unknown[]", OF_FUNCTION),
    ("string[]", "unknown", OF_FUNCTION),
    ("unknown[]", "unknown", None),
    ("string[]", "[number, () => string]", OF_FUNCTION),
    ("[string, number]", "[number, string]", None),
    ("[string, number]", "[string, () => string]", OF_FUNCTION),
    ("[string, () => string]", "[string, () => number]", None),
    (
        "[string, ...number[]]",
        "[() => string, number]",
        OF_FUNCTION,
    ),
    // A property of both, either way, as a write through the one is read
    // through the other.
    ("{ a: string }", "{ a: number }", None),
    ("{ a: string }", "{ a: () => string }", OF_FUNCTION),
    ("{ a: () => string }", "{ a: string }", OF_FUNCTION),
    ("{ a: C }", "{ a: D }", OF_CLASS),
    ("{ a: string }", "{ b: () => string }", None),
    ("{ a: string }", "Record<string, () => string>", OF_FUNCTION),
    ("{ a: string }", "unknown", OF_FUNCTION),
    ("{ a: unknown }", "unknown", None),
    (
        "{ a: { b: string } }",
        "{ a: { b: () => string } }",
        OF_FUNCTION,
    ),
    ("HasA", "D", None),
    ("HasM", "C", None),
    ("HasA", "{ a: number[] }", None),
    ("Node", "Leaf", None),
    ("Node", "Called", OF_FUNCTION),
    // A record's values: a method read by a key is told.
    ("Record<string, string>", "Record<string, number>", None),
    ("Record<string, string>", "{ a: number }", None),
    ("Record<string, string>", "{ a: () => string }", OF_FUNCTION),
    ("Record<string, string>", "HasM", None),
    ("Record<string, string>", "{ get m(): () => string }", None),
    ("Record<string, string>", "string[]", None),
    ("Record<string, unknown>", "unknown", None),
    ("Record<string, string>", "unknown", OF_FUNCTION),
    // A function: what it takes and gives.
    ("() => string", "string", None),
    ("() => string", "{ a: number }", None),
    ("() => string", "() => number", None),
    ("() => string", "() => () => string", OF_FUNCTION),
    ("(x: string) => void", "(x: number) => void", None),
    (
        "(x: string) => void",
        "(x: () => string) => void",
        OF_FUNCTION,
    ),
    ("() => C", "() => D", OF_CLASS),
    ("() => string", "unknown", OTHER),
    ("() => string", "(...xs: number[]) => number", OTHER),
    ("() => string", "<T>(x: T) => number", OTHER),
    (
        "() => string",
        "{ (x: string): string; (x: number): number }",
        OTHER,
    ),
];

/// What the check of a read past a predicate's call tells of the value the
/// call may have stored (`stale_values`, D-1998).
#[test]
fn a_read_past_a_predicates_call_is_narrowed_where_its_check_tells_the_value() {
    let mut wrong = String::new();
    for &(narrowed, beside, untold) in TOLD {
        let program = format!(
            "{TOLD_TYPES}function is(x: unknown): x is {narrowed} {{ return true; }}
function need(x: {narrowed}): void {{}}
function f(o: {{ v: ({narrowed}) | ({beside}) }}): void {{ if (is(o.v)) {{ need(o.v); }} }}"
        );
        let messages: Vec<String> = diagnostics(&program)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .filter(|message| row(message) != "not lowered")
            .collect();
        let holds = match (untold, messages.as_slice()) {
            (None, []) => true,
            (Some(what), [message]) => message.contains(&format!("may have changed to {what},")),
            _ => false,
        };
        if !holds {
            writeln!(
                wrong,
                "{narrowed} <- {beside}: {untold:?}, found {messages:#?}"
            )
            .unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// A value of a type parameter's type is of its constraint, and one read as
/// it is of no told type.
#[test]
fn a_read_past_a_predicates_call_of_a_type_parameters_value() {
    check(&[
        (
            "function f<T extends number | boolean>(o: { v: string | T }, is: (x: unknown) => x is string): number { if (is(o.v)) { return o.v.length; } return 0; }".to_string(),
            vec![],
        ),
        (
            "function f<T>(o: { v: string | T }, is: (x: unknown) => x is string): number { if (is(o.v)) { return len(o.v); } return 0; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        (
            "class Store<T> { v: T | null = null; get(): T { assert(this.v !== null); return this.v; } }".to_string(),
            vec![],
        ),
        (
            "function f<T>(o: { v: T | undefined }): T { assert(o.v !== undefined); return o.v; }".to_string(),
            vec![],
        ),
        (
            "function f<T extends { a: number }>(o: { v: { a: number } | T }, is: (x: unknown) => x is T): T | null { if (is(o.v)) { const t: T = o.v; return t; } return null; }".to_string(),
            vec![("o.v", "predicate")],
        ),
    ]);
}

/// Types of many parts, and of ever more, are compared within the limit: a
/// value of one past it is not told.
#[test]
fn large_types_past_a_predicates_call_are_compared_in_bounded_time() {
    let members = |of: &str, count: usize| {
        (0..count).fold(String::new(), |mut text, at| {
            write!(text, "p{at}: {of}; ").unwrap();
            text
        })
    };
    let beside = |types: &str, narrowed: &str, beside: &str| {
        format!(
            "{types}
function is(x: unknown): x is {narrowed} {{ return true; }}
function need(x: {narrowed}): void {{}}
function f(o: {{ v: {narrowed} | {beside} }}): void {{ {} }}",
            "if (is(o.v)) { need(o.v); } ".repeat(20)
        )
    };
    let small = format!(
        "type A = {{ {} }}; type B = {{ {} }};",
        members("string", 100),
        members("number", 100)
    );
    let large = format!(
        "type A = {{ {} }}; type B = {{ {} }};",
        members("{ a: string }", 600),
        members("{ a: number }", 600)
    );
    let names = |of: &str| {
        (0..200).fold(String::from("never"), |mut text, at| {
            write!(text, " | \"{of}{at}\"").unwrap();
            text
        })
    };
    let literals = format!(
        "type A = {{ kind: \"a\"; name: {} }}; type B = {{ kind: \"b\"; name: {} }};",
        names("a"),
        names("b")
    );
    let tuple = |of: &str| format!("[{} ...{of}[]]", format!("{of}, ").repeat(600));
    let tuples = format!(
        "type A = {}; type B = {};",
        tuple("{ a: string }"),
        tuple("{ a: number }")
    );
    let primitive =
        |of: &str, rest: &str| format!("[{} ...{rest}[]]", format!("{of}, ").repeat(8_000));
    let primitives = format!(
        "type A = {}; type B = {};",
        primitive("string", "number"),
        primitive("number", "string")
    );
    let growing = "interface A<T> { t: T; next: A<T[]> | null } interface B<T> { t: T; next: B<T[]> | null } interface G<T> { [key: string]: G<T[]> | T[] }";
    let keys = format!(
        "class I {{ a = 1; b = 2; }}
function is(x: unknown): x is \"a\" {{ return x === \"a\"; }}
function f(o: {{ v: {} | \"a\" }}, i: I, l: [number]): number {{ if (!is(o.v)) {{ return 0; }} const k = o.v; return 0{}; }}",
        names("b"),
        " + i[k]".repeat(2_000)
    );
    for (what, program, refused) in [
        ("small types", beside(&small, "A", "B"), false),
        ("large types", beside(&large, "A", "B"), true),
        ("large unions", beside(&literals, "A", "B"), false),
        ("large tuples", beside(&tuples, "A", "B"), true),
        (
            "large tuples of primitives",
            beside(&primitives, "A", "B"),
            false,
        ),
        (
            "ever larger types at null",
            beside(growing, "null", "G<string>"),
            true,
        ),
        (
            "ever larger types",
            beside(growing, "A<string>", "B<number>"),
            true,
        ),
    ] {
        // (A tuple with a rest is not lowered yet: an error of its own.)
        let found: Vec<String> = in_bounded_time(what, &program)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .filter(|message| row(message) == "predicate")
            .collect();
        assert!(
            found.is_empty() != refused
                && found
                    .iter()
                    .all(|message| message.contains("a value of another type")),
            "{what}: {:?}",
            found.first()
        );
    }
    let refused = in_bounded_time("many keys", &keys)
        .into_iter()
        .filter(|diagnostic| row(&diagnostic.message) == "key")
        .count();
    assert_eq!(refused, 2_000);
}

/// The types and the predicate of the tests of keys: past `isS(o.u)`,
/// `o.u.k` is a `"a"`, and the call may have stored a `T`, of a `"b"`.
const KEYED: &str = "class I { a = 1; b = 2; static a = 3; static b = 4; }
interface Ms { a(): number; b(): number; }
type S = { k: \"a\"; v: number }; type T = { k: \"b\"; v: string };
function isS(x: S | T): x is S { return x.k === \"a\"; }
";

/// `body` past the predicate's call.
fn keyed(body: &str) -> String {
    format!(
        "{KEYED}function f(o: {{ u: S | T }}, i: I, m: Ms, r: {{ a: number; b: number }}, c: boolean): number {{ let z = 0; if (!isS(o.u)) {{ return 0; }} {body} }}"
    )
}

/// The lowering takes a class's member, a method, a built-in's member and
/// what a pattern takes by the type of a key (I-3746), so a literal that the
/// call may have changed is no such key, by whatever way it comes there.
#[test]
fn a_key_that_a_predicates_call_may_have_changed_takes_no_member_by_its_type() {
    let refused = |key: &'static str| vec![(key, "key")];
    check(&[
        (keyed("return i[o.u.k];"), refused("o.u.k")),
        (keyed("return i[(o.u.k)];"), refused("(o.u.k)")),
        (keyed("i[o.u.k] = 9; return i.a;"), refused("o.u.k")),
        (keyed("return I[o.u.k];"), refused("o.u.k")),
        (keyed("return m[o.u.k]();"), refused("o.u.k")),
        (
            keyed("const { [o.u.k]: x } = r; return x;"),
            refused("o.u.k"),
        ),
        (keyed("({ [o.u.k]: z } = r); return z;"), refused("o.u.k")),
        // Kept first, by itself or within another value.
        (keyed("const k = o.u.k; return i[k];"), refused("k")),
        (keyed("const { k } = o.u; return i[k];"), refused("k")),
        (keyed("const h = o.u; return i[h.k];"), refused("h.k")),
        (
            keyed("const k: \"a\" | \"b\" = o.u.k; return i[k];"),
            refused("k"),
        ),
        (
            keyed("return i[c ? o.u.k : \"a\"];"),
            refused("c ? o.u.k : \"a\""),
        ),
        // Another literal, by the one read.
        (
            keyed("const t = { a: \"b\", b: \"a\" } as const; const k = t[o.u.k]; return i[k];"),
            refused("k"),
        ),
        // In another function.
        (
            format!(
                "function g(i: I, k: \"a\"): number {{ return i[k]; }}\n{}",
                keyed("return g(i, o.u.k);")
            ),
            refused("k"),
        ),
        // Members of built-ins.
        (
            "type S = { k: \"trim\" }; type T = { k: \"toUpperCase\" };
function isS(x: S | T): x is S { return x.k === \"trim\"; }
function f(o: { u: S | T }): string { return isS(o.u) ? \" a \"[o.u.k]() : \"\"; }"
                .to_string(),
            refused("o.u.k"),
        ),
        (
            "type S = { k: \"floor\" }; type T = { k: \"ceil\" };
function isS(x: S | T): x is S { return x.k === \"floor\"; }
function f(o: { u: S | T }): number { return isS(o.u) ? Math[o.u.k](1.5) : 0; }"
                .to_string(),
            refused("o.u.k"),
        ),
    ]);
}

/// A key is refused in another module than the read, and one that another
/// module's `const` shows is not; nor is an enum's member.
#[test]
fn a_key_is_followed_through_the_modules_of_a_program() {
    let keys = "export const KA = \"a\"; export enum E { A = \"a\", B = \"b\" }\nexport class I { a = 1; b = 2; }\nexport function of(i: I, k: \"a\"): number { return i[k]; }\n";
    let root = |body: &str| {
        format!(
            "import {{ I, KA, E, of }} from \"./keys\";
function isA(x: unknown): x is \"a\" {{ return x === \"a\"; }}
export function f(o: {{ v: \"a\" | \"b\" }}, i: I): number {{ if (!isA(o.v)) {{ return 0; }} {body} }}"
        )
    };
    let refused = |body: &str| {
        package_messages(&[("lib", &root(body)), ("keys", keys)])
            .iter()
            .map(|message| row(message))
            .collect::<Vec<_>>()
    };
    // (`keys`' own `i[k]` is the one.)
    assert_eq!(refused("return of(i, o.v);"), ["key"]);
    assert_eq!(
        refused("const k = o.v; return k === KA ? i[KA] + i[E.A] : 0;"),
        ["key"]
    );
    assert_eq!(
        refused("const k = o.v; return i[k] + i[KA];"),
        ["key", "key"]
    );
    assert_eq!(refused("return i[KA] + i[E.A] + of(i, KA);"), [""; 0]);
}

/// The value that the call stored may have no member where the narrowed type
/// has a literal: whatever kind it is of, and however deep the literal is.
#[test]
fn a_key_that_the_changed_value_may_not_have_takes_no_member_by_its_type() {
    let past = |narrowed: &str, beside: &str, key: &'static str| {
        let body = format!("return is(o.v) ? i[{key}] : 0;");
        let source = format!(
            "class I {{ a = 1; b = 2; }}
function is(x: unknown): x is {narrowed} {{ return true; }}
function f(o: {{ v: ({narrowed}) | ({beside}) }}, i: I): number {{ {body} }}"
        );
        // (The body of the predicate proves nothing: no row of this table.)
        let found = diagnostics(&source);
        (
            found
                .iter()
                .filter(|diagnostic| row(&diagnostic.message) == "key")
                .count(),
            source,
        )
    };
    for (narrowed, beside, key, count) in [
        ("{ k: \"a\"; v: number }", "{ z: number }", "o.v.k", 1),
        ("{ k: \"a\" }", "string", "o.v.k", 1),
        ("{ k: \"a\" }", "number", "o.v.k", 1),
        ("{ k: \"a\" }", "number[]", "o.v.k", 1),
        ("{ k: \"a\" }", "Map<string, string>", "o.v.k", 1),
        ("{ k: \"a\" }", "() => void", "o.v.k", 1),
        ("{ m: { k: \"a\" } }", "{ m: string }", "o.v.m.k", 1),
        ("{ m: { k: \"a\" } }", "{ z: string }", "o.v.m.k", 1),
        ("{ m(): \"a\" }", "{ z: string }", "o.v.m()", 1),
        ("{ m: Record<string, \"a\"> }", "string", "o.v.m[\"x\"]!", 1),
        // (A read on from no value throws.)
        ("{ k: \"a\" }", "null | undefined", "o.v.k", 0),
        ("\"a\"", "null", "o.v", 1),
    ] {
        let (found, source) = past(narrowed, beside, key);
        assert_eq!(found, count, "{source}");
    }
}

/// A key that reads by its value, or whose value the syntax shows, and a
/// key in a program of no such read.
#[test]
fn a_key_past_a_predicates_call_reads_by_its_value() {
    let accepted = |bodies: &[&str]| {
        let rows: Vec<_> = bodies.iter().map(|body| (keyed(body), vec![])).collect();
        check(&rows);
    };
    accepted(&[
        // An object's own, a record's, an interface's of no method.
        "return r[o.u.k];",
        "const k = o.u.k; return r[k];",
        "const q: { a: number; b: number } | undefined = c ? r : undefined; return q?.[o.u.k] ?? 0;",
        "const q: Record<\"a\" | \"b\", number> = { a: 1, b: 2 }; return q[o.u.k];",
        "const q = { [o.u.k]: 1 }; return o.u.v;",
        // A literal's, or a `const` of one.
        "const n = o.u.k; const k = \"a\"; return n === k ? i[k] : 0;",
        "const n = o.u.k; const k = \"a\" as const; return n === k ? i[k] : i[\"b\"];",
        "const n = o.u.k; const k = \"a\"; const { [k]: x } = r; return n === k ? x : 0;",
    ]);
    check(&[
        (
            "type S = { k: 0 }; type T = { k: 1 };
function isS(x: S | T): x is S { return x.k === 0; }
function f(o: { u: S | T }, l: string[], t: string): string { return isS(o.u) ? (l[o.u.k] ?? \"\") + (t[o.u.k] ?? \"\") : \"\"; }"
                .to_string(),
            vec![],
        ),
        // No read past a call may be another literal than its type says.
        (
            "class I { a = 1; b = 2; }
function f(o: { v: string | number }, i: I, k: \"a\" | \"b\"): number { return isNum(o.v) ? o.v + i[k] : 0; }"
                .to_string(),
            vec![],
        ),
        // Nor one whose use takes the type before the call.
        (
            "class I { a = 1; b = 2; }
function is(x: unknown): x is \"a\" { return x === \"a\"; }
function f(o: { v: \"a\" | \"b\" }, i: I, k: \"a\" | \"b\"): number { return is(o.v) && o.v.length > 0 ? i[k] : 0; }"
                .to_string(),
            vec![],
        ),
    ]);
}

/// The forms the agents write, of values that JSON gives.
#[test]
fn a_predicate_narrows_a_records_key() {
    const IS_OBJ: &str = "function isObj(v: unknown): v is Record<string, unknown> { return typeof v === \"object\" && v !== null && !Array.isArray(v); }\n";
    for body in [
        "if (isObj(j[\"data\"])) { return j[\"data\"][\"name\"]; } return null;",
        "const c = isObj(j[\"c\"]) ? (j[\"c\"] as Record<string, unknown>) : {}; return c[\"x\"];",
        "const c = isObj(j[\"c\"]) ? j[\"c\"] : {}; return c[\"x\"];",
        "if (!isObj(j.data) || !isObj(j.data[\"in\"])) { return null; } return j.data[\"in\"][\"x\"];",
        "assert(isObj(j[\"data\"])); return Object.keys(j[\"data\"]).length;",
    ] {
        let program =
            format!("{IS_OBJ}function f(j: Record<string, unknown>): unknown {{ {body} }}");
        holds(&[(&program, &[])]);
    }
}

#[test]
fn a_condition_kept_in_a_const_narrows_as_typescript_narrows() {
    // Past code that may change the path too, which the runtime's check of the
    // read meets (row `path-narrowing-across-calls`, D-1021); a predicate's
    // call in the condition narrows as where it is tested.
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
            vec![],
        ),
        (
            program(
                "function f(w: Box): number { const o: Ro = w; const ok = typeof o.v === \"number\"; touch(w); if (!ok) { return 0; } return o.v + 1; }",
            ),
            vec![],
        ),
        // One condition in another.
        (
            program(
                "function f(w: Box, b: boolean): number { const o: Ro = w; const ok = typeof o.v === \"number\"; const both = ok && b; touch(w); if (both) { return o.v + 1; } return 0; }",
            ),
            vec![],
        ),
        // A predicate's call in it.
        (
            program(
                "function f(o: Ro): number { const ok = isNum(o.v); if (ok) { return o.v + 1; } return 0; }",
            ),
            vec![],
        ),
        (
            "function f(o: { readonly v: number | (() => number) }): number { const ok = isNum(o.v); if (ok) { return o.v + 1; } return 0; }".to_string(),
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

/// A discriminant of the path kept in a `const` narrows as in TypeScript,
/// past code that may change the path too (D-1021).
#[test]
fn a_discriminant_kept_in_a_const_narrows_as_typescript_narrows() {
    const TYPES: &str = "type S = { kind: \"a\"; r: number } | { kind: \"b\"; w: string };
type O = { s: S };
type Ro = { readonly s: S };
function run(): void {}
";
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        "const kind = o.s.kind; if (kind === \"a\") { return o.s.r; }",
        "const { kind } = o.s; switch (kind) { case \"a\": return o.s.r; }",
        // A call, a write of the path's, or of its root, between.
        "const kind = o.s.kind; run(); if (kind === \"a\") { return o.s.r; }",
        "const { kind: k } = o.s; run(); if (k === \"a\") { return o.s.r; }",
        "const kind = o.s.kind; p.s = q.s; if (kind === \"a\") { return o.s.r; }",
        "const kind = o.s.kind; o = p; if (kind === \"a\") { return o.s.r; }",
        "const kind = o.s.kind; run(); switch (true) { case kind === \"a\": return o.s.r; }",
        // In a condition kept in a `const` itself, of a constant path.
        "const kind = q.s.kind; const ok = kind === \"a\"; run(); if (ok) { return q.s.r; }",
        // An assertion's own call.
        "const kind = o.s.kind; assert(kind === \"a\"); return o.s.r;",
        // In a function that runs later.
        "const kind = o.s.kind; const g = (): number => kind === \"a\" ? o.s.r : 0; return g();",
    ]
    .into_iter()
    .map(|body| {
        let end = if body.ends_with("return o.s.r;") || body.ends_with("g();") {
            ""
        } else {
            " return 0;"
        };
        (
            format!("{TYPES}function f(o: O, p: O, q: Ro): number {{ {body}{end} }}"),
            vec![],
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
        type_only: false,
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
fn a_librarys_predicate_that_takes_a_function_to_call_is_as_the_programs() {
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
    // (It may run what writes the path: to a value the check tells, or not.)
    let called = source.replace("SECOND", "() => true");
    assert_eq!(
        found_with_a_library_predicate(callback.clone(), &called),
        []
    );
    assert_eq!(
        found_with_a_library_predicate(
            callback,
            &called.replace("string | number", "number | (() => number)")
        ),
        [("o.v".to_string(), "predicate".to_string())]
    );
    // An array's own, given a function.
    holds(&[
        (
            "function f(o: { v: (string | number)[] }): number { return o.v.every((e): e is number => isNum(e)) ? o.v.reduce((a, b) => a + b, 0) : 0; }",
            &[],
        ),
        (
            "function f(o: { v: (number | (() => number))[] }): number { return o.v.every((e): e is number => isNum(e)) ? o.v.reduce((a, b) => a + b, 0) : 0; }",
            &[("o.v", "predicate")],
        ),
    ]);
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

/// Of the class `C`, which lacks `z`, and `D`, which declares `z: number`.
#[test]
fn a_view_of_a_class_writes_what_every_subclass_declares() {
    const CLASSES: &str = "class C { n: number = 0; }
class D extends C { z: number = 4; w: string | number = 1; y?: number; }
interface Z { z: string | number }
interface OZ { z?: number }
interface OY { y?: number }
function isZ(x: unknown): x is Z { return true; }
function isOZ(x: unknown): x is OZ { return true; }
function isOY(x: unknown): x is OY { return true; }
class G<T> { v?: T; }
class H extends G<string> { q: number = 1; }
class I<U> extends G<U> { k?: U; }
function id<T>(x: T): T { return x; }
";
    let write = |text: &'static str| vec![(text, "view write")];
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        // A test, a guard, of a variable, a property, an element, a type
        // parameter's value, and through a `const`.
        ("function f(c: C): void { if (\"z\" in c) { c.z = \"s\"; } }", write("c.z")),
        ("function f(c: C): void { if (isZ(c)) { c.z = \"s\"; } }", write("c.z")),
        ("function f(c: C | null): void { if (c !== null && \"z\" in c) { c[\"z\"] = \"s\"; } }", write("c[\"z\"]")),
        ("function f(o: { c: C }): void { if (\"z\" in o.c) { o.c.z = \"s\"; } }", write("o.c.z")),
        ("function f<T extends C>(c: T): void { if (\"z\" in c) { c.z = \"s\"; } }", write("c.z")),
        ("function f(c: C): void { if (\"z\" in c) { const d = c; d.z = \"s\"; } }", write("d.z")),
        ("function f(c: C): void { if (\"z\" in c) { const d = id(c); d.z = \"s\"; } }", write("d.z")),
        ("function f(c: C): void { if (\"z\" in c) { [c.z] = [\"s\"]; } }", write("c.z")),
        ("function f(cs: C[]): void { for (const c of cs) { if (\"z\" in c) { c.z = \"s\"; } } }", write("c.z")),
        ("function f(this: C): void { if (\"z\" in this) { this.z = \"s\"; } }", vec![("this: C", "this parameter"), ("this.z", "this write")]),
        // A value every subclass declares, the class's own member, and an
        // instance of the subclass.
        ("function f(c: C): void { if (\"z\" in c) { c.z = 5; } }", vec![]),
        ("function f(c: C): void { if (\"w\" in c) { c.w = \"s\"; } }", vec![]),
        ("function f(c: C): void { if (isZ(c)) { c.n = 5; } }", vec![]),
        ("function f(c: C): void { if (c instanceof D) { c.z = 5; } }", vec![]),
        // No class's value.
        ("function f(c: { n: number }): void { if (\"z\" in c) { c.z = \"s\"; } }", vec![]),
        // A `delete` of what the subclass requires, and of what it does not.
        ("function f(c: C): void { if (isOZ(c)) { delete c.z; } }", vec![("c.z", "view delete")]),
        ("function f(c: C): void { if (isOY(c)) { delete c.y; } }", vec![]),
        // Of a generic class, the subclasses its type arguments leave.
        ("function f(c: G<number>): void { if (\"q\" in c) { c.q = \"s\"; } }", vec![]),
        ("function f(c: G<string>): void { if (\"q\" in c) { c.q = \"s\"; } }", write("c.q")),
        ("function f(c: G<number>): void { if (\"k\" in c) { c.k = 1; } }", vec![]),
        ("function f(c: G<number>): void { if (\"k\" in c) { c.k = \"s\"; } }", write("c.k")),
        // What a declaration states no test gave.
        ("function f(c: C & Z): void { c.z = \"s\"; }", vec![]),
        ("function f(c: C): void { const v = c as C & Z; v.z = \"s\"; }", vec![]),
        ("function f(o: { c: C & Z }): void { o.c.z = \"s\"; const { c } = o; c.z = \"s\"; }", vec![]),
        ("function f(cs: (C & Z)[]): void { for (const c of cs) { c.z = \"s\"; } cs[0].z = \"s\"; cs.forEach((c) => { c.z = \"s\"; }); const [d] = cs; d.z = \"s\"; }", vec![]),
        ("function mk(): C & Z { throw new Error(\"\"); }\nfunction f(): void { const v = mk(); v.z = \"s\"; mk().z = \"s\"; }", vec![]),
        ("function f(this: C & Z): void { this.z = \"s\"; }", vec![("this: C & Z", "this parameter")]),
        // A copy of a tested value in a literal states nothing.
        ("function f(c: C): void { if (\"z\" in c) { const o = { c }; o.c.z = \"s\"; const cs = [c]; for (const d of cs) { d.z = \"s\"; } } }", vec![("o.c.z", "view write"), ("d.z", "view write")]),
    ]
    .into_iter()
    .map(|(program, errors)| (format!("{CLASSES}{program}"), errors))
    .collect();
    check(&rows);
    // Two classes neither of which extends the other are no one value's.
    holds(&[(
        "class A { a: number = 0; } class B { b: number = 0; } class A2 extends A { z: number = 1; }\nfunction isB(x: unknown): x is B & { z: string } { return true; }\nfunction f(c: A): void { if (isB(c)) { c.z = \"s\"; } }",
        &[],
    )]);
}

/// The classes of the tests of a view's origin.
const VIEW_CLASSES: &str = "class C { n: number = 0; }
class D extends C { z: number = 4; }
interface Z { z: string }
type CZ = C & Z;
type H = (x: CZ) => void;
class Both extends C { z: string = \"b\"; }
class Held<T> { constructor(public v: T) {} get(): T { return this.v; } }
function pick<T, S extends T>(xs: T[], guard: (x: T) => x is S): S { throw new Error(\"\"); }
function id<T>(x: T): T { return x; }
function run(g: (x: CZ) => void): void {}
function isZ(x: unknown): x is Z { return true; }
function allZ(x: unknown): x is Z[] { return true; }
";

/// Of the class `C`, which lacks `z`, and `D`, which declares `z: number`:
/// a type that a declaration states, in a program that tests nothing and in
/// one that does elsewhere.
#[test]
fn a_view_is_told_from_a_declared_type_by_the_reads_it_comes_from() {
    let elsewhere = "function other(q: C): void { if (isZ(q)) { q.z; } }\n";
    let stated = [
        "const h: H = (x) => { x.z = \"s\"; };",
        "function f(m: Map<string, CZ>): void { m.get(\"a\")!.z = \"s\"; for (const [, v] of m) { v.z = \"s\"; } for (const v of m.values()) { v.z = \"s\"; } }",
        "function f(s: Set<CZ>): void { for (const v of s) { v.z = \"s\"; } }",
        "function f(cs: CZ[]): void { const c = cs.find((x) => x.n > 0); if (c) { c.z = \"s\"; } cs.filter((x) => x.n > 0)[0].z = \"s\"; cs.pop()!.z = \"s\"; }",
        "function f(r: Record<string, CZ>, k: string): void { r[k].z = \"s\"; }",
        "function f(t: [CZ, number]): void { t[0].z = \"s\"; }",
        "function f(b: Held<CZ>): void { b.v.z = \"s\"; b.get().z = \"s\"; const v = b.v; v.z = \"s\"; }",
        "function f(b: boolean, c: CZ, d: CZ): void { const a = b ? c : d; a.z = \"s\"; }",
        "function f(c: CZ | null, d: CZ): void { const a = c ?? d; a.z = \"s\"; }",
        "function f(cs: CZ[]): void { const ds = [...cs]; ds[0].z = \"s\"; }",
        "function f(c: CZ): void { id(c).z = \"s\"; const o = { c }; o.c.z = \"s\"; new Held(c).v.z = \"s\"; }",
        "run((x) => { x.z = \"s\"; });",
        "function f(c: CZ): void { const mk = () => c; mk().z = \"s\"; const xs = [1].map(() => c); xs[0].z = \"s\"; }",
        "function f(c: CZ): void { const xs = []; xs.push(c); xs[0].z = \"s\"; let v; v = c; v.z = \"s\"; }",
        "function f(cs: CZ[]): void { for (const { a } of cs.map((c) => ({ a: c }))) { a.z = \"s\"; } }",
        "function f(c: CZ | null): void { if (c !== null) { c.z = \"s\"; } }",
        "function f(c: CZ): void { const o = { a: 1, b: \"s\", c, d: null, e: [c, c] as const }; o.c.z = \"s\"; o.e[0].z = \"s\"; }",
        "function f(c: CZ, b: boolean): void { (id(b), c).z = \"s\"; (c)!.z = \"s\"; }",
        "function f(o: { c: CZ, d: CZ[] }): void { const { c, d: [e] } = o; c.z = \"s\"; e.z = \"s\"; }",
        "function f(o: { c: CZ | null }): void { if (o.c !== null) { const { c } = o; c.z = \"s\"; } }",
        "class K { c = new Held<CZ>(new Both()); d: CZ = new Both(); t(): void { this.c.v.z = \"s\"; this.d.z = \"s\"; const { d } = this; d.z = \"s\"; } }",
        "run(((x) => { x.z = \"s\"; })); const fs: H[] = [(x) => { x.z = \"s\"; }]; const o: { h: H } = { h: (x) => { x.z = \"s\"; } };",
        "function f(b: boolean): void { run(b ? (x) => { x.z = \"s\"; } : (x) => { x.z = \"t\"; }); }",
        // The test gave another member than the one written.
        "function f(c: CZ): void { if (\"w\" in c) { c.z = \"s\"; } }",
        "function f(c: Z): void { if (c instanceof C) { c.z = \"s\"; } }",
        "function f(c: C & { [k: string]: unknown }): void { c.z = \"s\"; }",
    ];
    let mut rows: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    for program in stated {
        rows.push((format!("{VIEW_CLASSES}{program}"), vec![]));
        // (`xs = []` and `let v;` hold what a test may have made: see
        // below.)
        if !program.contains("const xs = []") {
            rows.push((format!("{VIEW_CLASSES}{elsewhere}{program}"), vec![]));
        }
    }
    check(&rows);
}

/// The same places where a test made the type.
#[test]
fn a_view_that_a_test_made_is_followed_to_where_it_is_written() {
    let mut rows: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    let guard = "function isCZ(x: C): x is C & Z { return true; }\n";
    let tested = [
        ("isZ(c)", "id(c).z", "id(c).z = \"s\";"),
        ("isZ(c)", "v.z", "const v = new Held(c).v; v.z = \"s\";"),
        (
            "isZ(c)",
            "v.z",
            "const v = b ? c : null; if (v) { v.z = \"s\"; }",
        ),
        (
            "isZ(c)",
            "v.z",
            "const v = (b ? null : c) ?? c; v.z = \"s\";",
        ),
        (
            "isZ(c)",
            "v.z",
            "const mk = () => { if (b) { return c; } return c; }; const v = mk(); v.z = \"s\";",
        ),
        (
            "isZ(c)",
            "x.z",
            "[1].map(() => c).forEach((x) => { x.z = \"s\"; });",
        ),
        ("isZ(c)", "a.z", "const [{ a }] = [{ a: c }]; a.z = \"s\";"),
        (
            "isZ(c)",
            "xs[0].z",
            "const xs = []; xs.push(c); xs[0].z = \"s\";",
        ),
        ("isZ(c)", "v.z", "let v; v = c; v.z = \"s\";"),
        ("isZ(c)", "ds[0].z", "const ds = [...[c]]; ds[0].z = \"s\";"),
        ("isZ(c) && \"w\" in c", "c.z", "c.z = \"s\";"),
        // A guard among the arguments claims it, by name and as inferred.
        ("b", "pick(cs, isCZ).z", "pick(cs, isCZ).z = \"s\";"),
        (
            "b",
            "v.z",
            "const v = pick(cs, (x) => isZ(x)); v.z = \"s\";",
        ),
        // What a pattern takes apart, whose member TypeScript narrows.
        ("\"z\" in o.c", "v.z", "const { c: v } = o; v.z = \"s\";"),
        (
            "\"z\" in w.a.c",
            "v.z",
            "const { a: { c: v } } = w; v.z = \"s\";",
        ),
        (
            "\"z\" in w.a.c",
            "v.z",
            "const { c: v } = w.a; v.z = \"s\";",
        ),
        (
            "\"z\" in o.c",
            "v.z",
            "const { c: v } = o; const e = v; e.n; v.z = \"s\";",
        ),
        // A comma, an assertion that states no type, a `null` first.
        ("isZ(c)", "(id(b), c).z", "(id(b), c).z = \"s\";"),
        (
            "isZ(c)",
            "v[0].z",
            "const v = [c] as const; v[0].z = \"s\";",
        ),
        ("isZ(c)", "v.z", "let v = null; v = c; v.z = \"s\";"),
        ("isZ(c)", "x.z", "[c].forEach(((x) => { x.z = \"s\"; }));"),
        // A guard of the array that holds it.
        ("allZ(cs)", "cs[0].z", "cs[0].z = \"s\";"),
        // The class beside the intersection is what the guard narrows.
        ("isZ(u)", "u.z", "u.z = \"s\";"),
        // A value with no type before its test.
        ("any instanceof C && isZ(any)", "any.z", "any.z = \"s\";"),
    ];
    for (test, at, program) in tested {
        rows.push((
            format!(
                "{VIEW_CLASSES}{guard}function f(c: C, cs: C[], u: C | (C & Z), any: unknown, b: boolean, o: {{ c: C }}, w: {{ a: {{ c: C }} }}, t: [C, number]): void {{ if ({test}) {{ {program} }} }}"
            ),
            vec![(at, "view write")],
        ));
    }
    // A `this` of a class, held.
    rows.push((
        "class C { n = 0; t(): void { if (\"z\" in this) { const me = this; me.z = \"s\"; } } }\nclass D extends C { z = 4; }".to_string(),
        vec![("me.z", "view write")],
    ));
    // A `this` with an annotation, and an element a pattern takes, whose
    // other rows' errors stand beside.
    rows.push((
        format!("{VIEW_CLASSES}function f(this: CZ): void {{ const me = this; me.z = \"s\"; }}"),
        vec![("this: CZ", "this parameter")],
    ));
    rows.push((
        format!("{VIEW_CLASSES}function f(t: [C, number]): void {{ if (\"z\" in t[0]) {{ const [v] = t; v.z = \"s\"; }} }}"),
        vec![("v", "element"), ("v.z", "view write")],
    ));
    // A field of a class, taken apart and typed by its initializer.
    rows.push((
        format!(
            "{VIEW_CLASSES}class K {{ c: C = new C(); t(): void {{ if (\"z\" in this.c) {{ const {{ c }} = this; c.z = \"s\"; }} }} }}"
        ),
        vec![("c.z", "view write")],
    ));
    check(&rows);
}

/// Of an exported variable or function, in its own module and through each
/// form of import: the value a test narrowed, and one declared.
#[test]
fn a_view_is_followed_through_a_packages_exports() {
    const LIB: &str = "class C { n: number = 0; }
class D extends C { z: number = 4; }
interface Z { z: string }
function isZ(x: unknown): x is Z { return x instanceof D; }
const c: C = new D();
const d: (C & Z) | null = null;
export const v = isZ(c) ? c : null;
export const w: (C & Z) | null = d;
export function got(a: C) { if (isZ(a)) { return a; } return null; }
";
    const WRITE: &str = "if (x !== null) { x.z = \"s\"; }";
    let view = |module: &str, uses: &str| {
        let lib = format!("{LIB}{}", if module.is_empty() { uses } else { "" });
        let mut modules = vec![("lib", lib.as_str()), ("mid", module)];
        if !module.is_empty() {
            modules.push(("use", uses));
        }
        package_messages(&modules)
            .iter()
            .filter(|message| row(message) == "view write")
            .count()
    };
    let write =
        |value: &str| format!("export function f(): void {{ const x = {value}; {WRITE} }}\n");
    assert_eq!(view("", &write("v")), 1);
    assert_eq!(view("", &write("w")), 0);
    assert_eq!(
        view(
            "",
            "export function f(): void { if (v !== null) { v.z = \"s\"; } }\n"
        ),
        1
    );
    let middle = "export { v as v2, w as w2, got } from \"./lib\";\nimport { v } from \"./lib\";\nexport default v;\n";
    for (import, value, count) in [
        ("import { v2 } from \"./mid\";", "v2", 1),
        ("import { w2 } from \"./mid\";", "w2", 0),
        ("import { v } from \"./lib\";", "v", 1),
        ("import { v as q } from \"./lib\";", "q", 1),
        ("import { w } from \"./lib\";", "w", 0),
        ("import * as m from \"./lib\";", "m.v", 1),
        ("import * as m from \"./lib\";", "m.w", 0),
        ("import q from \"./mid\";", "q", 1),
    ] {
        let uses = format!("{import}\n{}", write(value));
        assert_eq!(view(middle, &uses), count, "{uses}");
    }
}

/// Members that an index signature, or a key of more than one name, names.
#[test]
fn a_view_with_an_index_signature_writes_what_every_subclass_declares() {
    const CLASSES: &str = "class C { n: number = 0; }
class D extends C { z: number = 4; y: number = 5; }
interface ZY { z: string; y: string }
function isRec(x: unknown): x is Record<string, unknown> { return true; }
function isText(x: unknown): x is { [k: string]: string } { return true; }
function isZY(x: unknown): x is ZY { return true; }
";
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        ("if (isRec(c)) { c.z = \"s\"; }", vec![("c.z", "view write")]),
        ("if (isRec(c)) { c[\"z\"] = \"s\"; }", vec![("c[\"z\"]", "view write")]),
        ("if (isRec(c)) { const r = c; r.z = \"s\"; }", vec![("r.z", "view write")]),
        ("if (isRec(c) && \"z\" in c) { c.z = \"s\"; }", vec![("c.z", "view write")]),
        ("if (isText(c)) { c.z = \"s\"; }", vec![("c.z", "view write")]),
        // (Row `delete`'s own error.)
        ("if (isRec(c)) { delete c.z; }", vec![("delete c.z", "'delete' of anything but an optional property is excluded from this language profile.")]),
        ("if (isZY(c)) { c[k] = \"s\"; }", vec![("c[k]", "view write")]),
        ("if (isZY(c)) { c[g] = \"s\"; }", vec![("c[g]", "view write")]),
        // A value the subclass takes, and a member no subclass has.
        ("if (isRec(c)) { c.z = 5; c.q = \"s\"; }", vec![]),
    ]
    .into_iter()
    .map(|(body, errors)| {
        (
            format!("{CLASSES}function f<G extends \"z\" | \"y\">(c: C, k: \"z\" | \"y\", g: G): void {{ {body} }}"),
            errors,
        )
    })
    .collect();
    check(&rows);
    check(&[(
        "class C { n = 0; t(k: \"z\" | \"y\"): void { if (isZY(this)) { this[k] = \"s\"; } } }\nclass D extends C { z = 4; }\ninterface ZY { z: string; y: string }\nfunction isZY(x: unknown): x is ZY { return true; }".to_string(),
        vec![("this[k]", "this write")],
    )]);
}

#[test]
fn a_write_of_a_view_says_the_receiver_and_the_repair() {
    let source = "class C {}\nclass D extends C { z: number = 4; }\nfunction f(o: { c: C }): void { if (\"z\" in o.c) { o.c.z = \"s\"; } }\n";
    let (message, help) = one(source);
    assert_eq!(
        message,
        "'o.c.z' writes a value of the type '\"s\"' to a member of a narrowed 'o.c' that the class 'D', which 'o.c' may be an instance of, declares as 'number'."
    );
    assert_eq!(
        help,
        [
            "write through the class's own instance after `o.c instanceof D`, or write a value of the declared type (`number`)"
        ]
    );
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
        "all(b ? [{ v: xs[0] }] : []);",
        "const n: string = `${[xs[0]].length}`;",
        "const h: (() => string | null) | (() => number) = () => { if (xs[0] === null) { return null; } return xs[0]; };",
    ] {
        rows.push((program(statement), vec![]));
    }
    for statement in [
        "const o: { v: string }[] = b ? [{ v: xs[0] }] : [];",
        "const n = [xs[0]].concat([]);",
        "const h: (() => string) | (() => string | number) = () => { if (xs[0] === null) { return \"z\"; } return xs[0]; };",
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
        "type N = {{ n: N; v: number | (() => number) }};\nfunction f(o: N): number {{ if (isNum({long})) {{ return {long} + 1; }} return 0; }}"
    );
    check(&[
        // A join after the test ends it; a test after the join narrows.
        (
            "function f(o: Box): number { if (isNum(o.v)) { len(\"\"); } if (typeof o.v === \"number\") { return o.v + 1; } return 0; }".to_string(),
            vec![],
        ),
        // Each way to the read is of a predicate, or one is.
        (
            "function f(o: Job, b: boolean): number { if (b) { assertNum(o.v); } else { assertNum(o.v); } return o.v + 1; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        (
            "function f(o: Job, b: boolean): number { if (b) { assertNum(o.v); } else { if (typeof o.v !== \"number\") { return 0; } } return o.v + 1; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        // Through a `finally`, and a loop.
        (
            "function f(o: Job): number { try { assertNum(o.v); } finally {} return o.v + 1; }".to_string(),
            vec![("o.v", "predicate")],
        ),
        (
            "function f(o: Job): number { let n = 0; while (n < 3) { assertNum(o.v); n += o.v; } return n; }".to_string(),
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
            "type S = { k: \"s\"; v: number }; type T = { k: \"t\"; v: () => number };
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
            "function f(o: Job): number { if (isNum(o.v) === true) { return o.v + 1; } return 0; }".to_string(),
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
            vec![],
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
            vec![("this", "this outside")],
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
            "function f(o: Job, xs: (string | null)[], q: {{ b: Job; w: number }}): void {{\n  let t: number = 0; let s = \"\";\n  if ({test}) {{ return; }}\n  {statement}\n}}"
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

/// The forms a getter's read is taken anew in (I-857), and those beside
/// them that keep the row's answer.
#[test]
fn a_getters_value_is_taken_anew_in_each_form_that_checks_it() {
    const TYPES: &str = r#"enum Co { A, B }
class P { v: number = 1; o?: number; m(): number { return 1; } get w(): number { return 1; } }
class Q extends P { u: number = 2; }
class R { v: string = ""; }
class G { get g(): "a" | "b" | null { return null; } }
class V { get g(): Co { return Co.A; } }
class Y { get g(): boolean { return true; } }
class M { get g(): string | number | undefined { return 1; } }
class A { get g(): number[] | string { return ""; } }
class F { get g(): (() => number) | null { return null; } }
class I { get g(): P { return new P(); } }
class J { get g(): P | R { return new P(); } }
class N { get g(): string | null { return null; } }
class X { accessor g: string | null = null; }
class W { get g(): { t: string | null } { return { t: null }; } }
"#;
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        (r#"function f(c: G): "a" { if (c.g === "a") { return c.g as "a"; } return "a"; }"#, "c.g", 0),
        (r#"function f(c: G): "a" { if (c.g === "a") { return <"a">c.g; } return "a"; }"#, "c.g", 0),
        (r#"function f(c: G): "a" { if (c.g === "a") { return (c.g) as "a"; } return "a"; }"#, "c.g", 0),
        (r"function f(c: V): Co { if (c.g === Co.A) { return c.g as Co.A; } return Co.B; }", "c.g", 0),
        (r"function f(c: Y): boolean { if (c.g) { return c.g as true; } return false; }", "c.g", 0),
        (r"function f(c: M): undefined { if (c.g === undefined) { return c.g as undefined; } return undefined; }", "c.g", 0),
        (r"function f(c: M): string | number { if (c.g !== undefined) { return c.g as string | number; } return 1; }", "c.g", 0),
        (r#"function f(c: A): number[] { if (typeof c.g !== "string") { return c.g as number[]; } return []; }"#, "c.g", 1),
        (r"function f(c: F): number { if (c.g !== null) { return c.g(); } return 0; }", "c.g", 1),
        (r"function f(c: I): number { if (c.g instanceof Q) { return c.g.v; } return 0; }", "c.g", 0),
        (r"function f(c: I): number { if (c.g instanceof Q) { return (c.g).v; } return 0; }", "c.g", 0),
        (r"function f(c: I): number { if (c.g instanceof Q) { return c.g.m(); } return 0; }", "c.g", 1),
        (r#"function f(c: I): number { if (c.g instanceof Q) { return c.g["v"]; } return 0; }"#, "c.g", 0),
        (r"function f(c: I): number { if (c.g instanceof Q) { return c.g.w; } return 0; }", "c.g", 0),
        (r"function f(c: I): number { if (c.g instanceof Q) { return c.g.o ?? 1; } return 0; }", "c.g", 0),
        (r"function f(c: I): number { if (c.g instanceof Q) { return c.g.u; } return 0; }", "c.g", 1),
        (r"function f(c: I): number { if (c.g instanceof Q) { c.g.v += 1; return 1; } return 0; }", "c.g", 1),
        (r"function f(c: I): number { if (c.g instanceof Q) { c.g.v++; return 1; } return 0; }", "c.g", 1),
        (r"function f(c: I): number { if (c.g instanceof Q) { [c.g.v] = [1]; return 1; } return 0; }", "c.g", 1),
        (r"function f(c: I): number { if (c.g instanceof Q) { return c.g!.v; } return 0; }", "c.g", 0),
        (r"function f(c: J): number { if (c.g instanceof P) { return c.g.v; } return 0; }", "c.g", 1),
        (r"function f(c: N): number { if (c.g !== null) { return [c.g].length; } return 0; }", "c.g", 0),
        (r"function f(c: N): number { if (c.g !== null) { return ([c.g]).length; } return 0; }", "c.g", 0),
        (r"function f(c: N): number { if (c.g !== null) { [c.g].length = 1; return 1; } return 0; }", "c.g", 1),
        (r"function f(c: N): number { if (c.g !== null) { return c.g?.length; } return 0; }", "c.g", 1),
        (r#"function f(c: X): string { if (c.g !== null) { return c.g ?? "d"; } return ""; }"#, "c.g", 0),
        (r#"function f(c: X): string { if (c.g !== null) { return c.g; } return ""; }"#, "c.g", 1),
        (r"function f(c: W): number { if (c.g.t !== null) { return c.g.t.length; } return 0; }", "c.g.t", 1),
        (r#"function f(c: W): string { if (c.g.t !== null) { return c.g.t ?? "d"; } return ""; }"#, "c.g.t", 0),
    ]
    .into_iter()
    .map(|(program, read, errors)| {
        (format!("{TYPES}{program}"), vec![(read, "getter"); errors])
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
fn an_operator_whose_right_operand_the_narrowed_type_rules_out_keeps_it() {
    // (A getter's value is taken anew, by its type before the test: the
    // right operand runs where it gives a value the test ruled out.)
    reads_c_g(&[
        (
            "function f(c: N): string { if (c.g !== null) { return c.g ?? \"d\"; } return \"\"; }",
            0,
        ),
        // (A string may be empty.)
        (
            "function f(c: N): string { if (c.g !== null) { return c.g || \"d\"; } return \"\"; }",
            0,
        ),
        (
            "function f(c: O): number { if (c.g !== null) { return (c.g || { a: 2 }).a; } return 0; }",
            0,
        ),
        (
            "function f(c: N): string | number | null { if (c.g === null) { return c.g && 1; } return 0; }",
            0,
        ),
        (
            "function f(c: N, s: string): number { if (c.g !== null) { if (c.g ?? s) { return 1; } } return 0; }",
            0,
        ),
        // Through a negation (D-1021), and one operator in another.
        (
            "function f(c: O, y: boolean): number { if (c.g !== null) { if (!c.g && y) { return 1; } } return 0; }",
            0,
        ),
        (
            "function f(c: O, y: boolean): number { if (c.g !== null) { if (!c.g || y) { return 1; } } return 0; }",
            0,
        ),
        (
            "function f(c: O, y: boolean): number { if (c.g === null) { if ((c.g && y) || y) { return 1; } } return 0; }",
            0,
        ),
    ]);
    check(&[(
        "function isFn(x: unknown): x is () => number { return typeof x === \"function\"; }\nfunction f(b: { v: string | (() => number) }): string { if (isFn(b.v)) { return \"\"; } return b.v || \"d\"; }"
            .to_string(),
        vec![("b.v", "predicate")],
    )]);
    // Of an element, by a test and by a predicate's call.
    let element = |test: &str| {
        format!(
            "function isNull(x: unknown): x is null {{ return x === null; }}\nfunction f(xs: (string | null)[], s: string): string | null {{ if ({test}) {{ return xs[0] && s; }} return s; }}"
        )
    };
    check(&[
        (element("xs[0] === null"), vec![]),
        (element("isNull(xs[0])"), vec![]),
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
            0,
        ),
        (
            "function f(c: N): unknown { if (c.g !== null) { return c.g as unknown; } return \"\"; }",
            0,
        ),
        // (Of an object, no test tells what a cast gives.)
        (
            "function f(c: O): number { if (c.g !== null) { return (c.g as { a: number }).a; } return 0; }",
            1,
        ),
        (
            "function f(c: N): string { if (c.g !== null) { return ((c.g ?? null) ?? \"d\"); } return \"\"; }",
            0,
        ),
        // What the operator then gives is held to its own use.
        (
            "function f(c: N): string { if (c.g !== null) { return c.g ?? 5; } return \"\"; }",
            1,
        ),
        (
            "function f(c: N): string | number { if (c.g !== null) { return c.g ?? 5; } return \"\"; }",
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
            0,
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
        "function assert(c: boolean): asserts c { if (!c) { throw new Error(\"no\"); } }\nfunction f(o: { v: number | null | (() => number) }): number {\n  assert(typeof o.v === \"number\" || o.v === null);\n  if (o.v !== null) { return o.v + 1; }\n  return 0;\n}\n",
    );
    assert!(
        message.ends_with(
            "TypeScript types it 'number' here, this language profile 'number | (() => number)'."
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
            "function isFn(x: unknown): x is () => number { return typeof x === \"function\"; }\nfunction f(o: { v: string | (() => number) }): number { switch (true) { case isFn(o.v): return 0; case o.v === \"a\": return len(o.v); default: return len(o.v); } }".to_string(),
            vec![("o.v", "predicate"), ("o.v", "predicate")],
        ),
        (
            "function isFn(x: unknown): x is () => number { return typeof x === \"function\"; }\nfunction f(o: { v: string | (() => number) }): number { switch (true) { default: return len(o.v); case isFn(o.v): return 0; } }".to_string(),
            vec![("o.v", "predicate")],
        ),
        // An aliased condition; asserted, the assertion's call narrows.
        (
            format!("{RO}function f(o: Ro, w: Box): number {{ const ok = typeof o.v === \"number\"; touch(w); switch (true) {{ case ok: return o.v + 1; default: return 0; }} }}"),
            vec![],
        ),
        (
            format!("{RO}function f(o: Ro, w: Box): number {{ touch(w); const ok = typeof o.v === \"number\"; switch (true) {{ case ok: return o.v + 1; default: return 0; }} }}"),
            vec![],
        ),
        (
            "function f(o: { readonly v: number | (() => number) }): number { const ok = typeof o.v === \"number\"; assert(ok); return o.v + 1; }".to_string(),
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
            "function f{n}(c: C, xs: (string | null)[], o: Job): number {{\n  let n = 0;"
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
fn many_stores_and_reads_of_their_places_are_checked_in_bounded_time() {
    // Stores of one place, each before reads of it, in ten functions.
    let stores = |each: usize| {
        let mut source = String::from("function take(x: string | null): void {}\n");
        for n in 0..10 {
            let _ = writeln!(
                source,
                "function f{n}(xs: (string | null)[]): void {{\n  let u: string | null = null;"
            );
            for _ in 0..each {
                source.push_str("  if (xs[0] !== null) { u = xs[0]; take(u); }\n");
            }
            source.push_str("}\n");
        }
        source
    };
    assert!(in_bounded_time("stores", &stores(100)).is_empty());
    // Past the walks' steps a store needs the narrowed type.
    let past = in_bounded_time("more stores", &stores(300)).len();
    assert!((1..3000).contains(&past), "{past}");

    // Each read within functions one in another, and deep in an operator.
    let mut deep = String::from(
        "function f(xs: (string | null)[]): void {\n  let u: string | null = null;\n  if (xs[0] !== null) { u = xs[0]; }\n",
    );
    for depth in 0..60 {
        let _ = writeln!(
            deep,
            "  const g{depth} = (): void => {{ if (u !== null) {{ u.length; }}"
        );
    }
    deep.push_str(&"};\n".repeat(60));
    let _ = writeln!(
        deep,
        "  const all = \"\"{};\n}}",
        " + (u ?? \"\")".repeat(400)
    );
    assert!(in_bounded_time("deep reads", &deep).is_empty());

    // A chain of stores: each is taken as far as the rule follows them.
    let chain = |length: usize| {
        let mut chain = String::from(
            "function f(xs: (string | null)[]): string | null {\n  if (xs[0] === null) { return null; }\n  const k0: string | null = xs[0];\n",
        );
        for at in 1..length {
            let _ = writeln!(chain, "  const k{at}: string | null = k{};", at - 1);
        }
        let _ = writeln!(chain, "  return k{};\n}}", length - 1);
        chain
    };
    assert!(in_bounded_time("a chain", &chain(16)).is_empty());
    assert_eq!(in_bounded_time("a chain", &chain(17)).len(), 1);
    assert_eq!(in_bounded_time("a chain", &chain(400)).len(), 1);
}

/// The flow queries that tests of stored places ask, one a store here, end
/// at 4,096 of a program: each store past them needs the narrowed type.
#[test]
fn many_tests_of_stored_places_end_at_the_programs_queries() {
    let program = |count: usize| {
        let mut source = String::new();
        for n in 0..count {
            let _ = writeln!(
                source,
                "function f{n}(xs: (string | null)[]): void {{ let u: string | null = null; if (xs[0] !== null) {{ u = xs[0]; }} if (u !== null) {{ u.length; }} }}"
            );
        }
        source
    };
    assert_eq!(in_bounded_time("at the limit", &program(4096)).len(), 0);
    assert_eq!(in_bounded_time("past the limit", &program(4098)).len(), 2);
}

#[test]
fn many_writes_of_a_view_are_checked_in_bounded_time() {
    // Each write through its own test, and a chain of variables that hold
    // the view.
    let mut source = String::from("class C { n: number = 0; }\n");
    for n in 0..300 {
        let _ = writeln!(source, "class D{n} extends C {{ z: number = {n}; }}");
    }
    source.push_str("function f(c: C): void {\n");
    for _ in 0..200 {
        source.push_str("  if (\"z\" in c) { c.z = \"s\"; }\n");
    }
    source.push_str("}\nfunction g(c: C): void { if (\"z\" in c) {\n  const k0 = c;\n");
    for at in 1..300 {
        let _ = writeln!(
            source,
            "  const k{at} = k{}; k{at}.z = 1; k{at}.z = \"s\";",
            at - 1
        );
    }
    source.push_str("} }\n");
    assert_eq!(in_bounded_time("views", &source).len(), 200 + 299);
    // Writes that every subclass takes, of a class and of a generic one,
    // whose instantiations of all the writes sum to no limit.
    for (parameters, arguments) in [("", ""), ("<T>", "<number>")] {
        let mut source = format!("class C{parameters} {{ n: number = 0; }}\n");
        for n in 0..1200 {
            let _ = writeln!(
                source,
                "class D{n}{parameters} extends C{parameters} {{ z: number = {n}; }}"
            );
        }
        let _ = writeln!(
            source,
            "function f(c: C{arguments}): void {{\n  if (\"z\" in c) {{"
        );
        source.push_str(&"    c.z = 5;\n".repeat(1500));
        source.push_str("  }\n}\n");
        assert_eq!(in_bounded_time("taken writes", &source).len(), 0);
    }
    // As many classes, names of a key and writes, each of its own value,
    // of a value a test narrowed and of one declared so far back that the
    // way to its declaration ends.
    let count = 500;
    let mut source = String::from("class C { n: number = 0; }\n");
    for n in 0..count {
        let _ = writeln!(
            source,
            "class D{n} extends C {{ z{n}: string = \"a\"; y: number = 0; }}"
        );
    }
    let names: Vec<String> = (0..count).map(|n| format!("\"k{n}\"")).collect();
    let _ = writeln!(
        source,
        "type K = {} | \"y\";\nfunction isR(x: unknown): x is Record<K, number> {{ return true; }}\nfunction f(c: C, k: K): void {{\n  if (isR(c)) {{",
        names.join(" | ")
    );
    for n in 0..count {
        let _ = writeln!(source, "    c[k] = {n};");
    }
    source.push_str("  }\n}\nfunction g(c0: C & Record<K, number>, k: K): void {\n");
    for at in 1..2100 {
        let _ = writeln!(source, "  const c{at} = c{};", at - 1);
    }
    for n in 0..count {
        let _ = writeln!(source, "  c2099[k] = {n};");
    }
    source.push_str("}\n");
    assert_eq!(in_bounded_time("writes of many names", &source).len(), 0);
}

/// A value whose declaration is past the budget of the way back to it is
/// taken as a test's where a test makes its type, and as declared where
/// none does.
#[test]
fn a_long_way_back_to_a_declaration_ends() {
    let program = |links: usize, test: &str| {
        let mut source = format!(
            "class C {{ n: number = 0; }}\nclass D extends C {{ z: number = 4; }}\ninterface Z {{ z: string }}\nfunction isZ(x: unknown): x is Z {{ return true; }}\nfunction f(c: C & Z, d: C): void {{\n  {test}\n  const k0 = c;\n"
        );
        for at in 1..links {
            let _ = writeln!(source, "  const k{at} = k{};", at - 1);
        }
        let _ = writeln!(source, "  k{}.z = \"s\";\n}}", links - 1);
        source
    };
    let test = "if (isZ(d)) { d.n; }";
    for links in [100, 600] {
        assert_eq!(in_bounded_time("declared", &program(links, "")).len(), 0);
        assert_eq!(in_bounded_time("declared", &program(links, test)).len(), 0);
    }
    assert_eq!(in_bounded_time("declared", &program(3000, "")).len(), 0);
    assert_eq!(in_bounded_time("declared", &program(3000, test)).len(), 1);
}

#[test]
fn many_tests_kept_in_consts_are_checked_in_bounded_time() {
    let mut source = format!(
        "{HEAD}type Ro = {{ readonly v: number | (() => number) }};\nfunction touch2(o: Job): void {{ o.v = 2; }}\nfunction f(w: Job): number {{\n  const o: Ro = w;\n  let n = 0;\n"
    );
    for i in 0..500 {
        let _ = writeln!(
            source,
            "  const ok{i} = isNum(o.v); touch2(w); if (ok{i}) {{ n += o.v; }}"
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
                "function f{n}(o: Job, b: boolean): number {{\n  let t = 0;\n  if (isNum(o.v)) {{ t++; }}\n  if (typeof o.v !== \"number\") {{ return 0; }}"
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

/// The forms of one read that are the getter's value taken anew (I-857,
/// D-1233): a member that the classes share, by a name, a key or a pattern, of
/// the read itself or of an operator's value that it is; not a member of one of
/// them, or a value that another name holds.
#[test]
fn a_getters_value_is_taken_anew_by_each_form_of_a_shared_member() {
    const TYPES: &str = r#"class C { get g(): string | null { return "x"; } }
class A { kind = "a"; k = "ka"; j = 1; }
class B { kind = "b"; k = "kb"; z = "zz"; }
class D { get s(): A | B { return new A(); } }
"#;
    let rows: Vec<(String, Vec<(&str, &str)>)> = [
        (r#"function f(d: D): string { if (d.s instanceof A) { return d.s.k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return d["s"].k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return d.s["k"]; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return d["s"]["k"]; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return (d.s ?? new B()).k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return (d.s ?? new B())["k"]; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return (d.s ?? new B())!.k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return d.s?.k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return d.s?.["k"]; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return d.s!.k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return (d.s satisfies A | B).k; } return "no"; }"#, 0),
        (r#"function f(c: C): string { if (c.g !== null) { return String((c["g"] ?? "1") as string); } return "no"; }"#, 0),
        (r#"function f(c: C): string { if (c.g !== null) { return String((c.g ?? "1") as string); } return "no"; }"#, 0),
        (r#"function f(c: C): string { if (c.g !== null) { return ((c.g satisfies string | null) ?? "sat"); } return "no"; }"#, 0),
        (r#"function f(c: C): string { if (c.g !== null) { return String(c.g ?? c.g ?? "deep"); } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { const { k } = d.s; return k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { const { k: q, "kind": w } = d.s; return q + w; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { const { k } = d.s ?? new B(); return k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { const { k } = d["s"]; return k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { let { k } = d.s; k += "!"; return k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { const { k = "z" } = d.s; return k; } return "no"; }"#, 0),
        (r#"function f(d: D): string { if (d.s instanceof A) { return String(d.s.j); } return "no"; }"#, 1),
        (r#"function f(d: D): string { if (d.s instanceof A) { return String(d.s["j"]); } return "no"; }"#, 1),
        (r#"function f(d: D): string { if (d.s instanceof A) { const { j } = d.s; return String(j); } return "no"; }"#, 1),
        (r#"function f(d: D): string { if (d.s instanceof A) { const { k, ...r } = d.s; return JSON.stringify(r); } return "no"; }"#, 1),
        (r#"function f(d: D): string { if (d.s instanceof A) { const s: A | B = d.s; return s.k; } return "no"; }"#, 1),
        (r#"function f(d: D): string { if (d.s instanceof A) { return String((d.s && d.s).k); } return "no"; }"#, 2),
        (r#"function f(d: D): string { if (d.s instanceof A) { d.s.k = "n"; return "x"; } return "no"; }"#, 1),
        (r#"function f(d: D): string { if (d.s instanceof A) { d.s["k"] = "n"; return "x"; } return "no"; }"#, 1),
    ]
    .into_iter()
    .map(|(program, errors)| (format!("{TYPES}{program}"), vec![("d.s", "getter"); errors]))
    .collect();
    check(&rows);
}
