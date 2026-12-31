//! What a type's refusal names (INT-461, D-1855 to D-1862): the part of the
//! type that a decided row rejects, beside an error's `any` too; the syntax
//! the pin rejects, which has the pin's error alone; and the types that lower
//! since: one of no name that holds itself, an interface's `this`, a string
//! mapping of a mapping, a package's `declare` of a type.
//! The parity crate runs the forms that lower
//! (`submilli-tsc-contract-parity/tests/lowering/1458_*` to `1464_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{typecheck_checked, typecheck_to_typed_ast};
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    typecheck_checked(source, FILE).unwrap()
}

fn messages(source: &str) -> Vec<String> {
    diagnostics(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// `source` lowers with no diagnostic.
#[track_caller]
fn lowered(source: &str) {
    let (_, found) = typecheck_to_typed_ast(source, FILE);
    assert!(found.is_empty(), "{source}\n{found:#?}");
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The one refusal of `source` is of `construct`, with one note alone at its
/// own place, which holds `row`.
#[track_caller]
fn refused_for(source: &str, construct: &str, row: &str) {
    let found = diagnostics(source);
    let refusals: Vec<&Diagnostic> = found
        .iter()
        .filter(|diagnostic| diagnostic.message == not_lowered(construct))
        .collect();
    let [refusal] = refusals[..] else {
        panic!("{source}\n{found:#?}");
    };
    let named = refusal
        .notes
        .iter()
        .filter(|(span, note)| *span == refusal.span && note.contains(row))
        .count();
    assert_eq!(named, 1, "{source}\n{refusal:#?}");
}

#[test]
fn a_refused_type_names_the_part_a_row_rejects() {
    for (source, construct, row) in [
        (
            "class C { x = 1; }\nfunction f(c: { k: typeof C }): void {}",
            "the type `{ k: typeof C; }`",
            "row `construct-signatures`",
        ),
        (
            "type A = { s: symbol };\nfunction f(c: A[]): void {}",
            "the type `A`",
            "row `symbols`",
        ),
        (
            "interface Has { a: any }\nfunction f<S extends { [k in string | symbol]: Has }>(s: S): void {}",
            "the type `{ [x: string]: Has; [x: symbol]: Has; }`",
            "row `symbols`",
        ),
        (
            "function f(c: { k: { (): void; p: number } }): void {}",
            "the type `{ k: { (): void; p: number; }; }`",
            "row `function-expando`",
        ),
        (
            "class Item { x = 1; }\nconst xs: Item[] = [];\nconst h: { f: typeof xs.flat } = { f: xs.flat };",
            "the type `{ f: <A, D extends number = 1>(this: A, depth?: D | undefined) => FlatArray<A, D>[]; }`",
            "row `this-outside-class`",
        ),
        (
            "type G<T> = T extends (<P extends string>(p: P) => infer R extends P) ? R : never;\nfunction f<T>(x: G<T>): void {}",
            "the type `G<T>`",
            "CD-163",
        ),
        (
            "function f(r: Record<string, <T>(x: T) => T>): void {}",
            "the type `Record<string, <T>(x: T) => T>`",
            "row `generic-value-conversions`",
        ),
    ] {
        refused_for(source, construct, row);
    }
    // The same shapes without that part lower.
    for source in [
        "class C { x = 1; }\nfunction f(c: { k: () => C }): void {}",
        "type A = { s: string };\nfunction f(c: A[]): void {}",
        "function f(c: { k: () => void }): void {}",
        "type G<T> = T extends (<P extends string>(p: P) => infer R extends string) ? R : never;\nfunction f<T>(x: G<T>): void {}",
        "function f(r: Record<string, (x: number) => number>): void {}",
    ] {
        lowered(source);
    }
}

#[test]
fn a_type_with_an_errors_any_names_the_part_beside_it() {
    // Refused once the error is fixed too, so it keeps its error.
    for (value, part, row) in [
        ("1 as unknown as symbol", "symbol", "row `symbols`"),
        (
            "1 as unknown as [string, ...number[]]",
            "[string, ...number[]]",
            "row `tuple-rest`",
        ),
        (
            "1 as unknown as { (a: string): string; (a: number): number }",
            "{ (a: string): string; (a: number): number; }",
            "row `overloads`",
        ),
        ("C", "typeof C", "row `construct-signatures`"),
    ] {
        refused_for(
            &format!("class C {{ x = 1; }}\nconst o = {{ a: nope, b: {value} }};"),
            &format!("the type `{{ a: any; b: {part}; }}`"),
            row,
        );
    }
    // With no such part the error is alone.
    assert_eq!(
        messages("const o = { a: nope, b: 1, c: [\"s\"], d: (x: number) => x };"),
        ["Cannot find name 'nope'."]
    );
}

#[test]
fn syntax_the_pin_rejects_has_the_pins_error_alone() {
    for source in [
        "abstract class B { abstract n(x = 1): number; }",
        "function f(): void { export const x = 1; }",
        "{ export function g(): number { return 1; } }",
        "declare function g(): number { return 1; }",
        "function f(xs: number[]): void { for (var of xs) {} }",
        "class C { #x = 1; m(o: object): boolean { return (#x) in o; } }",
        "import a = require(\"x\");\nconst b = a;",
    ] {
        let found = messages(source);
        assert!(
            !found.is_empty() && !found.iter().any(|message| message.contains("cannot lower")),
            "{source}\n{found:#?}"
        );
    }
    // A name a `namespace` declares is refused with it, once.
    assert_eq!(
        messages("namespace N { export const x = 1; }\nconst y = N.x;\nconst z = [N.x];"),
        [not_lowered("a `ModuleDeclaration`")]
    );
    // The forms beside them lower.
    for source in [
        "abstract class B { abstract n(x?: number): number; }",
        "function f(): void { const x = 1; }",
        "function f(xs: number[]): void { for (const x of xs) {} }",
        "class C { #x = 1; m(o: object): boolean { return #x in o; } }",
    ] {
        lowered(source);
    }
}

#[test]
fn a_type_of_no_name_that_holds_itself_lowers() {
    for source in [
        "function f() { return f; }",
        "const o = { self() { return o; }, n: 1 };",
        // I-3151, whose run is past the back end's limit (I-2309).
        "type A = Partial<Set<A>>;\ntype D<X> = Partial<{ a: D<X>; x: X }>;\nconst y: D<A> = {};",
        "type A = Partial<Set<A>>;\ntype D<X> = 1 extends 2 ? 1 : Pick<{ a: D<X>; x: X }, \"a\" | \"x\">;\nconst e = <P,>(p: P): D<A> => null!;",
        "type A = Partial<Set<A>>;\nconst e = <P,>(p: { a: P }): { a: Readonly<A> } => null!;",
    ] {
        lowered(source);
    }
}

#[test]
fn an_alias_inside_a_type_that_does_not_lower_is_not_declared() {
    // The function's type holds itself inside the intersection, whose error's
    // `any` stops it: an alias made for a part names the intersection's, which
    // has no body.
    for parameter in ["(subkey: string)", "<T>(subkey: T)"] {
        let found = messages(&format!(
            "function recursive() {{ let x = {parameter} => recursive(); return x as typeof x & {{ p }}; }}"
        ));
        let [error, refusal] = &found[..] else {
            panic!("{found:#?}");
        };
        assert_eq!(error, "Member 'p' implicitly has an 'any' type.");
        assert!(refusal.contains("typeof x") || refusal.contains("& { p: any; }"));
    }
}

#[test]
fn a_key_of_a_type_parameter_is_read_without_symbol() {
    lowered(
        "function f<T>(k: keyof T): string { return (k as string) + k.toString() + String(k); }",
    );
    lowered("function f<T, K extends keyof T>(k: K): string { return k as string; }");
    // A `symbol` the program writes is refused where it is written.
    for source in [
        "function f<T>(k: keyof T | symbol): string { return String(k); }",
        "function f(k: string | symbol): string { return k.toString(); }",
    ] {
        let found = messages(source);
        assert!(
            found.iter().any(|message| message.contains("cannot lower")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_view_of_this_as_its_own_class_is_none() {
    lowered(
        "class Opt { v: number | undefined = 1; isSome(): this is Opt & { v: number } { return this.v !== undefined; } get(): number { if (this.isSome()) { return this.v; } return -1; } }",
    );
}

#[test]
fn types_that_hold_each_other_by_many_ways_are_each_written_once() {
    // Written out along each way between them, the types of nine such
    // methods took 3 GB.
    let mut source = String::from("const o = { n: 1,");
    for index in 0..40 {
        write!(source, " m{index}: () => ({{ o, i{index}: {index} }}),").unwrap();
    }
    source.push_str(" };\n");
    for (name, other) in [("p", "q"), ("q", "p")] {
        write!(source, "const {name} = {{ of_{name}: 1,").unwrap();
        for index in 0..40 {
            write!(source, " m{index}: () => {other},").unwrap();
        }
        source.push_str(" };\n");
    }
    let found = bounded(&source);
    assert!(found.is_empty(), "{:#?}", found.first());
}

/// `source`, of many types, is checked and lowered in bounded time.
#[track_caller]
fn bounded(source: &str) -> Vec<Diagnostic> {
    let started = Instant::now();
    let (_, found) = typecheck_to_typed_ast(source, FILE);
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    found
}

#[test]
fn many_types_that_hold_themselves_are_lowered_in_bounded_time() {
    let mut source = String::new();
    for index in 0..2_000 {
        writeln!(source, "function f{index}() {{ return f{index}; }}").unwrap();
        writeln!(
            source,
            "const o{index} = {{ self() {{ return o{index}; }}, n{index}: {index} }};"
        )
        .unwrap();
    }
    let found = bounded(&source);
    assert!(found.is_empty(), "{:#?}", found.first());
    // One that holds itself at many places.
    let mut source = String::from("const o = {");
    for index in 0..100 {
        write!(source, " m{index}() {{ return o; }},").unwrap();
    }
    source.push_str(" };");
    let found = bounded(&source);
    assert!(found.is_empty(), "{:#?}", found.first());
}

#[test]
fn the_parts_beside_an_any_are_looked_for_in_bounded_time() {
    // A wide type beside an error, read many times: its parts are walked for
    // the refusal of each place it is written at, no more.
    let mut source = String::from("interface W {");
    for index in 0..1_000 {
        write!(source, " p{index}: {{ a{index}: number }};").unwrap();
    }
    source.push_str(" }\nconst w: W = null!;\n");
    for index in 0..1_000 {
        writeln!(source, "const o{index} = {{ a: nope, w, n{index}: 1 }};").unwrap();
    }
    let found = bounded(&source);
    assert!(
        found
            .iter()
            .all(|diagnostic| diagnostic.message == "Cannot find name 'nope'."),
        "{:#?}",
        found.first()
    );
}

/// A type of no name that holds itself through a generic signature stays
/// refused (D-1857, INT-488): its alias inside the signature would name the
/// signature's type parameters where they are bound otherwise.
#[test]
fn a_type_that_holds_itself_through_a_generic_signature_is_refused() {
    let part = "inside a generic function type";
    for (source, refused) in [
        // One object.
        ("const b = { on: <K,>(key: K) => b, n: 1 };", 1),
        // Two that hold each other, each through its own.
        (
            "const users = { all: () => [1, 2], wrap: <T,>(data: T) => ({ data, next: posts }) };\nconst posts = { all: () => [\"p\"], wrap: <T,>(data: T) => ({ data, next: users }) };",
            2,
        ),
        // Two functions whose result names them.
        (
            "function f<T>(k: T) { return { k, f, g }; }\nfunction g<T>(k: T) { return { k, f, g }; }",
            2,
        ),
        // Beside an instance of an alias of its own.
        (
            "function part<T>(x: T): Partial<T> { return x; }\nconst a = { n: <T,>(x: T) => ({ x, w: Object.assign({ y: 2 }, a) }), m() { return part(a); } };",
            1,
        ),
    ] {
        let found = diagnostics(source);
        assert!(found.len() >= refused, "{source}\n{found:#?}");
        for diagnostic in &found {
            assert!(
                diagnostic.message.contains("cannot lower the type")
                    && diagnostic.notes.iter().any(|(_, note)| note.contains(part)),
                "{source}\n{diagnostic:#?}"
            );
        }
    }
    // The generic signature inside a type that does not go through it, one
    // that holds itself inside the signature alone, and a named type.
    for source in [
        "const b = { me() { return b; }, id: <T,>(x: T) => x };",
        "function f<T>(x: T) { const o = { x, me() { return o; } }; return o; }\nconst n: number = f(1).me().x;",
        "interface B { on<K>(key: K): B; n: number }\nconst b: B = { on: <K,>(key: K) => b, n: 1 };",
    ] {
        lowered(source);
    }
}

#[test]
fn many_types_that_hold_each_other_through_generic_signatures_end_in_bounded_time() {
    // Written out along each way between them, five such objects took minutes.
    let mut source = String::new();
    for index in 0..20 {
        write!(source, "const o{index} = {{ n{index}: 1,").unwrap();
        for other in 0..20 {
            write!(source, " m{other}: <T,>(x: T) => ({{ x, o: o{other} }}),").unwrap();
        }
        source.push_str(" };\n");
    }
    let found = bounded(&source);
    assert!(
        found
            .iter()
            .all(|diagnostic| diagnostic.message.contains("cannot lower the type")),
        "{:#?}",
        found.first()
    );
    assert!(!found.is_empty());
}

#[test]
fn a_type_that_stops_leaves_the_others_their_time() {
    // The alias of one that does not lower was asked about again at each
    // that did.
    let mut source = String::from(
        "function rec() { let x = <T>(subkey: T) => rec(); return x as typeof x & { p }; }\n",
    );
    for index in 0..3_000 {
        writeln!(
            source,
            "const o{index} = {{ self() {{ return o{index}; }}, n{index}: {index} }};"
        )
        .unwrap();
    }
    let found = bounded(&source);
    assert_eq!(found.len(), 2, "{:#?}", found.get(2));
}
