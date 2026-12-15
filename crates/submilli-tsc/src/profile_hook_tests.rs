//! The checker's hooks of PRF-012 and PRF-003 in both modes: the same script, checked
//! with the same options and global scope but for the profile, gives the
//! pin's result in `pin` mode and the row's in `submilli` mode
//! (`docs/refactor-rules.md` §6, the interventions of
//! `docs/interventions.md`):
//!
//! - `typed-multi-catch` (O-96): the grammar's later catch clauses (the
//!   pin's TS1005 after the first), a clause's annotation of a class
//!   derived from `Error` (the pin's TS1196), and the flow through each
//!   clause;
//! - `catch-binding-error` (O-19): an unannotated catch variable is an
//!   `Error` (the pin's `unknown`), read before any assignment (no TS2454);
//! - `named-iterator-protocol` (O-95): a `for…of` and a spread iterate an
//!   `Iterator<T>` and a value whose `iterator()` gives one (the pin's
//!   TS2488); a destructuring and a mixed union stay the pin's;
//!
//! and PRF-003's `loose-eq-as-strict` (O-11): `==` and `!=` narrow as
//! `===` and `!==` (the pin's coercing `==` in `pin` mode), but against a
//! value all `null` and `undefined` (row `eq-null`'s comparison).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use submilli_front_end::FileId;
use submilli_front_end::compiler_error::CompilerStage;
use submilli_tsc_core::options::Profile;

use crate::ast::Ast;
use crate::boundary;
use crate::front_end::{Library, SourceModule, program_options_with, submilli_options};
use crate::global_scope::{GlobalScope, RuntimeDeclarations};
use crate::modules::{Modules, Resolution};
use crate::prelude::{CompilerOptions, Node, SyntaxKind};
use crate::sources::{Files, text_of};

/// What the check of a script gives: its diagnostics, as
/// `"TS<code>: <message>"`, and the types of its declarations named
/// `probe`, in order.
#[derive(Debug, PartialEq, Eq)]
struct Checked {
    diagnostics: Vec<String>,
    probes: Vec<String>,
}

/// `source` checked as a script with the runtime's global scope in
/// `profile`'s mode.
fn checked(source: &str, profile: Profile) -> Checked {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let resolution = Resolution::new(Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        CompilerOptions {
            profile,
            ..submilli_options()
        },
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        let ast = program.ast();
        let diagnostics = diagnostics
            .iter()
            .map(|diagnostic| {
                format!(
                    "TS{}: {}",
                    diagnostic.code,
                    text_of(&diagnostic.formatted_text_or_fail(ast))
                )
            })
            .collect();
        let root = Files::of(program, &modules, CompilerStage::Infer)
            .unwrap()
            .roots()
            .next()
            .unwrap();
        let mut declarations = Vec::new();
        probes(ast, root, &mut declarations);
        let checker = pool.checker();
        checker.begin_query();
        let probes = declarations
            .into_iter()
            .map(|declaration| {
                let symbol = checker.get_symbol_of_declaration(declaration);
                let t = checker.get_type_of_symbol(symbol);
                checker.type_to_string(t)
            })
            .collect();
        Checked {
            diagnostics,
            probes,
        }
    })
    .unwrap()
}

/// The variable declarations named `probe` under `node`, in order.
fn probes(ast: &Ast, node: Node, found: &mut Vec<Node>) {
    node.for_each_child(ast, |child| {
        if child.kind(ast) == SyntaxKind::VariableDeclaration {
            let name = child.name(ast);
            if name.kind(ast) == SyntaxKind::Identifier && name.text(ast) == "probe" {
                found.push(child);
            }
        }
        probes(ast, child, found);
        false
    });
}

fn pin(source: &str) -> Checked {
    checked(source, Profile::Pin)
}

fn submilli(source: &str) -> Checked {
    checked(source, Profile::Submilli(Default::default()))
}

/// Whether `checked` has a diagnostic of the code `code`.
fn has(checked: &Checked, code: &str) -> bool {
    checked
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.starts_with(&format!("{code}:")))
}

const CLASSES: &str = "class HttpError extends Error { status = 404; }\nclass NotFound extends HttpError { path = \"/\"; }\n";

