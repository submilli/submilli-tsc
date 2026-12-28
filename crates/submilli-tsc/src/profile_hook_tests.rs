//! The checker's hooks of PRF-012, PRF-003 and PRF-016 in both modes: the same script, checked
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
//! PRF-003's `loose-eq-as-strict` (O-11): `==` and `!=` narrow as
//! `===` and `!==` (the pin's coercing `==` in `pin` mode), but against a
//! value all `null` and `undefined` (row `eq-null`'s comparison);
//!
//! and PRF-016's truthiness rows: `and-falsy-operand` (O-129), `a && b` of
//! a left operand that may be falsy has both operands' types, and
//! `object-type-truthiness` (O-131), an object type a primitive is
//! assignable to has `{}`'s type facts.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;

use submilli_front_end::FileId;
use submilli_front_end::compiler_error::CompilerStage;
use submilli_tsc_core::options::Profile;

use crate::ast::Ast;
use crate::boundary;
use crate::front_end::{Library, SourceModule, program_options_with, submilli_options};
use crate::global_scope::{GlobalScope, RuntimeDeclarations};
use crate::modules::{Modules, Resolution};
use crate::prelude::{Checker, CompilerOptions, Node, SyntaxKind, TypeId};
use crate::sources::{Files, text_of};

/// What the check of a script gives: its diagnostics, as
/// `"TS<code>: <message>"`, and the types of its declarations named
/// `probe`, in order.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Checked {
    pub(crate) diagnostics: Vec<String>,
    pub(crate) probes: Vec<String>,
}

/// `source` checked as a script with the runtime's global scope in
/// `profile`'s mode.
fn checked(source: &str, profile: Profile) -> Checked {
    checked_with(
        source,
        CompilerOptions {
            profile,
            ..submilli_options()
        },
    )
}

/// `source` checked as a script with the runtime's global scope and
/// `options`.
fn checked_with(source: &str, options: CompilerOptions) -> Checked {
    with_probes(source, options, |checker, _, diagnostics, probes| Checked {
        diagnostics,
        probes: probes
            .into_iter()
            .map(|probe| checker.type_to_string(probe))
            .collect(),
    })
}

/// What `ask` answers of `source`, checked as [`checked_with`] checks it:
/// of its checker, with its diagnostics and the types of its probes.
pub(crate) fn with_probes<T>(
    source: &str,
    options: CompilerOptions,
    ask: impl FnOnce(&mut Checker<'_>, &Ast, Vec<String>, Vec<TypeId>) -> T,
) -> T {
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
        options,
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
                checker.get_type_of_symbol(symbol)
            })
            .collect();
        ask(checker, ast, diagnostics, probes)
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

pub(crate) fn pin(source: &str) -> Checked {
    checked(source, Profile::Pin)
}

pub(crate) fn submilli(source: &str) -> Checked {
    checked(source, Profile::Submilli(Default::default()))
}

