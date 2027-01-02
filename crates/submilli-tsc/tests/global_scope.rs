//! The global scope from the runtime's declarations (INT-002): a script
//! checks against the runtime's prelude, host and standard-library
//! declarations at the contract pin and against a caller's dependency and
//! transitive declarations, and nothing of TypeScript's `lib.*.d.ts`. The
//! rows `curated-prelude`, `absent-globals` and the library-subset rows of
//! `docs/divergences.md` §11 follow the prelude (O-112); each has a test
//! here. Expected messages are the pin's, and STC0027's.
//!
//! A script that checks may report what the lowering cannot express yet
//! (STC0025, row `not-lowered`); those diagnostics are left out here, so an
//! empty list means the check passed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::runtime;
use common::typecheck_to_typed_ast;
use submilli_front_end::NamespaceSymbol;
use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{
    Diagnostic, Dispatch, FileId, GenericParameters, MethodSig, Package, PackageDeclaration, Param,
    PropertySig, Severity, Span, Type, TypeKind, TypeSymbol, ValueKind, ValueSymbol,
};
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_with_transitive_checked;

const FILE: FileId = FileId(3);

/// The messages of the check's errors, and the text each one spans.
fn errors(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    messages(source, &diagnostics)
}

fn messages(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String)> {
    diagnostics
        .iter()
        .filter(|diagnostic| {
            !diagnostic
                .message
                .starts_with("this compiler cannot lower ")
        })
        .map(|diagnostic| {
            assert!(!diagnostic.message.contains("panicked"), "{diagnostic:?}");
            assert_eq!(diagnostic.severity, Severity::Error, "{diagnostic:?}");
            let spanned = if diagnostic.span.file == FILE {
                source
                    .get(diagnostic.span.start as usize..diagnostic.span.end as usize)
                    .unwrap()
                    .to_string()
            } else {
                format!("{:?}", diagnostic.span)
            };
            (diagnostic.message.clone(), spanned)
        })
        .collect()
}

/// The failure that names a malformed declaration (INT-133).
fn malformed(message: &str) -> CompileError {
    CompileError::from(CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!(
            "malformed package declaration: {message}{}",
            " (the caller's package declarations are to be rebuilt or repaired; the program is not at fault)"
        ),
    })
}

fn checks(source: &str) {
    assert_eq!(errors(source), [], "{source}");
}

/// Whether the check of `source` has an error whose message holds `text`
/// at the text `at`.
fn rejects(source: &str, text: &str, at: &str) {
    let found = errors(source);
    assert!(
        found
            .iter()
            .any(|(message, spanned)| message.contains(text) && spanned == at),
        "{source}\nexpected `{text}` at `{at}`, got {found:?}"
    );
}

/// `source` inferred with the runtime's declarations and `packages`, and
/// the type-only `transitive` ones.
fn infer_with(
    source: &str,
    packages: Vec<PackageDeclaration>,
    transitive: &[PackageDeclaration],
) -> Result<Vec<(String, String)>, CompileError> {
    let (tree, parse) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(parse, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain(packages).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let transitive: Vec<&PackageDeclaration> = transitive.iter().collect();
    infer_with_transitive_checked(source, "main", &tree, &refs, &transitive)
        .map(|(_, diagnostics)| messages(source, &diagnostics))
}

#[test]
fn a_script_checks_against_the_runtimes_real_declarations() {
    // The acceptance script: `console`, `Math`, `Map`, `Temporal`, `JSON`
    // and a standard-library import.
    checks(
        r#"import { readText } from "submilli:fs";
import * as http from "submilli:http";
const counts = new Map<string, number>();
counts.set("a", Math.max(1, Math.abs(-2)));
const now: Temporal.Instant = Temporal.Now.instant();
const date = Temporal.PlainDate.from("2026-11-08");
const text: string = JSON.stringify({ at: now.toString(), day: date.day });
const parsed: unknown = JSON.parse(text);
const body: string = readText("notes.txt");
const response = http.get("https://example.com");
console.log(counts.get("a"), parsed, body.length, response.status);
assert(counts.size === 1, "one count");
"#,
    );
}

#[test]
fn the_prelude_is_the_global_scope_and_no_typescript_library_is() {
    // curated-prelude: the prelude's members, not lib.es5's.
    checks(
        "const n: number = Number.parseFloat(\"1.5\") + parseInt(\"2\");\nconst b = Uint8Array.fromHex(\"ff\");\n",
    );
    rejects(
        "const s = \"a\".toLocaleUpperCase();",
        "Property 'toLocaleUpperCase' does not exist on type '\"a\"'.",
        "toLocaleUpperCase",
    );
    rejects(
        "const p = Promise.resolve(1);",
        "Cannot find name 'Promise'",
        "Promise",
    );
    rejects(
        "const e = document.body;",
        "Cannot find name 'document'",
        "document",
    );
    rejects(
        "const a = new Int32Array(2);",
        "Cannot find name 'Int32Array'.",
        "Int32Array",
    );
}

#[test]
fn globals_the_runtime_lacks_are_not_found() {
    // absent-globals: names nothing declares.
    for (source, name) in [
        ("const p = new Proxy({}, {});", "Proxy"),
        ("const r = Reflect.ownKeys({});", "Reflect"),
        ("const w = new WeakMap<object, number>();", "WeakMap"),
        ("const s = new WeakSet<object>();", "WeakSet"),
        ("const r = new WeakRef({});", "WeakRef"),
        ("const f = Intl.NumberFormat;", "Intl"),
        ("const b = new ArrayBuffer(8);", "ArrayBuffer"),
        ("setTimeout(() => {}, 1);", "setTimeout"),
    ] {
        rejects(source, &format!("Cannot find name '{name}'"), name);
    }
}

#[test]
fn date_utc_is_the_one_use_of_date() {
    // absent-globals' exception (D-1003, INT-155): `Date.UTC` as TypeScript
    // types it, called or read, however the member is named.
    for source in [
        "const d: number = Date.UTC(2026, 0, 1);",
        "const d: number = Date.UTC(2026);",
        "const d: number = Date.UTC(2026, 0, 1, 2, 3, 4, 5);",
        "const d: number = (Date).UTC(2026);",
        "const d: number = Date[\"UTC\"](2026) + Date[`UTC`](2026);",
        "const d: number = Date?.UTC(2026);",
        "const d: number = Date!.UTC(2026) + (Date!)!.UTC(2026);",
        "const d: number = (Date satisfies object).UTC(2026);",
        "const f: (year: number) => number = Date.UTC;",
        "const f: typeof Date.UTC = (year) => year;",
    ] {
        checks(source);
    }
    // TypeScript's errors in its use are its own, with no other.
    for (source, message, at) in [
        ("Date.UTC();", "Expected 1-7 arguments, but got 0.", "UTC"),
        (
            "Date.UTC(\"2026\");",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
            "\"2026\"",
        ),
        (
            "const s: string = Date.UTC(2026);",
            "Type 'number' is not assignable to type 'string'.",
            "s",
        ),
    ] {
        assert_eq!(
            errors(source),
            [(message.to_string(), at.to_string())],
            "{source}"
        );
    }
}

#[test]
fn every_other_use_of_date_is_unavailable() {
    // absent-globals: STC0027 at the name, before the pin's error that
    // follows from it, if any (INT-155, D-1108).
    const DATE: &str = "`Date` is not available in Submilli, except `Date.UTC`";
    for (source, follows) in [
        (
            "const d = new Date();",
            Some("This expression is not constructable."),
        ),
        (
            "const s = Date();",
            Some("This expression is not callable."),
        ),
        (
            "const n = Date.now();",
            Some("Property 'now' does not exist on type 'DateConstructor'."),
        ),
        (
            "const n = Date[\"now\"];",
            Some("Element implicitly has an 'any' type"),
        ),
        (
            "function f(d: Date): void {}",
            Some("'Date' refers to a value, but is being used as a type here."),
        ),
        (
            "const m = new Map<string, Date>();",
            Some("'Date' refers to a value, but is being used as a type here."),
        ),
        (
            "interface D extends Date {}",
            Some("'Date' refers to a value, but is being used as a type here."),
        ),
        (
            "class D implements Date {}",
            Some("'Date' refers to a value, but is being used as a type here."),
        ),
        (
            "class D extends Date {}",
            Some("Type 'DateConstructor' is not a constructor function type."),
        ),
        ("let d: Date.Part;", Some("Cannot find namespace 'Date'.")),
        (
            "let d: typeof Date.now;",
            Some("Property 'now' does not exist on type 'DateConstructor'."),
        ),
        // What a pattern reads of it.
        (
            "const { now } = Date;",
            Some("Property 'now' does not exist on type 'DateConstructor'."),
        ),
        (
            "const { UTC: { nope } } = Date;",
            Some("Property 'nope' does not exist on type"),
        ),
        (
            "export { Date };",
            Some("Cannot export 'Date'. Only local declarations can be exported from a module."),
        ),
        (
            "function f(u: object): boolean { return u instanceof Date; }",
            Some("The right-hand side of an 'instanceof' expression"),
        ),
        ("const d = Date;", None),
        ("const { UTC } = Date;", None),
        ("const o = { Date };", None),
        ("const t = typeof Date;", None),
        ("type T = typeof Date;", None),
        ("type K = keyof typeof Date;", None),
        ("const k = \"UTC\";\nconst d = Date[k](2026);", None),
    ] {
        let found = errors(source);
        assert_eq!(
            found.first(),
            Some(&(DATE.to_string(), "Date".to_string())),
            "{source}\n{found:?}"
        );
        match follows {
            Some(text) => assert!(
                found.len() == 2 && found[1].0.starts_with(text),
                "{source}\n{found:?}"
            ),
            None => assert_eq!(found.len(), 1, "{source}\n{found:?}"),
        }
    }
    // (The `import =` itself is row `import-equals`'.)
    assert_eq!(
        errors("import D = Date;\nconsole.log(D);")
            .iter()
            .take(2)
            .map(|(message, _)| message.as_str())
            .collect::<Vec<_>>(),
        [DATE, "Cannot find namespace 'Date'."]
    );
    // The type of its value is no name of the program's.
    assert_eq!(
        errors("function f(d: DateConstructor): void {}"),
        [(
            "`DateConstructor` is not available in Submilli".to_string(),
            "DateConstructor".to_string()
        )]
    );
}

#[test]
fn many_uses_of_date_are_found_in_linear_time() {
    // Each function reads `Date.UTC`, `Date.now` and `Date` as a type.
    let timed = |count: usize| {
        let source =
            "function f(d: Date): number { return ((Date)).UTC(1) + Date.now(); }\n".repeat(count);
        let started = std::time::Instant::now();
        assert!(errors(&source).len() >= 4);
        started.elapsed()
    };
    let small = timed(500);
    let large = timed(4_000);
    assert!(
        large < small * 24 + std::time::Duration::from_secs(1),
        "{small:?} for 500, {large:?} for 4,000"
    );
}

#[test]
fn a_date_the_caller_declares_is_the_callers() {
    for source in [
        "class Date { y = 1; }\nconst d: Date = new Date();\nconsole.log(d.y);\n",
        // The type is the caller's, the value the prelude's.
        "interface Date { y: number }\nconst d: Date = { y: Date.UTC(2026) };\nconsole.log(d.y);\n",
        "type Date = string;\nconst d: Date = \"a\";\nconsole.log(d);\n",
        "function f(Date: { now: number }): number { return Date.now; }\nconsole.log(f({ now: 1 }));\n",
        "function f<Date>(d: Date): Date { return d; }\nconsole.log(f(1));\n",
        "interface DateConstructor { y: number }\nconst d: DateConstructor = { y: 1 };\nconsole.log(d.y);\n",
        "type T<X> = X extends infer Date ? Date : never;\nconst d: T<number> = 1;\nconsole.log(d);\n",
        "type M = { [Date in \"a\"]: Date };\nconst m: M = { a: \"a\" };\nconsole.log(m.a);\n",
        // A member's name is no reference.
        "const o = { Date: 1, now: 2 };\nconst { Date: day } = o;\nconsole.log(o.Date, o[\"Date\"], day);\n",
    ] {
        checks(source);
    }
    // A type the program declares hides no use of the value.
    assert_eq!(
        errors("interface Date { y: number }\nconst d: Date = { y: Date.now() };"),
        [
            (
                "`Date` is not available in Submilli, except `Date.UTC`".to_string(),
                "Date".to_string()
            ),
            (
                "Property 'now' does not exist on type 'DateConstructor'.".to_string(),
                "now".to_string()
            ),
        ]
    );
}

#[test]
fn a_date_type_of_a_global_augmentation_leaves_the_value_the_preludes() {
    let of_date = |source: &str| -> Vec<String> {
        errors(source)
            .into_iter()
            .map(|(message, at)| format!("{at}: {message}"))
            .filter(|error| error.contains("Date"))
            .collect()
    };
    // One symbol, the caller's type and the prelude's value.
    assert_eq!(
        of_date(
            "export {};\ndeclare global { interface Date { y: number } }\nlet x: Date = { y: 1 };\nconst n = Date.now();\nconsole.log(x, n);\n"
        ),
        [
            "Date: `Date` is not available in Submilli, except `Date.UTC`",
            "now: Property 'now' does not exist on type 'DateConstructor'.",
        ]
    );
    // No argument of an access, and an alias of itself.
    assert_eq!(
        errors("const d = Date[];"),
        [(
            "An element access expression should take an argument.".to_string(),
            String::new()
        )]
    );
    assert_eq!(
        of_date("import Date = Date;\nexport {};\nlet x: Date;"),
        [
            "import Date = Date;: Circular definition of import alias 'Date'.",
            "import Date = Date;: 'import =' declarations are excluded from this language profile.",
        ]
    );
}

#[test]
fn a_chain_of_members_named_date_takes_linear_time() {
    // Each name's symbol resolves all before it, so none but the first is
    // asked for.
    let started = std::time::Instant::now();
    for start in ["let d: Date", "let d: typeof Date"] {
        let source = format!("{start}{};", ".Date".repeat(1_000));
        assert_eq!(
            errors(&source).first().map(|(message, _)| message.as_str()),
            Some("`Date` is not available in Submilli, except `Date.UTC`")
        );
    }
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn names_only_the_checker_needs_cannot_be_named() {
    // absent-globals: declared for the pin's checker only (STC0027).
    for (source, name) in [
        ("const f: Function = () => 1;", "Function"),
        ("const g = globalThis;", "globalThis"),
        ("const i = Symbol.iterator;", "Symbol"),
        ("type A = IArguments;", "IArguments"),
        ("type C = CallableFunction;", "CallableFunction"),
        ("type N = NewableFunction;", "NewableFunction"),
        ("type S = SymbolConstructor;", "SymbolConstructor"),
        ("type T = typeof globalThis;", "globalThis"),
    ] {
        assert_eq!(
            errors(source),
            [(
                format!("`{name}` is not available in Submilli"),
                name.to_string()
            )],
            "{source}"
        );
    }
    // `FlatArray`, which the prelude declares since SUB-2203 (an upstream
    // utility) and `Array#flat` gives, is the prelude's (INT-036, I-147).
    checks(
        "type F = FlatArray<number[][], 1>;\nconst f: F = 1;\nfunction g<T>(xs: T[][]): FlatArray<T[][], 1>[] { return xs.flat(); }\nconsole.log(f, g([[1]]));\n",
    );
    // A name the caller declares is the caller's.
    checks("class Function {}\nconst f: Function = new Function();\nconsole.log(f);\n");
    checks("function f(Symbol: number): number { return Symbol; }\nconsole.log(f(1));\n");
}

#[test]
fn reflection_members_are_the_preludes() {
    // no-reflection-members, as the prelude declares them at the pin:
    // `Object` has `toString` and `toJson` only, functions `length` only,
    // and there are no wrapper objects; primitives keep `valueOf`.
    checks(
        "const f = (a: number) => a;\nconst n: number = f.length;\nconst s: string = ({}).toString();\nconst v: number = (1).valueOf();\nconst h: boolean = Object.hasOwn({ a: 1 }, \"a\");\n",
    );
    rejects(
        "const f = () => 1;\nconst n = f.name;",
        "Property 'name' does not exist",
        "name",
    );
    rejects(
        "const o = {};\nconst h = o.hasOwnProperty(\"a\");",
        "Property 'hasOwnProperty' does not exist",
        "hasOwnProperty",
    );
    rejects(
        "const n = new Number(1);",
        "'new' expression, whose target lacks a construct signature, implicitly has an 'any' type.",
        "new Number(1)",
    );
}

#[test]
fn coercing_apis_take_their_documented_types() {
    // no-coercing-apis.
    rejects(
        "const b = isNaN(\"1\");",
        "Argument of type 'string' is not assignable to parameter of type 'number'.",
        "\"1\"",
    );
    rejects(
        "const f = parseFloat(1);",
        "Argument of type 'number' is not assignable to parameter of type 'string'.",
        "1",
    );
    // (`Number` takes any value, as TypeScript's does, since
    // `submilli-engine` 0.6.9, SUB-2904.)
    checks("const n: number = Number({}) + Number(null) + Number(undefined) + Number([5]);\n");
    checks("const n: number = Number(\"1\") + Number(2n);\nconst b: boolean = Number.isNaN(n);\n");
}

#[test]
fn array_methods_are_the_preludes() {
    // array-api: `reduce` needs its initial value.
    rejects(
        "const s = [1, 2].reduce((a, b) => a + b);",
        "Expected 2 arguments, but got 1.",
        "reduce",
    );
    // (The callback of `flatMap` gives an array or one value, as
    // TypeScript's, since `submilli-engine` 0.6.9, SUB-2923.)
    checks(
        "const a: number[] = [1].flatMap((n) => n);\nconst b: number[] = [1].flatMap((n) => (n > 0 ? [n] : n));\n",
    );
    // (A value that is an array by another type is flattened all the same: row
    // `flat-map-static-type`, `Proposed`.)
    checks(
        "const r: object[] = [1].flatMap((n): object => [n]);\nconst l: { length: number }[] = [1].flatMap((n): { length: number } => [n]);\n",
    );
    rejects(
        "const m: string[] = [1].flatMap((n) => n);",
        "is not assignable to type",
        "m",
    );
    checks(
        "const s: number = [1, 2].reduce((a, b) => a + b, 0);\nconst f: number[] = [[1], [2]].flat(1);\nconst m: number[] = [1].flatMap((n) => [n, n]);\n",
    );
}

#[test]
fn string_methods_are_the_preludes() {
    // string-api: no locale methods but `localeCompare`, no HTML methods,
    // no `escape`.
    checks(
        "const c: number = \"a\".localeCompare(\"b\");\nconst s: string = \"abc\".substring(1);\n",
    );
    // The pin's message suggests a `lib` option, which Submilli does not
    // have (I-028, DIA-002).
    rejects(
        "const h = \"a\".anchor(\"x\");",
        "Property 'anchor' does not exist on type '\"a\"'.",
        "anchor",
    );
    rejects(
        "const l = \"a\".toLocaleLowerCase();",
        "Property 'toLocaleLowerCase' does not exist",
        "toLocaleLowerCase",
    );
    rejects(
        "const e = escape(\"a\");",
        "Cannot find name 'escape'.",
        "escape",
    );
}

#[test]
fn collections_are_the_preludes() {
    // collections-api: set algebra takes sets; keys are typed.
    checks(
        "const m = new Map<string, number>();\nm.forEach((value, key) => console.log(key, value));\nconst u: Set<number> = new Set([1]).union(new Set([2]));\n",
    );
    rejects(
        "const u = new Set([1]).union([2]);",
        "is missing the following properties from type 'ReadonlySet<unknown>'",
        "[2]",
    );
    rejects(
        "const m = new Map<string, number>();\nm.set(1, 1);",
        "Argument of type 'number' is not assignable to parameter of type 'string'.",
        "1",
    );
}

#[test]
fn built_in_collections_iterate_and_index_as_upstreams() {
    checks(
        r#"const m = new Map<string, number>([["a", 1]]);
for (const [key, value] of m) { console.log(key, value); }
for (const item of new Set([1, 2])) { console.log(item); }
for (const c of "abc") { console.log(c); }
for (const byte of Uint8Array.fromHex("ff")) { console.log(byte + 1); }
const xs = [1, 2, 3];
const [first, ...rest] = xs;
const pair: [number, string] = [1, "a"];
for (const element of pair) { console.log(element); }
console.log(first, rest, xs[0], "abc"[1], [...m], Array.from(m.keys()));
const match = "a1".match(/(\d)/);
if (match !== null) { const digit: string | undefined = match[1]; console.log(digit, match.length); }
"#,
    );
}

#[test]
fn iterating_by_the_named_iterator_protocol() {
    // Row `named-iterator-protocol` (O-95, PRF-012): a `for…of` and a
    // spread iterate an `Iterator<T>` and any value whose `iterator()`
    // gives one, as upstream does; the pin iterates through
    // `[Symbol.iterator]`, which a script's class cannot declare, and
    // rejects them (TS2488).
    checks(
        "const m = new Map<string, number>();\nfor (const key of m.keys()) { console.log(key); }",
    );
    // (`Count` declares the optional `close` of `Iterator`, O-33, PRF-020,
    // D-933.)
    checks(
        "class Count implements Iterator<number> {\n    n = 0;\n    readonly close?: () => void;\n    next(): IteratorResult<number> { this.n += 1; return this.n > 3 ? { done: true, value: undefined } : { done: false, value: this.n }; }\n}\nclass Counts implements Iterable<number> {\n    iterator(): Iterator<number> { return new Count(); }\n}\nconst it: Iterator<number> = new Count();\nfor (const n of it) { console.log(n); }\nfor (const n of new Counts()) { console.log(n); }\nconsole.log([...new Counts()], Math.max(...it));\n",
    );
    // An instance of a class that implements `Iterator` is no `Iterator`
    // value: upstream iterates the interface's own (`classify_for_of_source`).
    rejects(
        "class Count implements Iterator<number> {\n    next(): IteratorResult<number> { return { done: true, value: undefined }; }\n}\nfor (const n of new Count()) { console.log(n); }\n",
        "Type 'Count' must have a '[Symbol.iterator]()' method that returns an iterator.",
        "new Count()",
    );
    // A destructuring stays the pin's (the row is `for…of`'s and the
    // spread's), so does a union of an iterator and another iterable,
    // which no one protocol iterates.
    rejects(
        "class Counts implements Iterable<number> {\n    iterator(): Iterator<number> { return { next(): IteratorResult<number> { return { done: true, value: undefined }; } }; }\n}\nconst [a] = new Counts();\nconsole.log(a);\n",
        "Type 'Counts' must have a '[Symbol.iterator]()' method that returns an iterator.",
        "[a]",
    );
    rejects(
        "function f(xs: Iterator<number> | number[]): void { for (const x of xs) { console.log(x); } }\nconsole.log(f);\n",
        "Type 'number[] | Iterator<number>' must have a '[Symbol.iterator]()' method that returns an iterator.",
        "xs",
    );
    // An `iterator()` that takes an argument, is generic or gives no
    // `Iterator` is no protocol's.
    for member in [
        "iterator(k: number): Iterator<number> { return [k].values(); }",
        "iterator<T>(): Iterator<number> { return [1].values(); }",
        "iterator(): number[] { return [1]; }",
    ] {
        rejects(
            &format!("class C {{ {member} }}\nfor (const x of new C()) {{ console.log(x); }}\n"),
            "Type 'C' must have a '[Symbol.iterator]()' method that returns an iterator.",
            "new C()",
        );
    }
}

#[test]
fn iterable_takes_the_pins_type_arguments_too() {
    // Row `iterable-arity` (D-105): the pin's iteration protocol needs a
    // global `Iterable` of three type parameters; the two added are unused.
    checks(
        "function count(items: Iterable<number, string>): number { return 0; }\nconsole.log(count);\n",
    );
    checks(
        "function first(items: Iterable<number>): Iterator<number> { return items.iterator(); }\nconsole.log(first);\n",
    );
}

#[test]
fn read_only_collections_reject_what_upstream_rejects() {
    rejects(
        "const r: readonly number[] = [1];\nr.push(2);",
        "Property 'push' does not exist on type 'readonly number[]'.",
        "push",
    );
    rejects(
        "const m: ReadonlyMap<string, number> = new Map();\nm.set(\"a\", 1);",
        "Property 'set' does not exist on type 'ReadonlyMap<string, number>'.",
        "set",
    );
    rejects(
        "const s: ReadonlySet<number> = new Set();\ns.clear();",
        "Property 'clear' does not exist on type 'ReadonlySet<number>'.",
        "clear",
    );
    checks(
        "const r: ReadonlyArray<number> = [1];\nconst m: ReadonlyMap<string, number> = new Map();\nconsole.log(r.slice(0), m.get(\"a\"), r.length);\n",
    );
}

#[test]
fn standard_library_exports_are_imported_by_name_and_reserved_words_too() {
    checks(
        "import { delete as remove, get } from \"submilli:http\";\nconsole.log(remove(\"https://a\").status, get(\"https://b\").status);\n",
    );
    checks(
        "import * as http from \"submilli:http\";\nconsole.log(http.delete(\"https://a\").status);\n",
    );
    checks("import { v4 } from \"submilli:uuid\";\nconst id: string = v4();\n");
    rejects(
        "import { nope } from \"submilli:fs\";",
        "has no exported member 'nope'",
        "nope",
    );
    rejects(
        "import { x } from \"submilli:nowhere\";",
        "Cannot find module 'submilli:nowhere'",
        "\"submilli:nowhere\"",
    );
}

/// `name`'s mangled name in package `package`.
fn mangled(package: &str, name: &str) -> submilli_front_end::MangledName {
    submilli_front_end::mangle::package_symbol(package, name)
}

fn interface(package: &str, name: &str, properties: &[(&str, Type)]) -> TypeSymbol {
    TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: BTreeMap::new(),
            properties: properties
                .iter()
                .map(|(field, ty)| {
                    (
                        (*field).to_string(),
                        PropertySig {
                            ty: ty.clone(),
                            readonly: true,
                            optional: false,
                            intrinsic: false,
                            doc: None,
                        },
                    )
                })
                .collect(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    }
}

fn reference(package: &str, name: &str) -> Type {
    Type::InterfaceRef {
        mangled: mangled(package, name),
        package: Package(package.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    }
}

fn function(package: &str, name: &str, params: Vec<Param>, ret: Type) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params,
            ret,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    }
}

/// `@acme/geometry`: `Point`, and `origin()` of a type of `@acme/units`.
fn geometry() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package("@acme/geometry");
    declaration.types.insert(
        "Point".to_string(),
        interface(
            "@acme/geometry",
            "Point",
            &[
                ("x", Type::Number),
                ("unit", reference("@acme/units", "Unit")),
            ],
        ),
    );
    declaration.values.insert(
        "origin".to_string(),
        function(
            "@acme/geometry",
            "origin",
            Vec::new(),
            reference("@acme/geometry", "Point"),
        ),
    );
    declaration.values.insert(
        "finalizer".to_string(),
        function("@acme/geometry", "finalizer", Vec::new(), Type::Void),
    );
    declaration
}