#[test]
fn later_catch_clauses_are_submilli_modes_grammar() {
    let source = format!(
        "{CLASSES}function f(): number {{\n  try {{ return 0; }}\n  catch (e: NotFound) {{ const probe = e; return probe.status; }}\n  catch (e: HttpError) {{ const probe = e; return probe.status; }}\n  catch (e) {{ const probe = e; return probe.message.length; }}\n  finally {{ }}\n}}\n"
    );
    let found = submilli(&source);
    assert_eq!(found.diagnostics, Vec::<String>::new());
    assert_eq!(found.probes, ["NotFound", "HttpError", "Error"]);
    // The pin's grammar takes one clause: the second `catch` is a
    // statement the parser does not know (TS1005, `try` expected).
    let found = pin(&source);
    assert!(has(&found, "TS1005"), "{found:?}");
}

#[test]
fn a_catch_clause_annotated_with_an_error_class_binds_it() {
    // A class derived from `Error` (the global one too), not generic, as
    // the variable's annotation: the pin's TS1196 alone in `pin` mode.
    for (annotation, ty) in [
        ("TypeError", "TypeError"),
        ("HttpError", "HttpError"),
        ("NotFound", "NotFound"),
        ("Error", "Error"),
    ] {
        let source = format!(
            "{CLASSES}try {{ }} catch (e: {annotation}) {{ const probe = e; console.log(probe.message); }}\n"
        );
        let found = submilli(&source);
        assert_eq!(found.diagnostics, Vec::<String>::new(), "{annotation}");
        assert_eq!(found.probes, [ty], "{annotation}");
        let found = pin(&source);
        assert!(has(&found, "TS1196"), "{annotation}: {found:?}");
    }
    // A class whose base is a mixin's class over one derived from
    // `Error`: derived through the intersection of its base type.
    let source = format!(
        "{CLASSES}function Mix<B extends new (...a: any[]) => object>(b: B) {{ return class extends b {{ m = 1; }}; }}\nclass MH extends Mix(HttpError) {{ }}\ntry {{ }} catch (e: MH) {{ const probe = e; console.log(probe.message); }}\n"
    );
    let found = submilli(&source);
    assert!(!has(&found, "TS1196"), "{found:?}");
    assert_eq!(found.probes, ["MH"], "{found:?}");
    assert!(has(&pin(&source), "TS1196"));
    // What is no class derived from `Error` stays the pin's TS1196: a
    // primitive, an interface (`Error`'s shape alone), a class of no
    // `Error` base, a generic class, an object type, a union of classes.
    for annotation in [
        "string",
        "Shape",
        "Plain",
        "Boxed<number>",
        "{ message: string }",
        "TypeError | RangeError",
    ] {
        let source = format!(
            "interface Shape {{ name: string; message: string }}\nclass Plain {{ message = \"\"; }}\nclass Boxed<T> extends Error {{ value?: T; }}\ntry {{ }} catch (e: {annotation}) {{ console.log(e); }}\n"
        );
        let found = submilli(&source);
        assert!(has(&found, "TS1196"), "{annotation}: {found:?}");
    }
    // A generic class's own declared type, which is a class's: inside its
    // body, of its own type parameters, and a local class of an outer
    // function's type parameter. Each is TS1196 in both modes.
    for source in [
        "class Boxed<T> extends Error { value?: T; m(): void { try { } catch (e: Boxed<T>) { console.log(e); } } }\n",
        "function g<T>(): void { class Local extends Error { v?: T; } try { } catch (e: Local) { console.log(e); } }\n",
    ] {
        assert!(has(&submilli(source), "TS1196"), "{source}");
        assert!(has(&pin(source), "TS1196"), "{source}");
    }
    // `any` and `unknown` are the pin's in both modes.
    for annotation in ["any", "unknown"] {
        let source = format!("try {{ }} catch (e: {annotation}) {{ const probe = e; }}\n");
        assert_eq!(submilli(&source).probes, [annotation]);
        assert_eq!(pin(&source).probes, [annotation]);
    }
}