/// Whether `checked` has a diagnostic of the code `code`.
pub(crate) fn has(checked: &Checked, code: &str) -> bool {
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

// `Count` declares the optional `close` of `Iterator` (O-33, PRF-020,
// D-933).
const COUNTS: &str = "class Count implements Iterator<number> {\n  n = 0;\n  readonly close?: () => void;\n  next(): IteratorResult<number> { this.n += 1; return this.n > 3 ? { done: true, value: undefined } : { done: false, value: this.n }; }\n}\nclass Counts implements Iterable<number> {\n  iterator(): Iterator<number> { return new Count(); }\n}\n";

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

/// I-769: an array, a tuple and a built-in's iterator are the prelude's
/// `Iterable`, and what they give is inferred of them, as the pin does of its
/// library's; `pin` mode asks them for the prelude's `iterator`, as ever.
#[test]
fn an_array_and_an_iterator_are_the_preludes_iterable() {
    let each = "declare function each<T>(xs: Iterable<T>): T;\n";
    for (statement, probe) in [
        ("const probe = each([1, 2]);", "number"),
        (
            "const t: readonly [number, string] = [1, \"a\"];\nconst probe = each(t);",
            "string | number",
        ),
        ("const probe = each([1].values());", "number"),
        (
            "const probe = each(new Map<string, number>().entries());",
            "[string, number]",
        ),
        ("const probe = each(new Set([true]));", "boolean"),
        ("const probe = each(\"ab\");", "string"),
        // The context of an array literal's elements.
        (
            "declare function run(fs: Iterable<(n: number) => void>): void;\nrun([(probe) => { const p = probe; }]);",
            "",
        ),
        // What the context `Iterable` gives a call that makes an array.
        (
            "const xs: Iterable<[string, number]> = [\"a\"].map((x, i) => [x, i]);\nconst probe = each(xs);",
            "[string, number]",
        ),
        (
            "declare function boxed<U>(u: U): readonly U[];\nconst xs: Iterable<\"a\" | \"b\"> = boxed(\"a\");\nconst probe = 1;",
            "1",
        ),
        (
            "type Of<X> = X extends Iterable<infer U> ? U : never;\ndeclare const probe: Of<number[]>;",
            "number",
        ),
    ] {
        let source = format!("{each}{statement}\n");
        let found = submilli(&source);
        assert_eq!(found.diagnostics, Vec::<String>::new(), "{statement}");
        if !probe.is_empty() {
            assert_eq!(found.probes, [probe], "{statement}");
        }
    }
    // At a weak form of it, an array and an iterator have its member too; an
    // instance of another class has none.
    for value in ["[1]", "[1].values()"] {
        let source = format!("const xs: Partial<Iterable<string>> = {value};\n");
        assert!(!has(&submilli(&source), "TS2559"), "{value}");
        assert!(has(&pin(&source), "TS2559"), "{value}");
    }
    assert_eq!(
        submilli("const xs: Partial<Iterable<number>> = [1];\n").diagnostics,
        Vec::<String>::new()
    );
    for statement in ["each([1, 2]);", "each([1].values());"] {
        let found = pin(&format!("{each}{statement}\n"));
        assert!(has(&found, "TS2741"), "{statement}: {found:?}");
    }
}

/// What the pin's library does not type as an `Iterable` is none in the
/// product either: another type of an `iterator()`, a class that implements
/// `Iterator`, an optional `[Symbol.iterator]`, elements of another type, and
/// `iterator()` read off an array.
#[test]
fn nothing_else_is_made_an_iterable() {
    for (statement, code) in [
        (
            "interface Other<T> { iterator(): Iterator<T> }\nconst xs: Other<number> = [1];",
            "TS2741",
        ),
        (
            "const xs: { iterator(): Iterator<number> } = [1];",
            "TS2741",
        ),
        ("const xs: Iterable<number> = new Count();", "TS2741"),
        ("const xs: Iterable<number> = [\"a\"];", "TS2322"),
        (
            "declare const o: { [Symbol.iterator]?(): Iterator<number> };\nconst xs: Iterable<number> = o;",
            "TS2741",
        ),
        (
            "declare const o: { readonly length: number; readonly [n: number]: number };\nconst xs: Iterable<number> = o;",
            "TS2741",
        ),
        ("const xs: number[] = [1];\nxs.iterator();", "TS2339"),
        ("const xs: { iterator?: number } = [1];", "TS2559"),
        (
            "class Other { n: number = 1; }\nconst xs: Partial<Iterable<number>> = new Other();",
            "TS2559",
        ),
        (
            "const xs: Iterable<number> = [1];\nconst ys: number[] = xs;",
            "TS2740",
        ),
    ] {
        let source = format!("{COUNTS}{statement}\n");
        let found = submilli(&source);
        assert!(has(&found, code), "{statement}: {found:?}");
    }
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

#[test]
fn an_and_keeps_a_left_operand_that_may_be_falsy_in_submilli_mode() {
    // Row `and-falsy-operand` (O-129, `hook_and_falsy_operand`): the pin
    // gives `a && b` the falsy part of `a`'s type or `b`'s, and a member
    // that may be falsy with no falsy part to it (a type parameter's type,
    // `{}`, a string mapping, an intersection with a primitive) adds
    // nothing, nor does `number`'s `NaN`; `submilli` mode keeps them whole.
    // `&&=` is typed by the same arm.
    let source = "export function f<T>(x: T, y: number, n: number, s: string, u: Uppercase<string>, i: string & {}, e: {}): void {\n  const probe = x && y;\n  const probe = n && s;\n  const probe = u && y;\n  const probe = i && y;\n  const probe = e && y;\n  let a: {} = e;\n  const probe = (a &&= y);\n}\n";
    assert_eq!(
        pin(source).probes,
        [
            "number",
            "string | 0",
            "number",
            "number",
            "number",
            "number"
        ]
    );
    assert_eq!(
        submilli(source).probes,
        [
            "number | T",
            "string | number",
            "number | Uppercase<string>",
            "number | (string & {})",
            "number | {}",
            "number | {}",
        ]
    );
}

#[test]
fn an_and_keeps_the_pins_falsy_part_where_it_has_one_in_both_modes() {
    // A member of a falsy part (`""`, `false`, `null`, `0n`) or never
    // falsy (an object, a `T extends object`, a non-zero literal, a
    // `symbol`) is the pin's in both modes.
    let source = "export function f<T extends object>(x: T, y: number, s: string | null, b: boolean, g: bigint, o: { k: number }, l: 1 | 2, m: symbol): void {\n  const probe = x && y;\n  const probe = s && y;\n  const probe = b && y;\n  const probe = g && y;\n  const probe = o && y;\n  const probe = l && y;\n  const probe = m && y;\n}\n";
    let expected = [
        "number",
        "number | \"\" | null",
        "number | false",
        "number | 0n",
        "number",
        "number",
        "number",
    ];
    assert_eq!(pin(source).probes, expected);
    assert_eq!(submilli(source).probes, expected);
}

#[test]
fn an_object_type_a_primitive_is_assignable_to_has_the_facts_of_an_empty_object_in_submilli_mode() {
    // Row `object-type-truthiness` (O-131, `hook_object_type_truthiness`):
    // a `Number`, a `String`, a `Boolean`, an interface with no member
    // and `{ length: number }` may hold a falsy primitive; the pin takes
    // them as always truthy and as objects to `typeof`.
    let source = "interface E {}\nexport function f(n: Number, s: String, d: string, y: string, b: Boolean, e: E, l: { length: number }, h: Number | string): void {\n  const probe = !n;\n  const probe = n && y;\n  const probe = !b;\n  const probe = !e;\n  const probe = !l;\n  const probe = s || d;\n  if (n) { return; }\n  const probe = n;\n  if (typeof h === \"object\") { return; }\n  const probe = h;\n}\n";
    assert_eq!(
        pin(source).probes,
        [
            "false", "string", "false", "false", "false", "String", "never", "string"
        ]
    );
    assert_eq!(
        submilli(source).probes,
        [
            "boolean",
            "string | Number",
            "boolean",
            "boolean",
            "boolean",
            "string | String",
            "Number",
            "string | Number",
        ]
    );
}

#[test]
fn an_object_type_no_primitive_is_assignable_to_keeps_the_pins_facts_in_both_modes() {
    // An object type with a member no primitive has, an array, a function
    // type and `object` stay always truthy.
    // No primitive is assignable to a generic mapped type (the corpus's
    // `typeGuardOfFormTypeOfFunction.ts`).
    let source = "export function f<S extends object>(o: { k: number }, a: string[], g: () => void, w: object, r: Record<keyof S, () => void>): void {\n  const probe = !o;\n  const probe = !a;\n  const probe = !g;\n  const probe = !w;\n  const probe = !o;\n  const probe = !r;\n}\n";
    let expected = ["false", "false", "false", "false", "false", "false"];
    assert_eq!(pin(source).probes, expected);
    assert_eq!(submilli(source).probes, expected);
}

#[test]
fn an_object_type_a_primitive_is_assignable_to_has_the_facts_of_an_empty_object_without_strict_null_checks()
 {
    // The non-strict arm: `{}`'s facts without `strictNullChecks`, where
    // an object's own facts already hold `Falsy` but not `typeof`'s other
    // names.
    let options = |profile| CompilerOptions {
        profile,
        strict_null_checks: submilli_tsc_core::options::Tristate::False,
        ..submilli_options()
    };
    let source = "export function f(h: Number | string, i: (String & { extra?: number }) | number): void {\n  if (typeof h === \"object\") { return; }\n  const probe = h;\n  if (typeof i === \"object\") { return; }\n  const probe = i;\n}\n";
    assert_eq!(
        checked_with(source, options(Profile::Pin)).probes,
        ["string", "number"]
    );
    assert_eq!(
        checked_with(source, options(Profile::Submilli(Default::default()))).probes,
        ["string | Number", "number | (String & { extra?: number; })"]
    );
}

#[test]
fn a_primitive_is_assigned_to_an_object_type_by_typescripts_relation() {
    // The criterion is TypeScript's relation (D-893): a weak type takes a
    // primitive that shares a property with it, an index signature a
    // primitive's apparent type has with a value it is assignable to, and a
    // `BigInt`. A weak type that shares no property, an index signature no
    // primitive has or whose value no primitive's is assignable to
    // (`Record<number, Item>`, which a `String`'s index has a key for), and
    // a member of a type no primitive's is assignable to (`length:
    // boolean`) take none; an index signature takes one through `{}`
    // (O-190), so its value may be falsy, and is an object to `typeof`.
    let source = "interface Item { n: number }\nexport function f(w: { toFixed?: unknown }, x: { a?: number }, i: { [k: number]: string }, r: Record<string, number>, bi: BigInt, l: { length: boolean }, n: Record<number, Item>): void {\n  const probe = !w;\n  const probe = !x;\n  const probe = !i;\n  const probe = !r;\n  const probe = !bi;\n  const probe = !l;\n  const probe = !n;\n}\nexport function first(m: Record<number, Item> | undefined): Item | undefined { return m && m[0]; }\nexport function g(m: Record<number, Item> | string): number { if (typeof m === \"object\") { return 0; } return m.length; }\n";
    let pin = pin(source);
    assert_eq!(
        pin.probes,
        [
            "false", "false", "false", "false", "false", "false", "false"
        ]
    );
    // The probes redeclare one name (TS2451), which is all.
    assert!(pin.diagnostics.iter().all(|d| d.starts_with("TS2451")));
    let submilli = submilli(source);
    assert_eq!(
        submilli.probes,
        [
            "boolean", "false", "boolean", "boolean", "boolean", "false", "boolean"
        ]
    );
    // The probes redeclare one name (TS2451); `m && m[0]` may be the falsy
    // `m`, which the return type does not hold.
    let others: Vec<&String> = submilli
        .diagnostics
        .iter()
        .filter(|d| !d.starts_with("TS2451"))
        .collect();
    assert_eq!(others.len(), 1, "{others:?}");
    assert!(others[0].starts_with("TS2322"), "{others:?}");
}

// Row `empty-object-route-truthiness` (O-190, D-1209).

/// The type of the probe `const probe = <expression>` in a function of
/// `parameters`, in `submilli` mode; in `pin` mode it is `pin`.
fn truth(before: &str, parameters: &str, expression: &str, expected: &str) -> String {
    let source = format!(
        "{before}\nexport function f{parameters}: void {{ const probe = {expression}; }}\n"
    );
    let pinned = pin(&source);
    assert_eq!(pinned.diagnostics, Vec::<String>::new(), "{source}");
    assert_eq!(pinned.probes, [expected], "{source}");
    let ours = submilli(&source);
    assert_eq!(ours.diagnostics, Vec::<String>::new(), "{source}");
    ours.probes.first().cloned().unwrap()
}

#[test]
fn an_object_type_that_holds_a_primitive_through_an_empty_object_may_be_falsy() {
    for (before, parameters, expression, pinned, ours) in [
        ("", "(r: Record<string, unknown>)", "!r", "false", "boolean"),
        ("", "(r: { [k: string]: number })", "!r", "false", "boolean"),
        (
            "",
            "(r: Record<string, number>, d: string)",
            "r || d",
            "Record<string, number>",
            "string | Record<string, number>",
        ),
        (
            "",
            "(r: Record<string, number>, y: string)",
            "r && y",
            "string",
            "string | Record<string, number>",
        ),
        (
            "",
            "(r: Record<string, number> & { [k: number]: number })",
            "!r",
            "false",
            "boolean",
        ),
        // A type parameter: a homomorphic mapped type of a primitive is the
        // primitive, and a type that names one may have a primitive's shape.
        (
            "",
            "<T extends number>(r: Readonly<T>)",
            "!r",
            "false",
            "boolean",
        ),
        ("", "<T>(r: Partial<T>)", "!r", "false", "boolean"),
        (
            "interface Box<T> { valueOf(): T }",
            "<T>(r: Box<T>)",
            "!r",
            "false",
            "boolean",
        ),
        (
            "interface Indexed<T> { readonly length: number; readonly [i: number]: T }",
            "<T>(r: Indexed<T>)",
            "!r",
            "false",
            "boolean",
        ),
        ("", "<T>(r: T & { a?: number })", "!r", "false", "boolean"),
        // One whose constraint takes a primitive, though it names none.
        (
            "",
            "<T extends {}>(r: T & { a?: number })",
            "!r",
            "false",
            "boolean",
        ),
        (
            "",
            "<T extends { k: number } | { toFixed(): string }>(r: T & { a?: number }, d: string)",
            "!r",
            "false",
            "boolean",
        ),
        // A mapped type of keys that may be none, and one of renamed keys.
        (
            "",
            "<T, K extends keyof T>(r: Pick<T, K>)",
            "!r",
            "false",
            "boolean",
        ),
        (
            "",
            "<T extends string>(r: { readonly [K in T]: () => string })",
            "!r",
            "false",
            "boolean",
        ),
        (
            "",
            "<T extends string>(r: { readonly [K in T | \"length\"]: number })",
            "!r",
            "false",
            "boolean",
        ),
        (
            "type Only<T> = { [K in keyof T as K extends \"a\" ? K : never]: T[K] };",
            "<T extends { a: number }>(r: Only<T>)",
            "!r",
            "false",
            "boolean",
        ),
    ] {
        assert_eq!(
            truth(before, parameters, expression, pinned),
            ours,
            "{parameters}"
        );
    }
}

#[test]
fn an_object_type_that_holds_no_primitive_by_a_type_parameter_stays_truthy() {
    for (before, parameters) in [
        // A weak type and a class, at which `submilli` mode takes no `{}`
        // (O-33, O-30).
        ("", "(r: { a?: number })"),
        ("class C { a?: number }", "(r: C)"),
        ("", "<T extends { a?: number }>(r: T)"),
        // A member no primitive has, an array, and a constraint that holds
        // none.
        ("interface Box<T> { value: T }", "<T>(r: Box<T>)"),
        ("", "<T>(r: T[])"),
        ("", "<T extends object>(r: Readonly<T>)"),
        ("", "<T extends { k: number }>(r: Partial<T>)"),
        ("", "<T extends object>(r: T & { a?: number })"),
        ("", "<T>(r: T & { k: number })"),
        ("", "<T extends string[]>(r: T & { a?: number })"),
        // A key it names that no primitive has.
        ("", "<T extends string>(r: { [K in T | \"host\"]: string })"),
        ("", "(r: { [k: string]: number; a: number })"),
        ("", "(r: { (): void; [k: string]: unknown })"),
    ] {
        assert_eq!(
            truth(before, parameters, "!r", "false"),
            "false",
            "{parameters}"
        );
    }
}

#[test]
fn typeof_of_an_object_type_that_holds_a_primitive_through_an_empty_object_is_typescripts() {
    // `typeof` keeps the pin's facts (D-1209): the branches of a union with a
    // record are TypeScript's.
    let source = "export function f(x: string | Record<string, unknown>, h: (() => void) | Record<string, number>): string {\n  if (typeof h === \"function\") { h(); }\n  if (typeof x === \"object\") { return \"o\"; }\n  return x.toUpperCase();\n}\nexport function g(r: Record<string, unknown>): never[] {\n  if (typeof r === \"string\") { const n: never = r; return [n]; }\n  return [];\n}\n";
    for checked in [pin(source), submilli(source)] {
        assert_eq!(checked.diagnostics, Vec::<String>::new());
    }
}

#[test]
fn an_inferred_guard_of_a_record_is_typescripts() {
    // What a test of truth leaves in a guard TypeScript infers is
    // TypeScript's, so a filter still drops `undefined`, also past a loop
    // that tests the parameter, and beside an ordinary read of it.
    let source = "type R = Record<string, unknown>;\nexport function f(xs: (R | undefined)[]): R[] { return xs.filter(x => !!x); }\nexport function g(xs: (R | undefined)[]): undefined[] { return xs.filter(x => !x); }\nexport function h(xs: (R | null)[]): R[] {\n  return xs.filter(x => {\n    let n = 0;\n    while (n < 2 && x) { n += 1; }\n    const seen: boolean = !x;\n    return !!x;\n  });\n}\n";
    for checked in [pin(source), submilli(source)] {
        assert_eq!(checked.diagnostics, Vec::<String>::new());
    }
}

#[test]
fn an_intersection_of_type_variables_alone_has_every_fact() {
    // It has no object member whose facts would hide the variables': its truth
    // is TypeScript's, in expressions and in a condition's branches.
    // (`&&` keeps the left operand by row `and-falsy-operand`, O-129.)
    for (parameters, expression, pinned, ours) in [
        ("<T, U>(t: T & U)", "!t", "boolean", "boolean"),
        ("<A, B, C>(t: A & B & C)", "!t", "boolean", "boolean"),
        (
            "<T, K extends keyof T, U>(t: T[K] & U)",
            "!t",
            "boolean",
            "boolean",
        ),
        (
            "<T extends {}, U extends {}>(t: T & U)",
            "!t",
            "boolean",
            "boolean",
        ),
        (
            "<A, B>(t: (A & B) | null)",
            "t && \"x\"",
            "\"x\" | null",
            "\"x\" | (A & B) | null",
        ),
        (
            "<T, U>(t: T & U, d: string)",
            "t || d",
            "string | NonNullable<T & U>",
            "string | NonNullable<T & U>",
        ),
        (
            "<T, U>(t: T & U)",
            "t ? t : 0",
            "0 | NonNullable<T & U>",
            "0 | NonNullable<T & U>",
        ),
    ] {
        assert_eq!(
            truth("", parameters, expression, pinned),
            ours,
            "{parameters}"
        );
    }
}

#[test]
fn a_test_of_a_record_s_falsity_infers_no_guard() {
    // To TypeScript `!r` is `false`, of which it infers no guard; nor may
    // `submilli` mode, whose `!r` is a `boolean`, infer `r is never` (D-1209):
    // the record a caller tests stays one.
    for (parameters, value) in [
        ("(r: Record<string, unknown>)", "Record<string, unknown>"),
        ("<T>(r: Readonly<T>)", "Readonly<Env>"),
        (
            "<T extends Record<string, unknown>>(r: T)",
            "Record<string, unknown>",
        ),
        ("<T>(r: T & { a?: number })", "Weak"),
    ] {
        let source = format!(
            "interface Env {{ a: number }}\ninterface Weak {{ a?: number }}\nfunction none{parameters} {{ return !r; }}\nexport function f(v: {value}): string {{\n  if (none(v)) {{ const probe = v; }}\n  return \"\";\n}}\n"
        );
        for checked in [pin(&source), submilli(&source)] {
            assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
            assert_eq!(checked.probes, [value], "{source}");
        }
    }
}

#[test]
fn a_type_parameter_whose_constraint_maps_itself_is_asked_once() {
    // A constraint that names the type mapped over it, alone or by turns.
    let source = "export function f<T extends Readonly<T> | string>(r: Readonly<T>): void { const probe = !r; }\nexport function g<A extends Partial<B>, B extends Partial<A>>(a: Partial<A>, b: Partial<B>): void { const probe = !a; const probe2 = !b; }\n";
    assert_eq!(pin(source).diagnostics, Vec::<String>::new());
    let ours = submilli(source);
    assert_eq!(ours.diagnostics, Vec::<String>::new());
    assert_eq!(ours.probes, ["boolean", "boolean"]);
}

#[test]
fn a_type_parameter_bounded_by_its_own_view_alone_may_be_any_primitive() {
    // Every primitive is of its own view, `number` of `Readonly<number>`:
    // the bound tells nothing (I-1469). `probe` is `false` in TypeScript.
    for (parameters, ty) in [
        ("T extends Readonly<T>", "T & { a?: number }"),
        ("T extends Partial<T>", "T & { a?: number }"),
        ("T extends Readonly<Partial<T>>", "T & { a?: number }"),
        ("T extends Readonly<T>, U extends T", "U & { a?: number }"),
        ("T extends Readonly<T> | Partial<T>", "T & { a?: number }"),
        (
            "T extends { [K in keyof T]: unknown }",
            "T & { a?: number }",
        ),
    ] {
        let source =
            format!("export function f<{parameters}>(t: {ty}): void {{ const probe = !t; }}");
        let pinned = pin(&source);
        assert_eq!(pinned.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(pinned.probes, ["false"], "{source}");
        let ours = submilli(&source);
        assert_eq!(ours.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(ours.probes, ["boolean"], "{source}");
    }
    // A bound no primitive is of still tells.
    for (parameters, ty) in [
        ("T extends Readonly<T> & object", "T"),
        ("T extends Readonly<T> & { a: number }", "T"),
        ("T extends { [K in keyof T]: T[K] } & object", "T"),
        // The bound is not asked for at a primitive, where it may be an
        // error of its own (TS2589, of a `bigint` here).
        (
            "U extends unknown, T extends Readonly<T> & { valueOf(): Loop<T> }",
            "T",
        ),
    ] {
        let source = format!(
            "type Loop<U> = U extends bigint ? Loop<U> : unknown;\nexport function f<{parameters}>(t: {ty}): void {{ const probe = !t; }}"
        );
        for checked in [pin(&source), submilli(&source)] {
            assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
            assert_eq!(checked.probes, ["false"], "{source}");
        }
    }
}

#[test]
fn a_bound_of_its_own_view_and_another_part_lets_through_what_the_part_takes() {
    // `g<boolean>` of the first takes a `false`, and a `T extends Readonly<T>
    // & { readonly length: number }` a string (I-1735): TypeScript has `!t`
    // `false`.
    for bound in [
        "Readonly<T> & { a?: number }",
        "Readonly<T> & { readonly length: number }",
        "Readonly<T> & Partial<T>",
        "Readonly<T> & { valueOf(): unknown }",
        "(Readonly<T> & { toFixed(): string }) | object",
    ] {
        let source =
            format!("export function f<T extends {bound}>(t: T): void {{ const probe = !t; }}");
        let pinned = pin(&source);
        assert_eq!(pinned.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(pinned.probes, ["false"], "{source}");
        let ours = submilli(&source);
        assert_eq!(ours.diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(ours.probes, ["boolean"], "{source}");
    }
    // A part that no primitive is of, or that shares a member of another type.
    for bound in [
        "Readonly<T> & { a: number }",
        "Readonly<T> & { a?: number } & { b: string }",
        "Readonly<T> & { readonly length: number; toFixed(): string }",
        "{ a?: number } & { b: string }",
    ] {
        let source =
            format!("export function f<T extends {bound}>(t: T): void {{ const probe = !t; }}");
        for checked in [pin(&source), submilli(&source)] {
            assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
            assert_eq!(checked.probes, ["false"], "{source}");
        }
    }
}

#[test]
fn the_facts_of_many_types_that_name_type_parameters_cost_what_their_relation_does() {
    // 2,000 types of type parameters, tested once each, and a type of 2,000
    // members tested 2,000 times: each type is asked once.
    let mut source = String::from("interface Big<T> { valueOf(): T;");
    for i in 0..2_000 {
        write!(source, " m{i}?: Record<string, T>;").unwrap();
    }
    source.push_str(" }\n");
    for i in 0..2_000 {
        writeln!(
            source,
            "interface I{i}<T> {{ valueOf(): T; m{i}?: T }}\nexport function f{i}<T>(b: Big<T>, x: I{i}<T>): boolean {{ return !x || !b; }}"
        )
        .unwrap();
    }
    let started = std::time::Instant::now();
    let checked = submilli(&source);
    let time = started.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(time < std::time::Duration::from_secs(10), "{time:?}");
}

#[test]
fn an_intersection_of_object_types_a_primitive_may_be_assigned_to_has_the_facts_of_an_empty_object()
{
    // An intersection of object types is related as a whole (D-893): a
    // `string` is assignable to `String & { extra?: number }`, whose
    // members' facts the pin combines into always truthy. A weak
    // intersection takes a primitive that shares a property with one of
    // its members. An intersection with a function type, one of weak types
    // that share no property, and a primitive's brand keep the pin's
    // facts.
    let source = "export function f(s: String & { extra?: number }, w: { toFixed?: unknown } & { a?: number }, g: (() => void) & Number, x: { a?: number } & { b?: string }, b: string & { length: number }): void {\n  const probe = !s;\n  const probe = !w;\n  const probe = !g;\n  const probe = !x;\n  const probe = !b;\n  if (typeof b === \"object\") { const probe = b; }\n}\n";
    assert_eq!(
        pin(source).probes,
        ["false", "false", "false", "false", "boolean", "never"]
    );
    assert_eq!(
        submilli(source).probes,
        ["boolean", "boolean", "false", "false", "boolean", "never"]
    );
}

#[test]
fn an_intersection_no_primitive_may_be_assigned_to_has_its_members_pin_facts() {
    // The intersection is related as a whole (D-890, D-897): where no
    // primitive may be assigned to it (a `number` lacks `length`, a
    // `string` `toFixed`; `k` no primitive has), the pin's walk of it takes
    // each object member's facts as the pin's, though a primitive may be
    // assigned to a member alone, so `!y` and `!x` are `false` and
    // `typeof x` is never `"function"` or other than `"object"`, in both
    // modes.
    let source = "type Y = { toFixed(d?: number): string } & { length: number };\nexport function g(y: Y): boolean { const b: false = !y; return b; }\ntype X = { toFixed?: unknown } & { k: number };\nexport function h(x: X): boolean {\n  const b: false = !x;\n  if (typeof x === \"function\") { const f: never = x; return f; }\n  return b;\n}\nexport function f(x: X): number {\n  if (typeof x === \"object\") { return 1; }\n  const n: never = x;\n  return n;\n}\n";
    for checked in [pin(source), submilli(source)] {
        assert_eq!(checked.diagnostics, Vec::<String>::new());
    }
    // A member alone keeps the row: `!t` of `{ toFixed(d?: number): string
    // }` is `boolean` in `submilli` mode.
    let member =
        "export function g(t: { toFixed(d?: number): string }): void { const probe = !t; }\n";
    assert_eq!(pin(member).probes, ["false"]);
    assert_eq!(submilli(member).probes, ["boolean"]);
}

#[test]
fn a_relation_that_needs_the_inference_in_progress_is_typescripts_circularity() {
    // The relation is TypeScript's (D-893): where it needs a member's type
    // that the inference asking for the facts is computing (a class whose
    // method returns the value of a function that narrows a value of the
    // class), the check reports TypeScript's circularity error, TS7023, in
    // `submilli` mode, as a relation TypeScript asks in `getTypeFacts`
    // does; the pin asks none. A written return type of the member,
    // TypeScript's repair, checks clean, and the class is then taken as
    // possibly falsy: `h()` is `string | D` (TypeScript holds a `0` at
    // `D`; `submilli` mode does not since PRF-019, row `nominal-classes`,
    // so the programs declare their values).
    let source = "class D { valueOf() { return h(); } }\ndeclare const d: D | undefined;\nfunction h() { return d ? 1 : 2; }\n{ const probe = h(); }\nclass S { toString() { return k(); } }\ndeclare const s: S;\nfunction k() { return s ? \"a\" : \"b\"; }\n{ const probe = k(); }\nclass F { toFixed(n?: number) { return m(); } }\ndeclare const f: F;\nfunction m() { return f && \"s\"; }\n";
    assert_eq!(pin(source).diagnostics, Vec::<String>::new());
    let checked = submilli(source);
    assert_eq!(
        checked
            .diagnostics
            .iter()
            .map(|d| d.split(':').next().unwrap_or_default())
            .collect::<Vec<_>>(),
        ["TS7023"; 6],
        "{:?}",
        checked.diagnostics
    );
    // The same where the relation needs an interface's base types in
    // progress: TypeScript's TS2310 (the pin's relation would give it too).
    let base = "interface X { (n: number): string }\ninterface J extends ReturnType<typeof g> { }\nconst d: { toFixed(n?: number): J } = { toFixed: () => (n: number) => \"a\" };\nconst x: X = (n: number) => \"x\";\nfunction g() { return d && x; }\n";
    assert_eq!(pin(base).diagnostics, Vec::<String>::new());
    assert!(has(&submilli(base), "TS2310"));
    let repaired = "class D { toString(): string { return String(h()); } }\ndeclare let d: D;\nfunction h() { if (d) { return \"s\" as string; } return d; }\n{ const probe = h(); }\n";
    let repaired = submilli(repaired);
    assert_eq!(repaired.diagnostics, Vec::<String>::new());
    assert_eq!(repaired.probes, ["string | D"]);
    // The same where a written type reads the inference (`typeof y`,
    // `ReturnType<typeof h>`): TypeScript's TS2577 and the inference's
    // own error; the repair is the type of the variable or the function in
    // the cycle.
    let typeof_variable =
        "interface W { toFixed?(d?: number): typeof y }\nconst w: W = {};\nconst y = w && \"s\";\n";
    let return_type_of = "declare const d: D;\nconst t = !d;\ninterface D { toString(): ReturnType<typeof h>; length: boolean }\nfunction h() { if (d) { return \"s\" as string; } return d; }\nexport const r: string = h();\n";
    for (source, errors) in [
        (typeof_variable, ["TS2577", "TS7022"]),
        (return_type_of, ["TS2577", "TS7023"]),
    ] {
        assert_eq!(pin(source).diagnostics, Vec::<String>::new());
        let checked = submilli(source);
        assert_eq!(codes(&checked), errors, "{:?}", checked.diagnostics);
    }
    let repaired = "interface W { toFixed?(d?: number): typeof y }\nconst w: W = {};\nconst y: W | \"s\" = w && \"s\";\n";
    assert_eq!(submilli(repaired).diagnostics, Vec::<String>::new());
}

#[test]
fn a_fit_asked_again_while_its_relation_runs_is_typescripts_circularity() {
    // `!d` relates `D`, whose `toString` returns `h()`, so the relation
    // infers `h`, which asks for `D`'s facts again: a cycle, so every
    // resolution begun since the relation began is circular, as
    // `pushTypeResolution` makes a cycle's entries (D-894). `toString` and
    // `h` report TS7023 and keep no type computed from the pending answer,
    // which the structural step, wider than the relation, gave (`h()` of
    // `string | D` where `D` keeps the pin's facts: a TS2322 TypeScript
    // does not make). The pin asks no relation.
    let wider = "declare const d: D;\nconst t = !d;\nclass D { toString() { return h(); } length = true; }\nfunction h() { if (d) { return \"s\" as string; } return d; }\nexport const r: string = h();\n";
    assert_eq!(pin(wider).diagnostics, Vec::<String>::new());
    let checked = submilli(wider);
    assert_eq!(codes(&checked), ["TS7023"; 2], "{:?}", checked.diagnostics);
    // An arrow field, whose body the class's check defers: `m`, its
    // variable and the arrow are circular.
    let arrow = "class D { valueOf = () => (m(), 1 as number); }\ndeclare const d: D;\n{ const probe = !d; }\nfunction m() { const probe = !d; return probe; }\n";
    assert_eq!(pin(arrow).diagnostics, Vec::<String>::new());
    let checked = submilli(arrow);
    assert_eq!(
        codes(&checked),
        ["TS7024", "TS7023", "TS7022"],
        "{:?}",
        checked.diagnostics
    );
    // Where the relation fails before it reads `toString` (`length` first,
    // which no primitive's is assignable to), it infers nothing and `h()`
    // is the pin's `string` in both modes.
    let first = "declare const d: D;\nconst t = !d;\nclass D { length = true; toString() { return h(); } }\nfunction h() { if (d) { return \"s\" as string; } return d; }\n{ const probe = h(); }\n";
    for checked in [pin(first), submilli(first)] {
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert_eq!(checked.probes, ["string"]);
    }
}

/// The codes of `checked`'s diagnostics, in order.
fn codes(checked: &Checked) -> Vec<&str> {
    checked
        .diagnostics
        .iter()
        .map(|d| d.split(':').next().unwrap_or_default())
        .collect()
}

#[test]
fn a_type_whose_members_resolve_is_related_only_once_they_are_resolved() {
    // `W`'s number index signature is `typeof v`, a narrowing of a `W`: the
    // pin's `isFunctionObjectType(W)` resolves `W`'s members, whose index
    // signature asks for `W`'s facts while they are partial. A relation of
    // the partial `W` would be kept (`string` to `W` related without its
    // string index) and accept `const u: W = str`; `W`'s facts asked while
    // its own members resolve are a cycle: the hook relates and keeps
    // nothing (D-895, D-896), so the assignment is TypeScript's TS2322 in
    // both modes.
    let partial = "export function f(str: string): number {\n  let v: W = { length: 1 } as W;\n  if (v) { return 0; }\n  interface W { [k: string]: number | W; [k: number]: typeof v; length: number }\n  const u: W = str;\n  return 1;\n}\n";
    for checked in [pin(partial), submilli(partial)] {
        assert_eq!(codes(&checked), ["TS2322"], "{:?}", checked.diagnostics);
    }
    // The answer while the members resolve (and the pending answer, D-894,
    // where no resolution on the stack holds the asker) takes a value as
    // possibly falsy, and the index signature keeps it: `typeof v` is `W`,
    // not the pin's `never`, here a type error TypeScript does not make (the
    // residue, I-776; at a target it may accept); `W`'s own facts, asked
    // once resolved, are the pin's.
    let kept = "export function f(): void {\n  let v: W = { length: 1 } as W;\n  if (v) { return; }\n  interface W { [k: string]: unknown; [k: number]: typeof v; length: number }\n  let w: W = { length: 1 } as W;\n  const z: never = w[0];\n  const q: false = !w;\n}\n";
    assert_eq!(pin(kept).diagnostics, Vec::<String>::new());
    let checked = submilli(kept);
    assert_eq!(codes(&checked), ["TS2322"], "{:?}", checked.diagnostics);
    assert!(checked.diagnostics.iter().all(|d| d.contains("'never'")));
    // Only the type whose members resolve is taken so (D-896): `K`,
    // resolved, is related while `W`'s members resolve, so `v` is the
    // pin's `K` and `{ 0: "s" }` is TypeScript's TS2322 in both modes.
    let other = "interface K { k: number }\nlet o: K = { k: 1 };\ninterface W { [k: number]: typeof v }\nlet v = o || \"s\";\nconst w: W = { 0: \"s\" };\n";
    for checked in [pin(other), submilli(other)] {
        assert_eq!(codes(&checked), ["TS2322"], "{:?}", checked.diagnostics);
    }
    // An inference begun inside `W`'s member resolution that asks for
    // `W`'s facts is circular (D-896): TypeScript's TS7022, where it would
    // otherwise keep `W | 1` in `W`'s index signature.
    let inferred = "interface W { [k: number]: typeof v; length: boolean }\ndeclare const w: W;\nlet v = w && 1;\n";
    assert_eq!(pin(inferred).diagnostics, Vec::<String>::new());
    let checked = submilli(inferred);
    assert_eq!(codes(&checked), ["TS7022"], "{:?}", checked.diagnostics);
}

#[test]
fn the_facts_asked_while_a_primitives_type_resolves_are_not_circular() {
    // A global `Number` that extends an inferred type asks, while its base
    // types resolve, for the facts of `o`, which no primitive is
    // assignable to: nothing is circular (TS7023, TS2310) in either mode
    // (D-893).
    let source = "interface Box { a?: boolean }\ndeclare const o: { k: number };\ndeclare const x: Box;\nfunction g() { return o && x; }\ninterface Number extends ReturnType<typeof g> {}\nconst probe = g();\n";
    let pin = pin(source);
    assert_eq!(pin.diagnostics, Vec::<String>::new());
    assert_eq!(pin.probes, ["Box"]);
    let submilli = submilli(source);
    assert!(!has(&submilli, "TS7023") && !has(&submilli, "TS2310"));
    assert_eq!(submilli.probes, ["Box"]);
}

#[test]
fn an_intersection_asked_while_its_member_resolves_is_not_circular() {
    // A `for-in`, an `=== undefined`, an `=== null` and an `== null` ask
    // only whether `x` may be `null` or `undefined`, while `C`'s base
    // resolves: no object's facts decide that (with `strictNullChecks`, an
    // object's possible facts have none of those bits), so the pin resolves
    // no member, and the hook relates none (D-893), and nothing is circular
    // (TS2310, TS2506, TS7024) in either mode.
    for test in [
        "for (const _ in x)",
        "if (x === undefined)",
        "if (x === null)",
        "if (x == null)",
    ] {
        let source = format!(
            "class Base {{}}\nfunction pick<A>(a: unknown, b: A): A {{ return b; }}\nclass C extends (() => {{ let x!: C & {{ d?: number }}; {test} {{ return pick(x, Base); }} return Base; }})() {{}}\n"
        );
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{test}");
        let submilli = submilli(&source);
        assert!(
            !has(&submilli, "TS2310") && !has(&submilli, "TS2506") && !has(&submilli, "TS7024"),
            "{test}: {submilli:?}"
        );
    }
}

#[test]
fn intersections_that_share_a_large_member_are_related_in_linear_time() {
    // Row `object-type-truthiness` relates each member of an intersection
    // once (D-893): `k` intersections share a member of `n` properties, one
    // with a required property no primitive has and one weak that shares
    // `toFixed` with a `number`, each tested by `!`.
    let program = |n: usize, k: usize| {
        let optional: String = (0..n).map(|i| format!(" a{i}?: number;")).collect();
        let mut source = format!(
            "interface R {{{optional} zz: number }}\ninterface W {{{optional} toFixed?: string }}\n"
        );
        for j in 0..k {
            write!(
                source,
                "declare const r{j}: R & {{ k{j}?: 1 }};\nconst x{j} = !r{j};\ndeclare const w{j}: W & {{ k{j}?: 1 }};\nconst y{j} = !w{j};\n"
            )
            .unwrap();
        }
        source
    };
    let time = |n: usize, k: usize| {
        let source = program(n, k);
        let started = std::time::Instant::now();
        let checked = submilli(&source);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        started.elapsed()
    };
    let small = time(1_000, 200);
    let large = time(8_000, 1_600);
    // 8x the program: each intersection relating its shared member would
    // take 64x.
    assert!(
        large < small * 14 + std::time::Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn the_facts_of_an_evolving_array_are_the_pins_in_both_modes() {
    // The narrowing of an optional chain asks for the facts of an evolving
    // array, which no relation takes (the corpus's
    // `narrowSwitchOptionalChainContainmentEvolvingArrayNoCrash1.ts`): its
    // facts are the pin's, and the check ends without an internal failure.
    let source = "let foo = [];\nswitch (foo?.length) {\n  case 1:\n    foo[0];\n}\nlet bar = [];\nswitch (bar?.length) {\n  case 1: {\n    bar.push(\"baz\");\n    const probe: string[] = bar;\n  }\n}\n";
    assert_eq!(pin(source).probes, ["string[]"]);
    assert_eq!(submilli(source).probes, ["string[]"]);
}

#[test]
fn a_spread_of_an_and_of_a_number_is_a_spread_of_a_number_in_submilli_mode() {
    // A consequence of row `and-falsy-operand`'s `number` (in place of the
    // pin's `0`, which a spread takes as copying nothing): `n && { x: n }`
    // may be a `number`, which TypeScript does not spread (TS2698), as
    // upstream does not; the repair `...(n ? { x: n } : {})` spreads an
    // object.
    let source = "export function f(n: number): number {\n  const probe = { ...n && { x: n } };\n  return 0;\n}\n";
    assert!(!has(&pin(source), "TS2698"));
    assert!(has(&submilli(source), "TS2698"));
    let repaired = source.replace("...n && { x: n }", "...(n ? { x: n } : {})");
    assert!(!has(&submilli(&repaired), "TS2698"));
}

// ---------------------------------------------------------------------
// PRF-019's absorbed sites (D-924): the cost of the cache's answers
// ---------------------------------------------------------------------

/// The times the checks of `source` take in `submilli` mode and in `pin`
/// mode, its diagnostics' codes in both asserted to be `codes`.
fn timed(source: &str, codes: &[&str]) -> (std::time::Duration, std::time::Duration) {
    let time = |profile: Profile| {
        let mode = format!("{profile:?}");
        let started = std::time::Instant::now();
        let checked = checked(source, profile);
        let elapsed = started.elapsed();
        let seen: Vec<&str> = checked
            .diagnostics
            .iter()
            .map(|d| d.split(':').next().unwrap())
            .collect();
        assert_eq!(seen, codes, "{mode}: {:#?}", checked.diagnostics.first());
        elapsed
    };
    (
        time(Profile::Submilli(Default::default())),
        time(Profile::Pin),
    )
}

/// Many sites of `c ? u : v` whose union the pin's cache of a union with
/// another type answers (`getUnionTypeEx`): each answer notes what the
/// reduction dropped, kept with the cache's entry and shared, and a pair
/// that held is not checked again. So the sites cost in `submilli` mode
/// what they cost in `pin` mode, whatever the union's size (each costing
/// it, the notes would cost the sites times the members): where the
/// literal reduction alone drops (`v`'s literals for `string`), where the
/// subtype reduction drops (each `S` for its `K`), and where the reduction
/// fails at the pin's limit (TS2590, the error type).
#[test]
fn a_union_the_cache_answers_costs_no_more_with_more_members() {
    let literals = |members: usize| {
        let mut source = String::from("type V = \"s0\"");
        for i in 1..members {
            let _ = write!(source, " | \"s{i}\"");
        }
        source.push_str(";\n");
        for f in 0..8_000 {
            let _ = writeln!(
                source,
                "export function f{f}(c: boolean, u: string | number, v: V) {{\n  const r = c ? u : v;\n  return r;\n}}"
            );
        }
        timed(&source, &[])
    };
    let subclasses = |members: usize, codes: &[&str]| {
        let mut source = String::new();
        for i in 0..members {
            let _ = writeln!(
                source,
                "class K{i} {{\n  k{i} = {i};\n}}\nclass S{i} extends K{i} {{\n  s{i} = {i};\n}}"
            );
        }
        let union = |prefix: &str| {
            (0..members)
                .map(|i| format!("{prefix}{i}"))
                .collect::<Vec<_>>()
                .join(" | ")
        };
        let _ = writeln!(source, "type U = {};\ntype V = {};", union("K"), union("S"));
        for f in 0..8_000 {
            let _ = writeln!(
                source,
                "export function f{f}(c: boolean, u: U, v: V) {{\n  const r = c ? u : v;\n  return r;\n}}"
            );
        }
        timed(&source, codes)
    };
    for (case, (ours, pin)) in [
        ("literals", literals(800)),
        ("subclasses", subclasses(400, &[])),
        ("the limit", subclasses(1_600, &["TS2590"])),
    ] {
        eprintln!("{case}: {ours:?} against {pin:?}");
        assert!(
            ours < pin * 2 + std::time::Duration::from_millis(400),
            "{case}: {ours:?} against {pin:?}"
        );
    }
}

/// A site whose operand is of a union of many plain shapes, each absorbed
/// into a class: one error at the operand, whatever the union's size (an
/// error per member at one place would cost the diagnostics' collection
/// the square of the members).
#[test]
fn a_union_typed_operand_costs_one_error_whatever_its_members() {
    let mut source = String::from("class K {\n  x = 0;\n}\ntype U =");
    for i in 0..4_000 {
        let _ = write!(source, " | {{ x: number; t{i}: number }}");
    }
    source.push_str(";\nexport function f(k: K, u: U) {\n  return [k, u, k];\n}\n");
    let started = std::time::Instant::now();
    let ours = submilli(&source);
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = pin(&source);
    let pin_time = started.elapsed();
    assert_eq!(pin.diagnostics, Vec::<String>::new());
    let codes: Vec<&str> = ours
        .diagnostics
        .iter()
        .map(|d| d.split(':').next().unwrap())
        .collect();
    assert_eq!(codes, ["TS2322"], "{:#?}", ours.diagnostics.first());
    assert!(
        ours_time < pin_time * 2 + std::time::Duration::from_millis(400),
        "{ours_time:?} against {pin_time:?}"
    );
}

/// An array literal of many operands of distinct unions' types, absorbed
/// into a class (each a subclass with `null`, quiet; each a plain shape
/// with `null`, rejected): each dropped member finds its operand through
/// one index of the literal's union operands, and its slot in the note's
/// plan by a map, so the sites cost in `submilli` mode what they cost in
/// `pin` mode, but the errors.
#[test]
fn many_union_typed_operands_cost_what_the_pin_s_union_costs() {
    for (operand, count, rejected) in [
        ("S{i} | null", 16_000, false),
        ("{ x: number; t{i}: number } | null", 64_000, true),
    ] {
        let mut source = String::from("class K {\n  x = 0;\n}\n");
        let mut parameters = String::from("k: K");
        let mut elements = String::from("k");
        for i in 0..count {
            if !rejected {
                let _ = writeln!(source, "class S{i} extends K {{\n  t{i} = 0;\n}}");
            }
            let ty = operand.replace("{i}", &i.to_string());
            let _ = write!(parameters, ", u{i}: {ty}");
            let _ = write!(elements, ", u{i}");
        }
        let _ = writeln!(
            source,
            "export function f({parameters}) {{\n  return [{elements}];\n}}"
        );
        let started = std::time::Instant::now();
        let ours = submilli(&source);
        let ours_time = started.elapsed();
        let started = std::time::Instant::now();
        let pin = pin(&source);
        let pin_time = started.elapsed();
        assert_eq!(pin.diagnostics, Vec::<String>::new());
        assert_eq!(
            ours.diagnostics.is_empty(),
            !rejected,
            "{:#?}",
            ours.diagnostics.first()
        );
        // (The rejected form reports an error at each operand, which the
        // pin's program does not make.)
        let factor = if rejected { 4 } else { 2 };
        assert!(
            ours_time < pin_time * factor + std::time::Duration::from_millis(400),
            "{operand}: {ours_time:?} against {pin_time:?}"
        );
    }
}

/// Many rejected sites of one large union of plain shapes absorbed into a
/// class (`c ? u : k`, whose union the pin's cache answers, and `[k, u]`):
/// the first site's note walks the union's members, a later one of its
/// shape takes the plan (one error at `u`), so a site costs no more with
/// more members.
#[test]
fn many_rejected_sites_of_one_large_union_cost_no_more_with_more_members() {
    // (The returns of the last form differ in order and number from one
    // function to the next, of the same two types: the pin's cache
    // answers each.)
    for site in ["c ? u : k", "[k, u]", "returns"] {
        let mut source = String::from("class K {\n  x = 0;\n}\ntype U =");
        for i in 0..4_000 {
            let _ = write!(source, " | {{ x: number; t{i}: number }}");
        }
        source.push_str(";\ndeclare function g(): U;\n");
        for f in 0..8_000 {
            if site == "returns" {
                let _ = writeln!(source, "export function f{f}(c: number, k: K) {{");
                for bit in 0..3 {
                    let value = if (f >> bit) & 1 == 1 { "g()" } else { "k" };
                    let _ = writeln!(source, "  if (c === {bit}) return {value};");
                }
                let _ = writeln!(source, "  if (c === 3) return g();\n  return k;\n}}");
            } else {
                let _ = writeln!(
                    source,
                    "export function f{f}(c: boolean, k: K, u: U) {{\n  const r = {site};\n  return r;\n}}"
                );
            }
        }
        let started = std::time::Instant::now();
        let ours = submilli(&source);
        let ours_time = started.elapsed();
        let started = std::time::Instant::now();
        let pin = pin(&source);
        let pin_time = started.elapsed();
        assert_eq!(pin.diagnostics, Vec::<String>::new());
        assert_eq!(
            ours.diagnostics.len(),
            8_000,
            "{:#?}",
            ours.diagnostics.first()
        );
        eprintln!("{site}: {ours_time:?} against {pin_time:?}");
        // (Each site reports an error, which the pin's program does not.)
        assert!(
            ours_time < pin_time * 4 + std::time::Duration::from_millis(400),
            "{site}: {ours_time:?} against {pin_time:?}"
        );
    }
}

/// Many rejected array literals of one large union and a literal of
/// another value at each (`[1, u]`, `[2, u]`): the pin's cache answers
/// each by the literal's widened type, and the notes share one shape by
/// the operands' keys (a `number`, a `string`), so a site costs no more
/// with more members.
#[test]
fn many_array_literals_of_distinct_literals_cost_what_the_pin_s_cached_union_costs() {
    for literal in ["{i}", "\"s{i}\""] {
        let mut source = String::from("class K {\n  x = 0;\n}\ntype U = K");
        for i in 0..4_000 {
            let _ = write!(source, " | {{ x: number; t{i}: number }}");
        }
        source.push_str(";\n");
        for i in 0..8_000 {
            let value = literal.replace("{i}", &i.to_string());
            let _ = writeln!(
                source,
                "export function f{i}(u: U) {{\n  const r = [{value}, u];\n  return r;\n}}"
            );
        }
        let started = std::time::Instant::now();
        let ours = submilli(&source);
        let ours_time = started.elapsed();
        let started = std::time::Instant::now();
        let pin = pin(&source);
        let pin_time = started.elapsed();
        assert_eq!(pin.diagnostics, Vec::<String>::new());
        assert_eq!(
            ours.diagnostics.len(),
            8_000,
            "{:#?}",
            ours.diagnostics.first()
        );
        eprintln!("{literal}: {ours_time:?} against {pin_time:?}");
        // (Each site reports an error, which the pin's program does not;
        // a walk of the union per site took 3.7 times the pin's.)
        assert!(
            ours_time < pin_time * 2 + std::time::Duration::from_millis(400),
            "{literal}: {ours_time:?} against {pin_time:?}"
        );
    }
}

/// Many evolving arrays of one large final type, each written once with
/// a value of the union: the pin makes one evolving type and one final
/// type for them all, and the check shares their dropped members (once
/// per evolving type: every pair held, or one shape's plan), so an array
/// costs no more with more members. Subclasses hold (no error); plain
/// shapes do not (one error per array, at its write).
#[test]
fn many_evolving_arrays_of_one_large_final_type_cost_what_the_pin_s_cost() {
    for (subclasses, arrays) in [(true, 8_000), (false, 4_000)] {
        let mut source = String::from("class K {\n  x = 0;\n}\n");
        for i in 0..4_000 {
            if subclasses {
                let _ = writeln!(source, "class S{i} extends K {{\n  t{i} = 0;\n}}");
            }
        }
        source.push_str("type U = K");
        for i in 0..4_000 {
            if subclasses {
                let _ = write!(source, " | S{i}");
            } else {
                let _ = write!(source, " | {{ x: number; t{i}: number }}");
            }
        }
        source.push_str(";\n");
        for f in 0..arrays {
            let _ = writeln!(
                source,
                "export function f{f}(u: U): number {{\n  const xs = [];\n  xs.push(u);\n  const r = xs;\n  return r.length;\n}}"
            );
        }
        let started = std::time::Instant::now();
        let ours = submilli(&source);
        let ours_time = started.elapsed();
        let started = std::time::Instant::now();
        let pin = pin(&source);
        let pin_time = started.elapsed();
        assert_eq!(pin.diagnostics, Vec::<String>::new());
        let expected = if subclasses { 0 } else { arrays };
        assert_eq!(
            ours.diagnostics.len(),
            expected,
            "{:#?}",
            ours.diagnostics.first()
        );
        eprintln!("subclasses {subclasses}: {ours_time:?} against {pin_time:?}");
        let factor = if subclasses { 2 } else { 4 };
        assert!(
            ours_time < pin_time * factor + std::time::Duration::from_millis(400),
            "subclasses {subclasses}: {ours_time:?} against {pin_time:?}"
        );
    }
}

/// The codes of the diagnostics of `files` (a path and a text each),
/// checked as the command line's modules in `profile`'s mode.
fn checked_files(files: &[(String, String)], profile: Profile) -> Vec<String> {
    let modules: Vec<SourceModule<'_>> = files
        .iter()
        .enumerate()
        .map(|(index, (path, text))| SourceModule {
            path,
            file: FileId(u32::try_from(index).unwrap()),
            text,
            edits: &[],
        })
        .collect();
    let runtime = RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let resolution = Resolution::new(Modules::Files, &scope);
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
    boundary::check_program_with_checker(options, |_, _, diagnostics| {
        diagnostics
            .iter()
            .map(|diagnostic| format!("TS{}", diagnostic.code))
            .collect()
    })
    .unwrap()
}

/// The entries of a container are held alike in each order of a program's files,
/// where a class of one of them has its own `entries()` (D-1339).
#[test]
fn the_entries_of_a_container_are_held_alike_in_each_order_of_files() {
    let site = (
        "/a.ts".to_string(),
        "const m = new Map<string, number>();\nexport const x: Iterator<[string, number | string]> = m.entries();\n".to_string(),
    );
    let with = |gives: &str| {
        let class = format!(
            "export class Z extends Map<string, number> {{ override entries(): Iterator<[string, number]> {{ return {gives}; }} }}\nconst z = new Z();\nexport const y: Iterator<[string, number | string]> = z.entries();\n"
        );
        ("/b.ts".to_string(), class)
    };
    let checked =
        |files: &[(String, String)]| checked_files(files, Profile::Submilli(Default::default()));
    // (One error, the site's of any `Map`; what `Z` makes is told by its method.)
    let makes = with("super.entries()");
    assert_eq!(checked(&[site.clone(), makes.clone()]), ["TS2322"]);
    assert_eq!(checked(&[makes.clone(), site.clone()]), ["TS2322"]);
    assert_eq!(checked(&[makes]), Vec::<String>::new());
    let none = ("/b.ts".to_string(), "export const n = 1;\n".to_string());
    assert_eq!(checked(&[site.clone(), none.clone()]), Vec::<String>::new());
    assert_eq!(checked(&[none, site]), Vec::<String>::new());
}

/// Each member of a literal that a spread after it may have too is told by the
/// names of the literal's members, found once (D-1340).
#[test]
fn many_members_before_a_spread_that_may_have_them_cost_what_the_pin_s_cost() {
    let mut members = String::new();
    for i in 0..3_000 {
        let _ = write!(members, "o{i}: {{ v: \"a\" }}, ");
    }
    let source = format!(
        "const b = [1].length > 3;\nexport const x: {{ o0: {{ v: string | null }} }} = {{ {members}...(b && {{ {members} }}) }};\n"
    );
    let files = [("/main.ts".to_string(), source)];
    let started = std::time::Instant::now();
    let ours = checked_files(&files, Profile::Submilli(Default::default()));
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = checked_files(&files, Profile::Pin);
    let pin_time = started.elapsed();
    assert_eq!((ours, pin), (Vec::new(), Vec::new()));
    eprintln!("{ours_time:?} against {pin_time:?}");
    assert!(
        ours_time < pin_time * 3 + std::time::Duration::from_millis(400),
        "{ours_time:?} against {pin_time:?}"
    );
}

/// Many files, each with a site of one large union of another module's
/// types, absorbed into a class (`c ? u : k`): the pin's cache of the
/// union is the program's, and so are the strict check's pairs that held
/// and its plans, so a file costs no more with more members. Subclasses
/// hold (no error); plain shapes do not (one error per file).
#[test]
fn many_files_of_one_large_union_cost_what_the_pin_s_cached_union_costs() {
    for subclasses in [true, false] {
        let mut common = String::from("export class K {\n  x = 1;\n}\n");
        let mut union = String::from("export type U = K");
        for i in 0..4_000 {
            if subclasses {
                let _ = writeln!(common, "export class S{i} extends K {{\n  y{i} = 0;\n}}");
                let _ = write!(union, " | S{i}");
            } else {
                let _ = write!(union, " | {{ x: number; y{i}: 0 }}");
            }
        }
        common.push_str(&union);
        common.push_str(";\n");
        let mut files = vec![("/common.ts".to_string(), common)];
        for f in 0..4_000 {
            files.push((
                format!("/f{f}.ts"),
                "import { K, U } from \"./common\";\nexport function f(c: boolean, u: U, k: K) {\n  const r = c ? u : k;\n  return r;\n}\n".to_string(),
            ));
        }
        let started = std::time::Instant::now();
        let ours = checked_files(&files, Profile::Submilli(Default::default()));
        let ours_time = started.elapsed();
        let started = std::time::Instant::now();
        let pin = checked_files(&files, Profile::Pin);
        let pin_time = started.elapsed();
        assert_eq!(pin, Vec::<String>::new());
        let expected = if subclasses { 0 } else { 4_000 };
        assert_eq!(ours.len(), expected, "{:#?}", ours.first());
        eprintln!("subclasses {subclasses}: {ours_time:?} against {pin_time:?}");
        // (A walk of the union per file took 19 times the pin's, quiet.)
        assert!(
            ours_time < pin_time * 2 + std::time::Duration::from_millis(400),
            "subclasses {subclasses}: {ours_time:?} against {pin_time:?}"
        );
    }
}

/// Many rejected array literals of one large union and a `unique symbol`
/// of its own at each (`[s0, u]`, `[s1, u]`): the pin's union takes each
/// symbol widened (`symbol`), and the notes share one plan by the union
/// types alone (a site's own keys are checked at its operands), so a site
/// costs what the pin's does, whatever its members.
#[test]
fn many_array_literals_of_distinct_unique_symbols_cost_what_the_pin_s_costs() {
    let mut source = String::from("class K {\n  x = 0;\n}\ntype U = K");
    for i in 0..4_000 {
        let _ = write!(source, " | {{ x: number; t{i}: number }}");
    }
    source.push_str(";\n");
    for i in 0..8_000 {
        let _ = writeln!(
            source,
            "declare const s{i}: unique symbol;\nexport function f{i}(u: U) {{\n  const r = [s{i}, u];\n  return r;\n}}"
        );
    }
    let files = [("/main.ts".to_string(), source)];
    let started = std::time::Instant::now();
    let ours = checked_files(&files, Profile::Submilli(Default::default()));
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = checked_files(&files, Profile::Pin);
    let pin_time = started.elapsed();
    assert_eq!(pin, Vec::<String>::new());
    assert_eq!(ours.len(), 8_000, "{:#?}", ours.first());
    eprintln!("{ours_time:?} against {pin_time:?}");
    // (A walk of the union per site took 3.7 times the pin's.)
    assert!(
        ours_time < pin_time * 2 + std::time::Duration::from_millis(400),
        "{ours_time:?} against {pin_time:?}"
    );
}

/// Many evolving arrays of one evolving type, each written with the union
/// and two values of its members' own types, a distinct pair each: the
/// arrays share one plan by the writes' union types alone (each array's
/// own keys are checked at its writes), so an array costs what the pin's
/// does, whatever the union's members.
#[test]
fn many_evolving_arrays_of_distinct_writes_cost_what_the_pin_s_cost() {
    let mut source = String::from("class K {\n  x = 0;\n}\n");
    for i in 0..4_000 {
        let _ = writeln!(source, "type T{i} = {{ x: number; t{i}: number }};");
    }
    source.push_str("type U = K");
    for i in 0..4_000 {
        let _ = write!(source, " | T{i}");
    }
    source.push_str(";\n");
    let mut arrays = 0;
    'pairs: for j in 0..130 {
        for k in (j + 1)..130 {
            if arrays == 8_000 {
                break 'pairs;
            }
            let _ = writeln!(
                source,
                "export function f{arrays}(u: U, a: T{j}, b: T{k}): number {{\n  const xs = [];\n  xs.push(u);\n  xs.push(a);\n  xs.push(b);\n  const r = xs;\n  return r.length;\n}}"
            );
            arrays += 1;
        }
    }
    let started = std::time::Instant::now();
    let ours = submilli(&source);
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = pin(&source);
    let pin_time = started.elapsed();
    assert_eq!(pin.diagnostics, Vec::<String>::new());
    // (Each array: its two members at their writes, the rest at `u`.)
    assert_eq!(
        ours.diagnostics.len(),
        3 * arrays,
        "{:#?}",
        ours.diagnostics.first()
    );
    eprintln!("{ours_time:?} against {pin_time:?}");
    // (A walk of the union per array took 4.5 times the pin's.)
    assert!(
        ours_time < pin_time * 2 + std::time::Duration::from_millis(400),
        "{ours_time:?} against {pin_time:?}"
    );
}

/// Many rejected sites of one union of many object literals' types (each
/// a namespace's `const`), whose union with a class the pin's cache
/// answers (`c ? g() : k`): whether a literal of the base is inside a
/// site's node is asked of those within its text alone, so a site costs no
/// more with more literals.
#[test]
fn many_sites_of_a_union_of_object_literals_cost_no_more_with_more_literals() {
    let mut source = String::from("class K {\n  x = 1;\n}\ndeclare const k: K;\n");
    for i in 0..4_000 {
        let _ = writeln!(
            source,
            "namespace N{i} {{\n  export const l = {{ x: 1, y{i}: 0 }};\n}}"
        );
    }
    source.push_str("type U = typeof N0.l");
    for i in 1..4_000 {
        let _ = write!(source, " | typeof N{i}.l");
    }
    source.push_str(";\ndeclare function g(): U;\n");
    for f in 0..8_000 {
        let _ = writeln!(
            source,
            "export function r{f}(c: boolean) {{\n  const v = c ? g() : k;\n  return v;\n}}"
        );
    }
    let files = [("/main.ts".to_string(), source)];
    let started = std::time::Instant::now();
    let ours = checked_files(&files, Profile::Submilli(Default::default()));
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = checked_files(&files, Profile::Pin);
    let pin_time = started.elapsed();
    assert_eq!(pin, Vec::<String>::new());
    assert_eq!(ours.len(), 8_000, "{:#?}", ours.first());
    eprintln!("{ours_time:?} against {pin_time:?}");
    // (A scan of every literal per site took 7 times the pin's.)
    assert!(
        ours_time < pin_time * 2 + std::time::Duration::from_millis(200),
        "{ours_time:?} against {pin_time:?}"
    );
}

/// Many sites of one large union, absorbed into a class, each with a small
/// union of two of its members of its own (`[k, u, v0]`, `[k, u, v1]`, an
/// evolving array written `u` then `v0`, and `x ?? v0` of a left of the
/// large union): the sites share their reduction's (or evolving type's)
/// base, and each adds the chain of its own small union, so a site costs
/// what the pin's does, whatever the large union's members. (A plan per
/// list of the site's union keys held every member: 1.2 GB at 1,000 sites
/// of 4,000 members, 3.5 times the pin's time. Whether `x ?? v0`'s union
/// has every member is answered by its size, not a walk of the base.)
#[test]
fn many_sites_of_distinct_small_unions_of_one_large_union_cost_what_the_pin_s_cost() {
    for form in ["array", "evolving", "logical"] {
        let mut source = String::from("class K {\n  x = 0;\n}\ntype U = K");
        for i in 0..4_000 {
            let _ = write!(source, " | T{i}");
        }
        source.push_str(";\n");
        for i in 0..4_000 {
            let _ = writeln!(source, "type T{i} = {{ x: number; t{i}: number }};");
        }
        for f in 0..1_000 {
            let (a, b) = (f * 3, f * 3 + 1);
            let _ = writeln!(source, "type V{f} = T{a} | T{b} | null;");
            if form == "logical" {
                let _ = writeln!(
                    source,
                    "export function f{f}(x: U | undefined, v: V{f}) {{\n  const r = x ?? v;\n  return r;\n}}"
                );
            } else if form == "evolving" {
                let _ = writeln!(
                    source,
                    "export function f{f}(u: U, v: V{f}): number {{\n  const xs = [];\n  xs.push(u);\n  xs.push(v);\n  const r = xs;\n  return r.length;\n}}"
                );
            } else {
                let _ = writeln!(
                    source,
                    "export function f{f}(k: K, u: U, v: V{f}) {{\n  const r = [k, u, v];\n  return r;\n}}"
                );
            }
        }
        let files = [("/main.ts".to_string(), source)];
        let started = std::time::Instant::now();
        let ours = checked_files(&files, Profile::Submilli(Default::default()));
        let ours_time = started.elapsed();
        let started = std::time::Instant::now();
        let pin = checked_files(&files, Profile::Pin);
        let pin_time = started.elapsed();
        assert_eq!(pin, Vec::<String>::new());
        assert!(
            !ours.is_empty() && ours.iter().all(|code| code == "TS2322"),
            "{:#?}",
            ours.first()
        );
        eprintln!(
            "{form}: {} errors, {ours_time:?} against {pin_time:?}",
            ours.len()
        );
        assert!(
            ours_time < pin_time * 2 + std::time::Duration::from_millis(200),
            "{form}: {ours_time:?} against {pin_time:?}"
        );
    }
}

/// Many sites `h() ?? g()`, whose union the pin's cache of a union with a
/// union answers: `g()`'s union has each member but one, the left's, which
/// comes last. The scan of the members no union of the site has starts
/// where the list of union types' last stopped passing members, so a site
/// costs no more with more members. (Each site passed every member of
/// `g()`'s union first: 1.24 s against 0.04 s at 8,000 members.)
#[test]
fn many_sites_of_a_left_member_after_a_large_union_cost_no_more_with_more_members() {
    let mut source = String::from("class K {\n  x = 1;\n}\n");
    for i in 0..8_000 {
        let _ = writeln!(source, "type T{i} = {{ x: number; t{i}: number }};");
    }
    source.push_str("type V = K");
    for i in 0..8_000 {
        let _ = write!(source, " | T{i}");
    }
    source.push_str(
        ";\ndeclare function g(): V;\ndeclare function h(): { x: number; l: number } | undefined;\n",
    );
    for f in 0..8_000 {
        let _ = writeln!(
            source,
            "export function f{f}() {{\n  return h() ?? g();\n}}"
        );
    }
    let files = [("/main.ts".to_string(), source)];
    let started = std::time::Instant::now();
    let ours = checked_files(&files, Profile::Submilli(Default::default()));
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = checked_files(&files, Profile::Pin);
    let pin_time = started.elapsed();
    assert_eq!(pin, Vec::<String>::new());
    assert_eq!(ours.len(), 16_000, "{:#?}", ours.first());
    eprintln!("{ours_time:?} against {pin_time:?}");
    // (Each site reports two errors, which the pin's program does not:
    // 0.31 s against 0.10 s on GitHub's runner. The defect above is past this
    // limit still, 1.24 s against 0.48 s.)
    assert!(
        ours_time < pin_time * 2 + std::time::Duration::from_millis(400),
        "{ours_time:?} against {pin_time:?}"
    );
}

/// The source of `sites` functions of `body` (`{f}` their number) after
/// `class K`, `members` plain shapes `T{i}`, `type V = K | T0 | ...` and
/// `prelude`.
fn sites_of_a_large_union(members: usize, prelude: &str, sites: usize, body: &str) -> String {
    let mut source = String::from("class K {\n  x = 1;\n}\n");
    source.push_str(prelude);
    for i in 0..members {
        let _ = writeln!(source, "type T{i} = {{ x: number; t{i}: number }};");
    }
    source.push_str("type V = K");
    for i in 0..members {
        let _ = write!(source, " | T{i}");
    }
    source.push_str(";\ndeclare function g(): V;\ndeclare const c: boolean;\n");
    for f in 0..sites {
        let _ = writeln!(source, "{}", body.replace("{f}", &f.to_string()));
    }
    source
}

/// The times of `source` checked in `submilli` and `pin` mode, its
/// `submilli` codes asserted to be `errors` TS2322 and the pin's none.
fn timed_files(source: String, errors: usize) -> (std::time::Duration, std::time::Duration) {
    let files = [("/main.ts".to_string(), source)];
    let started = std::time::Instant::now();
    let ours = checked_files(&files, Profile::Submilli(Default::default()));
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = checked_files(&files, Profile::Pin);
    let pin_time = started.elapsed();
    assert_eq!(pin, Vec::<String>::new());
    assert_eq!(ours.len(), errors, "{:#?}", ours.first());
    assert!(ours.iter().all(|code| code == "TS2322"), "{ours:#?}");
    (ours_time, pin_time)
}

/// Many sites of two union types of one reduction, the second's members
/// the first's and one more (`c ? g() : gb()`, and an evolving array
/// written `g()` then `gb()`), whose union the pin's cache answers: a
/// list of union types scans the second's members the first claims once,
/// so a site costs no more with more members. And many sites of an
/// operand's own type whose member comes before the union's (`c ? lf() :
/// g()`, and returns of both): the member is kept for the list, not walked
/// past again. (Each site passed every member of `g()`'s union: 1.2 s
/// against 0.04 s at 8,000 members.)
#[test]
fn many_sites_of_members_another_slot_takes_cost_no_more_with_more_members() {
    let two = "declare function gb(): V | { x: number; l: number };\n";
    let own = "type L0 = { x: number; l: number };\ndeclare function lf(): L0;\n";
    for (case, prelude, body, errors) in [
        (
            "two unions",
            two,
            "export function f{f}() {\n  return c ? g() : gb();\n}",
            16_000,
        ),
        (
            "two unions, evolving",
            two,
            "export function f{f}(): number {\n  const xs = [];\n  xs.push(g());\n  xs.push(gb());\n  const r = xs;\n  return r.length;\n}",
            16_000,
        ),
        (
            "own first",
            own,
            "export function f{f}() {\n  return c ? lf() : g();\n}",
            16_000,
        ),
        (
            "own first, returns",
            own,
            "export function f{f}() {\n  if (c) return lf();\n  return g();\n}",
            16_000,
        ),
    ] {
        let source = sites_of_a_large_union(8_000, prelude, 8_000, body);
        let (ours, pin) = timed_files(source, errors);
        eprintln!("{case}: {ours:?} against {pin:?}");
        // (A site reports one or two errors, which the pin's program does
        // not.)
        assert!(
            ours < pin * 2 + std::time::Duration::from_millis(400),
            "{case}: {ours:?} against {pin:?}"
        );
    }
}

/// Many sites of a union whose members' pairs a cached failure of the
/// strict check left undecided (`C`'s base expression resolves `P`'s
/// relation to `O`): the absorbed sites are decided as the deferred sites
/// are, once per pair, and each site reports one error at its operand, so
/// the sites cost what the pin's do. (Each site checked and deferred
/// every member again, an error each: 1.09 s against 0.009 s at 200
/// members and 200 sites.)
#[test]
fn many_sites_of_members_left_undecided_cost_what_the_pin_s_cost() {
    let mut source = String::from(
        "function mk(x: unknown) {\n  return class {};\n}\ntype O = { p: object };\nfunction f(x: O): number {\n  return 1;\n}\ntype P = { p: Partial<C> };\nclass C extends mk(f(null as unknown as P)) {}\ntype Y = { q: O };\n",
    );
    source.push_str("type V = Y");
    for i in 0..400 {
        let _ = write!(source, " | X{i}");
    }
    source.push_str(";\n");
    for i in 0..400 {
        let _ = writeln!(source, "type X{i} = {{ q: P; t{i}: number }};");
    }
    source.push_str("declare function g(): V;\ndeclare const c: boolean;\ndeclare const y: Y;\n");
    for s in 0..400 {
        let _ = writeln!(
            source,
            "export function s{s}() {{\n  return c ? g() : y;\n}}"
        );
    }
    let files = [("/main.ts".to_string(), source)];
    let started = std::time::Instant::now();
    let ours = checked_files(&files, Profile::Submilli(Default::default()));
    let ours_time = started.elapsed();
    let started = std::time::Instant::now();
    let pin = checked_files(&files, Profile::Pin);
    let pin_time = started.elapsed();
    assert_eq!(pin, Vec::<String>::new());
    let absorbed = ours.iter().filter(|code| *code == "TS2322").count();
    assert_eq!(absorbed, 400, "{ours:#?}");
    eprintln!("{ours_time:?} against {pin_time:?}");
    assert!(
        ours_time < pin_time * 2 + std::time::Duration::from_millis(400),
        "{ours_time:?} against {pin_time:?}"
    );
}