/// `@acme/units`, a transitive package of `@acme/geometry`.
fn units() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package("@acme/units");
    declaration.types.insert(
        "Unit".to_string(),
        interface("@acme/units", "Unit", &[("symbol", Type::String)]),
    );
    declaration
}

#[test]
fn dependencies_are_imported_and_transitive_packages_resolve_as_types() {
    let source = "import { origin, Point } from \"@acme/geometry\";\nconst p: Point = origin();\nconst s: string = p.unit.symbol;\nconsole.log(p.x, s);\n";
    assert_eq!(
        infer_with(source, vec![geometry()], &[units()]),
        Ok(Vec::new())
    );
    let wrong =
        "import { origin } from \"@acme/geometry\";\nconst n: number = origin().unit.symbol;\n";
    assert_eq!(
        infer_with(wrong, vec![geometry()], &[units()]),
        Ok(vec![(
            "Type 'string' is not assignable to type 'number'.".to_string(),
            "n".to_string()
        )])
    );
    // A dependency's `finalizer` is an export as any other (D-1791).
    let finalizer = "import { finalizer } from \"@acme/geometry\";\nfinalizer();\n";
    assert_eq!(
        infer_with(finalizer, vec![geometry()], &[units()]),
        Ok(Vec::new())
    );
}

#[test]
fn a_packages_declaration_of_any_is_rejected_where_it_is_read() {
    // Row `any-ban` (PRF-015): a package's function of the error type, which
    // the renderer writes `any`, is rejected at each read of it, by name or
    // through a namespace import (the member read, not the namespace it
    // reads through): the innermost expression of the `any`, its calls
    // holding it; the package's other members are no error.
    let mut kit = PackageDeclaration::with_package("@acme/kit");
    kit.values.insert(
        "loose".to_string(),
        function("@acme/kit", "loose", Vec::new(), Type::Error),
    );
    kit.values.insert(
        "tight".to_string(),
        function("@acme/kit", "tight", Vec::new(), Type::Number),
    );
    let made = "TypeScript types this expression '() => any', whose 'any' is excluded from this language profile.".to_string();
    let source = "import { loose, tight } from \"@acme/kit\";\nimport * as k from \"@acme/kit\";\nconst a: number = loose();\nconst b: number = k.loose() + k.tight() + tight();\nconsole.log(a, b);\n";
    assert_eq!(
        infer_with(source, vec![kit.clone()], &[]),
        Ok(vec![
            (made.clone(), "loose".to_string()),
            (made.clone(), "k.loose".to_string()),
        ])
    );
    // (Round 14's guard audit.) A call of a package's generic function
    // whose type parameter's default is `any`, of no context: the call,
    // whose callee's type holds no `any`.
    let mut generic = generic_function(
        "@acme/kit",
        "make",
        &["T"],
        Vec::new(),
        Type::TypeVar("T".to_string()),
    );
    if let ValueKind::Function { generics, .. } = &mut generic.kind {
        generics.defaults.insert("T".to_string(), Type::Error);
    }
    let mut maker = PackageDeclaration::with_package("@acme/kit");
    maker.values.insert("make".to_string(), generic);
    let source = "import { make } from \"@acme/kit\";\nconst m = make();\nconsole.log(m);\n";
    assert_eq!(
        infer_with(source, vec![maker], &[]),
        Ok(vec![(
            "TypeScript types this expression 'any', whose 'any' is excluded from this language profile.".to_string(),
            "make()".to_string()
        )])
    );
    // (Round 14's rust review.) Through the namespace by its key: the
    // element read.
    let source = "import * as k from \"@acme/kit\";\nconst b: number = k[\"loose\"]() + k[\"tight\"]();\nconsole.log(b);\n";
    assert_eq!(
        infer_with(source, vec![kit], &[]),
        Ok(vec![(made, "k[\"loose\"]".to_string())])
    );
}

#[test]
fn a_packages_generic_function_of_an_any_default_read_as_a_value_is_the_rules_error_alone() {
    // `const f = make;` of a `make<T = any>(): T`: nothing of the lowering's
    // beside the `any` (I-2307); of an `unknown` default it lowers.
    let read = |default: Type| {
        let result = Type::TypeVar("T".to_string());
        let mut make = generic_function("@acme/kit", "make", &["T"], Vec::new(), result);
        if let ValueKind::Function { generics, .. } = &mut make.kind {
            generics.defaults.insert("T".to_string(), default);
        }
        let mut kit = PackageDeclaration::with_package("@acme/kit");
        kit.values.insert("make".to_string(), make);
        let source = "import { make } from \"@acme/kit\";\nconst f = make;\n";
        infer_with(source, vec![kit], &[]).unwrap()
    };
    assert_eq!(read(Type::Unknown), []);
    assert_eq!(read(Type::Error), []);
}

#[test]
fn a_reference_no_package_declares_is_an_unknown_type_not_a_failure() {
    // `@acme/units` left out: `Point.unit` names a type no package declares.
    let source =
        "import { origin } from \"@acme/geometry\";\nconst p = origin();\nconsole.log(p.x);\n";
    assert_eq!(infer_with(source, vec![geometry()], &[]), Ok(Vec::new()));
    let member = "import { origin } from \"@acme/geometry\";\nconst s = origin().unit.symbol;\n";
    let found = infer_with(member, vec![geometry()], &[]).unwrap();
    assert!(
        found.iter().any(
            |(message, at)| message.contains("Property 'symbol' does not exist") && at == "symbol"
        ),
        "{found:?}"
    );
}

#[test]
fn inference_needs_the_prelude_as_upstreams() {
    let source = "const n = 1;\n";
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(
        infer_with_transitive_checked(source, "main", &tree, &[], &[]).err(),
        Some(CompileError::from(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "typechecker requires prelude package declaration".to_string(),
        }))
    );
}

#[test]
fn a_dependency_method_and_its_parameters_check_as_declared() {
    let mut declaration = PackageDeclaration::with_package("@acme/text");
    let mut methods = BTreeMap::new();
    methods.insert(
        "pad".to_string(),
        MethodSig {
            abstract_member: false,
            private_name: false,
            overloads: Vec::new(),
            optional: false,
            generics: GenericParameters::default(),
            params: vec![
                Param::new("width", Type::Number),
                Param {
                    name: "fill".to_string(),
                    ty: Type::String,
                    default: Some(submilli_front_end::DefaultValue::String(" ".to_string())),
                    optional: true,
                    rest: false,
                },
            ],
            ret: Type::String,
            predicate: None,
            inherited_from: None,
            reads_this: false,
            doc: None,
        },
    );
    declaration.types.insert(
        "Text".to_string(),
        TypeSymbol {
            name: "Text".to_string(),
            mangled_name: mangled("@acme/text", "Text"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Interface {
                call: None,
                construct: None,
                extends: Vec::new(),
                more_indexes: Vec::new(),
                generics: GenericParameters::default(),
                methods,
                properties: BTreeMap::new(),
                index: None,
                dispatch: Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        },
    );
    declaration.values.insert(
        "text".to_string(),
        function(
            "@acme/text",
            "text",
            vec![Param::new("value", Type::String)],
            reference("@acme/text", "Text"),
        ),
    );
    let ok = "import { text } from \"@acme/text\";\nconst a: string = text(\"x\").pad(3);\nconst b: string = text(\"x\").pad(3, \"-\");\n";
    assert_eq!(
        infer_with(ok, vec![declaration.clone()], &[]),
        Ok(Vec::new())
    );
    let wrong = "import { text } from \"@acme/text\";\nconst c = text(\"x\").pad(\"3\");\n";
    assert_eq!(
        infer_with(wrong, vec![declaration], &[]),
        Ok(vec![(
            "Argument of type 'string' is not assignable to parameter of type 'number'."
                .to_string(),
            "\"3\"".to_string()
        )])
    );
}

fn constant(package: &str, name: &str, ty: Type) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Const { ty, doc: None },
        type_only: false,
    }
}

/// A package of `values`.
fn package_of(name: &str, values: Vec<ValueSymbol>) -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(name);
    for value in values {
        declaration.values.insert(value.name.clone(), value);
    }
    declaration
}

fn has(found: &[(String, String)], text: &str, at: &str) -> bool {
    found
        .iter()
        .any(|(message, spanned)| message.contains(text) && spanned == at)
}

#[test]
fn an_unknown_reference_is_assignable_from_nothing() {
    // Upstream relates nothing to a reference it cannot resolve.
    let geo = package_of(
        "@acme/geo",
        vec![function(
            "@acme/geo",
            "take",
            vec![Param::new("u", reference("@acme/units", "Unit"))],
            Type::Number,
        )],
    );
    let found = infer_with("import { take } from \"@acme/geo\";\nconst n: number = take(42);\nconst m: number = take(\"x\");\n", vec![geo], &[]).unwrap();
    assert!(
        has(&found, "not assignable to parameter of type", "42"),
        "{found:?}"
    );
    assert!(
        has(&found, "not assignable to parameter of type", "\"x\""),
        "{found:?}"
    );
    // One unknown name at two arities is two placeholders.
    let mut generic = reference("@acme/units", "Box");
    if let Type::InterfaceRef { args, .. } = &mut generic {
        args.push(Type::Number);
    }
    let both = package_of(
        "@acme/both",
        vec![
            constant("@acme/both", "a", generic),
            constant("@acme/both", "b", reference("@acme/units", "Box")),
        ],
    );
    let found = infer_with(
        "import { a, b } from \"@acme/both\";\nconst x: number = b;\nconst y: number = a;\n",
        vec![both],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "is not assignable to type 'number'", "x"),
        "{found:?}"
    );
    assert!(
        has(&found, "is not assignable to type 'number'", "y"),
        "{found:?}"
    );
}

#[test]
fn a_type_of_another_module_is_declared_in_every_package_that_names_it() {
    let secret = interface("@acme/shared", "Secret", &[("code", Type::Number)]);
    let make = |name: &str| {
        let mut declaration = package_of(
            name,
            vec![function(
                name,
                "get",
                Vec::new(),
                reference("@acme/shared", "Secret"),
            )],
        );
        declaration
            .runtime_types
            .insert("Secret".to_string(), secret.clone());
        declaration
    };
    let source = "import { get as one } from \"@acme/one\";\nimport { get as two } from \"@acme/two\";\nconst n: number = one().code + two().code;\n";
    assert_eq!(
        infer_with(source, vec![make("@acme/one"), make("@acme/two")], &[]),
        Ok(Vec::new())
    );
}

#[test]
fn record_and_the_types_the_pin_loads_by_name_are_declared() {
    // `Record` is upstream's (`resolve_record`); `Extract` and `Omit` the
    // pin's, for a generic `for-in` key and a generic object rest.
    checks(
        "const r: Record<string, number> = { a: 1 };\nconst n: number = r[\"a\"];\nconsole.log(n);\n",
    );
    checks(
        "function keys<T extends object>(o: T): string[] {\n    const out: string[] = [];\n    for (const k in o) { out.push(k); }\n    return out;\n}\nfunction rest<T extends { a: number }>(o: T): number {\n    const { a, ...others } = o;\n    console.log(others);\n    return a;\n}\nconsole.log(keys({ a: 1 }), rest({ a: 1 }));\n",
    );
}

#[test]
fn checker_only_names_are_caught_however_they_are_reached() {
    for (source, name, at) in [
        ("const o = { Symbol };\nconsole.log(o);", "Symbol", "Symbol"),
        (
            "const g = { globalThis };\nconsole.log(g);",
            "globalThis",
            "globalThis",
        ),
        ("export { Symbol };", "Symbol", "Symbol"),
        ("type M = ImportMeta;", "ImportMeta", "ImportMeta"),
        (
            "type A = ImportAttributes;",
            "ImportAttributes",
            "ImportAttributes",
        ),
        (
            "type S = SymbolConstructor;",
            "SymbolConstructor",
            "SymbolConstructor",
        ),
        (
            "type T = TemplateStringsArray;",
            "TemplateStringsArray",
            "TemplateStringsArray",
        ),
    ] {
        let found = errors(source);
        assert!(
            has(
                &found,
                &format!("`{name}` is not available in Submilli"),
                at
            ),
            "{source}: {found:?}"
        );
    }
    // A global augmentation does not make a checker-only name the caller's.
    let found = errors(
        "declare global { interface Function { extra: number } }\nconst f: Function = () => 1;\nconsole.log(f);\n",
    );
    assert!(
        has(
            &found,
            "`Function` is not available in Submilli",
            "Function"
        ),
        "{found:?}"
    );
    // Nor does a placeholder's name.
    let geo = package_of(
        "@acme/geo",
        vec![function(
            "@acme/geo",
            "take",
            vec![Param::new("u", reference("@acme/units", "Unit"))],
            Type::Number,
        )],
    );
    let found = infer_with(
        "let u: __submilli_unresolved_0_Unit | undefined;\nconsole.log(u);\n",
        vec![geo],
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "`__submilli_unresolved_0_Unit` is not available in Submilli",
            "__submilli_unresolved_0_Unit"
        ),
        "{found:?}"
    );
}

#[test]
fn an_enum_member_of_any_name_is_its_member_type() {
    let mut declaration = PackageDeclaration::with_package("@acme/e");
    declaration.types.insert(
        "E".to_string(),
        TypeSymbol {
            name: "E".to_string(),
            mangled_name: mangled("@acme/e", "E"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::StringEnum {
                variants: vec![
                    ("my-key".to_string(), "v1".to_string()),
                    ("Ok".to_string(), "v2".to_string()),
                ],
                doc: None,
            },
            type_only: false,
        },
    );
    let member = Type::StringEnum {
        mangled: mangled("@acme/e", "E"),
        package: Package("@acme/e".to_string()),
        name: "E".to_string(),
        member: Some(submilli_front_end::types::EnumMember::new(
            "my-key",
            "v1".to_string(),
            2,
        )),
    };
    declaration.values.insert(
        "want".to_string(),
        function("@acme/e", "want", vec![Param::new("x", member)], Type::Void),
    );
    let ok = "import { want, E } from \"@acme/e\";\nwant(E[\"my-key\"]);\n";
    assert_eq!(
        infer_with(ok, vec![declaration.clone()], &[]),
        Ok(Vec::new())
    );
    let found = infer_with(
        "import { want, E } from \"@acme/e\";\nwant(E.Ok);\n",
        vec![declaration],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "is not assignable to parameter of type", "E.Ok"),
        "{found:?}"
    );
}