#[test]
fn an_unannotated_catch_variable_is_an_error() {
    // Read at once (no TS2454: the variable is assigned by the catch), its
    // `message` read, a pattern of it too; `unknown` in `pin` mode, whose
    // `message` is TS18046.
    let source = "try { } catch (e) { const probe = e; console.log(e.message, probe.name); }\ntry { } catch ({ message }) { const probe = message; }\n";
    let found = submilli(source);
    assert_eq!(found.diagnostics, Vec::<String>::new());
    assert_eq!(found.probes, ["Error", "string"]);
    let found = pin(source);
    assert_eq!(found.probes[0], "unknown");
    assert!(has(&found, "TS18046"), "{found:?}");
    // A variable of the same name outside the clause is not assigned by
    // it: its read before its assignment stays TS2454.
    let source = "let e: Error;\ntry { } catch (e) { }\nconsole.log(e.message);\n";
    assert!(has(&submilli(source), "TS2454"));
}

#[test]
fn each_clause_is_reached_from_the_trys_start_and_ends_at_its_end() {
    // The flow of each later clause starts where the first's does (the
    // `try`'s block may have stopped anywhere) and joins the statement's
    // end; a clause that returns leaves the rest unreached by it.
    let source = "function f(k: number): string {\n  let s: string | number = 1;\n  try {\n    s = \"a\";\n    if (k > 0) throw new TypeError(\"t\");\n    s = 2;\n  } catch (e: TypeError) {\n    const probe = s;\n    s = \"t\";\n  } catch (e: RangeError) {\n    const probe = s;\n    return \"r\";\n  }\n  const probe = s;\n  return String(probe);\n}\n";
    let found = submilli(source);
    assert_eq!(found.diagnostics, Vec::<String>::new());
    assert_eq!(
        found.probes,
        ["string | number", "string | number", "string | number"]
    );
    // A `let` assigned in every clause is assigned after the statement;
    // one a later clause leaves unassigned is not (TS2454).
    let assigned = "function f(): number {\n  let n: number;\n  try { n = 1; } catch (e: TypeError) { n = 2; } catch (e) { n = 3; }\n  return n;\n}\n";
    assert_eq!(submilli(assigned).diagnostics, Vec::<String>::new());
    let unassigned = "function f(): number {\n  let n: number;\n  try { n = 1; } catch (e: TypeError) { n = 2; } catch (e) { }\n  return n;\n}\n";
    assert!(has(&submilli(unassigned), "TS2454"));
    // A function whose every clause returns ends there (no TS2366).
    let returns = "function f(): number {\n  try { return 1; } catch (e: TypeError) { return 2; } catch (e) { return 3; }\n}\n";
    assert_eq!(submilli(returns).diagnostics, Vec::<String>::new());
}

const COUNTS: &str = "class Count implements Iterator<number> {\n  n = 0;\n  next(): IteratorResult<number> { this.n += 1; return this.n > 3 ? { done: true, value: undefined } : { done: false, value: this.n }; }\n}\nclass Counts implements Iterable<number> {\n  iterator(): Iterator<number> { return new Count(); }\n}\n";

#[test]
fn a_for_of_and_a_spread_iterate_by_the_named_protocol() {
    for statement in [
        "for (const probe of new Counts()) { }",
        "const it: Iterator<number> = new Count();\nfor (const probe of it) { }",
        "function g(it: Iterator<number> | Iterator<string>): void { for (const probe of it) { } }",
        "function g<T extends Iterable<number>>(t: T): void { for (const probe of t) { } }",
        // An interface that extends `Iterable` (I-132's repro).
        "interface S extends Iterable<number> { tag: string }\nfunction g(s: S): void { for (const probe of s) { } }",
        "const [probe] = [...new Counts()];",
        "const it: Iterator<number> = new Count();\nconst probe = Math.max(...it);",
        "const probe: { iterator(): Iterator<string> } = { iterator: () => [\"a\"].values() };\nfor (const c of probe) { }",
    ] {
        let source = format!("{COUNTS}{statement}\n");
        let found = submilli(&source);
        assert_eq!(found.diagnostics, Vec::<String>::new(), "{statement}");
        let found = pin(&source);
        assert!(has(&found, "TS2488"), "{statement}: {found:?}");
    }
    let source = format!(
        "{COUNTS}for (const probe of new Counts()) {{ }}\nfunction g(it: Iterator<number> | Iterator<string>): void {{ for (const probe of it) {{ }} }}\n"
    );
    assert_eq!(submilli(&source).probes, ["number", "string | number"]);
}