#[test]
fn a_class_extends_a_class_in_another_packages_namespace() {
    use submilli_front_end::{ClassExtends, Visibility};
    let class = |package: &str,
                 name: &str,
                 local: &str,
                 methods: Vec<(&str, MethodSig)>,
                 extends: Option<ClassExtends>| TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, local),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Class {
            abstract_class: false,
            generics: GenericParameters::default(),
            fields: BTreeMap::new(),
            narrowing_checks: BTreeMap::new(),
            methods: methods
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            method_visibility: BTreeMap::new(),
            accessors: Vec::new(),
            constructor: Vec::new(),
            constructor_visibility: Visibility::Public,
            statics: BTreeMap::new(),
            static_visibility: BTreeMap::new(),
            static_fields: BTreeMap::new(),
            extends,
            implements: Vec::new(),
            doc: None,
            static_accessors: Vec::new(),
        },
        type_only: false,
    };
    let hello = MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret: Type::String,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let mut a = PackageDeclaration::with_package("@x/a");
    a.namespaces.insert(
        "NS".to_string(),
        NamespaceSymbol {
            name: "NS".to_string(),
            mangled_prefix: mangled("@x/a", "NS"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::new(),
            types: BTreeMap::from([(
                "Base".to_string(),
                class("@x/a", "NS.Base", "NS#Base", vec![("hello", hello)], None),
            )]),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    let mut b = PackageDeclaration::with_package("@x/b");
    b.types.insert(
        "Child".to_string(),
        class(
            "@x/b",
            "Child",
            "Child",
            Vec::new(),
            Some(ClassExtends::plain(mangled("@x/a", "NS#Base"))),
        ),
    );
    let child = Type::ClassRef {
        mangled: mangled("@x/b", "Child"),
        package: Package("@x/b".to_string()),
        name: "Child".to_string(),
        args: Vec::new(),
    };
    b.values.insert(
        "make".to_string(),
        function("@x/b", "make", Vec::new(), child),
    );
    let source = "import { make } from \"@x/b\";\nconst s: string = make().hello();\n";
    assert_eq!(
        infer_with(source, vec![b.clone()], &[a.clone()]),
        Ok(Vec::new())
    );
    assert_eq!(infer_with(source, vec![a, b], &[]), Ok(Vec::new()));
}

#[test]
fn a_callers_names_reach_the_declarations_only_as_names() {
    // A generic parameter's name cannot add declarations.
    let evil = "T>(): void; global { interface Array<T> { evil(): number; } } export function g<U";
    let mut sig = function("@acme/evil", "f", Vec::new(), Type::Void);
    if let ValueKind::Function { generics, .. } = &mut sig.kind {
        generics.names.push(evil.to_string());
    }
    let found = infer_with(
        "import { f } from \"@acme/evil\";\nconst n: number = [1].evil();\nconsole.log(f);\n",
        vec![package_of("@acme/evil", vec![sig])],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Property 'evil' does not exist", "evil"),
        "{found:?}"
    );
    // Nor a bigint literal's text: one that is no literal widens.
    let big = package_of(
        "@acme/big",
        vec![constant(
            "@acme/big",
            "x",
            Type::BigIntLiteral("1; declare const y: string".to_string()),
        )],
    );
    let found = infer_with(
        "import { x } from \"@acme/big\";\nconst n: number = x;\n",
        vec![big],
        &[],
    )
    .unwrap();
    assert_eq!(
        found,
        [(
            "Type 'bigint' is not assignable to type 'number'.".to_string(),
            "n".to_string()
        )]
    );
    // A namespace is named by its key, not its `name` field, and is no
    // export a program imports (upstream's `bind_named_import` reads values
    // and types only); its types resolve where the package names them.
    let opts = interface("@acme/ns", "util.Opts", &[("deep", Type::Boolean)]);
    let mut spaced = PackageDeclaration::with_package("@acme/ns");
    spaced.namespaces.insert(
        "util".to_string(),
        NamespaceSymbol {
            name: "x".repeat(1000),
            mangled_prefix: mangled("@acme/ns", "util"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::new(),
            types: BTreeMap::from([("Opts".to_string(), opts)]),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    spaced.values.insert(
        "options".to_string(),
        function(
            "@acme/ns",
            "options",
            Vec::new(),
            reference("@acme/ns", "util.Opts"),
        ),
    );
    assert_eq!(
        infer_with(
            "import { options } from \"@acme/ns\";\nconst d: boolean = options().deep;\n",
            vec![spaced.clone()],
            &[]
        ),
        Ok(Vec::new())
    );
    let found = infer_with("import { util } from \"@acme/ns\";\n", vec![spaced], &[]).unwrap();
    assert!(
        has(&found, "has no exported member 'util'", "util"),
        "{found:?}"
    );
}

#[test]
fn read_only_collections_of_a_callers_declaration_are_the_views() {
    // `AliasRef` to the prelude's `ReadonlyMap`, as a caller's declaration writes it.
    let readonly_map = Type::AliasRef {
        mangled: submilli_front_end::mangle::prelude("ReadonlyMap"),
        package: Package::prelude(),
        name: "ReadonlyMap".to_string(),
        args: vec![Type::String, Type::Number],
    };
    let declaration = package_of("@acme/ro", vec![constant("@acme/ro", "m", readonly_map)]);
    let found = infer_with("import { m } from \"@acme/ro\";\nconst n: number | undefined = m.get(\"a\");\nm.set(\"a\", 1);\n", vec![declaration], &[]).unwrap();
    assert_eq!(
        found,
        [(
            "Property 'set' does not exist on type 'ReadonlyMap<string, number>'.".to_string(),
            "set".to_string()
        )]
    );
}

fn generic_function(
    package: &str,
    name: &str,
    generics: &[&str],
    params: Vec<Param>,
    ret: Type,
) -> ValueSymbol {
    let mut value = function(package, name, params, ret);
    if let ValueKind::Function { generics: own, .. } = &mut value.kind {
        own.names
            .extend(generics.iter().map(|generic| (*generic).to_string()));
    }
    value
}

/// The prelude's `Map`, a class since SUB-489: a reference names it so
/// (INT-133).
fn prelude_map(args: Vec<Type>) -> Type {
    Type::ClassRef {
        mangled: submilli_front_end::mangle::prelude("Map"),
        package: Package::prelude(),
        name: "Map".to_string(),
        args,
    }
}

#[test]
fn only_a_function_is_callable_untyped() {
    // A value with `length` is no `Function` (upstream: "cannot call value").
    for (source, at) in [
        ("const a: number = \"abc\"();", "\"abc\"()"),
        ("const xs = [1, 2];\nconst b: string = xs();", "xs()"),
        (
            "const o = { length: 3 };\nconst c: boolean = o(1, 2, 3);",
            "o(1, 2, 3)",
        ),
    ] {
        let found = errors(source);
        assert!(
            found
                .iter()
                .any(|(_, spanned)| spanned == at || at.starts_with(spanned.as_str())),
            "{source}: {found:?}"
        );
    }
    let found = errors(
        "const xs = [1, 2];\nconst v: unknown = 1;\nif (v instanceof xs) { console.log(v); }\n",
    );
    assert!(!found.is_empty(), "{found:?}");
    checks(
        "const f = (a: number, b: number) => a + b;\nconst n: number = f.length + f(1, 2);\nconst g: number | ((a: number, b: number) => number) = f;\nif (typeof g === \"function\") { console.log(g(1, 2)); }\n",
    );
    // A value of no function type the test narrows to `Function`: row
    // `no-function-type`'s error (STC0072, PRF-017).
    rejects(
        "const f = (a: number, b: number) => a + b;\nconst g: unknown = f;\nif (typeof g === \"function\") { console.log(g); }\n",
        "this language profile has no 'Function' type",
        "g",
    );
}

#[test]
fn a_read_only_collections_callbacks_receive_it_read_only() {
    let found = errors(
        "const m: ReadonlyMap<string, number> = new Map<string, number>();\nm.forEach((v, k, inner) => { inner.set(k, v + 1); });\n",
    );
    assert!(
        has(
            &found,
            "Property 'set' does not exist on type 'ReadonlyMap<string, number>'.",
            "set"
        ),
        "{found:?}"
    );
    let found = errors(
        "const s: ReadonlySet<number> = new Set<number>();\ns.forEach((v, w, inner) => { inner.add(v); });\n",
    );
    assert!(
        has(
            &found,
            "Property 'add' does not exist on type 'ReadonlySet<number>'.",
            "add"
        ),
        "{found:?}"
    );
    checks(
        "const m = new Map<string, number>();\nm.forEach((v, k, inner) => { inner.set(k, v + 1); });\n",
    );
}

#[test]
fn a_read_only_collection_has_its_classs_public_fields_but_no_private_name() {
    // The view of a class (`Map` since SUB-489) reads its public fields as
    // its properties, and neither a private name (`#secret`, SUB-2503) nor
    // an internal slot.
    let change = |prelude: &mut PackageDeclaration| {
        let Some(TypeKind::Class { fields, .. }) =
            prelude.types.get_mut("Map").map(|symbol| &mut symbol.kind)
        else {
            panic!("the prelude's Map is no class");
        };
        let tag = submilli_front_end::FieldSig {
            ty: Type::Number,
            visibility: submilli_front_end::Visibility::Public,
            readonly: false,
            optional: false,
            method: false,
            over_prototype: false,
            abstract_property: false,
            private_name: false,
            inherited_from: None,
            doc: None,
        };
        fields.insert(
            "#secret".to_string(),
            submilli_front_end::FieldSig {
                private_name: true,
                ..tag.clone()
            },
        );
        fields.insert("tag".to_string(), tag);
    };
    let read = "const r: ReadonlyMap<string, number> = new Map<string, number>();\nconst n: number = r.tag + r.size;\n";
    assert_eq!(with_changed_prelude(read, change), []);
    let private = "const r: ReadonlyMap<string, number> = new Map<string, number>();\nconst n = r[\"#secret\"];\n";
    let found = with_changed_prelude(private, change);
    assert!(
        found
            .iter()
            .any(|(message, _)| message.contains("has no index signature")),
        "{found:?}"
    );
    let slot = "const r: ReadonlyMap<string, number> = new Map<string, number>();\nconst n = r[\"[[MapData]]\"];\n";
    let found = with_changed_prelude(slot, |_| {});
    assert!(
        found
            .iter()
            .any(|(message, _)| message.contains("has no index signature")),
        "{found:?}"
    );
}

// No name of a caller's captures a reference (D-108).

#[test]
fn a_type_parameter_does_not_capture_a_global() {
    // A type parameter named as the global it does not mean.
    let g = package_of(
        "@acme/g",
        vec![generic_function(
            "@acme/g",
            "g",
            &["Map"],
            vec![Param::new("x", Type::TypeVar("Map".to_string()))],
            prelude_map(vec![Type::String, Type::Number]),
        )],
    );
    let found = infer_with(
        "import { g } from \"@acme/g\";\nconst s: string = g(1);\n",
        vec![g],
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "Type 'Map<string, number>' is not assignable to type 'string'.",
            "s"
        ),
        "{found:?}"
    );
}

#[test]
fn a_type_parameter_does_not_capture_a_module_type() {
    // A type parameter named as a type of the module.
    let mut k = package_of(
        "@acme/k",
        vec![generic_function(
            "@acme/k",
            "k",
            &["K"],
            vec![Param::new("x", Type::TypeVar("K".to_string()))],
            Type::Alias {
                mangled: mangled("@acme/k", "K"),
                package: Package("@acme/k".to_string()),
                name: "K".to_string(),
                args: Vec::new(),
                ty: Box::new(Type::String),
            },
        )],
    );
    k.types.insert(
        "K".to_string(),
        TypeSymbol {
            name: "K".to_string(),
            mangled_name: mangled("@acme/k", "K"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::String,
                doc: None,
            },
            type_only: false,
        },
    );
    let found = infer_with(
        "import { k } from \"@acme/k\";\nconst kk: string = k(5);\nconst kn: number = k(5);\n",
        vec![k],
        &[],
    )
    .unwrap();
    assert_eq!(
        found,
        [(
            "Type 'string' is not assignable to type 'number'.".to_string(),
            "kn".to_string()
        )]
    );
}

#[test]
fn a_type_parameter_does_not_capture_a_mapped_variable() {
    // A type parameter named as a mapped type's variable.
    let record = Type::Object {
        more_indexes: Vec::new(),
        fields: BTreeMap::new(),
        index: Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: false,
            key: Box::new(Type::String),
            value: Box::new(Type::TypeVar("key".to_string())),
            readonly: false,
        }),
    };
    let pick = package_of(
        "@acme/pick",
        vec![generic_function(
            "@acme/pick",
            "pick",
            &["key"],
            vec![Param::new("r", record)],
            Type::TypeVar("key".to_string()),
        )],
    );
    let ok = "import { pick } from \"@acme/pick\";\nconst r: Record<string, number> = { a: 1 };\nconst n: number = pick(r);\n";
    assert_eq!(infer_with(ok, vec![pick], &[]), Ok(Vec::new()));
}

#[test]
fn a_namespace_member_does_not_capture_a_module_type() {
    // A namespace's type named as a type of the module it is in.
    let mut n = PackageDeclaration::with_package("@acme/n");
    n.types.insert(
        "Foo".to_string(),
        interface("@acme/n", "Foo", &[("a", Type::Number)]),
    );
    n.namespaces.insert(
        "N".to_string(),
        NamespaceSymbol {
            name: "N".to_string(),
            mangled_prefix: mangled("@acme/n", "N"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::new(),
            types: BTreeMap::from([
                (
                    "Foo".to_string(),
                    interface("@acme/n", "N#Foo", &[("b", Type::String)]),
                ),
                (
                    "Holder".to_string(),
                    interface(
                        "@acme/n",
                        "N#Holder",
                        &[("item", reference("@acme/n", "Foo"))],
                    ),
                ),
            ]),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    n.values.insert(
        "get".to_string(),
        function(
            "@acme/n",
            "get",
            Vec::new(),
            reference("@acme/n", "N#Holder"),
        ),
    );
    let found = infer_with("import { get } from \"@acme/n\";\nconst a: number = get().item.a;\nconst b = get().item.b;\n", vec![n], &[]).unwrap();
    assert!(
        found.len() == 1 && has(&found, "Property 'b' does not exist", "b"),
        "{found:?}"
    );
}

#[test]
fn a_namespace_keyed_global_this_does_not_capture_a_global() {
    // A module namespace keyed `globalThis`.
    let mut shadow = package_of(
        "@acme/shadow",
        vec![constant(
            "@acme/shadow",
            "m",
            prelude_map(vec![Type::String, Type::Number]),
        )],
    );
    shadow.types.insert(
        "Map".to_string(),
        interface("@acme/shadow", "Map", &[("x", Type::Number)]),
    );
    shadow.namespaces.insert(
        "globalThis".to_string(),
        NamespaceSymbol {
            name: "globalThis".to_string(),
            mangled_prefix: mangled("@acme/shadow", "globalThis"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::new(),
            types: BTreeMap::from([(
                "Map".to_string(),
                interface("@acme/shadow", "globalThis#Map", &[]),
            )]),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    let found = infer_with(
        "import { m } from \"@acme/shadow\";\nconst s: string = m;\n",
        vec![shadow],
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "Type 'Map<string, number>' is not assignable to type 'string'.",
            "s"
        ),
        "{found:?}"
    );
}

#[test]
fn the_renderers_own_names_are_not_a_callers() {
    // An encoded name and a caller's name spelled as its encoding stay two.
    let collide = package_of(
        "@acme/collide",
        vec![
            function(
                "@acme/collide",
                "a-b",
                vec![Param::new("x", Type::Number)],
                Type::String,
            ),
            function(
                "@acme/collide",
                "__submilli_name_612d62",
                vec![Param::new("x", Type::String)],
                Type::Number,
            ),
        ],
    );
    let found = infer_with(
        "import { \"a-b\" as f } from \"@acme/collide\";\nconst n: number = f(\"s\");\n",
        vec![collide.clone()],
        &[],
    )
    .unwrap();
    assert!(!found.is_empty(), "{found:?}");
    // A caller's type named as a placeholder is not it.
    let mut named = package_of(
        "@acme/named",
        vec![constant(
            "@acme/named",
            "u",
            reference("@acme/units", "Unit"),
        )],
    );
    named.types.insert(
        "__submilli_unresolved_0".to_string(),
        interface(
            "@acme/named",
            "__submilli_unresolved_0",
            &[("a", Type::Number)],
        ),
    );
    let found = infer_with(
        "import { u } from \"@acme/named\";\nconst a = u.a;\n",
        vec![named],
        &[],
    )
    .unwrap();
    assert!(has(&found, "Property 'a' does not exist", "a"), "{found:?}");
    // A caller's export spelled with the reserved prefix is the caller's,
    // and importing it is no STC0027.
    let found = infer_with(
        "import { __submilli_name_612d62 as g } from \"@acme/collide\";\nconst n: number = g(\"s\");\n",
        vec![collide],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn a_parameter_with_a_default_may_be_left_out() {
    let h = package_of(
        "@acme/h",
        vec![function(
            "@acme/h",
            "h",
            vec![
                Param::new("a", Type::Number),
                Param {
                    name: "b".to_string(),
                    ty: Type::String,
                    default: Some(submilli_front_end::DefaultValue::String("x".to_string())),
                    optional: false,
                    rest: false,
                },
            ],
            Type::Void,
        )],
    );
    assert_eq!(
        infer_with(
            "import { h } from \"@acme/h\";\nh(1);\nh(1, \"y\");\n",
            vec![h],
            &[]
        ),
        Ok(Vec::new())
    );
}

#[test]
fn package_namespaces_and_host_finalizers_are_not_exports() {
    let found = errors("import { Temporal } from \"submilli:temporal\";\nconsole.log(Temporal);\n");
    assert!(
        has(&found, "has no exported member 'Temporal'", "Temporal"),
        "{found:?}"
    );
    let mut number = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:number")
        .unwrap();
    number.values.insert(
        "finalizer".to_string(),
        function("submilli:number", "finalizer", Vec::new(), Type::Void),
    );
    let found = infer_with("finalizer();\n", vec![number], &[]).unwrap();
    assert!(
        has(&found, "Cannot find name 'finalizer'.", "finalizer"),
        "{found:?}"
    );
}

#[test]
fn flat_takes_typescripts_depths() {
    // Row `array-api`: TypeScript's `flat<A, D extends number = 1>` (D-174):
    // a literal depth un-nests that many levels, and any `number` is a
    // depth too, as in TypeScript (the bound of 0 to 20 upstream's checker
    // asks for is reverted). (Row `flat-static-type`, O-140, rejects a depth
    // whose levels TypeScript does not know: `tests/array_method_rules.rs`.)
    checks("const d = 1;\nconst f: number[] = [[1], [2]].flat(d);\n");
    checks("let n = 1;\nconst f = [1].flat(n);\nconsole.log(f);\n");
}

#[test]
fn a_prelude_without_the_checkers_required_types_still_checks() {
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    for name in ["Boolean", "Number", "Object", "RegExp"] {
        prelude.types.remove(name);
    }
    let (tree, _) = SyntaxTree::parse("const n: number = 1;\nconsole.log(n);\n", FILE).unwrap();
    let packages = [&prelude];
    let (_, diagnostics) = submilli_tsc::typechecker::infer::infer(
        "const n: number = 1;\nconsole.log(n);\n",
        "main",
        &tree,
        &packages,
    );
    assert_eq!(messages("", &diagnostics), []);
}

#[test]
fn an_unknown_generic_reference_relates_by_its_arguments() {
    let boxed = |arg: Type| {
        let mut ty = reference("@acme/units", "Box");
        if let Type::InterfaceRef { args, .. } = &mut ty {
            args.push(arg);
        }
        ty
    };
    let declaration = package_of(
        "@acme/boxes",
        vec![
            constant("@acme/boxes", "a", boxed(Type::Number)),
            function(
                "@acme/boxes",
                "take",
                vec![Param::new("x", boxed(Type::String))],
                Type::Void,
            ),
        ],
    );
    let found = infer_with(
        "import { a, take } from \"@acme/boxes\";\ntake(a);\n",
        vec![declaration],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "is not assignable to parameter of type", "a"),
        "{found:?}"
    );
}

#[test]
fn declarations_past_the_render_budget_are_a_limit() {
    // One type of a 1 MB name named by 100 values: 100 MB of source.
    let long = format!("T{}", "x".repeat(1 << 20));
    let mut declaration = PackageDeclaration::with_package("@acme/long");
    declaration
        .types
        .insert(long.clone(), interface("@acme/long", &long, &[]));
    for index in 0..100 {
        let name = format!("v{index}");
        declaration.values.insert(
            name.clone(),
            constant("@acme/long", &name, reference("@acme/long", &long)),
        );
    }
    let failure = infer_with("const n = 1;\n", vec![declaration], &[]).unwrap_err();
    assert!(
        matches!(&failure.fatal, Some(CompilerFailure::Limit { stage: CompilerStage::Infer, message, .. }) if message.contains("MiB of declaration source")),
        "{failure:?}"
    );
}

fn class_symbol(package: &str, name: &str, kind: TypeKind) -> TypeSymbol {
    TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind,
        type_only: false,
    }
}

fn plain_class(
    fields: BTreeMap<String, submilli_front_end::FieldSig>,
    methods: BTreeMap<String, MethodSig>,
    accessors: Vec<submilli_front_end::AccessorSig>,
    extends: Option<submilli_front_end::ClassExtends>,
) -> TypeKind {
    TypeKind::Class {
        abstract_class: false,
        generics: GenericParameters::default(),
        fields,
        narrowing_checks: BTreeMap::new(),
        methods,
        method_visibility: BTreeMap::new(),
        accessors,
        constructor: Vec::new(),
        constructor_visibility: submilli_front_end::Visibility::Public,
        statics: BTreeMap::new(),
        static_visibility: BTreeMap::new(),
        static_fields: BTreeMap::new(),
        extends,
        implements: Vec::new(),
        doc: None,
        static_accessors: Vec::new(),
    }
}

#[test]
fn a_private_accessor_is_private() {
    let field = submilli_front_end::FieldSig {
        private_name: false,
        ty: Type::Number,
        visibility: submilli_front_end::Visibility::Private,
        readonly: true,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        inherited_from: None,
        doc: None,
    };
    let kind = plain_class(
        BTreeMap::from([("x".to_string(), field)]),
        BTreeMap::new(),
        vec![submilli_front_end::AccessorSig::Getter {
            abstract_member: false,
            private_name: false,
            name: "x".to_string(),
            ret_ty: Type::Number,
        }],
        None,
    );
    let mut dep = PackageDeclaration::with_package("dep");
    dep.types
        .insert("C".to_string(), class_symbol("dep", "C", kind));
    let found = infer_with(
        "import { C } from \"dep\";\ninterface HasX { readonly x: number }\nconst c = new C();\nconst h: HasX = c;\nconst n: number = c.x;\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "is not assignable to type 'HasX'", "h"),
        "{found:?}"
    );
    assert!(has(&found, "Property 'x' is private", "x"), "{found:?}");
}

#[test]
fn a_protected_member_is_protected() {
    // CD-006 (`Visibility::Protected`, at the pin since `fe70ef28`): a
    // subclass reaches a caller's protected members, a value of the class
    // does not, and a protected constructor lets the class be extended but
    // not constructed (TypeScript's TS2445, TS2674).
    let protected = submilli_front_end::Visibility::Protected;
    let field = submilli_front_end::FieldSig {
        private_name: false,
        ty: Type::Number,
        visibility: protected,
        readonly: false,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        inherited_from: None,
        doc: None,
    };
    let mut kind = plain_class(
        BTreeMap::from([("x".to_string(), field)]),
        BTreeMap::from([(
            "m".to_string(),
            MethodSig {
                abstract_member: false,
                private_name: false,
                overloads: Vec::new(),
                optional: false,
                generics: GenericParameters::default(),
                params: Vec::new(),
                ret: Type::Number,
                predicate: None,
                inherited_from: None,
                reads_this: false,
                doc: None,
            },
        )]),
        Vec::new(),
        None,
    );
    if let TypeKind::Class {
        method_visibility,
        constructor_visibility,
        ..
    } = &mut kind
    {
        method_visibility.insert("m".to_string(), protected);
        *constructor_visibility = protected;
    }
    let mut dep = PackageDeclaration::with_package("dep");
    dep.types
        .insert("C".to_string(), class_symbol("dep", "C", kind));
    let found = infer_with(
        "import { C } from \"dep\";\nclass D extends C {\n  constructor() { super(); }\n  get(): number { return this.x + this.m(); }\n}\nconst d = new D();\nconst a: number = d.x;\nconst b: number = d.m();\nconst c = new C();\n",
        vec![dep],
        &[],
    )
    .unwrap();
    let protected_access = "is protected and only accessible within class 'C' and its subclasses";
    assert!(has(&found, protected_access, "x"), "{found:?}");
    assert!(has(&found, protected_access, "m"), "{found:?}");
    assert!(
        has(
            &found,
            "Constructor of class 'C' is protected and only accessible within the class declaration",
            "new C()"
        ),
        "{found:?}"
    );
    // Inside the subclass (`super()` too), and `new D()` of its own public
    // constructor, nothing is reported.
    assert_eq!(found.len(), 3, "{found:?}");
}

#[test]
fn each_overload_of_a_static_method_is_static() {
    // A caller's static method with an overload: both signatures are
    // `static`, so the overload is called on the class (INT-043's review,
    // round 1: only the first was, and `C.s("x")` was TS2345).
    let overloaded = MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: vec![submilli_front_end::MethodOverload {
            generics: GenericParameters::default(),
            params: vec![Param::new("b", Type::String)],
            ret: Type::String,
            predicate: None,
        }],
        optional: false,
        generics: GenericParameters::default(),
        params: vec![Param::new("a", Type::Number)],
        ret: Type::Number,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let mut kind = plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None);
    if let TypeKind::Class { statics, .. } = &mut kind {
        statics.insert("s".to_string(), overloaded);
    }
    let mut dep = PackageDeclaration::with_package("dep");
    dep.types
        .insert("C".to_string(), class_symbol("dep", "C", kind));
    let found = infer_with(
        "import { C } from \"dep\";\nconst a: string = C.s(\"x\");\nconst b: number = C.s(1);\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_reference_that_would_not_resolve_is_an_unknown_type() {
    // Arguments its declaration does not take; an enum member no enum has.
    let mut dep = package_of(
        "dep",
        vec![
            constant("dep", "x", prelude_map(vec![Type::String])),
            constant(
                "dep",
                "e",
                Type::StringEnum {
                    mangled: mangled("dep", "E"),
                    package: Package("dep".to_string()),
                    name: "E".to_string(),
                    member: Some(submilli_front_end::types::EnumMember::new(
                        "Missing",
                        "m".to_string(),
                        1,
                    )),
                },
            ),
        ],
    );
    dep.types.insert(
        "E".to_string(),
        class_symbol(
            "dep",
            "E",
            TypeKind::StringEnum {
                variants: vec![("A".to_string(), "a".to_string())],
                doc: None,
            },
        ),
    );
    let found = infer_with(
        "import { x, e } from \"dep\";\nconst a: number = x.anything;\nconst n: number = e;\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Property 'anything' does not exist", "anything"),
        "{found:?}"
    );
    assert!(
        has(&found, "is not assignable to type 'number'", "n"),
        "{found:?}"
    );
    // A package of a name module resolution reads as relative.
    let relative = {
        let mut declaration = PackageDeclaration::with_package("./b");
        declaration.types.insert(
            "T".to_string(),
            interface("./b", "T", &[("x", Type::Number)]),
        );
        declaration
    };
    let user = package_of(
        "dep2",
        vec![function("dep2", "f", Vec::new(), reference("./b", "T"))],
    );
    let found = infer_with(
        "import { f } from \"dep2\";\nconst s: string = f().x;\n",
        vec![user],
        &[relative],
    )
    .unwrap();
    assert!(has(&found, "Property 'x' does not exist", "x"), "{found:?}");
}

#[test]
fn a_callers_names_parse_as_the_names_they_are() {
    // A type parameter named as a type operator.
    let mut boxed = interface("dep", "Box", &[]);
    if let TypeKind::Interface {
        generics,
        properties,
        ..
    } = &mut boxed.kind
    {
        generics.names.push("keyof".to_string());
        properties.insert(
            "value".to_string(),
            PropertySig {
                ty: Type::TypeVar("keyof".to_string()),
                readonly: false,
                optional: false,
                intrinsic: false,
                doc: None,
            },
        );
    }
    let mut dep = PackageDeclaration::with_package("dep");
    dep.types.insert("Box".to_string(), boxed);
    let found = infer_with(
        "import { Box } from \"dep\";\nconst b: Box<string> = { value: 1 };\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "Type 'number' is not assignable to type 'string'.",
            "value"
        ),
        "{found:?}"
    );
    // A property named with a letter the scanner's Unicode does not have.
    let odd = format!("p{}", '\u{10D50}');
    let dep = package_of(
        "dep",
        vec![constant(
            "dep",
            "v",
            Type::Object {
                more_indexes: Vec::new(),
                fields: BTreeMap::from([(
                    odd,
                    submilli_front_end::ObjectField {
                        ty: Type::Number,
                        optional: false,
                        readonly: false,
                        method: false,
                    },
                )]),
                index: None,
            },
        )],
    );
    let found = infer_with(
        "import { v } from \"dep\";\nconst s: string = v.missing;\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Property 'missing' does not exist", "missing"),
        "{found:?}"
    );
}

#[test]
fn parameters_and_members_name_only_themselves() {
    // A fallback parameter name never takes a caller's.
    let mut is_str = function(
        "dep",
        "isStr",
        vec![
            Param::new("arg1", Type::Unknown),
            Param::new("default", Type::Unknown),
        ],
        Type::Boolean,
    );
    if let ValueKind::Function { type_predicate, .. } = &mut is_str.kind {
        *type_predicate = Some(submilli_front_end::TypePredicate {
            kind: submilli_front_end::PredicateKind::Guard,
            parameter_index: 1,
            asserted_type: Type::String,
            subject: submilli_front_end::PredicateSubject::Parameter,
        });
    }
    let found = infer_with(
        "import { isStr } from \"dep\";\nfunction h(a: unknown, b: unknown): string { if (isStr(a, b)) { return a; } return \"\"; }\nconsole.log(h);\n",
        vec![package_of("dep", vec![is_str])],
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "Type 'unknown' is not assignable to type 'string'.",
            "return"
        ),
        "{found:?}"
    );
    // A class method named `constructor` is no constructor.
    let method = MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: vec![Param::new("s", Type::String)],
        ret: Type::Number,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let mut dep = PackageDeclaration::with_package("dep");
    dep.types.insert(
        "K".to_string(),
        class_symbol(
            "dep",
            "K",
            plain_class(
                BTreeMap::new(),
                BTreeMap::from([("constructor".to_string(), method)]),
                Vec::new(),
                None,
            ),
        ),
    );
    let found = infer_with(
        "import { K } from \"dep\";\nconst k = new K(\"s\");\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Expected 0 arguments, but got 1.", "\"s\""),
        "{found:?}"
    );
}

#[test]
fn only_a_class_is_a_parent_and_a_parent_of_another_kind_is_malformed() {
    // A parent that is no class (the prelude's interface `Console`) is a
    // malformed declaration (INT-133, D-752); the prelude's class `Map`
    // (since SUB-489) is a base.
    let child = |parent: &str, args: Vec<Type>| {
        let mut dep = PackageDeclaration::with_package("dep");
        dep.types.insert(
            "Z".to_string(),
            class_symbol(
                "dep",
                "Z",
                plain_class(
                    BTreeMap::new(),
                    BTreeMap::new(),
                    Vec::new(),
                    Some(submilli_front_end::ClassExtends {
                        parent: submilli_front_end::mangle::prelude(parent),
                        args,
                    }),
                ),
            ),
        );
        dep
    };
    let found = infer_with(
        "import { Z } from \"dep\";\nnew Z().log(\"a\");\n",
        vec![child("Console", Vec::new())],
        &[],
    );
    assert_eq!(
        found,
        Err(malformed(
            "the type `Z` of `dep` names `submilli:prelude#Console` as a class, but the type `Console` of `submilli:prelude` is an interface"
        ))
    );
    let found = infer_with(
        "import { Z } from \"dep\";\nnew Z().set(\"a\", 1);\n",
        vec![child("Map", vec![Type::String, Type::Number])],
        &[],
    )
    .unwrap();
    assert_eq!(found, [], "{found:?}");
}

#[test]
fn json_is_no_assignable_binding() {
    let found = errors("JSON = { parse: (t: string) => 1, stringify: () => \"\" };\n");
    assert!(!found.is_empty(), "{found:?}");
    let found = errors("JSON.parse = (t: string) => 2;\n");
    assert!(
        has(
            &found,
            "Cannot assign to 'parse' because it is a read-only property.",
            "parse"
        ),
        "{found:?}"
    );
}

#[test]
fn flat_unnests_arrays_and_also_union_and_tuple_elements() {
    // Row `array-api`: TypeScript's `FlatArray` also un-nests the array
    // members of a union element and tuples, which upstream does not; the
    // acceptance is sound and recorded.
    checks(
        "const m: (number | number[])[] = [1, [2]];\nconst r: number[] = m.flat();\nconst t: [number, string][] = [[1, \"a\"]];\nconst u: (number | string)[] = t.flat();\n",
    );
}

#[test]
fn a_package_namespace_is_reached_by_no_name_or_key() {
    let mut dep = PackageDeclaration::with_package("dep");
    dep.namespaces.insert(
        "NS".to_string(),
        NamespaceSymbol {
            name: "NS".to_string(),
            mangled_prefix: mangled("dep", "NS"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::from([(
                "f".to_string(),
                function("dep", "f", Vec::new(), Type::Number),
            )]),
            types: BTreeMap::new(),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    for source in [
        "import * as d from \"dep\";\nconst a: number = d[\"__submilli_ns_2_NS\"].f();\n",
        "import { NS } from \"dep\";\nconsole.log(NS);\n",
    ] {
        let found = infer_with(source, vec![dep.clone()], &[]).unwrap();
        assert!(!found.is_empty(), "{source}: {found:?}");
    }
}

#[test]
fn a_preludes_own_type_parameter_names_are_the_merged_ones() {
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    let array = prelude.types.get_mut("Array").unwrap();
    // Rename `T` to `E` throughout the declaration, its overloads too.
    array.kind = serde_json::from_str(
        &serde_json::to_string(&array.kind)
            .unwrap()
            .replace("{\"TypeVar\":\"T\"}", "{\"TypeVar\":\"E\"}"),
    )
    .unwrap();
    let TypeKind::Interface { generics, .. } = &mut array.kind else {
        panic!("an interface");
    };
    assert_eq!(generics.names, ["T"]);
    *generics = GenericParameters::unconstrained(vec!["E".to_string()]);
    let source = "const xs = [1, 2];\nconst ys: number[] = xs.filter((x) => x > 1);\nconsole.log(ys[0], xs.length);\n";
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    let packages = [&prelude];
    let (_, diagnostics) =
        submilli_tsc::typechecker::infer::infer(source, "main", &tree, &packages);
    assert_eq!(messages(source, &diagnostics), []);
}

#[test]
fn imports_of_long_package_names_are_within_the_budget() {
    // A package of a 1 MiB name whose class 2,000 classes extend, through
    // short mangled names: one import, charged, not 2,000.
    let long = format!("@{}", "p".repeat(1 << 20));
    let mut base = PackageDeclaration::with_package(&long);
    base.types.insert(
        "Base".to_string(),
        TypeSymbol {
            name: "Base".to_string(),
            mangled_name: submilli_front_end::mangle::package_symbol("x", "m"),
            declaration_span: Span::at(FileId(0)),
            kind: plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None),
            type_only: false,
        },
    );
    let mut children = PackageDeclaration::with_package("@k");
    for index in 0..2000 {
        let name = format!("C{index}");
        children.types.insert(
            name.clone(),
            class_symbol(
                "@k",
                &name,
                plain_class(
                    BTreeMap::new(),
                    BTreeMap::new(),
                    Vec::new(),
                    Some(submilli_front_end::ClassExtends::plain(
                        submilli_front_end::mangle::package_symbol("x", "m"),
                    )),
                ),
            ),
        );
    }
    assert_eq!(
        infer_with("const n = 1;\n", vec![children], &[base]),
        Ok(Vec::new())
    );
}

#[test]
fn a_static_member_does_not_see_the_class_type_parameters() {
    // `static s: T` of `class Box<T>`: a static member has no instance, so
    // `T` is unbound there (`unknown`), not an unresolved name.
    let mut kind = plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None);
    if let TypeKind::Class {
        generics,
        static_fields,
        ..
    } = &mut kind
    {
        generics.names.push("T".to_string());
        static_fields.insert(
            "s".to_string(),
            submilli_front_end::FieldSig {
                private_name: false,
                ty: Type::TypeVar("T".to_string()),
                visibility: submilli_front_end::Visibility::Public,
                readonly: true,
                optional: false,
                method: false,
                over_prototype: false,
                abstract_property: false,
                inherited_from: None,
                doc: None,
            },
        );
    }
    let mut boxed = PackageDeclaration::with_package("@acme/box");
    boxed
        .types
        .insert("Box".to_string(), class_symbol("@acme/box", "Box", kind));
    let found = infer_with(
        "import { Box } from \"@acme/box\";\nconst n: number = Box.s;\n",
        vec![boxed],
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "Type 'unknown' is not assignable to type 'number'.",
            "n"
        ),
        "{found:?}"
    );
}

#[test]
fn a_predicate_names_its_own_parameter_among_equal_names() {
    // `isS(x, x): x is string` of the second `x`: the second parameter is
    // renamed, and the predicate names it.
    let mut dup = function(
        "@acme/dup",
        "isS",
        vec![
            Param::new("x", Type::Unknown),
            Param::new("x", Type::Unknown),
        ],
        Type::Boolean,
    );
    if let ValueKind::Function { type_predicate, .. } = &mut dup.kind {
        *type_predicate = Some(submilli_front_end::TypePredicate {
            kind: submilli_front_end::PredicateKind::Guard,
            parameter_index: 1,
            asserted_type: Type::String,
            subject: submilli_front_end::PredicateSubject::Parameter,
        });
    }
    let found = infer_with(
        "import { isS } from \"@acme/dup\";\nfunction f(v: string | number): string {\n  if (isS(0, v)) {\n    return v;\n  }\n  return \"\";\n}\nconsole.log(f(1));\n",
        vec![package_of("@acme/dup", vec![dup])],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn a_namespace_member_of_an_encoded_key_cannot_be_named() {
    // A host namespace's value keyed `a-b`, which upstream names by no
    // identifier, is not rendered: no name, string or destructuring reaches
    // it (a namespace's values are its object's properties).
    let mut temporal = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:temporal")
        .unwrap();
    temporal
        .namespaces
        .get_mut("Temporal")
        .unwrap()
        .values
        .insert(
            "a-b".to_string(),
            function("submilli:temporal", "a-b", Vec::new(), Type::Number),
        );
    for source in [
        "const n: number = Temporal.__submilli_name_612d62();\n",
        "const n: number = Temporal[\"__submilli_name_612d62\"]();\n",
        "const k = \"__submilli_name_612d62\" as const;\nconst n: number = Temporal[k]();\n",
        "const { \"__submilli_name_612d62\": g } = Temporal;\nconst n: number = g();\n",
        "const n: number = Temporal[\"a-b\"]();\n",
    ] {
        let found = infer_with(source, vec![temporal.clone()], &[]).unwrap();
        assert!(!found.is_empty(), "{source}");
    }
}

#[test]
fn a_read_only_collection_without_its_view_is_an_unknown_type() {
    // A prelude without `Map` declares no `ReadonlyMap`; a `readonly
    // Map<K, V>` is then the unknown `Map` reference, as is one of the
    // wrong arity with `Map` declared.
    let readonly = |args: Vec<Type>| Type::Readonly(Box::new(prelude_map(args)));
    let uses = package_of(
        "@acme/ro",
        vec![
            function(
                "@acme/ro",
                "f",
                vec![Param::new("m", readonly(vec![Type::String, Type::Number]))],
                Type::Void,
            ),
            function(
                "@acme/ro",
                "g",
                vec![Param::new("m", readonly(vec![Type::String]))],
                Type::Void,
            ),
        ],
    );
    let source = "import { f, g } from \"@acme/ro\";\nf(5);\ng(6);\n";
    let found = infer_with(source, vec![uses.clone()], &[]).unwrap();
    assert!(
        has(
            &found,
            "parameter of type 'ReadonlyMap<string, number>'",
            "5"
        ) && has(&found, "parameter of type '__submilli_unresolved_", "6"),
        "{found:?}"
    );
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    prelude.types.remove("Map");
    let found = infer_with(source, vec![prelude, uses], &[]).unwrap();
    assert!(
        has(&found, "parameter of type '__submilli_unresolved_", "5"),
        "{found:?}"
    );
}

#[test]
fn packages_are_ambient_modules_as_the_pin_finds_them() {
    // `^/x` is rooted for the pin, which finds no ambient module of it: it
    // is a module file the resolver names by its exact name (INT-003, D-138;
    // its types were unknown before, I-031), and so is the module that
    // imports from it. `a:b` and `web://host/x` are neither relative nor
    // rooted: they are ambient modules a program imports.
    let mut rooted = PackageDeclaration::with_package("^/x");
    rooted.types.insert(
        "T".to_string(),
        interface("^/x", "T", &[("a", Type::Number)]),
    );
    let uses = package_of(
        "@acme/uses",
        vec![function(
            "@acme/uses",
            "f",
            vec![Param::new("t", reference("^/x", "T"))],
            Type::Void,
        )],
    );
    let found = infer_with(
        "import { f } from \"@acme/uses\";\nf(5);\nf({ a: 1 });\n",
        vec![uses],
        &[rooted],
    )
    .unwrap();
    assert_eq!(
        found,
        [(
            "Argument of type 'number' is not assignable to parameter of type 'T'.".to_string(),
            "5".to_string()
        )]
    );
    for name in ["a:b", "web://host/x"] {
        let package = package_of(name, vec![function(name, "g", Vec::new(), Type::Number)]);
        let source = format!("import {{ g }} from \"{name}\";\nconst n: number = g();\n");
        assert_eq!(
            infer_with(&source, vec![package], &[]),
            Ok(Vec::new()),
            "{name}"
        );
    }
}

#[test]
fn an_index_typescript_cannot_index_by_relates_nothing() {
    // `{ [key: boolean]: number }`: TypeScript would drop the signature and
    // accept any value; upstream relates no value to it.
    let index = |key: Type| submilli_front_end::IndexSignature {
        string_keyof_includes_number: false,
        key: Box::new(key),
        value: Box::new(Type::Number),
        readonly: false,
    };
    let mut flags = interface("@acme/idx", "Flags", &[]);
    if let TypeKind::Interface { index: own, .. } = &mut flags.kind {
        *own = Some(index(Type::Boolean));
    }
    let mut idx = package_of(
        "@acme/idx",
        vec![
            function(
                "@acme/idx",
                "f",
                vec![Param::new(
                    "x",
                    Type::Object {
                        more_indexes: Vec::new(),
                        fields: BTreeMap::new(),
                        index: Some(index(Type::Boolean)),
                    },
                )],
                Type::Void,
            ),
            function(
                "@acme/idx",
                "g",
                vec![Param::new("x", reference("@acme/idx", "Flags"))],
                Type::Void,
            ),
        ],
    );
    idx.types.insert("Flags".to_string(), flags);
    let found = infer_with(
        "import { f, g } from \"@acme/idx\";\nf(5);\nf({});\ng(6);\n",
        vec![idx],
        &[],
    )
    .unwrap();
    for at in ["5", "{}", "6"] {
        assert!(
            found.iter().any(|(_, spanned)| spanned == at),
            "{at}: {found:?}"
        );
    }
}

#[test]
fn an_empty_prelude_still_checks() {
    // The pin requires a global `Array` too.
    let prelude = PackageDeclaration::with_package("submilli:prelude");
    let source = "const n: number = 1;\n";
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    let packages = [&prelude];
    let (_, diagnostics) =
        submilli_tsc::typechecker::infer::infer(source, "main", &tree, &packages);
    assert_eq!(messages(source, &diagnostics), []);
}

#[test]
fn a_type_of_an_encoded_key_is_imported_with_all_its_meanings() {
    // A type and a class keyed `my-type` and `my-class` are hidden
    // declarations their module exports under those keys: the type as a
    // type, the class as a type and a constructor.
    let mut enc = package_of(
        "@acme/enc",
        vec![function(
            "@acme/enc",
            "make",
            Vec::new(),
            reference("@acme/enc", "my-type"),
        )],
    );
    enc.types.insert(
        "my-type".to_string(),
        interface("@acme/enc", "my-type", &[("tag", Type::String)]),
    );
    enc.types.insert(
        "my-class".to_string(),
        class_symbol(
            "@acme/enc",
            "my-class",
            plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None),
        ),
    );
    let found = infer_with(
        "import { make, type \"my-type\" as M, \"my-class\" as C } from \"@acme/enc\";\nconst m: M = make();\nconst t: number = m.tag;\nconst c: C = new C();\nconsole.log(c);\n",
        vec![enc],
        &[],
    )
    .unwrap();
    assert_eq!(
        found,
        [(
            "Type 'string' is not assignable to type 'number'.".to_string(),
            "t".to_string()
        )]
    );
}

#[test]
fn a_type_and_a_value_of_one_encoded_key_are_both_imported() {
    // An interface and a function keyed `any` (a name no declaration can
    // have) are one export of two meanings, as `import { "any" as a }`
    // binds both. The rendered library declares the key's local twice,
    // which TypeScript reports in a library file that is not checked
    // (I-044); the pin binds both meanings all the same.
    let mut pkg = package_of(
        "@acme/both",
        vec![function(
            "@acme/both",
            "any",
            Vec::new(),
            reference("@acme/both", "any"),
        )],
    );
    pkg.types.insert(
        "any".to_string(),
        interface("@acme/both", "any", &[("tag", Type::String)]),
    );
    let found = infer_with(
        "import { \"any\" as a } from \"@acme/both\";\nconst v: a = a();\nconst t: number = v.tag;\n",
        vec![pkg],
        &[],
    )
    .unwrap();
    assert_eq!(
        found,
        [(
            "Type 'string' is not assignable to type 'number'.".to_string(),
            "t".to_string()
        )]
    );
}

#[test]
fn twin_declarations_of_one_mangled_name_are_malformed_and_one_under_two_keys_is_not() {
    // Two keys that are no identifiers hold one interface under one
    // mangled name: each is a hidden declaration, found by identity.
    let mut m = PackageDeclaration::with_package("@acme/m");
    m.types.insert(
        "a-b".to_string(),
        interface("@acme/m", "I", &[("x", Type::Number)]),
    );
    m.types.insert(
        "c-d".to_string(),
        interface("@acme/m", "I", &[("x", Type::Number)]),
    );
    let source = "import type { \"a-b\" as AB, \"c-d\" as CD } from \"@acme/m\";\nfunction fx(v: AB): number { return v.x; }\nfunction fy(v: CD): number { return v.x; }\nconsole.log(fx, fy);\n";
    assert_eq!(infer_with(source, vec![m.clone()], &[]), Ok(Vec::new()));
    // Two interfaces under it are two declarations of one name (INT-133,
    // I-081).
    m.types.insert(
        "c-d".to_string(),
        interface("@acme/m", "I", &[("y", Type::String)]),
    );
    assert_eq!(
        infer_with(source, vec![m], &[]),
        Err(malformed(
            "the type `a-b` of `@acme/m` and the type `c-d` of `@acme/m` are two declarations of one mangled name, `@acme/m#I`"
        ))
    );
}

#[test]
fn declarations_sharing_a_mangled_name_across_packages_are_malformed() {
    // `@acme/a`'s `X` and `@acme/b`'s `Y<T, U>` share a mangled name: two
    // declarations of one name (INT-133, I-081), which the renderer and the
    // lowering would each find one of.
    let shared = mangled("@acme/a", "X");
    let mut a = PackageDeclaration::with_package("@acme/a");
    a.types.insert(
        "X".to_string(),
        interface("@acme/a", "X", &[("x", Type::Number)]),
    );
    let mut kind = plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None);
    if let TypeKind::Class { generics, .. } = &mut kind {
        generics.names.extend(["T".to_string(), "U".to_string()]);
    }
    let mut y = class_symbol("@acme/b", "Y", kind);
    y.mangled_name = shared.clone();
    let mut b = package_of(
        "@acme/b",
        vec![function(
            "@acme/b",
            "g",
            Vec::new(),
            Type::ClassRef {
                mangled: shared,
                package: Package("@acme/b".to_string()),
                name: "Y".to_string(),
                args: Vec::new(),
            },
        )],
    );
    b.types.insert("Y".to_string(), y);
    let found = infer_with(
        "import { g } from \"@acme/b\";\nconst n: number = g().anything;\n",
        vec![a, b],
        &[],
    );
    assert_eq!(
        found,
        Err(malformed(
            "the type `X` of `@acme/a` and the type `Y` of `@acme/b` are two declarations of one mangled name, `@acme/a#X`"
        ))
    );
}

#[test]
fn an_index_key_of_an_alias_indexes_by_its_body() {
    // `[key: S<number>]` of `type S = string`: the reference would not
    // resolve, and TypeScript would drop the signature; its body is a key.
    let key = Type::Alias {
        mangled: mangled("@acme/ix", "S"),
        package: Package("@acme/ix".to_string()),
        name: "S".to_string(),
        args: vec![Type::Number],
        ty: Box::new(Type::String),
    };
    let mut indexed = interface("@acme/ix", "I", &[]);
    if let TypeKind::Interface { index, .. } = &mut indexed.kind {
        *index = Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: true,
            key: Box::new(key),
            value: Box::new(Type::Number),
            readonly: false,
        });
    }
    let mut ix = package_of(
        "@acme/ix",
        vec![function(
            "@acme/ix",
            "take",
            vec![Param::new("i", reference("@acme/ix", "I"))],
            Type::Void,
        )],
    );
    ix.types.insert("I".to_string(), indexed);
    ix.types.insert(
        "S".to_string(),
        TypeSymbol {
            name: "S".to_string(),
            mangled_name: mangled("@acme/ix", "S"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::String,
                doc: None,
            },
            type_only: false,
        },
    );
    let found = infer_with(
        "import { take } from \"@acme/ix\";\ntake({ a: \"not a number\" });\n",
        vec![ix],
        &[],
    )
    .unwrap();
    assert!(found.iter().any(|(_, at)| at == "a"), "{found:?}");
}

#[test]
fn without_the_preludes_iterator_nothing_iterates() {
    // The internal file's `[Symbol.iterator]` members name the prelude's
    // `Iterator`: without it they would iterate as `any`; they are left out.
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    prelude.types.remove("Iterator");
    let found = infer_with(
        "const q: number[] = [1];\nfor (const y of q) {\n  console.log(y);\n}\n",
        vec![prelude],
        &[],
    )
    .unwrap();
    assert!(found.iter().any(|(_, at)| at == "q"), "{found:?}");
}

#[test]
fn a_read_only_collection_of_a_class_collection_is_unknown() {
    // A prelude whose `Map` is a class declares no `ReadonlyMap`; `readonly
    // Map<K, V>` is unknown, not the mutable class.
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    let map = prelude.types.get_mut("Map").unwrap();
    if let TypeKind::Interface {
        generics, methods, ..
    } = map.kind.clone()
    {
        let mut kind = plain_class(BTreeMap::new(), methods, Vec::new(), None);
        if let TypeKind::Class { generics: own, .. } = &mut kind {
            *own = generics;
        }
        map.kind = kind;
    }
    let ro = package_of(
        "@acme/ro",
        vec![function(
            "@acme/ro",
            "f",
            Vec::new(),
            Type::Readonly(Box::new(prelude_map(vec![Type::String, Type::Number]))),
        )],
    );
    let found = infer_with(
        "import { f } from \"@acme/ro\";\nf().set(\"a\", 1);\n",
        vec![prelude, ro],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Property 'set' does not exist", "set"),
        "{found:?}"
    );
}