#[test]
fn a_destructuring_and_a_mixed_union_stay_the_pins() {
    // The row is `for…of`'s and the spread's: an array pattern of a value
    // iterated by the named protocol alone is TS2488 in both modes; a
    // union of an `Iterator` and another iterable is too, which no one
    // protocol iterates (upstream's `classify_for_of_source`).
    for statement in [
        "const [a] = new Counts();",
        "let a = 0;\n[a] = new Counts();",
        "function g(it: Iterator<number>): void { const [a] = it; }",
        "function g(xs: Iterator<number> | number[]): void { for (const x of xs) { } }",
        "function g(xs: Iterator<number> | Counts): void { for (const x of xs) { } }",
        // The named protocol's own guards: an `iterator` that is optional,
        // takes an argument, has a type parameter, or gives no `Iterator`.
        "function g(o: { iterator?(): Iterator<number> }): void { for (const x of o) { } }",
        "function g(o: { iterator(n: number): Iterator<number> }): void { for (const x of o) { } }",
        "function g(o: { iterator<U>(): Iterator<number> }): void { for (const x of o) { } }",
        "function g(o: { iterator(): number[] }): void { for (const x of o) { } }",
        "function g(o: { n: number }): void { for (const x of o) { } }",
    ] {
        let source = format!("{COUNTS}{statement}\n");
        assert!(has(&submilli(&source), "TS2488"), "{statement}");
        assert!(has(&pin(&source), "TS2488"), "{statement}");
    }
    // A `[Symbol.iterator]` member the pin iterates by stops the named
    // protocol: a non-optional one that gives no iterator is the pin's
    // TS2488; an optional one leaves the value to `iterator()`.
    let source = format!(
        "{COUNTS}function g(p: {{ [Symbol.iterator](): number; iterator(): Iterator<number> }}): void {{ for (const x of p) {{ }} }}\n"
    );
    assert!(has(&submilli(&source), "TS2488"));
    assert!(has(&pin(&source), "TS2488"));
    let source = format!(
        "{COUNTS}function g(o: {{ [Symbol.iterator]?(): Iterator<number>; iterator(): Iterator<number> }}): void {{ for (const probe of o) {{ }} }}\n"
    );
    let found = submilli(&source);
    assert_eq!(found.diagnostics, Vec::<String>::new());
    assert_eq!(found.probes, ["number"]);
    // A destructuring after a spread of the same value stays the pin's
    // TS2488: the spread's iteration types are cached apart.
    let source = format!(
        "{COUNTS}function g(c: Counts): number {{ const s = [...c]; const [a] = c; return a + s.length; }}\n"
    );
    let found = submilli(&source);
    assert_eq!(found.diagnostics.len(), 1, "{found:?}");
    assert!(has(&found, "TS2488"));
    // A type parameter's value is asked of its apparent type: iterated
    // where it is an `Iterator`, and a union of it with an array is mixed.
    let source = format!(
        "{COUNTS}function g<T extends Iterator<number>>(t: T): void {{ for (const probe of t) {{ }} }}\n"
    );
    let found = submilli(&source);
    assert_eq!(found.diagnostics, Vec::<String>::new());
    assert_eq!(found.probes, ["number"]);
    let source = format!(
        "{COUNTS}function g<T extends Iterator<number>>(xs: T | number[]): void {{ for (const x of xs) {{ }} }}\n"
    );
    assert!(has(&submilli(&source), "TS2488"));
    // Of an overloaded `iterator`, the overloads of no argument and no
    // type parameter count, their returns intersected: one `Iterator` is
    // iterated, two of other elements are none.
    let source = format!(
        "{COUNTS}function g(o: {{ iterator(): Iterator<number>; iterator(n: number): Iterator<string> }}): void {{ for (const probe of o) {{ }} }}\n"
    );
    let found = submilli(&source);
    assert_eq!(found.diagnostics, Vec::<String>::new());
    assert_eq!(found.probes, ["number"]);
    let source = format!(
        "{COUNTS}function g(o: {{ iterator(): Iterator<number>; iterator(): Iterator<string> }}): void {{ for (const x of o) {{ }} }}\n"
    );
    assert!(has(&submilli(&source), "TS2488"));
    // A `for await` iterates the named protocol's iterator as the pin's
    // a synchronous iterable: each element awaited (a thenable's value).
    let source = format!(
        "{COUNTS}interface Th {{ then(f: (v: number) => void): void }}\nasync function g(it: Iterator<Th>) {{ for await (const probe of it) {{ }} }}\n"
    );
    let found = submilli(&source);
    assert_eq!(found.probes, ["number"], "{found:?}");
    assert!(!has(&found, "TS2504"), "{found:?}");
    let found = pin(&source);
    assert!(has(&found, "TS2504"), "{found:?}");
    // A spread after a destructuring of the same value is still iterated
    // (the iteration's cache is kept apart by use).
    let source =
        format!("{COUNTS}function g(c: Counts): number[] {{ const [a] = c; return [...c]; }}\n");
    let found = submilli(&source);
    assert_eq!(found.diagnostics.len(), 1, "{found:?}");
    assert!(has(&found, "TS2488"));
    // A spread of a mixed union takes each member by its own protocol.
    let source = format!(
        "{COUNTS}function g(xs: Iterator<number> | number[]): number[] {{ const probe = [...xs]; return probe; }}\n"
    );
    let found = submilli(&source);
    assert_eq!(found.diagnostics, Vec::<String>::new());
    assert_eq!(found.probes, ["number[]"]);
}