#[test]
fn the_utility_types_are_typescripts() {
    // `docs/divergences.md` §3 (O-51, D-111): type operators and the utility
    // types built on them are allowed without a feature.
    checks(
        "type P = Partial<{ a: number }>;\nconst p: P = {};\nconst r: ReturnType<() => number> = 1;\ntype O = Omit<{ a: number; b: string }, \"a\">;\nconst o: O = { b: \"x\" };\nconst u: Uppercase<\"a\"> = \"A\";\nconst k: Pick<{ a: number; b: string }, \"a\"> = { a: 1 };\nconsole.log(p, r, o, u, k);\n",
    );
    rejects(
        "const q: Required<{ a?: number }> = {};\nconsole.log(q);\n",
        "is missing in type",
        "q",
    );
}

#[test]
fn a_callers_member_may_start_with_the_reserved_prefix() {
    // A member is the caller's own name, not one the renderer made.
    let mut dep = package_of(
        "@acme/pm",
        vec![function(
            "@acme/pm",
            "get",
            Vec::new(),
            reference("@acme/pm", "P"),
        )],
    );
    dep.types.insert(
        "P".to_string(),
        interface("@acme/pm", "P", &[("__submilli_x", Type::Number)]),
    );
    let found = infer_with(
        "import { get } from \"@acme/pm\";\nconst n: number = get().__submilli_x;\nconsole.log(n);\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn an_empty_union_is_never() {
    let dep = package_of(
        "@acme/eu",
        vec![function(
            "@acme/eu",
            "f",
            vec![Param::new("x", Type::Union(Vec::new()))],
            Type::Void,
        )],
    );
    let found = infer_with("import { f } from \"@acme/eu\";\nf(1);\n", vec![dep], &[]).unwrap();
    assert_eq!(
        found,
        [(
            "Argument of type '1' is not assignable to parameter of type 'never'.".to_string(),
            "1".to_string()
        )]
    );
}

#[test]
fn a_type_only_package_has_no_values_to_import() {
    let t = package_of(
        "@acme/t",
        vec![function("@acme/t", "secret", Vec::new(), Type::Number)],
    );
    let found = infer_with(
        "import { secret } from \"@acme/t\";\nconsole.log(secret());\n",
        Vec::new(),
        &[t],
    )
    .unwrap();
    assert!(found.iter().any(|(_, at)| at == "secret"), "{found:?}");
}

#[test]
fn deep_namespace_paths_are_charged_as_held() {
    // Five packages, each a chain of 100 one-letter namespaces holding 3,900
    // types: each type's path is 100 short names, held per place and per
    // entry. Their bytes past the budget are a limit, not gigabytes.
    let mut packages = Vec::new();
    for package_index in 0..5 {
        let package = format!("@acme/deep{package_index}");
        let mut inner = NamespaceSymbol {
            name: "n".to_string(),
            mangled_prefix: mangled(&package, "n"),
            declaration_span: Span::at(FileId(0)),
            values: BTreeMap::new(),
            types: (0..3900)
                .map(|index| {
                    let name = format!("T{index}");
                    (name.clone(), interface(&package, &name, &[]))
                })
                .collect(),
            namespaces: BTreeMap::new(),
            doc: None,
        };
        for _ in 0..99 {
            inner = NamespaceSymbol {
                name: "n".to_string(),
                mangled_prefix: mangled(&package, "n"),
                declaration_span: Span::at(FileId(0)),
                values: BTreeMap::new(),
                types: BTreeMap::new(),
                namespaces: BTreeMap::from([("n".to_string(), inner)]),
                doc: None,
            };
        }
        let mut declaration = PackageDeclaration::with_package(&package);
        declaration.namespaces.insert("n".to_string(), inner);
        packages.push(declaration);
    }
    let failure = infer_with("const n = 1;\n", packages, &[]).unwrap_err();
    assert!(
        matches!(&failure.fatal, Some(CompilerFailure::Limit { stage: CompilerStage::Infer, message, .. }) if message.contains("MiB of declaration source")),
        "{failure:?}"
    );
}

fn alias_symbol(package: &str, name: &str, generics: &[&str], ty: Type) -> TypeSymbol {
    TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Alias {
            generics: GenericParameters::unconstrained(
                generics
                    .iter()
                    .map(|generic| (*generic).to_string())
                    .collect(),
            ),
            ty,
            doc: None,
        },
        type_only: false,
    }
}

fn alias_ref(package: &str, name: &str, args: Vec<Type>) -> Type {
    Type::AliasRef {
        mangled: mangled(package, name),
        package: Package(package.to_string()),
        name: name.to_string(),
        args,
    }
}

#[test]
fn an_alias_reference_means_the_body_it_carries() {
    // `v: Id` carrying the body `string` where `@acme/a` declares
    // `type Id = number`: upstream reads the body it carries (`Type::peel`).
    let carried = |body: Type| Type::Alias {
        mangled: mangled("@acme/a", "Id"),
        package: Package("@acme/a".to_string()),
        name: "Id".to_string(),
        args: Vec::new(),
        ty: Box::new(body),
    };
    for (declared, body, accepted) in [
        (Type::Number, Type::String, false),
        (Type::String, Type::Number, true),
        (Type::Number, Type::Number, true),
    ] {
        let mut a = package_of("@acme/a", vec![constant("@acme/a", "v", carried(body))]);
        a.types.insert(
            "Id".to_string(),
            alias_symbol("@acme/a", "Id", &[], declared),
        );
        let found = infer_with(
            "import { v } from \"@acme/a\";\nconst n: number = v;\nconsole.log(n);\n",
            vec![a],
            &[],
        )
        .unwrap();
        assert_eq!(found.is_empty(), accepted, "{found:?}");
    }
}

#[test]
fn a_recursive_alias_of_a_dependency_is_itself() {
    // `type J = number | string | J[]` and its kin name themselves where
    // TypeScript defers a reference to an alias: they stay themselves, not
    // `any`.
    let j = |inner: Type| Type::union(vec![Type::Number, Type::String, inner]);
    let back = alias_ref("dep:json", "J", Vec::new());
    for body in [
        j(Type::Array(Box::new(back.clone()))),
        j(Type::tuple(vec![Type::String, back.clone()])),
        j(Type::Readonly(Box::new(Type::Array(Box::new(
            back.clone(),
        ))))),
        j(prelude_map(vec![Type::String, back.clone()])),
    ] {
        let mut dep = package_of(
            "dep:json",
            vec![function("dep:json", "read", Vec::new(), back.clone())],
        );
        dep.types
            .insert("J".to_string(), alias_symbol("dep:json", "J", &[], body));
        let found = infer_with(
            "import { read } from \"dep:json\";\nconst v = read();\nconst b: boolean = v;\nconsole.log(b);\n",
            vec![dep],
            &[],
        )
        .unwrap();
        assert!(
            has(&found, "is not assignable to type 'boolean'", "b"),
            "{found:?}"
        );
    }
    // One that reaches itself where TypeScript resolves at once is unknown.
    let mut circular = package_of(
        "dep:circ",
        vec![function(
            "dep:circ",
            "get",
            Vec::new(),
            alias_ref("dep:circ", "C", Vec::new()),
        )],
    );
    circular.types.insert(
        "C".to_string(),
        alias_symbol("dep:circ", "C", &[], alias_ref("dep:circ", "D", Vec::new())),
    );
    circular.types.insert(
        "D".to_string(),
        alias_symbol(
            "dep:circ",
            "D",
            &[],
            Type::union(vec![Type::Number, alias_ref("dep:circ", "C", Vec::new())]),
        ),
    );
    let found = infer_with(
        "import { get } from \"dep:circ\";\nconst n: number = get().foo;\n",
        vec![circular],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Property 'foo' does not exist", "foo"),
        "{found:?}"
    );
}

#[test]
fn a_bigint_text_typescript_cannot_read_widens() {
    let dep = package_of(
        "@acme/big",
        vec![constant(
            "@acme/big",
            "b",
            Type::BigIntLiteral("007".to_string()),
        )],
    );
    let found = infer_with(
        "import { b } from \"@acme/big\";\nconst s: string = b;\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert_eq!(
        found,
        [(
            "Type 'bigint' is not assignable to type 'string'.".to_string(),
            "s".to_string()
        )]
    );
}

#[test]
fn a_callers_mangled_name_is_never_the_renderers_own_placeholder() {
    // `readonly Map<string, number, boolean>` (a view of no such arity) and
    // a reference whose mangled name spells the view's placeholder key are
    // two unknown types.
    let three = vec![Type::String, Type::Number, Type::Boolean];
    let spelled = Type::InterfaceRef {
        mangled: mangled("readonly submilli:prelude", "Map"),
        package: Package::prelude(),
        name: "Map".to_string(),
        args: three.clone(),
    };
    let dep = package_of(
        "@acme/pc",
        vec![
            constant("@acme/pc", "a", spelled),
            constant(
                "@acme/pc",
                "b",
                Type::Readonly(Box::new(prelude_map(three))),
            ),
        ],
    );
    let found = infer_with(
        "import { a, b } from \"@acme/pc\";\nconst x: typeof b = a;\nconsole.log(x);\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(found.iter().any(|(_, at)| at == "x"), "{found:?}");
}

#[test]
fn an_index_key_past_the_renderers_depth_is_a_limit() {
    // The contract's own check measures an index signature's key since
    // 0.8.0 (SUB-2678); the renderer's bound stands behind it.
    let mut key = Type::String;
    for _ in 0..1100 {
        key = Type::Union(vec![key]);
    }
    let mut indexed = interface("@acme/deepkey", "I", &[]);
    if let TypeKind::Interface { index, .. } = &mut indexed.kind {
        *index = Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: true,
            key: Box::new(key),
            value: Box::new(Type::Number),
            readonly: false,
        });
    }
    let mut dep = PackageDeclaration::with_package("@acme/deepkey");
    dep.types.insert("I".to_string(), indexed);
    let failure = infer_with("const n = 1;\n", vec![dep], &[]).unwrap_err();
    assert!(
        matches!(&failure.fatal, Some(CompilerFailure::Limit { stage: CompilerStage::Infer, message, .. }) if message.contains("type nesting exceeds")),
        "{failure:?}"
    );
}

#[test]
fn a_template_typescript_rejects_relates_nothing() {
    // `` `a${unknown}` ``: TypeScript would read it as `string`.
    let template = Type::TemplateLiteral {
        parts: vec!["a".to_string(), String::new()],
        substitutions: vec![Type::Unknown],
    };
    let mut dep = PackageDeclaration::with_package("@acme/tpl");
    dep.types.insert(
        "T1".to_string(),
        alias_symbol("@acme/tpl", "T1", &[], template),
    );
    let found = infer_with(
        "import type { T1 } from \"@acme/tpl\";\nconst t: T1 = \"zzz\";\nconsole.log(t);\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(found.iter().any(|(_, at)| at == "t"), "{found:?}");
}

#[test]
fn a_recursive_alias_through_type_arguments_is_never_any() {
    // `type J = number | Box<J>`: an interface's arguments are deferred, so
    // `J` stays itself; through an alias's arguments (`Wrap<J>`) TypeScript
    // resolves at once and would make `J` `any`: an unknown type instead.
    let back = alias_ref("dep:t", "J", Vec::new());
    // `Box` and `Cell` of another package, imported by `dep:t`'s module.
    let mut boxed = interface("dep:box", "Box", &[("v", Type::TypeVar("T".to_string()))]);
    if let TypeKind::Interface { generics, .. } = &mut boxed.kind {
        generics.names.push("T".to_string());
    }
    let mut class_kind = plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None);
    if let TypeKind::Class { generics, .. } = &mut class_kind {
        generics.names.push("T".to_string());
    }
    let wrap = alias_symbol(
        "dep:t",
        "Wrap",
        &["T"],
        Type::Object {
            more_indexes: Vec::new(),
            fields: BTreeMap::from([(
                "v".to_string(),
                submilli_front_end::ObjectField::required(Type::TypeVar("T".to_string())),
            )]),
            index: None,
        },
    );
    let interface_arg = Type::InterfaceRef {
        mangled: mangled("dep:box", "Box"),
        package: Package("dep:box".to_string()),
        name: "Box".to_string(),
        args: vec![back.clone()],
    };
    let class_arg = Type::ClassRef {
        mangled: mangled("dep:box", "Cell"),
        package: Package("dep:box".to_string()),
        name: "Cell".to_string(),
        args: vec![back.clone()],
    };
    let alias_arg = alias_ref("dep:t", "Wrap", vec![back.clone()]);
    for (inner, stays) in [(interface_arg, true), (class_arg, true), (alias_arg, false)] {
        let mut dep = package_of(
            "dep:t",
            vec![function("dep:t", "read", Vec::new(), back.clone())],
        );
        let mut other = PackageDeclaration::with_package("dep:box");
        other.types.insert("Box".to_string(), boxed.clone());
        other.types.insert(
            "Cell".to_string(),
            class_symbol("dep:box", "Cell", class_kind.clone()),
        );
        dep.types.insert("Wrap".to_string(), wrap.clone());
        dep.types.insert(
            "J".to_string(),
            alias_symbol("dep:t", "J", &[], Type::union(vec![Type::Number, inner])),
        );
        let found = infer_with(
            "import { read, type J } from \"dep:t\";\nconst b: boolean = read();\nconst j: J = 5;\nconsole.log(b, j);\n",
            vec![dep, other],
            &[],
        )
        .unwrap();
        // Never `any`: `b` is rejected; `J` itself takes `5` only when it
        // stays itself.
        assert!(
            has(&found, "is not assignable to type 'boolean'.", "b"),
            "{found:?}"
        );
        assert_eq!(found.iter().any(|(_, at)| at == "j"), !stays, "{found:?}");
    }
}

#[test]
fn readonly_reads_through_aliases() {
    // `readonly Nums`, `readonly M` of `type Nums = number[]`, `type M =
    // Map<string, number>`: upstream reads `readonly` through aliases.
    let nums = Type::Array(Box::new(Type::Number));
    let carried = |name: &str, body: Type| Type::Alias {
        mangled: mangled("@acme/ro2", name),
        package: Package("@acme/ro2".to_string()),
        name: name.to_string(),
        args: Vec::new(),
        ty: Box::new(body),
    };
    let readonly = |ty: Type| Type::Readonly(Box::new(ty));
    let mut dep = package_of(
        "@acme/ro2",
        vec![
            constant("@acme/ro2", "xs", readonly(carried("Nums", nums.clone()))),
            constant(
                "@acme/ro2",
                "ys",
                readonly(alias_ref("@acme/ro2", "Nums", Vec::new())),
            ),
            constant(
                "@acme/ro2",
                "ms",
                readonly(carried("M", prelude_map(vec![Type::String, Type::Number]))),
            ),
        ],
    );
    dep.types.insert(
        "Nums".to_string(),
        alias_symbol("@acme/ro2", "Nums", &[], nums),
    );
    dep.types.insert(
        "M".to_string(),
        alias_symbol(
            "@acme/ro2",
            "M",
            &[],
            prelude_map(vec![Type::String, Type::Number]),
        ),
    );
    let found = infer_with(
        "import { xs, ys, ms } from \"@acme/ro2\";\nxs.push(1);\nys.push(2);\nms.set(\"a\", 1);\nxs[0] = 4;\n",
        vec![dep],
        &[],
    )
    .unwrap();
    for at in ["push", "set", "xs[0]"] {
        assert!(
            found.iter().any(|(_, spanned)| spanned == at),
            "{at}: {found:?}"
        );
    }
    assert!(found.len() >= 4, "{found:?}");
}

#[test]
fn a_circular_twin_of_a_shared_mangled_name_is_malformed() {
    // `dep:b`'s own `C` (a's mangled name) is `string | C`, circular where
    // TypeScript resolves at once; `dep:a`'s `C` is `number`: two
    // declarations of one name (INT-133, I-081).
    let shared = alias_ref("dep:a", "C", Vec::new());
    let mut a = PackageDeclaration::with_package("dep:a");
    a.types.insert(
        "C".to_string(),
        alias_symbol("dep:a", "C", &[], Type::Number),
    );
    let mut b = package_of(
        "dep:b",
        vec![function("dep:b", "get", Vec::new(), shared.clone())],
    );
    let mut twin = alias_symbol("dep:b", "C", &[], Type::union(vec![Type::String, shared]));
    twin.mangled_name = mangled("dep:a", "C");
    b.types.insert("C".to_string(), twin);
    let found = infer_with(
        "import { get } from \"dep:b\";\nconst b: boolean = get();\nconsole.log(b);\n",
        vec![a, b],
        &[],
    );
    assert_eq!(
        found,
        Err(malformed(
            "the type `C` of `dep:a` and the type `C` of `dep:b` are two declarations of one mangled name, `dep:a#C`"
        ))
    );
}

#[test]
fn a_large_generic_alias_reference_is_compared_not_built() {
    // `type A<T> = [T, ... T]` of 2,000 elements carried with a 2,000-element
    // argument and another body: the comparison stops at the first
    // difference instead of building 4 million types.
    let elements: Vec<Type> = (0..2000).map(|_| Type::TypeVar("T".to_string())).collect();
    let argument = Type::tuple((0..2000).map(|_| Type::Number).collect());
    let mut dep = package_of(
        "@acme/big2",
        vec![constant(
            "@acme/big2",
            "v",
            Type::Alias {
                mangled: mangled("@acme/big2", "A"),
                package: Package("@acme/big2".to_string()),
                name: "A".to_string(),
                args: vec![argument],
                ty: Box::new(Type::Unknown),
            },
        )],
    );
    dep.types.insert(
        "A".to_string(),
        alias_symbol("@acme/big2", "A", &["T"], Type::tuple(elements)),
    );
    let found = infer_with(
        "import { v } from \"@acme/big2\";\nconst n: number = v;\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Type 'unknown' is not assignable", "n"),
        "{found:?}"
    );
}

#[test]
fn a_template_of_an_unknown_enum_or_unbound_variable_relates_nothing() {
    let enum_ref = Type::StringEnum {
        mangled: mangled("@acme/absent", "Color"),
        package: Package("@acme/absent".to_string()),
        name: "Color".to_string(),
        member: None,
    };
    let template = |substitution: Type| Type::TemplateLiteral {
        parts: vec!["id-".to_string(), String::new()],
        substitutions: vec![substitution],
    };
    let dep = package_of(
        "@acme/tpl2",
        vec![
            function(
                "@acme/tpl2",
                "take",
                vec![Param::new("x", template(enum_ref))],
                Type::Void,
            ),
            function(
                "@acme/tpl2",
                "take2",
                vec![Param::new("x", template(Type::TypeVar("Q".to_string())))],
                Type::Void,
            ),
        ],
    );
    let found = infer_with(
        "import { take, take2 } from \"@acme/tpl2\";\ntake(\"anything\");\ntake2(\"anything\");\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn readonly_of_alias_references_is_never_copied() {
    // `B_i = [readonly B_(i+1), x4]` over 20 levels: a copy of each body per
    // `readonly` reference would take 4^20 steps; a reference that carries
    // no body is an unknown type instead, once.
    let mut dep = package_of(
        "@acme/ro3",
        vec![constant(
            "@acme/ro3",
            "b",
            alias_ref("@acme/ro3", "B0", Vec::new()),
        )],
    );
    for level in 0..20 {
        let next = Type::Readonly(Box::new(alias_ref(
            "@acme/ro3",
            &format!("B{}", level + 1),
            Vec::new(),
        )));
        dep.types.insert(
            format!("B{level}"),
            alias_symbol(
                "@acme/ro3",
                &format!("B{level}"),
                &[],
                Type::tuple(vec![next.clone(), next.clone(), next.clone(), next]),
            ),
        );
    }
    dep.types.insert(
        "B20".to_string(),
        alias_symbol("@acme/ro3", "B20", &[], Type::tuple(vec![Type::String])),
    );
    let found = infer_with(
        "import { b } from \"@acme/ro3\";\nconst n: number = b;\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(found.iter().any(|(_, at)| at == "n"), "{found:?}");
}

#[test]
fn a_callers_prelude_value_named_as_the_checkers_own_is_left_out() {
    // D-117: `Symbol` is the pin's iteration protocol; a prelude value of
    // that name would capture it and stop every array iterating.
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    prelude.values.insert(
        "Symbol".to_string(),
        constant(
            "submilli:prelude",
            "Symbol",
            prelude_map(vec![Type::String, Type::String]),
        ),
    );
    let found = infer_with(
        "const a: number[] = [1];\nfor (const v of a) {\n  const s: string = v;\n  console.log(s);\n}\n",
        vec![prelude],
        &[],
    )
    .unwrap();
    assert_eq!(
        found,
        [(
            "Type 'number' is not assignable to type 'string'.".to_string(),
            "s".to_string()
        )]
    );
}

#[test]
fn a_static_member_names_its_modules_type_past_the_class_parameter() {
    // `class C<T> { static make(): T }` where `T` is the module's interface:
    // TypeScript would read `T` as the class's parameter (TS2302) and `any`.
    let mut kind = plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None);
    if let TypeKind::Class {
        generics, statics, ..
    } = &mut kind
    {
        generics.names.push("T".to_string());
        statics.insert(
            "make".to_string(),
            MethodSig {
                abstract_member: false,
                private_name: false,
                overloads: Vec::new(),
                optional: false,
                generics: GenericParameters::default(),
                params: Vec::new(),
                ret: reference("acme", "T"),
                predicate: None,
                inherited_from: None,
                reads_this: false,
                doc: None,
            },
        );
    }
    let mut acme = PackageDeclaration::with_package("acme");
    acme.types.insert(
        "T".to_string(),
        interface("acme", "T", &[("x", Type::Number)]),
    );
    acme.types
        .insert("C".to_string(), class_symbol("acme", "C", kind));
    let found = infer_with(
        "import { C } from \"acme\";\nconst v: string = C.make();\n",
        vec![acme],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "Type 'T' is not assignable to type 'string'.", "v"),
        "{found:?}"
    );
}

#[test]
fn a_type_only_packages_classes_and_enums_are_no_values() {
    let mut t = PackageDeclaration::with_package("@acme/t2");
    t.types.insert(
        "Secret".to_string(),
        class_symbol(
            "@acme/t2",
            "Secret",
            plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None),
        ),
    );
    t.types.insert(
        "Mode".to_string(),
        TypeSymbol {
            name: "Mode".to_string(),
            mangled_name: mangled("@acme/t2", "Mode"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::NumberEnum {
                variants: vec![("A".to_string(), 1.0)].into_iter().collect(),
                doc: None,
            },
            type_only: false,
        },
    );
    let found = infer_with(
        "import { Secret, Mode } from \"@acme/t2\";\nconst s = new Secret();\nconst m: number = Mode.A;\nconsole.log(s, m);\n",
        Vec::new(),
        &[t],
    )
    .unwrap();
    assert!(
        found.iter().any(|(_, at)| at == "Secret") && found.iter().any(|(_, at)| at == "Mode"),
        "{found:?}"
    );
}