#[test]
fn loose_equality_narrows_as_strict_equality_in_submilli_mode() {
    // Row `loose-eq-as-strict` (O-11, `hook_loose_eq_as_strict`): `x == y`
    // of a `y: number` keeps the pin's `string`, which its `==` coerces;
    // `submilli` mode narrows as `===` does, so does `!=`'s else branch.
    // `unknown` compared with a literal is the literal's type by `===`.
    let source = "export function f(x: string | number, y: number, u: unknown): void {\n  if (x == y) { const probe = x; }\n  if (x != y) { } else { const probe = x; }\n  if (x === y) { const probe = x; }\n  if (u == 5) { const probe = u; }\n}\n";
    assert_eq!(
        pin(source).probes,
        ["string | number", "string | number", "number", "unknown"]
    );
    assert_eq!(submilli(source).probes, ["number", "number", "number", "5"]);
}

#[test]
fn loose_equality_of_an_optional_chain_narrows_as_strict_equality_in_submilli_mode() {
    // `o?.x == v` of a `v: number | null`: the pin keeps `o`'s `undefined`
    // (its `undefined == null` matches); `===` removes it.
    let source = "export function f(o: { x: number } | undefined, v: number | null): void {\n  if (o?.x == v) { const probe = o; }\n}\n";
    assert_eq!(pin(source).probes, ["{ x: number; } | undefined"]);
    assert_eq!(submilli(source).probes, ["{ x: number; }"]);
}

#[test]
fn loose_equality_of_a_discriminant_narrows_as_strict_equality_in_submilli_mode() {
    // `u.k == y` of a `y: number`: the pin keeps the member whose `k` is a
    // `string`, which its `==` coerces to a number; `===` keeps only the
    // member whose `k` is `1`.
    let source = "type U = { k: string; a: number } | { k: 1; b: number };\nexport function f(u: U, y: number): void {\n  if (u.k == y) { const probe = u; }\n  if (u.k != y) { } else { const probe = u; }\n}\n";
    assert_eq!(pin(source).probes, ["U", "U"]);
    assert_eq!(
        submilli(source).probes,
        ["{ k: 1; b: number; }", "{ k: 1; b: number; }"]
    );
}

#[test]
fn an_equality_with_a_nullish_value_narrows_as_the_pin_in_both_modes() {
    // Row `eq-null`'s comparisons (a value all `null` and `undefined`),
    // rejected after the check in `submilli` mode, keep the pin's `==`,
    // which matches both: the error is their only one. (A value of `null
    // | undefined` is no unit type: the pin's `x != n` narrows nothing.)
    let source = "export function f(x: string | null | undefined, n: null | undefined, o: { x: number } | undefined): void {\n  if (x == null) { const probe = x; }\n  if (x != n) { const probe = x; }\n  if (o?.x != n) { const probe = o; }\n}\n";
    let expected = [
        "null | undefined",
        "string | null | undefined",
        "{ x: number; }",
    ];
    assert_eq!(pin(source).probes, expected);
    assert_eq!(submilli(source).probes, expected);
}