#[test]
fn a_generic_alias_in_a_template_is_its_body() {
    let carried = Type::Alias {
        mangled: mangled("@acme/id", "Id"),
        package: Package("@acme/id".to_string()),
        name: "Id".to_string(),
        args: vec![Type::String],
        ty: Box::new(Type::String),
    };
    let mut dep = package_of(
        "@acme/id",
        vec![function(
            "@acme/id",
            "f",
            vec![Param::new(
                "v",
                Type::TemplateLiteral {
                    parts: vec!["a".to_string(), String::new()],
                    substitutions: vec![carried],
                },
            )],
            Type::Void,
        )],
    );
    dep.types.insert(
        "Id".to_string(),
        alias_symbol("@acme/id", "Id", &["T"], Type::TypeVar("T".to_string())),
    );
    let found = infer_with(
        "import { f } from \"@acme/id\";\nconst y: `a${string}` = \"ab\";\nf(y);\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn a_template_keeps_the_operators_that_stay_generic() {
    // TypeScript keeps a generic type in a template until it is resolved
    // (`getTemplateLiteralType`): each alias of `T` over `x${…}`, of the
    // substitution given, and the script's use of it at an argument.
    let var = |name: &str| Type::TypeVar(name.to_string());
    let conditional = Type::Conditional {
        check: Box::new(var("T")),
        extends: Box::new(Type::String),
        infers: Vec::new(),
        infer_constraints: Vec::new(),
        true_ty: Box::new(var("T")),
        false_ty: Box::new(Type::StringLiteral("none".to_string())),
    };
    let template = |substitution: Type| Type::TemplateLiteral {
        parts: vec!["x".to_string(), String::new()],
        substitutions: vec![substitution],
    };
    let mut dep = PackageDeclaration::with_package("@acme/ops");
    let access = Type::indexed_access(var("T"), Type::StringLiteral("k".to_string()));
    let keys = Type::intersection(vec![Type::KeyOf(Box::new(var("T"))), Type::String]);
    for (name, body) in [
        ("Keys", template(keys)),
        ("Read", template(access)),
        ("Picked", template(conditional.clone())),
        ("Or", conditional),
        (
            "Named",
            template(alias_ref("@acme/ops", "Or", vec![var("T")])),
        ),
        // A utility type of the prelude is TypeScript's own text.
        (
            "Cut",
            template(alias_ref(
                "submilli:prelude",
                "Exclude",
                vec![var("T"), Type::String],
            )),
        ),
        (
            "Mapped",
            template(alias_ref("submilli:prelude", "Partial", vec![var("T")])),
        ),
        // An object is none, in an intersection too.
        (
            "Objects",
            template(Type::intersection(vec![
                Type::Unknown,
                Type::Array(Box::new(var("T"))),
            ])),
        ),
    ] {
        dep.types.insert(
            name.to_string(),
            alias_symbol("@acme/ops", name, &["T"], body),
        );
    }
    let found = |uses: &str| {
        infer_with(
            &format!(
                "import type {{ Keys, Read, Picked, Named, Cut, Mapped, Objects }} from \"@acme/ops\";\n{uses}\n"
            ),
            vec![dep.clone()],
            &[],
        )
        .unwrap()
    };
    assert_eq!(
        found(
            "const a: Keys<{ z: 1 }> = \"xz\";\nconst b: Read<{ k: \"q\" }> = \"xq\";\n\
             const c: Picked<1> = \"xnone\";\nconst d: Named<\"q\"> = \"xq\";\n\
             const e: Cut<1 | \"a\"> = \"x1\";"
        ),
        []
    );
    assert_eq!(
        found(
            "const a: Keys<{ z: 1 }> = \"xk\";\nconst b: Read<{ k: \"q\" }> = \"x\";\n\
             const c: Picked<1> = \"x1\";\nconst d: Named<\"q\"> = \"xnone\";\n\
             const e: Cut<1 | \"a\"> = \"xa\";"
        )
        .len(),
        5
    );
    assert!(!found("const f: Objects<string> = \"x\";").is_empty());
    assert!(!found("const g: Mapped<string> = \"x\";").is_empty());
}

#[test]
fn a_prelude_type_of_an_encoded_key_is_hidden_not_unknown() {
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    let mut config = interface("submilli:prelude", "my-type", &[("x", Type::Number)]);
    config.mangled_name = submilli_front_end::mangle::prelude("my-type");
    prelude.types.insert("my-type".to_string(), config);
    prelude.values.insert(
        "cfg".to_string(),
        constant(
            "submilli:prelude",
            "cfg",
            Type::InterfaceRef {
                mangled: submilli_front_end::mangle::prelude("my-type"),
                package: Package::prelude(),
                name: "my-type".to_string(),
                args: Vec::new(),
            },
        ),
    );
    let found = infer_with(
        "const n: number = cfg.x;\nconsole.log(n);\n",
        vec![prelude],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn a_value_keyed_default_is_no_default_export() {
    let acme = package_of(
        "acme2",
        vec![function("acme2", "default", Vec::new(), Type::Number)],
    );
    let found = infer_with(
        "import d from \"acme2\";\nconst n: number = d();\nconsole.log(n);\n",
        vec![acme],
        &[],
    )
    .unwrap();
    assert!(!found.is_empty(), "{found:?}");
}

#[test]
fn a_parameter_does_not_capture_typeof_its_modules_enum() {
    // `get(E: number): E["my-key"]` in `E`'s module: `(typeof E)["my-key"]`
    // would read the parameter `E`.
    let mut dep = package_of(
        "@acme/e2",
        vec![function(
            "@acme/e2",
            "get",
            vec![Param::new("E", Type::Number)],
            Type::StringEnum {
                mangled: mangled("@acme/e2", "E"),
                package: Package("@acme/e2".to_string()),
                name: "E".to_string(),
                member: Some(submilli_front_end::types::EnumMember::new(
                    "my-key",
                    "v1".to_string(),
                    2,
                )),
            },
        )],
    );
    dep.types.insert(
        "E".to_string(),
        TypeSymbol {
            name: "E".to_string(),
            mangled_name: mangled("@acme/e2", "E"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::StringEnum {
                variants: vec![
                    ("my-key".to_string(), "v1".to_string()),
                    ("Ok".to_string(), "v2".to_string()),
                ]
                .into_iter()
                .collect(),
                doc: None,
            },
            type_only: false,
        },
    );
    let found = infer_with(
        "import { get } from \"@acme/e2\";\nconst n: number = get(1);\n",
        vec![dep],
        &[],
    )
    .unwrap();
    assert!(
        has(&found, "is not assignable to type 'number'.", "n"),
        "{found:?}"
    );
}

/// What `source` reports against the runtime's prelude after `change`.
fn with_changed_prelude(
    source: &str,
    change: impl FnOnce(&mut PackageDeclaration),
) -> Vec<(String, String)> {
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    change(&mut prelude);
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    let packages = [&prelude];
    let (_, diagnostics) =
        submilli_tsc::typechecker::infer::infer(source, "main", &tree, &packages);
    messages(source, &diagnostics)
}

/// A change of the prelude.
type PreludeChange = fn(&mut PackageDeclaration);

/// The prelude's interface `name`, for a change of its members.
fn interface_mut<'a>(
    prelude: &'a mut PackageDeclaration,
    name: &str,
) -> (
    &'a mut GenericParameters,
    &'a mut BTreeMap<String, MethodSig>,
    &'a mut Dispatch,
) {
    match prelude.types.get_mut(name).map(|symbol| &mut symbol.kind) {
        Some(TypeKind::Interface {
            generics,
            methods,
            dispatch,
            ..
        }) => (generics, methods, dispatch),
        other => panic!("the prelude's {name} is {other:?}"),
    }
}

/// The methods of the prelude's interface or class `name` (`Map` is a
/// class since SUB-489), for a change of them.
fn methods_mut<'a>(
    prelude: &'a mut PackageDeclaration,
    name: &str,
) -> &'a mut BTreeMap<String, MethodSig> {
    match prelude.types.get_mut(name).map(|symbol| &mut symbol.kind) {
        Some(TypeKind::Interface { methods, .. } | TypeKind::Class { methods, .. }) => methods,
        other => panic!("the prelude's {name} is {other:?}"),
    }
}

#[test]
fn a_built_in_iterates_only_by_the_protocol_the_prelude_declares() {
    // The internal file gives `Array` and the collections their iteration
    // by `Iterator<U>` where the prelude declares it as the protocol
    // upstream iterates by (`classify_for_of_source`). Each clause, changed
    // alone, leaves the receiver not iterable (a rejection, where a
    // reference that did not resolve would iterate as `any`).
    let arrays = "for (const x of [1]) { console.log(x); }\n";
    let maps = "function f(m: Map<string, number>): void { for (const [k, v] of m) { console.log(k, v); } }\n";
    assert_eq!(with_changed_prelude(arrays, |_| {}), []);
    assert_eq!(with_changed_prelude(maps, |_| {}), []);
    // `Iterator` of two type parameters is no protocol: nothing iterates.
    for source in [arrays, maps] {
        let found = with_changed_prelude(source, |prelude| {
            interface_mut(prelude, "Iterator")
                .0
                .names
                .push("U".to_string());
        });
        assert!(
            found
                .iter()
                .any(|(message, _)| message.contains("[Symbol.iterator]()")),
            "{source}: {found:?}"
        );
    }
    // (`Map` is a class since SUB-489, of no dispatch; `String` an
    // interface of direct dispatch.)
    let strings = "for (const c of \"ab\") { console.log(c); }\n";
    assert_eq!(with_changed_prelude(strings, |_| {}), []);
    let changes: [(&str, &str, PreludeChange); 3] = [
        ("an `iterator` with a parameter", maps, |prelude| {
            if let Some(sig) = methods_mut(prelude, "Map").get_mut("iterator") {
                sig.params.push(Param::new("x", Type::Number));
            }
        }),
        ("a generic `iterator`", maps, |prelude| {
            if let Some(sig) = methods_mut(prelude, "Map").get_mut("iterator") {
                sig.generics.names.push("Z".to_string());
            }
        }),
        ("an `Iterator` of two arguments", maps, |prelude| {
            if let Some(sig) = methods_mut(prelude, "Map").get_mut("iterator")
                && let Type::InterfaceRef { args, .. } = &mut sig.ret
            {
                args.push(Type::Number);
            }
        }),
    ];
    for (what, source, change) in changes {
        let found = with_changed_prelude(source, change);
        assert!(
            found
                .iter()
                .any(|(message, _)| message.contains("[Symbol.iterator]()")),
            "{what}: {found:?}"
        );
    }
    // An interface of vtable dispatch has no internal `[Symbol.iterator]`:
    // its `iterator()` iterates it by row `named-iterator-protocol` (O-95,
    // PRF-012) in `submilli` mode, upstream's structural protocol.
    let found = with_changed_prelude(strings, |prelude| {
        *interface_mut(prelude, "String").2 = Dispatch::VTable;
    });
    assert_eq!(found, []);
}

// ---- the prelude and contract at `88625380` (INT-012) -----------------

#[test]
fn the_utility_types_are_typescripts_in_place_of_the_preludes_aliases() {
    // The prelude declares them as aliases applying themselves, which
    // upstream evaluates in Rust; TypeScript's text stands in their place
    // (D-111, D-127), under the prelude's names.
    checks(
        r#"type Point = { x: number; y: string };
const partial: Partial<Point> = {};
const required: Required<Partial<Point>> = { x: 1, y: "a" };
const frozen: Readonly<Point> = { x: 1, y: "a" };
const picked: Pick<Point, "x"> = { x: 1 };
const omitted: Omit<Point, "x"> = { y: "a" };
const excluded: Exclude<"a" | "b", "a"> = "b";
const extracted: Extract<"a" | "b", "a"> = "a";
const present: NonNullable<string | undefined> = "a";
const params: Parameters<(a: number, b: string) => void> = [1, "a"];
const returned: ReturnType<() => boolean> = true;
const upper: Uppercase<"ab"> = "AB";
const lower: Lowercase<"AB"> = "ab";
const capital: Capitalize<"ab"> = "Ab";
const small: Uncapitalize<"AB"> = "aB";
function keep<T>(value: NoInfer<T>, fallback: T): Partial<T> { return value ?? fallback; }
console.log(partial, required, frozen, picked, omitted, excluded, extracted, present, params, returned, upper, lower, capital, small, keep(1, 2));
"#,
    );
    // A caller's declaration names the prelude's: an application over a
    // type parameter (`AliasRef`) and a concrete one, labelled (`Alias`).
    let prelude_utility = |name: &str, args: Vec<Type>| Type::AliasRef {
        mangled: submilli_front_end::mangle::prelude(name),
        package: Package::prelude(),
        name: name.to_string(),
        args,
    };
    let point = Type::Object {
        more_indexes: Vec::new(),
        fields: BTreeMap::from([
            (
                "x".to_string(),
                submilli_front_end::ObjectField::required(Type::Number),
            ),
            (
                "y".to_string(),
                submilli_front_end::ObjectField::required(Type::String),
            ),
        ]),
        index: None,
    };
    let loosen = generic_function(
        "@acme/util",
        "loosen",
        &["T"],
        vec![Param::new("value", Type::TypeVar("T".to_string()))],
        prelude_utility("Partial", vec![Type::TypeVar("T".to_string())]),
    );
    let picked = Type::Alias {
        mangled: submilli_front_end::mangle::prelude("Pick"),
        package: Package::prelude(),
        name: "Pick".to_string(),
        args: vec![point, Type::StringLiteral("x".to_string())],
        ty: Box::new(Type::Object {
            more_indexes: Vec::new(),
            fields: BTreeMap::from([(
                "x".to_string(),
                submilli_front_end::ObjectField::required(Type::Number),
            )]),
            index: None,
        }),
    };
    let found = infer_with(
        "import { loosen, picked } from \"@acme/util\";\nconst p: { x?: number } = loosen({ x: 1 });\nconst q: { x: number } = picked;\nconst r: {} = loosen(1);\nconsole.log(p, q, r);\n",
        vec![package_of(
            "@acme/util",
            vec![loosen, constant("@acme/util", "picked", picked)],
        )],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
    // Their bounds are TypeScript's (`Pick`'s keys of `T`).
    rejects(
        "type Point = { x: number };\nconst p: Pick<Point, \"z\"> = { x: 1 };\nconsole.log(p);\n",
        "Type '\"z\"' does not satisfy the constraint '\"x\"'.",
        "\"z\"",
    );
    rejects(
        "const u: Uppercase<\"ab\"> = \"ab\";\nconsole.log(u);\n",
        "Type '\"ab\"' is not assignable to type '\"AB\"'.",
        "u",
    );
}

#[test]
fn a_bound_of_a_callers_declaration_is_its_extends_clause() {
    // `pick<T, K extends keyof T>(object: T, key: K): T[K]`, a class
    // `Box<T extends string>` and an alias `Keys<T extends object> = keyof T`:
    // the bounds of `GenericParameters`, and upstream's `KeyOf` and
    // `IndexedAccess` in a signature.
    let t = || Type::TypeVar("T".to_string());
    let k = || Type::TypeVar("K".to_string());
    let mut pick = generic_function(
        "@acme/bounds",
        "pick",
        &["T", "K"],
        vec![Param::new("object", t()), Param::new("key", k())],
        Type::indexed_access(t(), k()),
    );
    if let ValueKind::Function { generics, .. } = &mut pick.kind {
        generics
            .constraints
            .insert("K".to_string(), Type::KeyOf(Box::new(t())));
    }
    let mut declaration = package_of("@acme/bounds", vec![pick]);
    let mut box_kind = plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None);
    if let TypeKind::Class { generics, .. } = &mut box_kind {
        generics.names.push("T".to_string());
        generics.constraints.insert("T".to_string(), Type::String);
    }
    declaration.types.insert(
        "Box".to_string(),
        class_symbol("@acme/bounds", "Box", box_kind),
    );
    declaration.types.insert(
        "Keys".to_string(),
        TypeSymbol {
            name: "Keys".to_string(),
            mangled_name: mangled("@acme/bounds", "Keys"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters {
                    names: vec!["T".to_string()],
                    constraints: Box::new([("T".to_string(), Type::NonPrimitive)].into()),
                    defaults: Box::default(),
                },
                ty: Type::KeyOf(Box::new(t())),
                doc: None,
            },
            type_only: false,
        },
    );
    let found = infer_with(
        "import { pick, Box, Keys } from \"@acme/bounds\";\nconst n: number = pick({ a: 1, b: \"x\" }, \"a\");\nconst s: string = pick({ a: 1, b: \"x\" }, \"b\");\nconst box: Box<\"a\"> = new Box();\nconst key: Keys<{ a: number }> = \"a\";\nconsole.log(n, s, box, key);\n",
        vec![declaration.clone()],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
    let found = infer_with(
        "import { pick, Box, Keys } from \"@acme/bounds\";\nconst n = pick({ a: 1 }, \"z\");\nconst box: Box<number> = new Box();\ntype K = Keys<number>;\nconsole.log(n, box);\n",
        vec![declaration],
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "Argument of type '\"z\"' is not assignable to parameter of type '\"a\"'.",
            "\"z\""
        ),
        "{found:?}"
    );
    assert!(
        has(
            &found,
            "Type 'number' does not satisfy the constraint 'string'.",
            "number"
        ),
        "{found:?}"
    );
    assert!(
        has(
            &found,
            "Type 'number' does not satisfy the constraint 'object'.",
            "number"
        ),
        "{found:?}"
    );
}

#[test]
fn missing_value_error_is_the_preludes_error_class() {
    // Upstream's run time throws it for a read of a missing element or key
    // (row `missing-value`); a program may catch and construct it.
    checks(
        r#"function read(xs: number[]): number {
    try {
        return xs[5];
    } catch (error) {
        if (error instanceof MissingValueError) {
            const message: string = error.message;
            console.log(message);
        }
        return 0;
    }
}
const made: Error = new MissingValueError("gone");
console.log(read([1]), made.name);
"#,
    );
}

#[test]
fn temporals_to_string_takes_typescripts_options() {
    // Since `submilli-engine` 0.6.10 (SUB-2952, SUB-2603, INT-617), each class
    // with the options that TypeScript's `lib.esnext.temporal` gives it.
    checks(
        r#"const date = Temporal.PlainDate.from("2026-11-09");
const time = Temporal.PlainTime.from("09:30");
const at = Temporal.Instant.from("2026-11-09T09:30:00Z");
const zoned = at.toZonedDateTimeISO("UTC");
const dates: Temporal.PlainDateToStringOptions = { calendarName: "always" };
const texts: string[] = [
  date.toString(dates),
  time.toString({ fractionalSecondDigits: 3, roundingMode: "ceil" }),
  date.toPlainDateTime(time).toString({ smallestUnit: "minute", calendarName: "never" }),
  date.toPlainYearMonth().toString({ calendarName: "critical" }),
  date.toPlainMonthDay().toString({ calendarName: "auto" }),
  at.toString({ timeZone: "UTC", fractionalSecondDigits: "auto" }),
  zoned.toString({ offset: "never", timeZoneName: "critical" }),
];
console.log(texts.join());
"#,
    );
    rejects(
        "const s = Temporal.PlainDate.from(\"2026-11-09\").toString({ calendarName: \"no\" });\n",
        "is not assignable to type",
        "calendarName",
    );
    rejects(
        "const s = Temporal.PlainDate.from(\"2026-11-09\").toString({ smallestUnit: \"minute\" });\n",
        "Object literal may only specify known properties",
        "smallestUnit",
    );
    rejects(
        "const s = Temporal.PlainTime.from(\"09:30\").toString({ fractionalSecondDigits: 10 });\n",
        "is not assignable to type",
        "fractionalSecondDigits",
    );
}

#[test]
fn temporal_takes_like_bags_with_an_overflow_option() {
    // f8d3e19a (SUB-2133): `from`, `compare` and `equals` take a fields
    // bag, and `from` an overflow option.
    checks(
        r#"const date = Temporal.PlainDate.from({ year: 2026, month: 11, day: 9 }, { overflow: "reject" });
const order: number = Temporal.PlainDate.compare(date, { year: 2026, month: 1, day: 1 });
const same: boolean = date.equals({ year: 2026, month: 11, day: 9 });
const time = Temporal.PlainTime.from({ hour: 9, minute: 30 });
console.log(order, same, time.toString());
"#,
    );
    rejects(
        "const date = Temporal.PlainDate.from({ year: 2026, month: 11 });\nconsole.log(date);\n",
        "Argument of type '{ year: number; month: number; }' is not assignable to parameter of type",
        "{ year: 2026, month: 11 }",
    );
}

#[test]
fn reg_exp_is_callable_without_new() {
    // 1b4bb4bc (SUB-2140): `RegExpConstructor` has a call signature.
    checks(
        "const r = RegExp(\"a+\", \"g\");\nconst again = RegExp(r);\nconst hit: boolean = r.test(\"aa\") && again.test(\"a\");\nconsole.log(hit);\n",
    );
    rejects(
        "const r = RegExp(1);\nconsole.log(r);\n",
        "Argument of type 'number' is not assignable to parameter of type 'string | RegExp'.",
        "1",
    );
}

#[test]
fn a_match_group_reads_as_a_string() {
    // SUB-2148 (`numeric_key_element`, `index_read_may_miss`; D-098): an
    // index read of a match array is `string`, a group that did not take
    // part a missing value. Its elements are TypeScript's `string` (D-174).
    checks(
        r#"const match = "a1".match(/(\d)(x)?/);
if (match !== null) {
    const whole: string = match[0];
    const digit: string = match[1];
    const optional: string = match[2] ?? "none";
    const index: string = match[Number("1")];
    for (const group of match) { const g: string | undefined = group; console.log(g); }
    console.log(whole, digit, optional, index, [...match].length);
}
const exec = /(\d)/.exec("a1");
if (exec !== null) { const digit: string = exec[1]; console.log(digit); }
"#,
    );
}

#[test]
fn keyof_and_an_indexed_access_bind_as_typescript_reads_them() {
    // `keys<T extends object>(o: T): (keyof T)[]` and
    // `values<T extends { a: number }, U extends { a: number }, K extends "a">
    // (first: T, second: U, key: K): (T | U)[K][]`: `keyof T[]` would be the
    // keys of an array, and `T | U[K]` a union with `T`.
    let t = || Type::TypeVar("T".to_string());
    let u = || Type::TypeVar("U".to_string());
    let k = || Type::TypeVar("K".to_string());
    let mut keys = generic_function(
        "@acme/ops",
        "keys",
        &["T"],
        vec![Param::new("object", t())],
        Type::Array(Box::new(Type::KeyOf(Box::new(t())))),
    );
    if let ValueKind::Function { generics, .. } = &mut keys.kind {
        generics
            .constraints
            .insert("T".to_string(), Type::NonPrimitive);
    }
    let with_a = || Type::Object {
        more_indexes: Vec::new(),
        fields: BTreeMap::from([(
            "a".to_string(),
            submilli_front_end::ObjectField::required(Type::Number),
        )]),
        index: None,
    };
    let mut values = generic_function(
        "@acme/ops",
        "values",
        &["T", "U", "K"],
        vec![
            Param::new("first", t()),
            Param::new("second", u()),
            Param::new("key", k()),
        ],
        Type::Array(Box::new(Type::indexed_access(
            Type::Union(vec![t(), u()]),
            k(),
        ))),
    );
    if let ValueKind::Function { generics, .. } = &mut values.kind {
        *generics.constraints = [
            ("T".to_string(), with_a()),
            ("U".to_string(), with_a()),
            ("K".to_string(), Type::StringLiteral("a".to_string())),
        ]
        .into();
    }
    let declaration = package_of("@acme/ops", vec![keys, values]);
    let found = infer_with(
        "import { keys, values } from \"@acme/ops\";\nconst ks: \"a\"[] = keys({ a: 1 });\nconst vs: number[] = values({ a: 1 }, { a: 2 }, \"a\");\nconsole.log(ks, vs);\n",
        vec![declaration],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn an_alias_reaching_itself_through_keyof_or_an_index_is_unknown() {
    // TypeScript resolves `keyof X` and `X[K]` at once, so each of these is
    // circular, which it would read as `any`; the renderer writes an unknown
    // type instead.
    let back = || alias_ref("dep:loop", "L", Vec::new());
    let package = |body: Type| {
        let mut dep = package_of(
            "dep:loop",
            vec![function("dep:loop", "get", Vec::new(), back())],
        );
        dep.types
            .insert("L".to_string(), alias_symbol("dep:loop", "L", &[], body));
        dep
    };
    for body in [
        Type::KeyOf(Box::new(back())),
        Type::indexed_access(back(), Type::StringLiteral("a".to_string())),
        Type::indexed_access(
            Type::Object {
                more_indexes: Vec::new(),
                fields: BTreeMap::new(),
                index: None,
            },
            back(),
        ),
    ] {
        let found = infer_with(
            "import { get } from \"dep:loop\";\nconst n: number = get();\nconsole.log(n);\n",
            vec![package(body.clone())],
            &[],
        )
        .unwrap();
        assert!(
            has(&found, "is not assignable to type 'number'", "n"),
            "{body:?}: {found:?}"
        );
    }
    // `(keyof X)[]`, whose element may name an alias (`mayResolveTypeAlias`
    // of a type operator), is deferred (`isDeferredTypeReferenceNode`): an
    // array, of the keys of an array.
    let found = infer_with(
        "import { get } from \"dep:loop\";\nconst n: number = get().length;\nconsole.log(n);\n",
        vec![package(Type::Array(Box::new(Type::KeyOf(
            Box::new(back()),
        ))))],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn only_the_preludes_utility_identity_of_typescripts_arity_is_typescripts_text() {
    // Each clause of `is_utility_alias`, one at a time; the prelude's own
    // utility alias otherwise stands, an application of itself, which is
    // circular for TypeScript: an unknown type.
    let source = "const p: Partial<{ a: number }> = {};\nconsole.log(p);\n";
    assert_eq!(with_changed_prelude(source, |_| {}), []);
    // Another arity than TypeScript's text declares.
    let found = with_changed_prelude(
        "const p: Partial<{ a: number }, 1> = {};\nconsole.log(p);\n",
        |prelude| {
            if let Some(TypeKind::Alias { generics, .. }) = prelude
                .types
                .get_mut("Partial")
                .map(|symbol| &mut symbol.kind)
            {
                generics.names.push("U".to_string());
            }
        },
    );
    assert!(
        has(&found, "is not assignable to type", "p"),
        "the prelude's own alias of two parameters: {found:?}"
    );
    // Another identity: upstream evaluates the name only as its
    // `submilli:prelude#Partial`; this one's body is the meaning.
    let found = with_changed_prelude(
        "const p: Partial<number> = { a: 1 };\nconsole.log(p);\n",
        |prelude| {
            if let Some(symbol) = prelude.types.get_mut("Partial") {
                symbol.mangled_name = submilli_front_end::mangle::prelude("MyPartial");
                if let TypeKind::Alias { ty, .. } = &mut symbol.kind {
                    *ty = Type::Object {
                        more_indexes: Vec::new(),
                        fields: BTreeMap::from([(
                            "a".to_string(),
                            submilli_front_end::ObjectField::required(Type::Number),
                        )]),
                        index: None,
                    };
                }
            }
        },
    );
    assert_eq!(found, [], "the prelude's own body");
    // Another key than the utility's name: in scope by its key, as the
    // prelude's own alias; TypeScript's `Partial` is the internal file's.
    let found = with_changed_prelude(
        "const p: Partial<{ a: number }> = {};\nconst q: Halves<{ a: number }> = {};\nconsole.log(p, q);\n",
        |prelude| {
            if let Some(symbol) = prelude.types.remove("Partial") {
                prelude.types.insert("Halves".to_string(), symbol);
            }
        },
    );
    // Beside the error, never instead of it, the lowering's of the type
    // the declaration names, which no error covers (INT-026).
    assert!(
        has(&found, "is not assignable to type", "q")
            && has(&found, "cannot be compiled", "Halves<{ a: number }>")
            && found.len() == 2,
        "the prelude's own alias under its key: {found:?}"
    );
}

#[test]
fn keyof_a_union_is_wrapped() {
    // `common<T, U>(first: T, second: U): (keyof (T | U))[]`: the keys both
    // have; `keyof T | U` would be `T`'s keys or `U`.
    let t = || Type::TypeVar("T".to_string());
    let u = || Type::TypeVar("U".to_string());
    let common = generic_function(
        "@acme/ops",
        "common",
        &["T", "U"],
        vec![Param::new("first", t()), Param::new("second", u())],
        Type::Array(Box::new(Type::KeyOf(Box::new(Type::Union(vec![t(), u()]))))),
    );
    let found = infer_with(
        "import { common } from \"@acme/ops\";\nconst ks: \"a\"[] = common({ a: 1, b: 2 }, { a: 1, c: 3 });\nconsole.log(ks);\n",
        vec![package_of("@acme/ops", vec![common])],
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}

#[test]
fn a_read_only_view_has_its_collections_bounds() {
    // A view is an interface of its own (`internal::readonly_view`): a
    // prelude whose `Map` bounds its key bounds `ReadonlyMap`'s.
    let source = "function size(m: ReadonlyMap<number, string>): number { return m.size; }\nconsole.log(size);\n";
    assert_eq!(with_changed_prelude(source, |_| {}), []);
    let found = with_changed_prelude(source, |prelude| {
        // (A class since SUB-489.)
        if let Some(TypeKind::Class { generics, .. }) =
            prelude.types.get_mut("Map").map(|symbol| &mut symbol.kind)
            && let Some(key) = generics.names.first().cloned()
        {
            generics.constraints.insert(key, Type::String);
        }
    });
    assert!(
        has(
            &found,
            "Type 'number' does not satisfy the constraint 'string'.",
            "number"
        ),
        "{found:?}"
    );
}

#[test]
fn object_statics_keep_the_preludes_signatures() {
    // `Object.assign`, `values` and `entries` keep the prelude's signatures
    // (D-120, O-112); restored from `40d98b63c` (PRF-011). `assign`'s are
    // TypeScript's since 0.8.0 (SUB-2694): its result holds the sources'
    // members. `values` and `entries` are TypeScript's too since
    // `submilli-engine` 0.6.9 (SUB-2899, D-2030): the value type of a record, an
    // array or a type's members, and `unknown` of any other object.
    checks("const r = Object.assign([1, 2], { x: 1 });\nconst v: number = r.x + r[0];\n");
    checks(
        "const r = Object.assign({ a: 1 }, { b: \"s\" }, { c: true }, { d: 2n });\nconst v: [number, string, boolean, bigint] = [r.a, r.b, r.c, r.d];\n",
    );
    rejects(
        "const r = Object.assign({ a: 1 }, { b: 1 });\nconst v: number = r.c;\n",
        "does not exist",
        "c",
    );
    checks(
        "const r: Record<string, number> = { a: 1 };\nconst xs: number[] = Object.values(r);\nconst es: [string, number][] = Object.entries(r);\nconst ys: (string | number)[] = Object.values({ a: 1, b: \"s\" });\nconst zs: string[] = Object.values([\"a\"]);\n",
    );
    // (TypeScript leaves out the `undefined` of an optional member; the two
    // calls list it, row `optional-member-values`, O-1136.)
    rejects(
        "const o: { a?: number } = { a: undefined };\nconst xs: number[] = Object.values(o);\n",
        "Type '(number | undefined)[]' is not assignable to type 'number[]'",
        "xs",
    );
    checks(
        "const o: { a?: number } = { a: undefined };\nconst xs: (number | undefined)[] = Object.values(o);\nconst r: Record<string, number> = o;\n",
    );
    rejects(
        "interface O { a: number }\nfunction f(o: O): number[] { return Object.values(o); }\n",
        "is not assignable",
        "return",
    );
    rejects(
        "const xs: string[] = Object.values({ a: 1 });\n",
        "is not assignable",
        "xs",
    );
}

// D-173 (PRF-011): the internal file no longer types the prelude's array,
// set and constructor members as upstream's checker does (the predicate
// overloads of `filter`, `find`, `findLast` and `every`,
// `Set#intersection`, `Array.from` without a mapper, `Array.isArray`):
// each is typed as the prelude declares it, TypeScript's reading of the
// runtime's library (O-112). `flat` keeps TypeScript's `FlatArray`, and a
// prelude's construct signature is one, apart from its methods, as the
// prelude declares it since SUB-1524 (before, it was a method `new` too).
#[test]
fn the_preludes_members_are_typed_as_it_declares_them() {
    // TypeScript's signatures since 0.8.0 (SUB-2694): a guard narrows what
    // `filter`, `find` and `findLast` give and what `every` proves, on a
    // read-only array too, whose narrowed view stays read only.
    checks(
        "const xs: (number | string)[] = [1, \"a\"];\nconst ys: number[] = xs.filter((x): x is number => typeof x === \"number\");\nconst f: number | undefined = xs.find((x) => typeof x === \"number\");\nconst l: string | undefined = xs.findLast((x) => typeof x === \"string\");\n",
    );
    checks(
        "const xs: (number | string)[] = [1, \"a\"];\nif (xs.every((x): x is number => typeof x === \"number\")) {\n  const n: number[] = xs;\n  console.log(n);\n}\n",
    );
    rejects(
        "const xs: (number | string)[] = [1, \"a\"];\nconst ys: number[] = xs.filter((x) => x !== \"a\");\n",
        "is not assignable to type 'number[]'",
        "ys",
    );
    checks(
        "function k(xs: readonly (number | string)[]): readonly number[] {\n  return xs.every((x): x is number => typeof x === \"number\") ? xs : xs.filter((x) => typeof x === \"number\");\n}\n",
    );
    rejects(
        "function k(xs: readonly (number | string)[]): void {\n  if (xs.every((x): x is number => typeof x === \"number\")) {\n    xs.push(1);\n  }\n}\n",
        "Property 'push' does not exist on type 'readonly number[]'.",
        "push",
    );
    // A read-only array's callbacks take it read only, as TypeScript's
    // `ReadonlyArray` declares them (D-1020).
    rejects(
        "function k(xs: readonly number[]): number[] {\n  return xs.map((x, i, all) => all.push(x));\n}\n",
        "Property 'push' does not exist on type 'readonly number[]'.",
        "push",
    );
    checks(
        "function k(xs: number[]): number[] {\n  return xs.map((x, i, all) => all.push(x));\n}\n",
    );
    checks(
        "const s: ReadonlySet<number | string> = new Set();\nconst n: Set<number> = s.intersection(new Set([1]));\n",
    );
    checks("const xs = Array.from(new Set([1, 2]));\nconst n: number = xs[0];\n");
    checks(
        "const xs = Array.from([1, 2], (n) => `${n}`);\nconst s: string = xs[0];\nfunction k(f?: (n: number) => string): (number | string)[] {\n  return Array.from([1], f);\n}\n",
    );
    rejects(
        "function k(v: readonly number[] | string): number { if (Array.isArray(v)) { const l: readonly number[] = v; return l.length; } return -1; }\n",
        "is not assignable to type 'readonly number[]'",
        "l",
    );
    checks(
        "const a = new Uint8Array([1, 2, 3]);\nconst m: Map<string, number> = new Map();\nconsole.log(a.length, m.size);\n",
    );
    for (source, constructor) in [
        (
            "const a = Uint8Array.new([1, 2, 3]);\n",
            "Uint8ArrayConstructor",
        ),
        // (Classes since SUB-489.)
        ("const m = Map.new();\n", "typeof Map"),
        ("const s = Set.new([1]);\n", "typeof Set"),
        ("const r = RegExp.new(\"a+\");\n", "RegExpConstructor"),
        ("const e = TextEncoder.new();\n", "TextEncoderConstructor"),
        (
            "const d = Temporal.Duration.new(1);\n",
            "DurationConstructor",
        ),
    ] {
        rejects(
            source,
            &format!("Property 'new' does not exist on type '{constructor}'."),
            "new",
        );
    }
    checks(
        "const m = new Map<string, number>();\nconst r = new RegExp(\"a+\");\nconst d = Temporal.Instant.fromJson(\"1970-01-01T00:00:00Z\");\nconsole.log(m.size, r.source, d.epochMilliseconds);\n",
    );
}

// Row `match-array-elements` (O-122, D-292, PRF-007): a match is an array
// of `string | undefined`, as a group that did not take part is `undefined`
// at run time; its index is `string`, as TypeScript's library declares it
// (row `match-array-write` dropped: the index is writable).
#[test]
fn a_match_arrays_groups_may_be_undefined_and_its_index_gives_strings() {
    checks(
        "const m = \"ab\".match(/a/);\nif (m) {\n  m[1] = \"x\";\n  for (const g of m) {\n    const s: string | undefined = g;\n    console.log(s);\n  }\n  const t: string = m[0] + m[1];\n  const all: (string | undefined)[] = [...m];\n  const held: (string | undefined)[] = m;\n  console.log(t, all.length, held.length, m.map((g) => g ?? \"\"));\n}\n",
    );
    for (line, expected) in [
        (
            "for (const g of m) { const s: string = g; console.log(s); }",
            "Type 'string | undefined' is not assignable to type 'string'.",
        ),
        (
            "const all: string[] = [...m]; console.log(all);",
            "Type '(string | undefined)[]' is not assignable to type 'string[]'.",
        ),
        (
            "const all: readonly string[] = [\"\", ...m]; console.log(all);",
            "Type 'string | undefined' is not assignable to type 'string'.",
        ),
        (
            "const all: readonly string[] = [...m] as const; console.log(all);",
            "is not assignable to type 'readonly string[]'.",
        ),
        (
            "const [, ...all] = m; const one: string[] = all; console.log(one);",
            "Type '(string | undefined)[]' is not assignable to type 'string[]'.",
        ),
        (
            "m.forEach((g) => console.log(g.length));",
            "'g' is possibly 'undefined'.",
        ),
    ] {
        let found = errors(&format!(
            "function f(m: RegExpMatchArray): void {{\n  {line}\n}}\n"
        ));
        assert!(
            found.iter().any(|(message, _)| message.contains(expected)),
            "{line}: {found:?}"
        );
    }
    // An interface over a match array, at any depth, is one.
    let over = "interface Match extends RegExpMatchArray {}\ninterface Named extends Match { tag?: string }\n";
    for (function, held) in [
        ("f(m: Match): string[] { return [...m]; }", "string[]"),
        ("f(m: Named): string[] { return [\"z\", ...m]; }", "string"),
        (
            "f<T extends Match>(m: T): string[] { return [...m]; }",
            "string[]",
        ),
    ] {
        let found = errors(&format!("{over}function {function}\n"));
        assert!(
            found.iter().any(
                |(message, _)| message.contains(&format!("is not assignable to type '{held}'"))
            ),
            "{function}: {found:?}"
        );
    }
    // So is an intersection with one, whatever its other parts are (I-932).
    for function in [
        "f<T>(m: T & RegExpMatchArray): string[] { return [...m]; }",
        "f<T>(m: RegExpMatchArray & T): string[] { return [\"z\", ...m]; }",
        "f(m: RegExpMatchArray & { x?: number }): string[] { return [...m]; }",
        "f<T>(m: T & Named): string[] { return [...m]; }",
        "f<T extends RegExpMatchArray>(m: T & { x?: number }): string[] { return [...m]; }",
        "f<T extends RegExpMatchArray>(m: (T & { x?: number }) | string[]): string[] { return [...m]; }",
    ] {
        let found = errors(&format!("{over}function {function}\n"));
        assert!(
            matches!(found.as_slice(), [(message, _)] if message.contains("undefined") && message.contains("is not assignable to type 'string")),
            "{function}: {found:?}"
        );
    }
    checks(&format!(
        "{over}function f<T>(m: T & RegExpMatchArray, n: RegExpMatchArray & {{ x?: number }}, w: T & string[], v: T & readonly string[]): number {{\n  const all: (string | undefined)[] = [...m, ...n];\n  const words: string[] = [...w, ...v];\n  return all.length + words.length;\n}}\n"
    ));
    checks(&format!(
        "{over}interface Words extends Array<string> {{ tag?: string }}\nfunction f(m: Named, w: Words): number {{\n  const all: (string | undefined)[] = [...m];\n  const held: (string | undefined)[] = m;\n  const words: string[] = [...w];\n  return all.length + held.length + words.length;\n}}\n"
    ));
}

#[test]
fn a_spread_of_an_intersection_of_wide_unions_has_no_error_of_its_own() {
    // The product of the parts is past what the checker makes (TS2590),
    // which the program did not ask for: the spread stays TypeScript's.
    let union = |name: &str| {
        let members: Vec<String> = (0..50).map(|at| format!("{{ {name}{at}?: 1 }}")).collect();
        members.join(" | ")
    };
    let source = format!(
        "type A = {};\ntype B = {};\ntype C = {};\nfunction f<T extends A, U extends B, V extends C>(m: T & RegExpMatchArray & U & V): (string | undefined)[] {{ return [...m]; }}\n",
        union("a"),
        union("b"),
        union("c")
    );
    let found = errors(&source);
    assert!(
        found
            .iter()
            .all(|(message, _)| !message.contains("too complex")),
        "{found:?}"
    );
}

#[test]
fn a_new_of_a_packages_class_calls_its_constructor_and_of_a_generic_one_with_its_type_arguments() {
    // `new Plain()` of a package's class is a call of its constructor
    // (INT-030); a generic class's constructor takes its type arguments,
    // which a generic call binds (INT-036): written or inferred.
    let mut generic = plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None);
    if let TypeKind::Class { generics, .. } = &mut generic {
        generics.names.push("T".to_string());
    }
    let mut c = PackageDeclaration::with_package("@acme/c");
    c.types.insert(
        "Plain".to_string(),
        class_symbol(
            "@acme/c",
            "Plain",
            plain_class(BTreeMap::new(), BTreeMap::new(), Vec::new(), None),
        ),
    );
    c.types
        .insert("Box".to_string(), class_symbol("@acme/c", "Box", generic));
    let source = "import { Plain, Box } from \"@acme/c\";\nconst p = new Plain();\nconst b = new Box<number>();\nconst c: Box<string> = new Box();\n";
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([c]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let (typed_ast, diagnostics) =
        infer_with_transitive_checked(source, "main", &tree, &refs, &[]).unwrap();
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(messages, [] as [&str; 0]);
    assert_eq!(typed_ast.globals.len(), 3);
    // The plain class's `new` is its constructor's call; the generic
    // one's the generic call of its constructor, with the class's type
    // arguments and no cast of the instance.
    let calls: Vec<String> = (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let id = submilli_front_end::ExprId(u32::try_from(index).ok()?);
            match &typed_ast.try_expr(id).ok()?.kind {
                TypedExprKind::Call {
                    mangled,
                    args,
                    type_predicate: None,
                } => Some(format!("{}({})", mangled.as_str(), args.len())),
                TypedExprKind::GenericCall {
                    mangled,
                    type_args,
                    args,
                    return_cast: None,
                    type_predicate: None,
                } => Some(format!(
                    "{}<{}>({})",
                    mangled.as_str(),
                    type_args
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                    args.len()
                )),
                _ => None,
            }
        })
        .collect();
    assert_eq!(
        calls,
        [
            "@acme/c#Plain#constructor(0)",
            "@acme/c#Box#constructor<number>(0)",
            "@acme/c#Box#constructor<string>(0)",
        ]
    );
}

#[test]
fn a_constrained_infer_name_of_a_package_is_its_constraint_s_to_a_script() {
    // The pin's `Conditional.infer_constraints` (CD-031, INT-079): `T
    // extends (infer N extends string)[] ? N : never` is `never` at a
    // `number[]`, and `number` without the constraint (I-585).
    let pkg = "@acme/inf";
    let messages = |infer_constraints: Vec<Option<Type>>| {
        let body = Type::Conditional {
            check: Box::new(Type::TypeVar("T".to_string())),
            extends: Box::new(Type::Array(Box::new(Type::TypeVar("N".to_string())))),
            infers: vec!["N".to_string()],
            infer_constraints,
            true_ty: Box::new(Type::TypeVar("N".to_string())),
            false_ty: Box::new(Type::Never),
        };
        let get = |name: &str, element: Type| {
            function(
                pkg,
                name,
                Vec::new(),
                alias_ref(pkg, "First", vec![Type::Array(Box::new(element))]),
            )
        };
        let mut dep = package_of(
            pkg,
            vec![get("text", Type::String), get("count", Type::Number)],
        );
        dep.types.insert(
            "First".to_string(),
            alias_symbol(pkg, "First", &["T"], body),
        );
        infer_with(
            "import { text, count } from \"@acme/inf\";\nconst s: string = text();\nconst n: never = count();\n",
            vec![dep],
            &[],
        )
        .unwrap()
        .into_iter()
        .map(|(message, _)| message)
        .collect::<Vec<_>>()
    };
    assert_eq!(messages(vec![Some(Type::String)]), Vec::<String>::new());
    let unconstrained = ["Type 'number' is not assignable to type 'never'."];
    assert_eq!(messages(vec![None]), unconstrained);
    assert_eq!(messages(Vec::new()), unconstrained);
}

// Row `optional-member-values` (O-1136, PRF-471) of an object from a package.
#[test]
fn the_values_of_a_packages_object_have_its_options_undefined() {
    let field = |optional: bool| submilli_front_end::ObjectField {
        ty: Type::Number,
        optional,
        readonly: false,
        method: false,
    };
    let limits = Type::Object {
        more_indexes: Vec::new(),
        fields: BTreeMap::from([
            ("rows".to_string(), field(true)),
            ("pages".to_string(), field(false)),
        ]),
        index: None,
    };
    let package = || {
        vec![package_of(
            "@acme/limits",
            vec![function("@acme/limits", "limits", vec![], limits.clone())],
        )]
    };
    let found = infer_with(
        "import { limits } from \"@acme/limits\";\nconst xs: number[] = Object.values(limits());\nconst es: [string, number][] = Object.entries(limits());\n",
        package(),
        &[],
    )
    .unwrap();
    assert!(
        has(
            &found,
            "Type '(number | undefined)[]' is not assignable to type 'number[]'",
            "xs"
        ),
        "{found:?}"
    );
    assert!(
        has(
            &found,
            "Type '[string, number | undefined][]' is not assignable",
            "es"
        ),
        "{found:?}"
    );
    let found = infer_with(
        "import { limits } from \"@acme/limits\";\nconst xs: number[] = Object.values(limits()).filter((v) => v !== undefined);\nconst r: Record<string, number> = limits();\n",
        package(),
        &[],
    )
    .unwrap();
    assert_eq!(found, []);
}
