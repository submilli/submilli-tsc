//! What a program with an error refuses is what it refuses once fixed: the
//! forms INT-108 to INT-115 left (INT-116; I-551, I-553, I-599, I-758,
//! I-760, I-761, I-768, I-2216).
//!
//! A case is a body and the places the lowering refuses, stated once for
//! both forms of the program. The error is written in the body as
//! `«wrong¦fixed»`; a body of none stands beside `const f = (x) => x;`
//! (TypeScript's TS7006), whose fixed form is `(x: number) => x`. `$X` is
//! the type that error decides (`ReturnType<typeof f>`), `$Y` a `symbol`
//! cast. A place may write its error so too.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

/// `text`, each error written in it as it is or `fixed`.
fn form(text: &str, fixed: bool) -> String {
    let body = text
        .replace("$X", "ReturnType<typeof f>")
        .replace("$Y", "1 as unknown as symbol");
    let mut written = String::new();
    let mut rest = body.as_str();
    while let Some((before, after)) = rest.split_once('«') {
        let (choice, after) = after.split_once('»').unwrap();
        let (wrong, right) = choice.split_once('¦').unwrap();
        written.push_str(before);
        written.push_str(if fixed { right } else { wrong });
        rest = after;
    }
    written.push_str(rest);
    written
}

/// The program of `body`, its error as it is or `fixed`.
fn program(body: &str, fixed: bool) -> String {
    let written = form(body, fixed);
    if body.contains('«') {
        written
    } else {
        let parameter = if fixed { "x: number" } else { "x" };
        format!("const f = ({parameter}) => x;\n{written}")
    }
}

/// Whether `diagnostic` is a refusal of the lowering's.
fn is_refusal(diagnostic: &Diagnostic) -> bool {
    diagnostic.message.starts_with("this compiler cannot lower")
        || diagnostic.message.contains("cannot be checked at run time")
}

/// The places (source texts) of the lowering's refusals of `source`,
/// sorted, and whether another error is reported; no internal failure.
fn refused(source: &str) -> (Vec<String>, bool) {
    let found = typecheck_to_typed_ast(source, FILE).1;
    let mut places = Vec::new();
    let mut rejected = false;
    for diagnostic in &found {
        assert!(
            !diagnostic.message.contains("internal compiler failure"),
            "{source}\n{found:#?}"
        );
        if is_refusal(diagnostic) {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            places.push(source.get(start..end).unwrap().to_string());
        } else if diagnostic.severity == submilli_front_end::Severity::Error {
            rejected = true;
        }
    }
    places.sort();
    (places, rejected)
}

/// Asserts that each body refuses its stated places with its error, which
/// is reported, and once that is fixed.
fn as_fixed(cases: &[(&str, &[&str])]) {
    for (body, stated) in cases {
        let stated = |fixed: bool| {
            let mut places: Vec<String> = stated.iter().map(|place| form(place, fixed)).collect();
            places.sort();
            places
        };
        let wrong = program(body, false);
        let (places, rejected) = refused(&wrong);
        assert!(rejected, "no error: {wrong}");
        assert_eq!(places, stated(false), "{wrong}");
        let fixed = program(body, true);
        assert_eq!(refused(&fixed).0, stated(true), "{fixed}");
    }
}

#[test]
fn an_abstract_member_redeclared_past_a_stopped_base_is_walked() {
    // An abstract member's redeclared kind past a base an error stops: the
    // subclass's bodies are walked past it, and a bodyless optional method over
    // a method is refused as in the fixed program.
    as_fixed(&[
        (
            "abstract class A { x = f(1); abstract m(): number; }\nclass B extends A { m = () => 1; n() { return [$Y].length; } }",
            &["[$Y]"],
        ),
        (
            "abstract class A { x = f(1); abstract m(): number; }\nclass B extends A { constructor(public m: () => number) { super(); } n() { return [$Y].length; } }",
            &["[$Y]"],
        ),
        (
            "class A { x = f(1); m?(): number; } class B extends A { m?(): number; }",
            &[],
        ),
        (
            "abstract class A { x = f(1); abstract m(): number; } class B extends A { m = () => 1; k() { return [$Y].length; } }",
            &["[$Y]"],
        ),
        (
            "abstract class A { x = f(1); abstract m(): number; } class B extends A { constructor(public m: () => number) { super(); [$Y]; } }",
            &["[$Y]"],
        ),
        (
            "class A { x = f(1); m?(): number { return 1; } } class B extends A { m?(): number; k() { return $Y; } }",
            &["m?(): number;"],
        ),
        (
            "class A { x = f(1); m?(): number { return 1; } } class C extends A { m?(): number { return 2; } } class B extends C { y = 1; m?(): number; k() { return $Y; } }",
            &["m?(): number;"],
        ),
    ]);
}

#[test]
fn an_abstract_accessor_the_pin_rejects_is_its_error_alone() {
    // An abstract accessor TypeScript rejects (TS1318, TS2676) is that error's:
    // a field over it is not refused beside it (I-760), and what the rest of the
    // subclass refuses stays.
    as_fixed(&[
        (
            "«abstract class A { abstract get x(): number { return 1; } }¦abstract class A { abstract get x(): number; }» class B extends A { x = 2; }",
            &[],
        ),
        (
            "«abstract class A { abstract get x(): number; set x(v: number) { } }¦abstract class A { abstract get x(): number; abstract set x(v: number); }» class B extends A { x = 2; }",
            &[],
        ),
        (
            "«abstract class A { abstract get x(): number { return 1; } }¦abstract class A { abstract get x(): number; }» class B extends A { x = 2; m() { return [$Y].length; } }",
            &["[$Y]"],
        ),
        (
            "«abstract class A { abstract get x(): number { return 1; } }¦abstract class A { abstract get x(): number; }» class B extends A { y: symbol = null!; x = 2; }",
            &["symbol"],
        ),
        (
            "«abstract class A { abstract get x(): number { return 1; } }¦abstract class A { get x(): number { return 1; } }» class B extends A { get x() { return 2; } }",
            &[],
        ),
    ]);
}

#[test]
fn a_covered_bound_of_a_declaration_stops_nothing_after_it() {
    // A class's, an interface's or a function's bound an error covers: the rest
    // of the declaration is asked past it, its own refusals reported.
    as_fixed(&[
        (
            "class C<T extends typeof f> { m() { return [$Y].length; } }",
            &["[$Y]"],
        ),
        (
            "interface I<T extends typeof f> { a: symbol; t: T }\nfunction g(x: I<typeof f>): number { return [$Y].length; }",
            &["symbol"],
        ),
        (
            "interface I<T extends typeof f> { t: T }\nfunction g(x: I<typeof f>): number { return [$Y].length; }",
            &["[$Y]"],
        ),
        (
            "function g<T extends typeof f>(t: T, n: number): number { return n; }\ng(f, [$Y].length);",
            &["[$Y]"],
        ),
        (
            "function g1<T extends (unknown | symbol)>(p2: Map<string, number>) { return new Map([[1, [f(1)][0]]]); }",
            &[],
        ),
        (
            "function g1<T>(p2: Map<string, number>) { return new Map([[1, f(1)]]); }",
            &[],
        ),
        (
            "function g2<T extends [number, $X]>(p3: symbol) { return k2(p3, 1); } function k2<A, B>(a: A, b: B): A | B { return a; }",
            &["symbol"],
        ),
        (
            "class C14<T extends symbol> { static b: { a: $X } = null!; }",
            &["symbol"],
        ),
        (
            "function k() { function h<T extends symbol, U extends typeof f>(t: T, u: U) { return 1; } return 1; }",
            &["h"],
        ),
        (
            "function h<T extends typeof f, U extends symbol>(t: T, u: U) { return [$Y].length; }",
            &["symbol"],
        ),
        (
            "class C { h<T extends typeof f, U extends symbol>(t: T, u: U) { return [$Y].length; } }",
            &["symbol"],
        ),
        (
            "interface C { h<T extends typeof f, U extends symbol>(t: T, u: U): void; }",
            &["symbol"],
        ),
        (
            "interface I { h<T extends typeof f>(t: T): symbol; }",
            &["symbol"],
        ),
        (
            "interface I { h<T extends typeof f>(t: T): void; } const i: I = null!; [$Y];",
            &["[$Y]"],
        ),
    ]);
}

#[test]
fn a_generic_closures_own_part_is_refused_past_a_covered_bound() {
    // A generic closure of a covered bound beside a bound, a default, a
    // parameter or a result refused for itself: the closure's own refusal.
    as_fixed(&[
        (
            "const h = <T extends typeof f, U extends symbol>(t: T, u: U) => 1;",
            &["<T extends typeof f, U extends symbol>(t: T, u: U) => 1"],
        ),
        (
            "const h = <T extends typeof f, U extends number>(t: T, u: U) => [$Y].length;",
            &["[$Y]"],
        ),
        (
            "const h = <T extends typeof f>(t: T, u: symbol) => 1;",
            &["<T extends typeof f>(t: T, u: symbol) => 1"],
        ),
        (
            "const h = <T extends typeof f>(t: T): symbol => null!;",
            &["<T extends typeof f>(t: T): symbol => null!"],
        ),
        (
            "const h = <T,>(t: T, u: typeof f, v: symbol) => 1;",
            &["<T,>(t: T, u: typeof f, v: symbol) => 1"],
        ),
        (
            "const h = <T extends symbol, U extends typeof f>(t: T, u: U) => 1;",
            &["<T extends symbol, U extends typeof f>(t: T, u: U) => 1"],
        ),
        (
            "const o = { h<T extends typeof f, U extends symbol>(t: T, u: U) { return 1; } };",
            &["{ h<T extends typeof f, U extends symbol>(t: T, u: U) { return 1; } }"],
        ),
        (
            "const h = <T extends typeof f, U extends symbol>(t: T, u: U) => [$Y].length;",
            &["<T extends typeof f, U extends symbol>(t: T, u: U) => [$Y].length"],
        ),
        (
            "const h = <T extends typeof f>(t: T, u: () => symbol) => [$Y].length;",
            &["<T extends typeof f>(t: T, u: () => symbol) => [$Y].length"],
        ),
        (
            "const h = function <T extends typeof f, U extends symbol[]>(t: T, u: U) { return [$Y].length; };",
            &[
                "function <T extends typeof f, U extends symbol[]>(t: T, u: U) { return [$Y].length; }",
            ],
        ),
        (
            "const h = <T extends typeof f, U = symbol>(t: T, u: U) => 1;",
            &["<T extends typeof f, U = symbol>(t: T, u: U) => 1"],
        ),
        (
            "const h = <T,>(t: typeof f): symbol => null!;",
            &["<T,>(t: typeof f): symbol => null!"],
        ),
        (
            "const h = <T,>(t: T, u: typeof f): symbol => null!;",
            &["<T,>(t: T, u: typeof f): symbol => null!"],
        ),
        (
            "const h = <T extends typeof f>(t: T): [symbol] => null!;",
            &["<T extends typeof f>(t: T): [symbol] => null!"],
        ),
        (
            "const h = <T extends typeof f,>(t: number): symbol => null!;",
            &["<T extends typeof f,>(t: number): symbol => null!"],
        ),
        (
            "const q = { h: <T extends typeof f,>(t: number): symbol => null! };",
            &["{ h: <T extends typeof f,>(t: number): symbol => null! }"],
        ),
    ]);
}

#[test]
fn a_function_with_properties_is_its_rules_error_alone() {
    // A function whose header or default an error covers, with a property
    // written onto it: row `function-expando`'s error roots it.
    as_fixed(&[
        ("function g(x = f(1)) { return 1; }\ng.p = 1;", &[]),
        ("function g(x: typeof f) { return 1; }\ng.p = 1;", &[]),
        (
            "function g<T extends typeof f>(t: T) { return 1; }\ng.p = 1;",
            &[],
        ),
        (
            "function g(x: typeof f) { return [$Y].length; }\ng.p = 1;",
            &[],
        ),
    ]);
}

#[test]
fn an_enum_member_of_a_covered_value_is_refused_as_a_run_time_one() {
    // An enum's member of a value an error covers: the fixed program refuses it
    // as a run-time value, and a constant one lowers.
    as_fixed(&[
        ("enum E { A = f(1) }", &["A = f(1)"]),
        (
            "enum E { A = f(1), B = 2 }\nfunction h(): number { return [$Y].length; }",
            &["A = f(1)", "[$Y]"],
        ),
        (
            "function h(): number { enum E { A = f(1) } return [$Y].length; }",
            &["A = f(1)", "[$Y]"],
        ),
        ("const c = f(1); enum E { A = c }", &["A = c"]),
        (
            "const c = f(1); const d = c; enum E { B = 1, A = d + 1 }",
            &["A = d + 1"],
        ),
        ("let c = f(1); enum E { A = c }", &["A = c"]),
        ("const o = { a: f(1) }; enum E { A = o.a }", &["A = o.a"]),
        (
            "enum D { X = 1 } enum E { A = D.X, B = D[\"X\"] } const v = E.A;",
            &[],
        ),
        (
            "enum E { A = (f(1) as number), B = \"x\" }",
            &["A = (f(1) as number)"],
        ),
    ]);
}

#[test]
fn a_this_pattern_refuses_the_method_it_reads() {
    // A pattern of a `this` (or of an instance) of a class an error stops: an
    // element that reads a method off the prototype is refused as in the fixed
    // program; a field, an accessor, an optional method of no body, or a method
    // over one, reads as it does there (I-551).
    as_fixed(&[
        (
            "class C { n() { return 1; } a = f(1); m() { const { n } = this as C; return 1; } }",
            &["n"],
        ),
        (
            "class C { n() { return 1; } a = f(1); m() { let n: () => number; ({ n } = this); return 1; } }",
            &["n"],
        ),
        (
            "class C { n() { return 1; } a = f(1); m() { const [x] = [this]; const { n } = x; return 1; } }",
            &["n"],
        ),
        (
            "class C { n() { return 1; } a = f(1); m() { const { n } = this; return 1; } }",
            &["n"],
        ),
        (
            "class C1 { a?(): typeof f; b() { let v11; ({ a: v11 } = this); } c() { const { a } = this; return 1; } }",
            &[],
        ),
        (
            "abstract class C2 { b?(): number; } class C8 extends C2 { a() { let v10; ({ b: v10 } = this); return 1; } b() { return f(1); } }",
            &[],
        ),
        (
            "interface I { b(): number } class C2 implements I { b() { return 1; } m(o: I) { const { b } = o; const { b: c } = this; } x = f(1); }",
            &["b: c"],
        ),
        (
            "class A { m() { return 1; } } class B extends A { m() { return f(1); } n() { const { m } = this; } }",
            &["m"],
        ),
        (
            "abstract class A { abstract m(): number; } class B extends A { m() { return f(1); } n() { const { m } = this; } }",
            &["m"],
        ),
        (
            "class A { static m() { return 1; } n = 1; x = f(1); k() { const { n } = this; return n; } }",
            &[],
        ),
    ]);
}

#[test]
fn a_this_pattern_reads_a_covered_field_as_the_fixed_program_does() {
    // A pattern's read of a field or an accessor of a type an error decides, of
    // a `this`, a parameter or an instance (I-551).
    as_fixed(&[
        (
            "class B { b = f(1); m() { const { b } = this; return b; } }",
            &[],
        ),
        (
            "class B { b = f(1); } class C extends B { m() { const { b } = this; return b; } }",
            &[],
        ),
        (
            "class B { b = { c: f(1) }; m() { const { b: { c } } = this; return c; } }",
            &[],
        ),
        (
            "class B { b = f(1); m() { const { b = 1 } = this; return b; } }",
            &[],
        ),
        (
            "class B { b = f(1); m() { let b; ({ b } = this); return b; } }",
            &[],
        ),
        (
            "class B { b = f(1); } function h(x: B) { const { b } = x; return b; }",
            &[],
        ),
        (
            "interface I { b: typeof f; } function h(x: I) { const { b } = x; return [b]; }",
            &[],
        ),
        (
            "class B { get b() { return f(1); } m() { const { b: c } = this; return [c]; } }",
            &[],
        ),
        (
            "class B { constructor(public b: typeof f) {} m() { const { b } = this; return b; } }",
            &[],
        ),
        (
            "class B { b = f(1); m() { let c; ({ b: c = 1 } = this); return [c]; } }",
            &[],
        ),
        (
            "class B { b = { c: f(1) }; m() { let c; ({ b: { c } } = this); return c; } }",
            &[],
        ),
        (
            "class B { b = f(1); a = 1; m() { const { a } = this; return [a, $Y]; } }",
            &["m"],
        ),
        (
            "class B { b = f(1); a = 1; m() { let a; ({ a } = this); return [a, $Y]; } }",
            &["m"],
        ),
        (
            "class B { b = f(1); m() { for (const { b } of [this]) { return b; } return 1; } }",
            &[],
        ),
        (
            "class B { b = f(1); m() { const [{ b }] = [this]; return b; } }",
            &[],
        ),
        (
            "class B { b = f(1); } function h({ b }: B) { return b; }",
            &[],
        ),
    ]);
}

#[test]
fn a_static_this_of_a_walked_class_is_refused_where_it_is_a_value() {
    // A `this` of a static member or block of a class an error stops: refused as
    // a value, not where it is only read through.
    as_fixed(&[
        (
            "class C { a = f(1); static n() { return 1; } static m() { const { n } = this; return 1; } }",
            &["this"],
        ),
        (
            "class C { a = f(1); static n = 1; static { const { n } = this; } }",
            &["this"],
        ),
        (
            "class C { a = f(1); static n = 1; static q = this.n; }",
            &[],
        ),
        (
            "class C { a = f(1); static n = 1; static m() { const q = this.n; return this; } }",
            &["m"],
        ),
        (
            "class C { a = f(1); static n = 1; static get g() { const { n } = this; return n; } }",
            &["this"],
        ),
        (
            "class C { a = f(1); static n = 1; static m() { return [this]; } }",
            &["m"],
        ),
        (
            "class C { a = f(1); static { const q = [this]; } }",
            &["[this]"],
        ),
        (
            "class B { static b = f(1); static m() { const { b } = B; return b; } }",
            &["B"],
        ),
    ]);
}

#[test]
fn a_rejected_literals_cascade_is_the_checkers_error_alone() {
    // A literal the checker rejects whole (TS2322 at its variable) is no refusal
    // of its own (I-758).
    as_fixed(&[(
        "«const q0 = 1; function g<T>(x: T): T { return x; } function h(x: number): number { return x + 1; }\nfunction main(): string { const f: typeof g | string = [g, h]; return \"x\"; }¦const q0 = 1; function g<T>(x: T): T { return x; } function h(x: number): number { return x + 1; }\nfunction main(): string { const f: typeof g | string = \"a\"; return \"x\"; }»",
        &[],
    )]);
}

#[test]
fn a_setter_before_its_getter_keeps_what_the_fixed_program_refuses() {
    // A setter before its getters, in a class (I-551) and in an object literal:
    // the first member form of no lowering is refused, or the literal whole for
    // a part of its own.
    as_fixed(&[
        (
            "class C { set a(v) {} get a() { return f(1); } get a() { return 2; } }",
            &[],
        ),
        ("class C { set a(v) {} get a() { return f(1); } }", &[]),
        (
            "const o = { set a(v) {}, get a() { return f(1); } };",
            &["set a(v) {}"],
        ),
        (
            "const o = { get a() { return f(1); }, set a(v) {} };",
            &["get a() { return f(1); }"],
        ),
        (
            "const o = { set a(v) {}, get a() { return $Y; }, b: f(1) };",
            &["{ set a(v) {}, get a() { return $Y; }, b: f(1) }"],
        ),
        (
            "class C { static set a(v) {} static get a() { return f(1); } }",
            &[],
        ),
        (
            "const o = { b: f(1), set a(v) {}, c: [$Y], get a() { return f(1); } };",
            &["{ b: f(1), set a(v) {}, c: [$Y], get a() { return f(1); } }"],
        ),
        (
            "const o = { b: 1, set a(v: number) {} };",
            &["set a(v: number) {}"],
        ),
    ]);
}

#[test]
fn an_interface_of_a_covered_member_is_a_root_in_its_component() {
    // An interface or an alias of a covered member in a component of circular
    // declarations: a use of it walks the body past it, one refused for itself
    // still ends the header.
    as_fixed(&[
        (
            "type S = symbol; interface I { a: A; s: typeof f } type A = { i: I }; function h(x: I): number { return [$Y].length; }",
            &["[$Y]", "symbol"],
        ),
        (
            "interface I { a: A; s: typeof f } type A = { i: I }; function h(x: A): number { return [$Y].length; }",
            &["[$Y]"],
        ),
        (
            "interface I { a: A; s: typeof f } type A = { i: I; s: typeof f }; function h(x: A): number { return [$Y].length; }",
            &["[$Y]"],
        ),
        (
            "type A = { i: I; s: typeof f }; interface I { a: A; s: typeof f } function h(x: A): number { return [$Y].length; }",
            &["[$Y]"],
        ),
        (
            "type S = symbol; interface I { a: A; s: typeof f; t: symbol } type A = { i: I; s: S }; function h(x: A): number { return [$Y].length; }",
            &["[$Y]", "symbol", "{ i: I; s: S }"],
        ),
        (
            "interface I1 { b: number } function g2(p2: [I1, $X], p3: symbol) { return 1; }",
            &["symbol"],
        ),
        (
            "interface I1 { b: $X } function g2(p2: [I1, $X], p3: symbol) { return 1; }",
            &["symbol"],
        ),
        (
            "type S = symbol; interface I1 { b: S } function g2(p2: [I1, $X], p3: symbol) { return 1; }",
            &["symbol", "symbol"],
        ),
        (
            "interface I1 { b: symbol } function g2(p2: [I1, $X], p3: symbol) { return 1; }",
            &["symbol"],
        ),
        (
            "interface I1 { b: $X } function g2(p2: { a: I1; b: $X }, p3: symbol) { return 1; }",
            &["symbol"],
        ),
        (
            "interface I1 { b: $X } function g2(p2: { a: { a: I1 }; b: Map<string, $X> }, p3: symbol) { return 1; }",
            &["symbol"],
        ),
        (
            "interface I1 { b: number } function g2(p2: (p: { a: I1 }) => typeof f, p3: symbol) { return 1; }",
            &["symbol"],
        ),
        (
            "interface I1 { b: symbol } function g2(p2: (p: { a: I1 }) => typeof f, p3: symbol) { return 1; }",
            &["symbol"],
        ),
        (
            "interface I1 { b: symbol } class C<T extends symbol> { static b: { a: $X; b: I1 } = null!; }",
            &["symbol"],
        ),
        (
            "interface I1 { b: symbol } class C<T extends symbol> { static b: { b: I1; a: $X } = null!; }",
            &["symbol"],
        ),
        (
            "class A2 { static { } } function g21(p22: { a: { a: A2 }; b: Map<string, $X> }, p3: symbol) { return 1; }",
            &["symbol"],
        ),
    ]);
}

#[test]
fn a_bound_of_the_error_type_refuses_no_member_read() {
    // A type parameter bound to a type the checker rejects: a member read
    // through it is that error's (I-599), and one refused for itself stays.
    as_fixed(&[
        (
            "class D { size = 1; } function f1<T extends «Dd¦D»>(m: T | D): number { return m.size; }",
            &[],
        ),
        (
            "class D { size = 1; } function f1<T extends «Sett<number>¦Set<number>»>(m: T | D): number { return m.size; }",
            &[],
        ),
        (
            "class D { size = 1; } function f1<T extends «Dd¦number»>(m: T | D): number { return 1; }",
            &[],
        ),
        (
            "class D { a = 1; b = 2; } function f1<T extends «Dd¦D»>(m: T | D, k: \"a\" | \"b\"): number { return m[k]; }",
            &[],
        ),
        (
            "class D { size() { return 1; } } function f1<T extends «Dd¦D», U extends T>(m: U | D): number { return m.size(); }",
            &[],
        ),
        (
            "class D { s = $Y; } function f1<T extends «Dd¦number»>(m: T, d: D): number { return [d.s].length; }",
            &["s = $Y;"],
        ),
        (
            "class D { size = 1; } function f1<T extends «Dd¦D»>(m: T | D): void { const { size } = m; for (const x of [m]) { x.size; } }",
            &[],
        ),
    ]);
}

#[test]
fn a_written_any_covers_what_reads_it() {
    // What reads a written `any` (row `any-ban`'s error) is refused by nothing
    // else: an operand, a member read, a call, a parameter's context (I-761,
    // I-768).
    as_fixed(&[
        (
            "let h = undefined as (() => «any¦number») | undefined; const x = h ?? (() => 1); const o = { x };",
            &[],
        ),
        (
            "let h = undefined as (() => «any¦number») | undefined; const x = h ?? h; const o = { x };",
            &[],
        ),
        (
            "let h = undefined as (() => «any¦number») | undefined; const g = () => 1; const x = h ?? g; const o = { x };",
            &[],
        ),
        (
            "let v«¦: { a: number }»; ({ ...v } = { a: 1 }); const o = { v };",
            &[],
        ),
        (
            "interface F { (): «any¦number» } const f1: F = () => 1; const n: number = f1();",
            &[],
        ),
        (
            "interface T { (s: readonly string[]): «any¦number» } const tag: T = (s) => 1; const n: number = tag`a`;",
            &[],
        ),
        (
            "const g: (a: «any¦number»[]) => number = (a) => a.length;",
            &[],
        ),
        ("const g: (a: «any¦number»[]) => number = ([x]) => 1;", &[]),
        ("const g: (a: «any¦number»[]) => number = ([]) => 1;", &[]),
        (
            "function t(fn: unknown, v: unknown): void { if (typeof fn === \"function\" && v instanceof Map) { fn(v.size); } }\n«¦»",
            &[],
        ),
        (
            "type A = «any¦number»; const m = new Map<A, number>();",
            &[],
        ),
        (
            "class Box<T = «any¦number»> { v: T[] = []; } const b = new Box();",
            &[],
        ),
        (
            "function f1(«{ a: [] }¦{ a: [] }: { a: number[] }»): number { return 1; }",
            &[],
        ),
        (
            "function f1(«{ a: [, ] }¦{ a: [, ] }: { a: number[] }»): number { return 1; }",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const [s, t = new Set([«s¦\"x\"»])] = id([\"x\"]);",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const [s, t = [s]] = id([[\"x\"]]);",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const [s, t = { a: s }.a] = id([\"x\"]);",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const [s, t = [s, 1].length] = id([1, 2]);",
            &[],
        ),
    ]);
}

#[test]
fn a_written_any_of_an_index_or_a_bound_covers_its_reads() {
    // A read through an index signature of a written `any`, or through a type
    // parameter whose bound writes one (I-761, I-768).
    as_fixed(&[
        (
            "interface R { [k: string]: «any¦number» } function f1<T extends R>(r: T): number { const v: number = r[\"a\"]; return v; }",
            &[],
        ),
        (
            "type A = «any¦number»; function f1<T extends Record<string, A>>(r: T): number { const v: number = r[\"a\"]; return v; }",
            &[],
        ),
        (
            "function f1<T extends Record<string, «any¦number»>>(r: T): number { const v: number = r[\"a\"]; return v; }",
            &[],
        ),
        (
            "function f1<K extends string, T extends Record<K, «any¦number»[] | string>>(o: T, k: K): number { return o[k].length; }",
            &[],
        ),
        (
            "function f1<T extends { a: «any¦number»[]; b: string }>(o: T, k: \"a\" | \"b\"): number { return o[k].length; }",
            &[],
        ),
        (
            "function f1<T extends «any¦number»[] | string>(o: T) { return o.length; }",
            &[],
        ),
        (
            "interface R { [k: string]: «any¦number» } function f1<T extends R>(r: T): number { const v: number = r.a; return v; }",
            &[],
        ),
        (
            "interface R { [k: string]: «any¦number» } function f1(r: R): number { const v: number = r[\"a\"]; return v; }",
            &[],
        ),
        (
            "interface R { [k: string]: «any¦number» } function f1<T extends R>(r: T, k: string) { const v = r[k]; return [v]; }",
            &[],
        ),
        (
            "type A = «any¦number»; function f1<T extends Record<string, A>>(r: T) { const v = r[\"a\"]; return [v]; }",
            &[],
        ),
        (
            "type A = «any¦number»[]; function f1<T extends { a: A }>(r: T) { const v = r.a; return [v, r.a.length]; }",
            &[],
        ),
        (
            "function f1<T extends «any¦number»[], U extends T>(r: U) { const v = r[0]; return [v, r.length]; }",
            &[],
        ),
        (
            "function f1<T extends «any¦number»[] | string>(o: T) { const p = o; if (typeof o === \"string\") { return 1; } return o[0]; }",
            &[],
        ),
        (
            "type A = «any¦number»; function f1(r: Record<string, A>) { const v = r[\"a\"]; return [v]; }",
            &[],
        ),
        (
            "function f1<T extends «any¦number»[], U extends T>(r: U) { const v = r[0]; return [v]; }",
            &[],
        ),
        (
            "function f1<T extends «any¦number»[], U extends T>(r: U) { return r[0]; }",
            &[],
        ),
        (
            "function f1<T extends «any¦number»[], U extends T>(r: U) { return [r.length]; }",
            &[],
        ),
        (
            "function f1<T extends «any¦number»[]>(r: T) { const v = r[0]; return [v]; }",
            &[],
        ),
        (
            "type A = «any¦number»; function f1<T extends A[]>(r: T) { const v = r[0]; return [v]; }",
            &[],
        ),
        (
            "type A = «any¦number»; function f1<T extends { a: A }>(r: T, k: \"a\") { const v = r[k]; return [v]; }",
            &[],
        ),
        (
            "type A = «any¦number»; function f1<T extends Record<\"a\" | \"b\", A>>(r: T, k: \"a\") { const v = r[k]; return [v]; }",
            &[],
        ),
        (
            "function f1<T extends typeof f[]>(r: T) { const v = r[0]; return [r.length, v]; }",
            &[],
        ),
    ]);
}

#[test]
fn an_argument_of_a_written_any_keeps_its_own_refusal() {
    // An argument given to a parameter of a written `any`: its own refusal, as
    // to one of `unknown` (I-761).
    as_fixed(&[
        (
            "function k(o: «any¦unknown»): number { return 1; } k({ m() { return $Y; }, b: 1 });",
            &["{ m() { return $Y; }, b: 1 }"],
        ),
        (
            "function k(o: «any¦unknown»): number { return 1; } k([$Y]);",
            &["[$Y]"],
        ),
        (
            "function k(o: «any¦unknown», p: number): number { return 1; } k({ m() { return $Y; } }, 1);",
            &["{ m() { return $Y; } }"],
        ),
        (
            "function k(o: «any¦unknown»): number { return 1; } k(() => $Y);",
            &["() => $Y"],
        ),
        (
            "function k(o: «any¦unknown»): number { return 1; } k({ m() { return [$Y].length; }, b: 1 });",
            &["[$Y]"],
        ),
        (
            "function k(o: «any¦unknown»): number { return 1; } k({ m: [$Y], b: 1 });",
            &["{ m: [$Y], b: 1 }"],
        ),
        (
            "function k(o: typeof f): number { return 1; } k([$Y] as never);",
            &["[$Y]"],
        ),
        (
            "function k(o: typeof f, p: number): number { return 1; } k(null!, [$Y].length);",
            &["[$Y]"],
        ),
        (
            "function k(o«¦: unknown»): number { return 1; } k([$Y]);",
            &["[$Y]"],
        ),
        (
            "function k(o«¦: unknown», p: number): number { return 1; } k(1, [$Y].length);",
            &["[$Y]"],
        ),
        (
            "function k(o: «any¦unknown», p: number): number { return 1; } k(1, [$Y].length);",
            &["[$Y]"],
        ),
        (
            "function k(o: «any¦unknown», p: number): number { return 1; } const q = k(1, [$Y].length);",
            &["[$Y]"],
        ),
        (
            "function k(o: «any¦unknown», p: number): number { return 1; } function j() { return k(1, [$Y].length); }",
            &["[$Y]"],
        ),
        (
            "const k = (o: «any¦unknown», p: number): number => 1;  k(1, [$Y].length);",
            &["[$Y]"],
        ),
        (
            "function k(cb: (x: «any¦number») => void): number { return 1; } k((x) => { [x]; }); k((x) => { [$Y]; });",
            &["[$Y]"],
        ),
        (
            "function k(o: «any¦(x: number) => number»): number { return 1; } k((x«¦: number») => x);",
            &[],
        ),
        (
            "function k(o: «any¦unknown»): number { return 1; } k((x: number) => [x]); k({ a: [], b: null }); k([]);",
            &[],
        ),
        (
            "function k(o: «any¦unknown»): «any¦unknown» { return o; } const z = k([1]); const w = [z, k(1)]; const y = [k($Y)];",
            &["$Y"],
        ),
        (
            "function k(o: «any¦{ a: number, m(x: number): void }»): number { return 1; } k({ a: 1, m(x) { [x]; } });",
            &[],
        ),
    ]);
}

#[test]
fn a_cast_that_cannot_be_tested_is_refused_past_a_covered_part() {
    // A cast to a type that holds a function no run-time test tells, of an
    // operand or beside a part an error covers: refused as in the fixed program
    // (I-2216).
    as_fixed(&[
        (
            "interface K { (y: number): void; p: $X }\nconst h = (1 as unknown) as K;",
            &["(1 as unknown) as K"],
        ),
        (
            "const h = f(1) as unknown as Map<string, () => $X>;",
            &["f(1) as unknown as Map<string, () => $X>"],
        ),
        (
            "const u: unknown = 1; const h = u as Map<string, () => $X>;",
            &["u as Map<string, () => $X>"],
        ),
        (
            "interface I { m(): $X }\nconst u: unknown = 1; const h = u as I;",
            &["u as I"],
        ),
        (
            "interface K { m(): number }\nconst u: unknown = 1; const h = u as { k: K; p: $X };",
            &["u as { k: K; p: $X }"],
        ),
        (
            "const h = f(1) as unknown as (() => void);",
            &["f(1) as unknown as (() => void)"],
        ),
        (
            "const o = { a: f(1) }; const h = o as unknown as { m: () => void };",
            &["o as unknown as { m: () => void }"],
        ),
        (
            "const h = f(1) as unknown as (() => void);",
            &["f(1) as unknown as (() => void)"],
        ),
        (
            "const k = f(1); const h = k as unknown as (() => void);",
            &["k as unknown as (() => void)"],
        ),
        (
            "const k = f(1) as unknown; const h = k as (() => void);",
            &["k as (() => void)"],
        ),
        (
            "interface N { m(): number } const h = f(1) as unknown as N; const i = [f(1)] as unknown[] as N[];",
            &["[f(1)] as unknown[] as N[]", "f(1) as unknown as N"],
        ),
        (
            "const h = { a: f(1) } as { a: unknown } as { a: () => void };",
            &["{ a: f(1) } as { a: unknown } as { a: () => void }"],
        ),
        (
            "class B<T> { x = 1; m(t: T) {} } const h = f(1) as unknown as B<number>;",
            &["f(1) as unknown as B<number>"],
        ),
        (
            "function g<T>(x: T) { return f(1) as unknown as { [K in keyof T]: T[K] }; }",
            &["f(1) as unknown as { [K in keyof T]: T[K] }"],
        ),
        (
            "const h = f(1) as unknown as { a: number }; const i = (f(1), 2 as unknown) as Set<() => void>;",
            &["(f(1), 2 as unknown) as Set<() => void>"],
        ),
        (
            "interface P { f: { g: $X; h: () => void } } const u: unknown = 1; const h = u as P; const j = u as Partial<P>;",
            &["u as P", "u as Partial<P>"],
        ),
        (
            "interface P<T> { v: T; w: P<T[]>[] | number; r: $X } const u: unknown = 1; const h = u as P<number>; const i = u as P<() => void>;",
            &["u as P<() => void>"],
        ),
    ]);
}

#[test]
fn a_utility_types_covered_argument_hides_only_what_it_reaches() {
    // A type an operator or a utility alias builds of a covered part and one of
    // its own: refused where the own part reaches it, and not where it is left
    // out (I-2216).
    as_fixed(&[
        (
            "const o = { a: $Y }; let q: Parameters<(p: $X[]) => typeof o>;",
            &["{ a: $Y }"],
        ),
        (
            "function g(v: number): { b?: symbol } { return {}; } let q: Parameters<(p: $X[]) => ReturnType<typeof g>>;",
            &["{ b?: symbol }"],
        ),
        (
            "const o = { a: $Y }; let q: Parameters<(p: $X[], q: Record<string, typeof o>) => 1>[0];",
            &["{ a: $Y }"],
        ),
        (
            "const o = { a: $Y }; let q: Parameters<(p: $X[]) => typeof o> = [[]];",
            &["{ a: $Y }"],
        ),
        (
            "const o = { a: $Y }; let q: Parameters<(p: $X[], r: typeof o) => number> = null!;",
            &["Parameters<(p: $X[], r: typeof o) => number>", "{ a: $Y }"],
        ),
        (
            "const o = { a: $Y }; let q: { a: $X[]; b: typeof o }[\"a\"] = null!;",
            &["{ a: $Y }"],
        ),
        (
            "const o = { a: $Y }; let q: ReturnType<(x: typeof o) => $X[]> = null!;",
            &["{ a: $Y }"],
        ),
        (
            "const o = { a: $Y }; let q: ReturnType<(x: $X[]) => (typeof o)[]> = null!;",
            &["ReturnType<(x: $X[]) => (typeof o)[]>", "{ a: $Y }"],
        ),
        (
            "type S = { a: number; b: $X[] }; const o = { a: $Y }; let q: [S, typeof o][0][\"b\"] = null!;",
            &["{ a: $Y }"],
        ),
        (
            "const o = { a: $Y }; let q: Partial<{ z: $X; o: typeof o }> = null!;",
            &["Partial<{ z: $X; o: typeof o }>", "{ a: $Y }"],
        ),
        (
            "function k<A, B>(a: A, b: B, cb: (t: number) => symbol, n: number): number { return n; }\nconst v = f(1); k(...([v, v] as const), (t) => ($Y), [$Y].length);",
            &["(t: number) => symbol"],
        ),
        (
            "function z(s: [$X, symbol]) { return [s[0]]; }",
            &["[$X, symbol]"],
        ),
    ]);
}

#[test]
fn a_class_value_beside_a_covered_part_is_a_part_of_its_own() {
    // A class's value in a composite beside a covered part refuses the
    // composite, as in the fixed program (I-2216).
    as_fixed(&[
        ("const q = [Map, f(1)];", &["[Map, f(1)]"]),
        (
            "const g = () => Map; const q = [g(), f(1)];",
            &["() => Map", "[g(), f(1)]"],
        ),
        ("class C {} const q = [C, f(1)];", &["[C, f(1)]"]),
        (
            "class C {} const g = () => C; const q = [g(), f(1)];",
            &["() => C", "[g(), f(1)]"],
        ),
        (
            "const q = [Map, f(1)]; const r = { a: Map, b: f(1) };",
            &["[Map, f(1)]", "{ a: Map, b: f(1) }"],
        ),
        (
            "const g = () => Map; const q = [g()]; const r = [Map];",
            &["() => Map", "[Map]", "[g()]"],
        ),
        (
            "const m = f(1) ? Map : Set; const q = [m]; const r = [f(1), m];",
            &["[f(1), m]", "[m]", "f(1) ? Map : Set"],
        ),
        (
            "function g(c: typeof Map, d: $X) { return [c, d]; } const q = [g(Map, 1)];",
            &["[g(Map, 1)]", "typeof Map"],
        ),
        (
            "class C { a = f(1); } const q = { c: C }; const r = [q, f(1)];",
            &["[q, f(1)]", "{ c: C }"],
        ),
    ]);
}

#[test]
fn a_calls_part_is_its_functions_result() {
    // A call of a function whose result an error covers holds what the result
    // holds, not the parameters' types (I-2216, I-553).
    as_fixed(&[
        (
            "function g(v: symbol) { return f(1); }\nconst q = [g(null!)];",
            &["symbol"],
        ),
        (
            "function g(v: symbol) { return f(1); }\nlet q: ReturnType<typeof g>[] = [];",
            &["symbol"],
        ),
        (
            "function g(v: symbol) { return [f(1), $Y]; } const q = [g(null!)];",
            &["[g(null!)]", "symbol"],
        ),
        (
            "function g(v: symbol) { if (f(1)) { return f(1); } return $Y; } const q = [g(null!)];",
            &["[g(null!)]", "symbol"],
        ),
        (
            "function g(v: symbol, s: { a: symbol; b: $X }) { return s; } const q = [g(null!, null!)];",
            &["[g(null!, null!)]", "symbol"],
        ),
        (
            "function g(v: symbol) { return () => f(1); } const q = [g(null!)()];",
            &["symbol"],
        ),
        (
            "const g = (v: symbol) => f(1); const q = [g(null!)];",
            &["symbol"],
        ),
        (
            "function g(v: symbol) { return f(1); } const q = [g];",
            &["[g]", "symbol"],
        ),
        (
            "function g(v: symbol) { const w = [f(1), v]; return w; } const q = [g(null!)];",
            &["[g(null!)]", "symbol"],
        ),
        (
            "function g(v: symbol) { let w; w = v; return { w, a: f(1) }; } const q = [g(null!)];",
            &["[g(null!)]", "symbol"],
        ),
        (
            "function g(v: symbol) { return v ? h() : f(1); } function h() { return $Y; } const q = [g(null!)];",
            &["[g(null!)]", "h", "symbol"],
        ),
        (
            "function g(v: symbol, w = f(1)) { return w; } const q = [g(null!)];",
            &["symbol"],
        ),
        (
            "function g() { return [f(1), $Y]; } const q = [g()];",
            &["[g()]", "g"],
        ),
        (
            "function g(v: number) { return [f(1), $Y]; } const q = [g(1)];",
            &["[g(1)]", "g"],
        ),
        (
            "function g(v: number): number { return 1; } function h(v: symbol) { return [f(1), $Y]; } const q = [h(null!)];",
            &["[h(null!)]", "symbol"],
        ),
        (
            "const g = (v: symbol) => { return [f(1), $Y]; }; const q = [g(null!)];",
            &["[g(null!)]", "symbol"],
        ),
    ]);
}

#[test]
fn a_result_of_a_covered_part_and_its_own_is_refused() {
    // A function of a result of a covered part and one of its own, and what
    // holds a call of it.
    as_fixed(&[
        (
            "function g() { return { a: f(1), b: $Y }; } const q = [g()];",
            &["[g()]", "g"],
        ),
        (
            "function g() { return [$Y, f(1)]; } const q = [g()];",
            &["[g()]", "g"],
        ),
        (
            "function g() { return [f(1), $Y]; } const q = { b: g() };",
            &["g", "{ b: g() }"],
        ),
        (
            "function g() { return [[f(1)], $Y]; } const q = [g()];",
            &["[g()]", "g"],
        ),
        ("function g() { return [f(1), $Y]; } const q = g();", &["g"]),
        (
            "function g(): ($X | symbol)[] { return null!; } const q = [g()];",
            &["($X | symbol)[]", "[g()]"],
        ),
        (
            "const v = [f(1), $Y]; const q = [v];",
            &["[f(1), $Y]", "[v]"],
        ),
        (
            "function g() { return [f(1), $Y]; } const q = [[g()].length];",
            &["[g()]", "g"],
        ),
        (
            "function g2<T extends [number, $X]>(p3: symbol) { return p3; } function g5(p6: number): ReturnType<typeof g2> {  return null!; }",
            &["ReturnType<typeof g2>", "symbol"],
        ),
        (
            "function g13<T extends number>(p14: ((p: number) => [string, typeof f])) { return ($Y); }",
            &["g13"],
        ),
        (
            "function g13(p14: ((p: number) => [string, typeof f])) { return ($Y); } interface I16 { a: [string, string]; b: symbol; m(): ReturnType<typeof g13>; }",
            &["g13", "symbol"],
        ),
    ]);
}

#[test]
fn a_method_or_closure_calls_part_is_its_result() {
    // The same of a method, a closure and a function a literal or a class holds.
    as_fixed(&[
        (
            "class C { g(v: symbol) { return f(1); } } const q = [new C().g(null!)];",
            &["symbol"],
        ),
        (
            "class C { g(v: symbol) { return [f(1), $Y]; } } const q = [new C().g(null!)];",
            &["[new C().g(null!)]", "symbol"],
        ),
        (
            "const g = (v: symbol): $X => 1; const q = [g(null!)];",
            &["symbol"],
        ),
        (
            "const g = (v: symbol): ($X | symbol)[] => []; const q = [g(null!)];",
            &["[g(null!)]", "symbol"],
        ),
        (
            "const o = { g: (v: symbol) => f(1) }; const q = [o.g(null!)];",
            &["{ g: (v: symbol) => f(1) }"],
        ),
        (
            "const o = { g: (v: symbol) => [f(1), v] }; const q = [o.g(null!)];",
            &["[o.g(null!)]", "{ g: (v: symbol) => [f(1), v] }"],
        ),
        (
            "const o = { g(v: symbol) { return [f(1), v]; } }; const q = [o.g(null!)];",
            &["[o.g(null!)]", "{ g(v: symbol) { return [f(1), v]; } }"],
        ),
        (
            "class C { g = (v: symbol) => [f(1), v]; h = (v: symbol) => f(1); } const q = [new C().g(null!)]; const r = [new C().h(null!)];",
            &["[new C().g(null!)]", "g = (v: symbol) => [f(1), v];"],
        ),
        (
            "class C { g(v: symbol) { return [f(1), v]; } h(v: symbol) { return f(1); } } const q = [new C().g(null!)]; const r = [new C().h(null!)];",
            &["[new C().g(null!)]", "symbol"],
        ),
        (
            "const g = (v: symbol) => (w: symbol) => f(1); const q = [g(null!)(null!)]; const r = [g(null!)];",
            &["[g(null!)]", "symbol"],
        ),
    ]);
}

#[test]
fn an_assignments_value_is_its_right_operands() {
    // An assignment read as a value holds what its right operand holds.
    as_fixed(&[
        (
            "function z(c: { a: $X; s: symbol }) { let o: unknown; const q = [(o = c)]; }",
            &["{ a: $X; s: symbol }"],
        ),
        (
            "let c: { a: $X; s: symbol } = null!; let o: unknown = 1; const q = [(o = c)];",
            &["[(o = c)]", "{ a: $X; s: symbol }"],
        ),
        (
            "let o; const s = $Y; const q = [(o = [f(1), s])];",
            &["$Y", "[(o = [f(1), s])]"],
        ),
        ("let o; const q = [(o = f(1))]; const r = [o];", &[]),
        (
            "const o = { p: f(1), q: $Y }; let w: unknown = 1; const q = [(w = o.p)]; const r = [(w = o)];",
            &["[(w = o)]", "{ p: f(1), q: $Y }"],
        ),
    ]);
}

#[test]
fn a_contextual_closure_of_a_covered_parameter_is_searched() {
    // A closure whose parameter an error's context types is walked past it.
    as_fixed(&[
        (
            "const h: ((t: $X) => void) | ((t: string) => void) = (t: number) => { const z = [$Y].length; };",
            &["[$Y]"],
        ),
        (
            "const h: ((t: $X) => void) = (t) => { const z = [$Y].length; };",
            &["[$Y]"],
        ),
        (
            "const h: ((t: $X) => void) | number = (t) => { const z = [$Y].length; };",
            &["[$Y]"],
        ),
        (
            "const h: ((t: $X) => void) | ((t: string) => void) = () => { const z = [$Y].length; };",
            &["[$Y]"],
        ),
        (
            "function id<T>(x: T): T { return x; } const h: (k: $X[]) => void = id((k) => { const z = [$Y].length; });",
            &["[$Y]"],
        ),
        (
            "const h: { m: (k: keyof $X) => void } = { m: (k) => { const z = [$Y].length; } };",
            &["[$Y]"],
        ),
    ]);
}

#[test]
fn a_member_signature_of_a_covered_type_hides_no_later_one() {
    // A class's bodyless optional methods, one of a covered type.
    as_fixed(&[
        (
            "class C1 { m?(): typeof f; m?(): string; m?(): symbol; }",
            &["m?(): typeof f;"],
        ),
        ("class C1 { m?(): typeof f; }", &[]),
        (
            "function g1(p2: Map<string, ((p: number) => $X)>) { return new Map([[1, f(1)]]); }",
            &[],
        ),
    ]);
}

#[test]
fn a_reference_of_a_covered_default_is_covered() {
    // A reference that leaves out the argument of a type parameter whose default
    // an error covers, in the declaration itself or before it is refused: of an
    // interface or a class. An argument refused for itself stays.
    as_fixed(&[
        (
            "interface EC<O, C = { q: «any¦number» }> { a: C; e?: EC<O> }",
            &[],
        ),
        (
            "interface EC<O, C = EC<O, { q: «any¦number» }>> { a: C; e?: EC<O> }",
            &[],
        ),
        (
            "interface EC<O, C extends XC<O> | EC<O> = EC<O, «any¦XC<O>»>> { name: string; a?: (o: C) => O }\ninterface XC<O> extends EC<O, XC<O>> {}",
            &[],
        ),
        (
            "class A<O, C = { q: «any¦number» }> { a?: C; e?: A<O> }",
            &[],
        ),
        (
            "class A<O, C = { q: «any¦number» }> { a?: C; m(): A<O> | undefined { return undefined } }",
            &[],
        ),
        (
            "interface A<O, C = { q: «any¦number» }> { a?: C; m(): A<O>[] }",
            &[],
        ),
        (
            "interface A<O, C = { q: «any¦number» }> { a?: C; m(b: B): O } \ninterface B { a: A<string> }",
            &[],
        ),
        (
            "interface A<O, C = { q: «any¦number» }> { a?: C; m(b: B): O } \ntype B = { a: A<string> } | number;",
            &[],
        ),
        (
            "interface A<O, C = { q: «any¦number» }> { a?: C; m(b: B): O } \nclass B { a?: A<string>; f(): A<number> | undefined { return this.a ? undefined : undefined } }",
            &[],
        ),
        (
            "const f = (x«¦: number») => x;\ninterface A<O, C = { q: $X }> { a?: C; m(b: A<O>): O }",
            &[],
        ),
        (
            "interface A<O, C = { q: «any¦number» }> { a?: C; m(b: A<symbol>): O }",
            &["A<symbol>"],
        ),
        (
            "interface A<O, C = { q: «any¦number» }> { a?: C; m(b: [A<O>, symbol]): O }",
            &["[A<O>, symbol]"],
        ),
        (
            "interface A<O, C = «any¦number»> { a?: C; s: symbol; m(b: A<O>): O }",
            &["symbol"],
        ),
        ("interface A<O = «any¦number»> { a?: O; m(b: A): O }", &[]),
        (
            "interface A<O = «any¦number»> { a?: O; m(b: A<symbol>): O }",
            &["A<symbol>"],
        ),
        (
            "interface A<O, C = «any¦number»> { a?: C; m<T extends A<O>>(b: T): O }",
            &[],
        ),
        (
            "interface A<O, C = «any¦number»> extends Array<A<O>> { a?: C; }",
            &[],
        ),
        (
            "interface Z<T> { t: T }\ninterface A<O, C = «any¦number»> extends Z<A<O>[]> { a?: C; }",
            &[],
        ),
        (
            "class Z<T> { t?: T }\nclass A<O, C = «any¦number»> extends Z<A<O>[]> { a?: C; }",
            &[],
        ),
        (
            "type A = «any¦number»;\ninterface J6<O, C = A> extends Array<J6<string>> { a: { x: J6<string> } | null; }",
            &[],
        ),
        (
            "type A = «any¦number»;\ninterface J<C = A> { a: [J, symbol]; }",
            &["[J, symbol]"],
        ),
    ]);
}

#[test]
fn a_reference_of_a_covered_default_beside_one_of_its_own_is_refused() {
    // A reference that leaves out two arguments, one of a default an error covers and
    // one of a default refused for itself: refused where the fixed program refuses
    // it, at the reference where a class's members come first.
    as_fixed(&[
        (
            "class J<O = «any¦unknown», C = symbol> { a(): J { return null!; } }",
            &["J"],
        ),
        (
            "class J<O = symbol, C = «any¦unknown»> { a(): J { return null!; } }",
            &["J"],
        ),
        (
            "interface J<O = «any¦unknown», C = symbol> { a: J; }",
            &["symbol"],
        ),
        (
            "class J<O = «any¦unknown», C = symbol> { a(): number { return 1; } }\nconst x: J = null!;",
            &["symbol"],
        ),
        (
            "class J<O = «any¦unknown», C = symbol> { a(): J<number> { return null!; } }",
            &["J<number>"],
        ),
        (
            "class J<O = «any¦unknown», C = symbol> { a(): J<number, string> { return null!; } }",
            &["symbol"],
        ),
        (
            "type J<O = «any¦unknown», C = symbol> = { a: O, c: C };\nconst x: J = null!;",
            &["symbol"],
        ),
        (
            "class J<O = $X, C = symbol> { a: J | null = null; }",
            &["J | null"],
        ),
        (
            "function g(j: J): number { return 1; }\nclass J<O = «any¦unknown», C = symbol> { }",
            &["symbol"],
        ),
        (
            "interface I { a: J }\nclass J<O = «any¦unknown», C = symbol> { }",
            &["symbol"],
        ),
    ]);
}

#[test]
fn a_reference_of_a_covered_default_of_an_alias_is_covered() {
    // The same of an alias, whose default is of no other use of it.
    as_fixed(&[
        (
            "type A<O, C = { q: «any¦number» }> = { a: C; e?: A<O> }",
            &[],
        ),
        ("type A<C = «any¦number»> = { a: C; e?: A }", &[]),
        ("type A<O, C = «any¦number»> = { a: C; e?: A<O>[] }", &[]),
        (
            "type A<O, C = «any¦number»> = { a: C; e?: B<O> }\ntype B<O> = { a: A<O> }",
            &[],
        ),
        ("type A<O, C = «any¦number»> = O | A<O>[]", &[]),
        (
            "interface I { e?: A }\ntype A<C = «any¦number»> = { a: C; e?: A }",
            &[],
        ),
        ("type A<C = «any¦number»> = { a: C; f: { e?: A }}", &[]),
        ("type A<C = «any¦number»> = { a: C; e: A | null }", &[]),
        ("type A<C = «any¦number»> = { a: C; e: null | A[] }", &[]),
        (
            "type A<O, C = «any¦number»> = O | { c: C };\ntype B = A<symbol>;",
            &["A<symbol>"],
        ),
        (
            "type A<O, C = «any¦number»> = O;\ntype B = { a: A<number>, b: A<symbol> };",
            &["{ a: A<number>, b: A<symbol> }"],
        ),
        (
            "class J31<O = «any¦unknown», C = symbol> { a(): J31<number, number> { return null!; } }",
            &["symbol"],
        ),
        (
            "class C<T = «any¦unknown»> { method(): string | (this extends C ? undefined : null) { return \"\"; } }",
            &[],
        ),
        (
            "class B<T> { method(): string | (this extends C ? undefined : null) { return \"\"; } }\nclass C<T = «any¦unknown»> extends B<T> { marker!: string; }\nconst x = new C<{}>();",
            &[],
        ),
        (
            "type A = «any¦number»[];\ntype J<O, C = A> = { a: J<O> | null; };",
            &[],
        ),
        ("type J<O, C = J<O, string>> = { a: «any¦unknown»; };", &[]),
        (
            "type J<O = «any¦unknown», C = J<string, string>> = { a: «any¦unknown»; };",
            &[],
        ),
        ("type J2<O, C = «any¦unknown»> = { a(): J2<C>; };", &[]),
        (
            "type J<O extends «any¦unknown», C = J<string, string>> = { a: «any¦unknown»; };",
            &[],
        ),
        (
            "type J<O = «any¦unknown», C = K<O>> = { a: C; };\ntype K<O> = { a: symbol };",
            &["{ a: symbol }"],
        ),
        (
            "type J<O, C = J<O, string>> = { a: «any¦unknown»; b: symbol };",
            &["J<O, string>"],
        ),
        (
            "type J<O, C = J<O, string>> = { a: «any¦unknown»; b: J<O, symbol> };",
            &[],
        ),
        (
            "type A<O = «any¦unknown», C = number> = { a(p: A<O, C>): O; b?: A<string>[]; };",
            &[],
        ),
    ]);
}

#[test]
fn an_application_of_a_covered_alias_is_refused_for_its_arguments_alone() {
    // An alias written of an application of a generic alias an error stops: refused
    // only for an argument refused for itself.
    as_fixed(&[
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<unknown>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<[unknown]>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<{ a: unknown }>;",
            &[],
        ),
        (
            "type J1<O = «any¦number»> = { a?: J1; b: O; };\ntype A2 = J1<unknown>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<{ [k: string]: unknown }>;",
            &[],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\ntype A2 = J1<unknown>;",
            &[],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\ntype A2 = J1<object>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<{ a: number }>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<Map<string, number>>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<(x: number) => string>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<J1>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ninterface I { x: number } type A2 = J1<I>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2<T> = J1<T>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<{ m(): number }>;",
            &[],
        ),
        (
            "type J1<O = $X> = { a?: J1; b: O; };\ntype A2 = J1<Record<string, number>>;",
            &[],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\ntype A2 = J1<{ a: number }>;",
            &[],
        ),
    ]);
}

#[test]
fn an_application_of_a_covered_alias_keeps_its_arguments_refusal() {
    // The same where an argument is refused for itself, or the applied declaration
    // is: the first refusal ends the declaration that names it.
    as_fixed(&[
        (
            "type J1<O> = { a?: $X; b: O; };\ntype A2 = J1<Map<string, symbol>>;",
            &["J1<Map<string, symbol>>"],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\ntype A2 = J1<new () => number>;",
            &["J1<new () => number>"],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\nclass K { x = 1; } type A2 = J1<typeof K>;",
            &["J1<typeof K>"],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\ntype A2 = J1<{ a: number; s: symbol }>;",
            &["J1<{ a: number; s: symbol }>"],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\ntype A2 = J1<[number, ...string[]]>;",
            &["J1<[number, ...string[]]>"],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\ntype Q = { q: symbol }; type A2 = J1<Q>;",
            &["{ q: symbol }"],
        ),
        (
            "type J1<O> = { a?: $X; b: O; };\nclass K { x = 1; } const k = K; type A2 = J1<typeof k>;",
            &["J1<typeof k>", "K"],
        ),
        (
            "type J<O = symbol> = { a?: O; b?: number };\ninterface I { q: J<typeof f>; r: symbol }",
            &["symbol"],
        ),
        (
            "type J<O> = { a?: O; b?: number };\ninterface I { q: J<typeof f>; r: symbol }",
            &["symbol"],
        ),
        (
            "type J<O> = { a?: O; s: symbol };\ninterface I { q: J<$X>; r: symbol[] }",
            &["{ a?: O; s: symbol }"],
        ),
        (
            "type K = { p: $X }; type J<O> = { a?: O; k: K };\ninterface I { q: J<$X>; r: symbol[] }",
            &["symbol[]"],
        ),
        (
            "type J1<O = symbol> = { b?: typeof f; o?: O };\ninterface I3 { q: J1<typeof f>; r: symbol }",
            &["symbol"],
        ),
        (
            "type J1<O = symbol> = { b?: number; o?: O };\ntype A2 = J1<$X>;\ninterface I3 { q: A2; r: symbol }",
            &["symbol", "symbol"],
        ),
        (
            "type J1<O = symbol> = { b?: number; o?: O };\ninterface I3 { q: J1<ReturnType<(z: number) => $X>>; r: symbol }",
            &["symbol"],
        ),
    ]);
}

#[test]
fn a_union_an_unknown_absorbs_holds_no_part() {
    // A union written with an `unknown` is `unknown`: a member refused for itself is
    // no part of it.
    as_fixed(&[
        (
            "type J1<O> = { a?: O; b?: (unknown | symbol); c: ($X)[] };",
            &[],
        ),
        (
            "const x: { a: $X | unknown | symbol } = null!;\nconst y = [x];",
            &[],
        ),
        (
            "type J1<O> = { b?: ({ s: symbol }[] | string); c: ($X)[] };",
            &["{ b?: ({ s: symbol }[] | string); c: ($X)[] }"],
        ),
    ]);
}

#[test]
fn an_undecided_conditional_types_branches_are_its_parts() {
    // A conditional type of a type parameter is of both its branches: one refused
    // for itself refuses it beside a branch an error covers. Of one the checker
    // decided, the branch it takes alone.
    as_fixed(&[
        (
            "type T1<T> = T extends 0 ? symbol : $X;",
            &["T extends 0 ? symbol : $X"],
        ),
        (
            "interface G<A = $X> { a: A }\ntype T1<T> = T extends 0 ? symbol : G;",
            &["T extends 0 ? symbol : G"],
        ),
        (
            "type T1<T> = [T extends 0 ? T extends 1 ? symbol : 2 : { a: $X }];",
            &["[T extends 0 ? T extends 1 ? symbol : 2 : { a: $X }]"],
        ),
        (
            "type T1<T> = T extends 0 ? new () => T : { a: $X };",
            &["T extends 0 ? new () => T : { a: $X }"],
        ),
        (
            "type T1<T> = T extends (infer U)[] ? { u: U; s: symbol } : { a: $X };",
            &["T extends (infer U)[] ? { u: U; s: symbol } : { a: $X }"],
        ),
        ("type T1<T> = T extends 0 ? 1 : { a: $X };", &[]),
        ("type T1 = $X extends string ? symbol : 3;", &[]),
        ("type T1 = 1 extends 0 ? symbol : { a: $X };", &[]),
    ]);
}

#[test]
fn an_operand_no_operator_reaches_is_no_part() {
    // The right operand of an `||` past a left one that is never falsy, of a `??`
    // past one that is never nullish, and the left one of an `&&`: no part of the
    // operator's type, nor is what they read and call.
    as_fixed(&[
        (
            "const g = (p: typeof f) => 1 || [f, $Y];\nconst h: (p: ReturnType<typeof g>) => unknown = (p) => { return f(1); };",
            &[],
        ),
        (
            "const g = (p: typeof f, n: number) => n || [f, $Y];\nconst h = [g(f, 1)];",
            &["(p: typeof f, n: number) => n || [f, $Y]", "[g(f, 1)]"],
        ),
        ("const v = f(1) || [$Y];\nconst w = [v];", &["[$Y]", "[v]"]),
        (
            "function id<T>(x: T): T { return x; }\nconst v2: (p: ((p: typeof f) => string)) => unknown = (p3) => { const v4 = Map; return (p3 || id(v4)); };",
            &["Map"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v2 = (p3: (p: typeof f) => string) => { const v4 = Map; return p3 || id(v4); };",
            &["Map"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v2: (p: ((p: typeof f) => string)) => unknown = (p3) => { return (p3 || id(Map)); };",
            &["id(Map)"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v2: (p: ((p: typeof f) => string)) => unknown = (p3) => { const v4 = [$Y]; return (p3 || id(v4)); };",
            &["[$Y]"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v2: (p: ((p: typeof f) => string)) => unknown = (p3) => { const v4 = [$Y]; return (id(v4) && p3); };",
            &["[$Y]"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v4 = [$Y]; const w = [id(v4) && f(1)];",
            &["[$Y]"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v4 = [$Y]; const w = [f(1) && id(v4)];",
            &["[$Y]", "[f(1) && id(v4)]"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v4 = [$Y]; const w = [f(1) || id(v4)];",
            &["[$Y]", "[f(1) || id(v4)]"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nconst v4 = [$Y]; const w = [id({ a: f(1) }) ?? id(v4)];",
            &["[$Y]"],
        ),
    ]);
}

#[test]
fn an_operand_past_one_never_falsy_decides_nothing() {
    // The right operand of an `||` past a left one that is never falsy: an error in
    // it covers no refusal of the operator, whose type is the left one's.
    as_fixed(&[
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map || new Map([[1, 2]]);",
            &["Map || new Map([[1, 2]])"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map || f(1);",
            &["Map || f(1)"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map || [1, f];",
            &["Map || [1, f]"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map || new Map([[1, f]]);",
            &["Map || new Map([[1, f]])"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map || f;",
            &["Map || f"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map || new Map([[1, [1, f]]]);",
            &["Map || new Map([[1, [1, f]]])"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst o = { a: 1 }; const w = o || { b: $Y };",
            &["{ b: $Y }"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nfunction g(o: { a: number }) { return o || f(1); }\nconst w = [g({ a: 1 }), $Y];",
            &["[g({ a: 1 }), $Y]"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nfunction g(o: { a: number }) { return o || [$Y, f(1)]; }",
            &["[$Y, f(1)]"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst w = (Map || Map) || f;",
            &["(Map || Map) || f"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst w = { a: Map || f, b: 1 };",
            &["{ a: Map || f, b: 1 }"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nfunction g(s: string) { return s || f(1); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nfunction g(s: string) { return [s || f(1), $Y]; }",
            &["g"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst w = [f || symbolX()]; function symbolX() { return $Y; }",
            &["symbolX"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst h = (x: number) => x; const w = [h || Map];",
            &["Map"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst w = [f || [$Y]];",
            &["[$Y]"],
        ),
    ]);
}

#[test]
fn a_class_refused_for_its_members_result_names_no_missing_type() {
    // A method or an accessor of a result that holds a class's value beside a part
    // an error makes: refused where the class is built, so that no type of the tree
    // names a class it does not declare.
    as_fixed(&[
        (
            "class C { a() { return [«nope¦1», () => Map]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class D { x = 1; } class C { a() { return [«nope¦1», () => D]; } b() { const v = this; return 1; } }",
            &["a"],
        ),
        (
            "class C { get a() { return [«nope¦1», () => Map]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class C { static a() { return [«nope¦1», () => Map]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class C { static get a() { return [«nope¦1», () => Map]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class C { a() { return [«nope¦1», C]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class C { a() { return [«nope¦1», () => Map]; } }\nclass E { a() { return 1; } }\nconst z = new E();",
            &["a"],
        ),
        (
            "class C { a() { return { m: «nope¦1», n() { return Map; } }; } }\nconst z = [new C()];",
            &["a"],
        ),
        (
            "class C { a() { return [«nope¦1», 1]; } }\nconst z: C = null!;",
            &[],
        ),
        (
            "class C { a() { return [«nope¦1», [$Y].slice()]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class C { a() { return [«nope¦1», [$Y].entries()]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class C { a() { return [«nope¦1», new Map([[1, $Y]]).values()]; } }\nconst z: C = null!;",
            &["a"],
        ),
        (
            "class C { a() { return [«nope¦1», [1].slice()]; } }\nconst z: C = null!;",
            &[],
        ),
    ]);
}

#[test]
fn a_tuple_of_one_variadic_element_is_refused_for_its_parts_alone() {
    // A tuple of one variadic element with required ones after it lowers
    // (CD-032): an error that makes a part covers it. One of a rest element, of
    // two variadic ones or of an optional one after it is refused for itself.
    as_fixed(&[
        (
            "const g = <T extends $X[], L>(...args: [...T, L]): void => {};",
            &[],
        ),
        ("type P<T extends unknown[]> = [...T, $X];", &[]),
        (
            "type P<T extends unknown[]> = [$X, ...T, ...T];",
            &["[$X, ...T, ...T]"],
        ),
        (
            "type P<T extends unknown[]> = [$X, ...T, symbol];",
            &["[$X, ...T, symbol]"],
        ),
        ("type P = [$X, ...number[]];", &["[$X, ...number[]]"]),
        (
            "type P<T extends unknown[]> = [$X, ...T, string?];",
            &["[$X, ...T, string?]"],
        ),
    ]);
}

#[test]
fn a_written_any_the_gates_error_hides_covers_its_uses() {
    // A written `any` inside a construct the syntax gate rejects, whose error is
    // the construct's (`var x: any`): its uses are that `any`'s (I-761).
    as_fixed(&[
        (
            "«var x: any[]¦let x: unknown[]» = []; function g(a = x[0]) { }",
            &[],
        ),
        (
            "«var h: () => any¦let h: () => unknown» = () => 1; const v = [h(), 1]; const o = { a: h() };",
            &[],
        ),
        (
            "«var x: any¦let x: unknown» = 1; const y = [x, x]; function g() { return x; }",
            &[],
        ),
        (
            "function k() { «var x: any¦let x: unknown» = {}; const s = [$Y]; return x; }",
            &["[$Y]"],
        ),
        (
            "«var x: any[]¦let x: unknown[]» = []; class C { a = x; m(p = x) { return { p }; } }",
            &[],
        ),
    ]);
}

#[test]
fn a_refused_declaration_of_a_part_an_error_makes_is_the_errors() {
    // An application of a declaration of the script to a part an error makes: no
    // refusal beside the error, in an operator's parts and in a component.
    as_fixed(&[
        (
            "type OA<T, K extends keyof «any¦string» = keyof «any¦string»> = T[] | Record<K, T | Record<K, T> | T[]>; export type TV<K extends keyof TT, TT> = TT[K] extends OA<infer F> ? F : never;",
            &[],
        ),
        (
            "type OA<T, K extends string = keyof «any¦string»> = T[] | Record<K, T>; export type TV<K extends keyof TT, TT> = TT[K] extends OA<infer F> ? F : never;",
            &[],
        ),
        (
            "type OA<T, K = «Nope¦string»> = T[] | { k: K; t: T }; export type TV<K extends keyof TT, TT> = TT[K] extends OA<infer F> ? F : never;",
            &[],
        ),
        (
            "type NF<T> = { [K in keyof T]: T[K] extends «Nope¦string» ? never : K }[keyof T]; type DO<T> = { readonly [P in NF<T>]: DO<T[P]>; };",
            &[],
        ),
        (
            "type FN<T> = { [K in keyof T]: T[K] extends «Nope¦string» ? K : never }[keyof T]; type NF<T> = { [K in keyof T]: T[K] extends «Nope¦string» ? never : K }[keyof T];\ntype DR<T> = T extends «any¦unknown»[] ? DA<T[number]> : T extends object ? DO<T> : T;\ninterface DA<T> extends ReadonlyArray<DR<T>> {}\ntype DO<T> = { readonly [P in NF<T>]: DR<T[P]>; };",
            &[],
        ),
        (
            "type NF<T> = { [K in keyof T]: T[K] extends «Nope¦string» ? never : K }[keyof T];\ntype DR<T> = T extends string ? DO<T> : T;\ntype DO<T> = { readonly [P in NF<T>]: DR<T[P]>; };",
            &[],
        ),
        (
            "type NF<T> = { [K in keyof T]: T[K] extends «Nope¦string» ? never : K }[keyof T];\ntype DR<T> = T extends string ? { b: DO<T> } : T;\ntype DO<T> = { readonly [P in NF<T>]: DR<T[P]>; };",
            &[],
        ),
        (
            "class TB<P extends Record<keyof I, «any¦unknown»>, I extends Record<keyof P, «any¦unknown»> | undefined = undefined> { m() { let i = null! as I; if (i === undefined) { return; } i[null! as keyof I]; i[null! as keyof P]; } }",
            &[],
        ),
        (
            "function g<P, I extends Record<keyof P, «any¦unknown»> | undefined>(i: I) { if (i === undefined) { return; } i[null! as keyof P]; }",
            &[],
        ),
        (
            "function g<P, I extends Record<keyof P, «any¦unknown»>>(i: I) { i[null! as keyof P]; }",
            &[],
        ),
        (
            "interface EC<O = «any¦unknown», C extends XC<O> | EC<O> = EC<O, XC<O>>> { name: string; add?: () => «Nope¦O»; } interface XC<O = «any¦unknown»> extends EC<O, XC<O>> {}",
            &[],
        ),
        (
            "interface EC<O, C extends XC<O> | number> { name: string; add?: () => «Nope¦O»; } interface XC<O> extends EC<O, XC<O>> {}",
            &[],
        ),
    ]);
}

#[test]
fn an_argument_an_alias_does_not_name_is_no_part_of_its_type() {
    // An argument or a default of a type parameter an alias's body does not name:
    // no part of what the alias makes, but refused for itself beside a body refused
    // so (D-1492).
    as_fixed(&[
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map;\ntype J2<O, C> = { a?: C };\nfunction h3(p: J2<typeof v1, $X>) { return 1; }",
            &["Map"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = Map;\ntype J2<O, C> = { a?: C };\nfunction h3(p: J2<typeof v1, { a: Parameters<(z: $X) => number>; b: typeof f }[\"a\"]>) { return 1; }",
            &["Map"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = (f(1) ? Map : new Map([[1, 2]]));\ntype J2<O, C> = { a?: C };\nfunction h3(p: J2<typeof v1, $X>) { return 1; }",
            &["f(1) ? Map : new Map([[1, 2]])"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nconst v1 = (f(1) ? Map : new Map([[1, 2]]));\ntype J2<O> = { a?: O };\nfunction h3(p: J2<typeof v1>) { return 1; }",
            &["J2<typeof v1>", "f(1) ? Map : new Map([[1, 2]])"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = string, C = number> = { a?: typeof f; b: J2<string, symbol | $X> };",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = $X, C = number> = { a?: typeof f; b: J2<string, symbol | $X> };",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<C> = { a?: typeof f; b: J2<symbol | $X> };",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f };\ntype A3 = J2;",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = «any¦unknown», C = O> = { a: C };\ntype A = J2;",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = «any¦unknown», C = O> = { a: number };\ntype A = J2;",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = «any¦unknown», C = O[]> = { a: C };\nfunction g(p: J2): number { return 1; }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = «any¦unknown», C = O[]> = { a: C };\nfunction g(p: J2 | symbol): number { return 1; }",
            &["J2 | symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = ($X | symbol)> = { a?: typeof f };\ntype A3 = J2<[((p: number) => number), number]>;",
            &["($X | symbol)"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: O[] };\ntype A3 = J2<$X>;",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J<O> = { a?: typeof f; b: symbol };\ntype A = J<symbol>;",
            &["J<symbol>", "{ a?: typeof f; b: symbol }"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J<O> = { a?: typeof f; b: symbol };\ntype A = J<typeof f>;",
            &["J<typeof f>", "{ a?: typeof f; b: symbol }"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J<O> = { a?: typeof f };\ntype A = J<symbol>;",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J<O, C> = { a: C };\ntype A = J<symbol, Map<string, $X>>;",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J<O, C> = { a: C; b: symbol };\ntype A = J<symbol, Map<string, $X>>;",
            &["J<symbol, Map<string, $X>>", "{ a: C; b: symbol }"],
        ),
    ]);
}

#[test]
fn an_application_of_an_alias_refused_for_its_header_is_its_bodys_errors() {
    // An application of an alias whose bound or default is refused for itself and
    // whose body an error is in: that error's, but for an argument of its own.
    as_fixed(&[
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f };\ntype A3 = J2<string>;",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f };\nfunction g(a: J2<string>) { return 1; }",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f };\ntype A3 = { q: J2<string> };",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O extends symbol> = { a?: typeof f };\ntype A3 = J2<never>;",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = Map<symbol, string>> = { a?: typeof f };\ntype A3 = J2<string>;",
            &["Map<symbol, string>"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = ($X | symbol)> = { a?: typeof f };\ntype A3 = J2<string>;",
            &["($X | symbol)"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: O };\ntype A3 = J2<symbol>;",
            &["J2<symbol>", "symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: O };\ntype A3 = J2;",
            &["J2", "symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: O };\ntype A3 = J2<string>;",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: symbol };\ntype A3 = J2<string>;",
            &["J2<string>", "symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: O[] };\ntype A3 = J2<symbol | string>;",
            &["J2<symbol | string>", "symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: O[] };\ntype A3 = J2<$X>;",
            &["symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ninterface Q { s: symbol }\ntype J2<O = symbol> = { a?: typeof f; o: O[] };\ntype A3 = J2<Q>;",
            &["symbol", "symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ninterface Q { s: symbol }\ntype J2<O = symbol> = { a?: typeof f; o: Q };\ntype A3 = J2<string>;",
            &["symbol", "symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\nclass Q { s = $Y; }\ntype J2<O = symbol> = { a?: typeof f; o: O };\ntype A3 = J2<Q | null>;",
            &["s = $Y;", "symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction id<T>(x: T): T { return x; } function k2<A, B>(a: A, b: B): A | B { return a; } function take(a: unknown, b: $X): number { return 1; }\ntype J2<O = symbol> = { a?: typeof f; o: O };\ntype A3 = J2<{ q: symbol[] }>;",
            &["J2<{ q: symbol[] }>", "symbol"],
        ),
    ]);
}

#[test]
fn a_function_refused_for_its_result_is_no_function_of_the_tree() {
    // A function whose inferred result hides a part of its own behind the error's type:
    // refused where its calls and reads are told so, and no tree names it (an internal
    // failure before).
    as_fixed(&[
        ("function g() { return [«nope¦1», Map]; }\ng();", &["g"]),
        (
            "class K {} function g() { return [«nope¦1», K]; }\ng();",
            &["g"],
        ),
        (
            "class K {} function g() { return [«nope¦1», K]; }\nconst h = g;",
            &["g"],
        ),
        (
            "class K {} function g() { return [«nope¦1», () => K]; }\ng();",
            &["g"],
        ),
        ("function g() { return [«nope¦1», ($Y)]; }\ng();", &["g"]),
        (
            "function g() { return [«nope¦1», ($Y)]; }\nconst h = g;",
            &["g"],
        ),
        (
            "function g() { return [«nope¦1», [($Y)].slice()]; }\ng();",
            &["g"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction g() { return [f(1), ($Y)]; }\ng();",
            &["g"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nfunction g() { return [f(1), Map]; }\ng();",
            &["g"],
        ),
    ]);
}

#[test]
fn a_captured_evolving_variable_is_of_no_part_of_its_assignments() {
    // A read of an evolving variable in a function inside the one that declares it:
    // TypeScript follows no assignment there.
    as_fixed(&[
        (
            "let l1; l1 = [Map]; function g2() { return [l1, «nope¦1»]; }\ng2();",
            &["[Map]"],
        ),
        (
            "type Q = «Nope¦number»; let l1; l1 = [Map]; function g2() { return (x: Q) => l1; }\ng2();",
            &["[Map]"],
        ),
        (
            "let l1; l1 = [Map]; function g2() { return [l1, 1]; }\ng2(); const f = «(x)¦(x: number)» => x;",
            &["[Map]"],
        ),
        (
            "let l1; l1 = [Map]; function g2() { return l1; }\nconst f = «(x)¦(x: number)» => x;",
            &["[Map]"],
        ),
        (
            "let l1; l1 = [Map]; function g2() { return [l1, «nope¦1»]; }",
            &["[Map]"],
        ),
        (
            "const l1 = [Map]; function g2() { return [l1, «nope¦1»]; }",
            &["[Map]", "g2"],
        ),
        (
            "const l1 = [Map]; function g2() { return [l1, 1]; } const f = «(x)¦(x: number)» => x;",
            &["[Map]", "g2"],
        ),
        (
            "let l1; l1 = [$Y]; function g2() { return [l1, «nope¦1»]; }",
            &["[$Y]"],
        ),
    ]);
}

#[test]
fn an_evolving_variable_is_followed_into_a_closure_made_past_it() {
    // A closure or a method made past the last assignment of an evolving variable
    // is of what it was given: refused itself, as in the fixed program.
    as_fixed(&[
        (
            "let l; l = [f(1), $Y];\nconst h = () => l;",
            &["() => l", "[f(1), $Y]"],
        ),
        (
            "let l; l = [f(1), $Y];\nconst h = function () { return l; };",
            &["[f(1), $Y]", "function () { return l; }"],
        ),
        (
            "let l; l = [f(1), $Y];\nconst h = { m() { return l; } };",
            &["[f(1), $Y]", "{ m() { return l; } }"],
        ),
        (
            "let l; l = [f(1), $Y];\nconst h = () => [l];",
            &["() => [l]", "[f(1), $Y]"],
        ),
        (
            "let l; l = [f(1), $Y];\nconst h = [1].map(() => l);",
            &["() => l", "[f(1), $Y]"],
        ),
        (
            "let l; l = 1; l = [f(1), $Y];\nconst h = () => l;",
            &["() => l", "[f(1), $Y]"],
        ),
        (
            "let l; if (f(1)) { l = [f(1), $Y]; } else { l = 1; }\nconst h = () => l;",
            &["() => l", "[f(1), $Y]"],
        ),
        (
            "function o() { let l; l = [f(1), $Y]; return () => l; }",
            &["o"],
        ),
        (
            "function o() { let l; l = [f(1), $Y]; const h = () => l; }",
            &["() => l", "[f(1), $Y]"],
        ),
        (
            "let l; l = [f(1), $Y];\nfunction h() { return l; }",
            &["[f(1), $Y]"],
        ),
        (
            "let l; l = [f(1), $Y];\nconst h = () => l; l = 2;",
            &["[f(1), $Y]"],
        ),
        (
            "let l; l = f(1);\nconst h = () => [l, $Y];",
            &["() => [l, $Y]"],
        ),
        (
            "const l = []; l.push(f(1)); l.push($Y);\nconst h = () => l;",
            &["$Y"],
        ),
        (
            "const l = []; l.push(f(1)); l.push($Y);\nfunction h() { return l; }",
            &["$Y"],
        ),
        (
            "const l = []; l.push($Y);\nfunction h() { return [l, f(1)]; }",
            &["$Y"],
        ),
        (
            "let l; l = [Map]; class K { m() { return [l, f(1)]; } }",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; const h = () => [l, f(1)];",
            &["() => [l, f(1)]", "[Map]"],
        ),
        (
            "let l; l = [Map]; const h = () => [l, f(1)]; l = 1;",
            &["[Map]"],
        ),
        (
            "let l; l = $Y; if (f(1)) { l = $Y; } else { l = f(1); }\nconst h = () => { return l; };",
            &["() => { return l; }", "$Y", "$Y"],
        ),
        (
            "let l; l = [$Y]; if (f(1)) { l = [$Y, 2]; } else { l = f(1); }\nconst h = [1].map(() => l ?? l);",
            &["() => l ?? l", "[$Y, 2]", "[$Y]"],
        ),
    ]);
}

#[test]
fn an_evolving_variables_any_is_of_the_assignments_that_reach_it() {
    // The error's `any` absorbs what else reaches a read: its assignments tell.
    as_fixed(&[
        (
            "let l; l = f(1); if (f(1)) { l = l; } else { l = { a: [Map] }; }",
            &["{ a: [Map] }"],
        ),
        ("let l; l = f(1); const q = [l]; l = [Map];", &["[Map]"]),
        (
            "let l; l = [Map]; l = f(1); const q = () => [l];",
            &["[Map]"],
        ),
        (
            "let l; if (f(1)) { l = f(1); } else { l = [Map]; } const q = [l];",
            &["[Map]", "[l]"],
        ),
        (
            "let l; l = f(1); while (f(1)) { const q = [l]; l = [Map]; }",
            &["[Map]", "[l]"],
        ),
        (
            "let l; l = f(1); for (const i of [1]) { l = [Map]; } const q = [l];",
            &["[Map]", "[l]"],
        ),
        (
            "let l; l = f(1); try { l = [Map]; } finally { l = 1; } const q = [l];",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; try { l = f(1); } catch { } const q = [l];",
            &["[Map]", "[l]"],
        ),
        (
            "let l; l = f(1); switch (f(1)) { case 1: l = [Map]; break; default: } const q = [l];",
            &["[Map]", "[l]"],
        ),
        ("let l; l = [Map]; [l] = [f(1)]; const q = [l];", &["[Map]"]),
        (
            "let l; l = f(1); [l] = [[Map]]; const q = [l, f(1)];",
            &["[[Map]]", "[l, f(1)]"],
        ),
        (
            "let l; l = [Map]; l ??= f(1); const q = [l];",
            &["[Map]", "[l]"],
        ),
        (
            "let l; l = f(1); l ??= [Map]; const q = [l];",
            &["[Map]", "[l]"],
        ),
        (
            "let l; l = [Map]; for (l of [f(1)]) { const q = [l]; }",
            &["[Map]"],
        ),
        (
            "let l; l = f(1); for (l of [[Map]]) { const q = [l, f(1)]; }",
            &["[[Map]]", "[l, f(1)]", "l"],
        ),
        ("let l; l = [Map]; (l) = f(1); const q = [l];", &["[Map]"]),
        (
            "function k() { let l; l = [Map]; l = f(1); return l; } const q = [k()];",
            &["[Map]"],
        ),
        (
            "function k() { let l; l = f(1); if (f(1)) l = [Map]; return l; } const q = [k()];",
            &["[k()]", "k"],
        ),
    ]);
}

#[test]
fn each_form_of_assignment_ends_what_reaches_an_evolving_read() {
    // Patterns, heads, logical and arithmetic assignments, other variables.
    as_fixed(&[
        (
            "let l; l = [Map]; l = f(1); const h = { m() { return [l]; } };",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; l = f(1); class K { m() { return [l]; } }",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; l = f(1); const h = () => () => [l];",
            &["[Map]"],
        ),
        (
            "let l = null; l = [Map]; const q = [l, f(1)]; l = f(1); const r = [l];",
            &["[Map]", "[l, f(1)]"],
        ),
        (
            "let l; const m = f(1); l = [Map]; l = m; const q = [l];",
            &["[Map]"],
        ),
        (
            "let l; l = f(1); l = l; const q = [l]; l = [Map];",
            &["[Map]"],
        ),
        (
            "let l; if (f(1)) { l = [Map]; } else { l = f(1); } l = l; const q = [l];",
            &["[Map]", "[l]", "l"],
        ),
        (
            "let l; l = [Map]; l = f(1) ? f(1) : 1; const q = [l];",
            &["[Map]"],
        ),
        (
            "let l; l = f(1); l ??= f(1); const q = [l]; l = [Map];",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; l ??= 1; const q = [l, f(1)];",
            &["[Map]", "[l, f(1)]"],
        ),
        (
            "let l; l = [Map]; l = f(1); l += 1; const q = [l];",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; for (const k in {}) { l = f(1); const q = [l]; }",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; for (l in { a: 1 }) { const q = [l, f(1)]; }",
            &["[Map]"],
        ),
        (
            "let l; l = [Map]; ({ a: l } = { a: f(1) }); const q = [l];",
            &["[Map]"],
        ),
        (
            "let l; l = f(1); ({ a: l } = { a: [Map] }); const q = [l, f(1)];",
            &["[l, f(1)]", "{ a: [Map] }"],
        ),
        (
            "let l; l = [Map]; for ([l] of [[f(1)]]) { const q = [l]; }",
            &["[Map]"],
        ),
        (
            "let l; let m; m = f(1); l = m; const q = [l]; l = [Map];",
            &["[Map]"],
        ),
        (
            "let l; let m; m = [Map]; m = f(1); l = m; const q = [l];",
            &["[Map]"],
        ),
        (
            "let l; let m; if (f(1)) { m = [Map]; } else { m = f(1); } l = m; const q = [l];",
            &["[Map]", "[l]", "m"],
        ),
    ]);
}

#[test]
fn an_any_deeper_in_an_evolving_read_is_of_its_assignments_too() {
    // The members and the elements of what it was given are asked.
    as_fixed(&[
        ("let l; l = [f(1)]; const q = [l]; l = [Map];", &["[Map]"]),
        (
            "let l; l = [f(1)]; if (f(1)) { l = l; } else { l = [Map]; }",
            &["[Map]"],
        ),
        ("let l; l = [f(1)]; const q = l; l = Map;", &["Map"]),
        (
            "let l; l = [[1][0], [f(1)]]; if (f(1)) { l = l; } else { l = [{ a: [Map] }]; }",
            &["[{ a: [Map] }]"],
        ),
        (
            "let l; l = [f(1)]; l = [l]; l = [l, 1]; const q = l; l = [Map];",
            &["[Map]"],
        ),
        (
            "let l; l = { a: f(1) }; const q = [l]; l = [Map];",
            &["[Map]"],
        ),
        (
            "let l; if (f(1)) { l = [f(1)]; } else { l = [Map]; } const q = [l];",
            &["[Map]", "[l]"],
        ),
        (
            "let l; l = [f(1), 1 as unknown as symbol]; const q = () => l;",
            &["() => l", "[f(1), 1 as unknown as symbol]"],
        ),
        (
            "let l; l = [Map]; l = [f(1)]; const q = () => l;",
            &["[Map]"],
        ),
        (
            "let l; l = { a: f(1), b: Map }; const q = [l];",
            &["[l]", "{ a: f(1), b: Map }"],
        ),
        (
            "let l; l = { a: [f(1), Map] }; const q = [l];",
            &["[l]", "{ a: [f(1), Map] }"],
        ),
        (
            "let l; l = Map; const q = [l, f(1)];",
            &["Map", "[l, f(1)]"],
        ),
        (
            "let l; l = Map; const q = { a: l, b: f(1) };",
            &["Map", "{ a: l, b: f(1) }"],
        ),
        (
            "let m; m = [f(1)]; let l; l = [Map]; if (f(1)) { l = l; } else { l = m; }",
            &["[Map]", "l"],
        ),
        (
            "let a; let b; [a, b] = [(1 as unknown as symbol), f(1)]; const o = [a, b];",
            &["[(1 as unknown as symbol), f(1)]", "[a, b]"],
        ),
        (
            "let l; for (l of [f(1), Map]) { const o = [l]; }",
            &["[f(1), Map]", "[l]", "l"],
        ),
        (
            "let l; l = [Map]; [l] = [[f(1)]]; const o = [l];",
            &["[Map]"],
        ),
    ]);
}

#[test]
fn an_evolving_array_is_of_what_it_was_given_before_the_read() {
    // A `push`, an `unshift` or an element's assignment adds to it.
    as_fixed(&[
        (
            "const a = []; a.push(f(1)); a.push((1 as unknown as symbol)); const o = { a };",
            &["1 as unknown as symbol", "{ a }"],
        ),
        (
            "const a = []; a.push(f(1)); const o = { a }; a.push((1 as unknown as symbol));",
            &["1 as unknown as symbol"],
        ),
        (
            "const a = []; a[0] = f(1); a[1] = (1 as unknown as symbol); const o = [a];",
            &["1 as unknown as symbol", "[a]"],
        ),
        (
            "let v; v = []; v.push(f(1)); v.push((1 as unknown as symbol)); const o = [v];",
            &["1 as unknown as symbol", "[v]"],
        ),
        (
            "let v; v = []; v.push(f(1)); const o = [v]; v.push((1 as unknown as symbol));",
            &["1 as unknown as symbol"],
        ),
        (
            "const a = []; a.unshift(f(1), (1 as unknown as symbol)); const o = () => a;",
            &["1 as unknown as symbol"],
        ),
        (
            "let a = []; a.push((1 as unknown as symbol)); a = []; a.push(f(1)); const o = [a];",
            &["1 as unknown as symbol"],
        ),
        (
            "const a = []; for (const i of [1, 2]) { const o = [a]; a.push(f(1)); a.push((1 as unknown as symbol)); }",
            &["1 as unknown as symbol"],
        ),
        (
            "const a = []; (a).push(f(1)); (a).push((1 as unknown as symbol)); const o = [a];",
            &["1 as unknown as symbol"],
        ),
        (
            "let a = []; let b; b = a; a.push(f(1)); a.push((1 as unknown as symbol)); b = a; const o = [b];",
            &["1 as unknown as symbol"],
        ),
        (
            "const m = []; m.push([[Map, 1], f(1)]); let l; l = 1; if (f(1)) { l = l; } else { l = m; }",
            &["[[Map, 1], f(1)]", "m"],
        ),
    ]);
}

#[test]
fn a_closure_that_assigns_an_evolving_variable_reads_what_it_gives() {
    // TypeScript follows a read out of a closure past the last assignment alone.
    as_fixed(&[
        (
            "let l; const h = () => { l = [f(1), (1 as unknown as symbol)]; const q = [l]; return 1; };",
            &["[f(1), (1 as unknown as symbol)]", "[l]"],
        ),
        (
            "let l; const h = () => { l = [f(1), (1 as unknown as symbol)]; return l; };",
            &["() => { l = [f(1), (1 as unknown as symbol)]; return l; }"],
        ),
        (
            "let l; const h = () => { l = [f(1), (1 as unknown as symbol)]; return l; }; l = 1;",
            &["() => { l = [f(1), (1 as unknown as symbol)]; return l; }"],
        ),
        (
            "let l; l = 1; const h = () => { l = [f(1), (1 as unknown as symbol)]; return l; }; const q = [l];",
            &["() => { l = [f(1), (1 as unknown as symbol)]; return l; }"],
        ),
        (
            "let l; const h = () => { try { l = [f(1), (1 as unknown as symbol)]; } finally { } return l; };",
            &["() => { try { l = [f(1), (1 as unknown as symbol)]; } finally { } return l; }"],
        ),
        (
            "let l; const o = { m() { l = [f(1), (1 as unknown as symbol)]; return l; } };",
            &["{ m() { l = [f(1), (1 as unknown as symbol)]; return l; } }"],
        ),
        (
            "let l; const h = () => { l = [f(1), (1 as unknown as symbol)]; const q = l; };",
            &["[f(1), (1 as unknown as symbol)]", "l"],
        ),
        (
            "let l; [1].forEach((x) => { l = [f(x), (1 as unknown as symbol)]; const q = [l]; });",
            &["[f(x), (1 as unknown as symbol)]", "[l]"],
        ),
        (
            "let l; const h = () => { [l] = [[f(1), (1 as unknown as symbol)]]; return l; };",
            &["() => { [l] = [[f(1), (1 as unknown as symbol)]]; return l; }"],
        ),
        (
            "let l; const h = () => { for (l of [[f(1), (1 as unknown as symbol)]]) { const q = [l]; } };",
            &["[[f(1), (1 as unknown as symbol)]]", "[l]", "l"],
        ),
        (
            "function o() { let l; const h = () => { l = [f(1), (1 as unknown as symbol)]; const q = [l]; }; h(); }",
            &["[f(1), (1 as unknown as symbol)]", "[l]"],
        ),
        (
            "let l; const h = () => { l = [(1 as unknown as symbol)]; l = f(1); const q = [l]; };",
            &["[(1 as unknown as symbol)]"],
        ),
        (
            "let l; const h = () => { l = f(1); const k = () => [l]; l = [(1 as unknown as symbol)]; };",
            &["[(1 as unknown as symbol)]"],
        ),
        (
            "let l; const h = () => { l = [f(1), (1 as unknown as symbol)]; const k = () => [l]; };",
            &["[f(1), (1 as unknown as symbol)]"],
        ),
        (
            "let l; function h() { l = [f(1), (1 as unknown as symbol)]; const q = [l]; }",
            &["[f(1), (1 as unknown as symbol)]", "[l]"],
        ),
        (
            "let l; class K { m() { l = [f(1), (1 as unknown as symbol)]; const q = [l]; } }",
            &["[f(1), (1 as unknown as symbol)]", "[l]"],
        ),
        (
            "let l; const o = { get m() { l = [f(1), (1 as unknown as symbol)]; return l; } };",
            &["{ get m() { l = [f(1), (1 as unknown as symbol)]; return l; } }"],
        ),
        (
            "let l; const h = () => { l = [f(1), (1 as unknown as symbol)]; }; const q = [l];",
            &["[f(1), (1 as unknown as symbol)]"],
        ),
    ]);
}

#[test]
fn an_evolving_variable_is_of_what_it_was_given_where_it_is_read() {
    // A read before an assignment, or of another branch, is not of the shape
    // refused there.
    as_fixed(&[
        (
            "let l; if (f(1)) { l = [l, f(1)]; } else { l = Map; }",
            &["Map"],
        ),
        ("let l; l = { a: [l, f(1)] }; l = Map;", &["Map"]),
        (
            "let l; l = \"x\"; const q = [l, f(1)]; l = [$Y];",
            &["[$Y]"],
        ),
        ("let l; l = $Y; const q = [l, f(1)];", &["$Y", "[l, f(1)]"]),
        (
            "let l; l = { a: 1 }; if (f(1)) { l = [Map]; } else { l = [[l], f(1)]; }",
            &["[Map]"],
        ),
        (
            "let l; l = { a: $Y }; if (f(1)) { l = [Map]; } else { l = [[l], f(1)]; }",
            &["[Map]", "[[l], f(1)]", "{ a: $Y }"],
        ),
        (
            "function g<T>(t: T) { let l; l = t; const q = [l, f(1)]; l = [$Y]; return 1; }",
            &["[$Y]"],
        ),
    ]);
}

#[test]
fn a_method_read_of_a_type_built_of_a_class_is_a_fields() {
    // A pattern over a mapped type or an intersection of a class reads a field, of
    // the class itself a method.
    as_fixed(&[
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: Readonly<C>) { const { m } = c; return m(); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: Partial<C>) { const { m } = c; return m; }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: Required<C>) { const { m } = c; return m(); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: Pick<C, 'm' | 'a'>) { const { m } = c; return m(); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: C & { z: number }) { const { m } = c; return m(); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: Readonly<C> & { b: $X }) { const { m } = c; return m(); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: C) { const { m } = c; return m(); }",
            &["m"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: { r: Readonly<C> }) { const { r: { m } } = c; return m(); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\nfunction g(c: Readonly<C>) { let m; ({ m } = c); return m; }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } n() { const { m } = this as Readonly<C>; return m; } }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass G<T> { a: T = null!; m() { return 1; } }\nfunction g(c: Readonly<G<$X>>) { const { m } = c; return m(); }",
            &[],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\nclass C { a = f(1); m() { return 1; } }\ntype M<T> = { [K in keyof T]: T[K] };\nfunction g(c: M<C>) { const { m } = c; return m(); }",
            &[],
        ),
    ]);
}

#[test]
fn a_cast_of_a_refused_operand_is_its_operands() {
    // A cast no test tells, of an operand refused for itself beside the error: the
    // operand's refusal alone.
    as_fixed(&[
        (
            "const v0 = «nope¦1»; const s: symbol = null!; const c = (v0 ?? s) as unknown as (() => void);",
            &["symbol"],
        ),
        (
            "class C { s = ($Y); } const v0 = «nope¦1»; const c = (v0 ?? new C()) as unknown as (() => void);",
            &["s = ($Y);"],
        ),
        (
            "const b0 = [1].length > 0; const v0 = «nope¦1»; const o1 = { s: ($Y) }; const c = (b0 ? o1 : v0) as unknown as (() => void);",
            &["{ s: ($Y) }"],
        ),
    ]);
}

#[test]
fn a_decided_conditional_alias_is_of_the_branch_it_takes() {
    // An application of a conditional alias, whose other branch is refused.
    as_fixed(&[
        (
            "const f = «(x)¦(x: number)» => x;\ntype Cd<T> = T extends string ? $X : symbol; const x: Cd<string> = null!;",
            &["T extends string ? $X : symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\ntype Cd<T> = T extends string ? $X : symbol; function g(): Cd<string> { return null!; } const w = [g()];",
            &["T extends string ? $X : symbol"],
        ),
        (
            "const f = «(x)¦(x: number)» => x;\ntype Cd<T> = T extends string ? $X : symbol; const x: Cd<number> = null!;",
            &["Cd<number>", "T extends string ? $X : symbol"],
        ),
    ]);
}

#[test]
fn an_error_past_a_left_operand_never_falsy_covers_nothing() {
    // An error within the right operand of a `||` or a `??` its left one decides.
    as_fixed(&[
        (
            "const b0 = [1].length > 0; const c = Map || (b0 ? «nope¦1» : ($Y));",
            &["Map || (b0 ? «nope¦1» : ($Y))"],
        ),
        ("const c = Map || «nope¦1»;", &["Map || «nope¦1»"]),
        ("const c = Map ?? «nope¦1»;", &["Map ?? «nope¦1»"]),
        ("const c = [Map || «nope¦1»];", &["[Map || «nope¦1»]"]),
        (
            "const c = { m: Map || «nope¦1» };",
            &["{ m: Map || «nope¦1» }"],
        ),
        (
            "const c = (x = Map || «nope¦1») => 1;",
            &["x = Map || «nope¦1»"],
        ),
    ]);
}

#[test]
fn an_enums_member_computed_after_an_error_is_refused() {
    // The first member no fix makes constant, after one an error is in.
    as_fixed(&[
        (
            "enum E { A = «nope¦1», B = [1].length }",
            &["B = [1].length"],
        ),
        (
            "function g() { return 1; } enum E { A = «nope¦1», B = g() }",
            &["B = g()"],
        ),
        (
            "enum E { A = «nope¦1», B = 'x'.length }",
            &["B = 'x'.length"],
        ),
    ]);
}

#[test]
fn a_function_of_a_hidden_part_is_refused_before_its_calls() {
    // A function refused for a class's value or a type parameter's default beside
    // the error: foreseen before a call or a read names it, so that the tree does
    // not.
    as_fixed(&[
        ("function g() { return [Map, «nope¦1»]; }\ng();", &["g"]),
        (
            "class C { m = 1; } function g() { return [new C(), «nope¦1», C]; } const r = g();",
            &["g"],
        ),
        (
            "function h<T = { a: typeof Map }>() {} function k() { return [«nope¦1», h]; } k;",
            &["k", "{ a: typeof Map }"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; function g<T = Set<J>>() {} g();",
            &["typeof C"],
        ),
        ("function g() { return [«nope¦1», $Y]; } g();", &["g"]),
    ]);
}

#[test]
fn a_defaults_own_refusal_is_the_root_of_its_references() {
    // A default refused for itself in a header: what leaves the argument out is
    // that refusal's, whatever else the type holds.
    as_fixed(&[
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; let x: Set<J>;",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; function g<T = J>() {} g();",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; let x: J[];",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = «Nope¦number» | O[]; let x: Set<J>;",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; interface I { a: Set<J> }",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; function g(p: Set<J>) {}",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; function g(): Set<J> { return null!; } g();",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; class D<T = Set<J>> { x = 1; } let d: D;",
            &["typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; let x: { a: J, b: typeof C };",
            &["typeof C", "{ a: J, b: typeof C }"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; let x: Map<J, symbol>;",
            &["Map<J, symbol>", "typeof C"],
        ),
        (
            "class C { a = 1; } type J<O = typeof C> = O extends number ? 1 : «Nope¦number»; function g(p: { a: J }[]): [J, J] { return null!; } const v = g([]);",
            &["typeof C"],
        ),
        (
            "type J<O = symbol> = { a: «Nope¦number» }; function g(p: { a: J }[]): [J, J] { return null!; } const v = g([]);",
            &["symbol"],
        ),
        (
            "type J<O = symbol> = { a: «Nope¦number» }; let x: Set<J<symbol>>;",
            &["symbol"],
        ),
        (
            "interface J0<P0 = { a: typeof Map }, P1 = «Nope¦number»> { a: boolean }\nfunction g0(p: J0<typeof Set>): Partial<{ a: J0 }> { return null!; }\nconst v0 = g0(null!);",
            &["{ a: typeof Map }"],
        ),
        (
            "class J0<P0 = typeof Map, P1 = «Nope¦number»> { a = 1; }\nfunction g0<T = J0<typeof Set>>() { return 1; }\ng0();",
            &["typeof Map"],
        ),
        (
            "type J0<P0 = [typeof Map, symbol]> = { a: Set<«Nope¦number»> };\nfunction g0<T = Map<[J0, typeof Map], boolean>>() { return 1; }\ng0();",
            &["[typeof Map, symbol]"],
        ),
        (
            "type J0 = Map<symbol, «Nope¦number»>;\ninterface I { a: (string extends number ? 1 : J0) }",
            &["Map<symbol, «Nope¦number»>"],
        ),
        (
            "class J0<P0 = «Nope¦number»> { a: { a: P0 } = null!; }\ntype J1<P0 = [number, symbol]> = J0;\nfunction g0(p: J1<string>): J0<symbol> { return null!; } const v0 = g0(null!);",
            &["[number, symbol]"],
        ),
        (
            "class J0<P0 = «Nope¦number»> { a: P0 = null!; }\ntype J1<P0 = symbol> = J0;\nfunction g0(p: J1<string>): number { return null!; } const v0 = g0(null!);",
            &["symbol"],
        ),
        (
            "class J0<P0 = «Nope¦number»> { a: P0 = null!; }\ntype J1<P0 = symbol> = J0; type J2<P = boolean> = J1[];\nfunction g0(p: J2): number { return null!; } const v0 = g0(null!);",
            &["symbol"],
        ),
    ]);
}

#[test]
fn a_conditional_leaves_out_what_it_asks_of() {
    // A covered default in what a conditional type asks of, or in the branch it
    // does not take, covers nothing of its type.
    as_fixed(&[
        (
            "class J0<P0 = [«Nope¦number», number]> { a: symbol = null!; } interface I2 { a: (J0 extends number ? J0<string> : symbol) }",
            &["(J0 extends number ? J0<string> : symbol)", "symbol"],
        ),
        (
            "class J0<P0 = [«Nope¦number», number]> { a: symbol = null!; } interface I2 { a: (J0 extends number ? 1 : symbol) }",
            &["(J0 extends number ? 1 : symbol)", "symbol"],
        ),
        (
            "class J0<P0 = [«Nope¦number», number]> { a = 1; } interface I2 { a: (J0 extends number ? 1 : symbol) }",
            &["(J0 extends number ? 1 : symbol)"],
        ),
        (
            "class J0<P0 = [«Nope¦number», number]> { a = 1; } let x: (J0 extends number ? 1 : symbol);",
            &["(J0 extends number ? 1 : symbol)"],
        ),
        (
            "class J0<P0 = «Nope¦number»> { a = 1; } let x: (J0 extends number ? 1 : symbol);",
            &["(J0 extends number ? 1 : symbol)"],
        ),
        (
            "class J0<P0 = «Nope¦number»> { a = 1; } let x: (J0<string> extends number ? 1 : symbol);",
            &["(J0<string> extends number ? 1 : symbol)"],
        ),
        (
            "type J0 = { a: «Nope¦number» }; let x: (J0 extends number ? 1 : symbol);",
            &["(J0 extends number ? 1 : symbol)"],
        ),
        (
            "interface J0 { a: «Nope¦number» }; let x: (J0 extends number ? 1 : symbol);",
            &["(J0 extends number ? 1 : symbol)"],
        ),
        (
            "type J1 = «Nope¦number»; interface I1 { a: (string extends number ? 1 : (J1 extends number ? symbol : string)) }",
            &["(string extends number ? 1 : (J1 extends number ? symbol : string))"],
        ),
        (
            "type J1 = «Nope¦number»; interface I1 { a: (string extends number ? 1 : (string extends number ? J1 : symbol)) }",
            &["(string extends number ? 1 : (string extends number ? J1 : symbol))"],
        ),
        (
            "type J0 = «Nope¦number»[];\nfunction g0(p: J0): (string extends number ? 1 : [symbol, string]) { return null!; } const v0 = g0(null!);",
            &["(string extends number ? 1 : [symbol, string])"],
        ),
        (
            "type J1<P0 = string> = (Set<string>)[]; type J0<P0 = typeof Map, P1 = («Nope¦number» extends number ? string : number)> = P1;\nfunction g0(p: number): ((J1<symbol> extends number ? typeof Map : J1) extends number ? (J0)[] : [symbol, string]) { return null!; } const v0 = g0(null!);",
            &[
                "((J1<symbol> extends number ? typeof Map : J1) extends number ? (J0)[] : [symbol, string])",
                "typeof Map",
            ],
        ),
        (
            "type J0<P1 = («Nope¦number» extends number ? string : number)> = P1;\nfunction g0(p: number): (string extends number ? (J0)[] : [symbol, string]) { return null!; } const v0 = g0(null!);",
            &["(string extends number ? (J0)[] : [symbol, string])"],
        ),
    ]);
}

#[test]
fn a_unions_own_part_is_refused_beside_an_alias_of_an_error() {
    // A union of a part of its own and an alias of the error's type, which the
    // checker types as that error alone.
    as_fixed(&[
        (
            "type J0 = «Nope¦number»; interface J1 { a: ([symbol, typeof Map] | J0) }",
            &["([symbol, typeof Map] | J0)"],
        ),
        (
            "type J0 = «Nope¦number»; interface J1 { a: (symbol | J0) }",
            &["(symbol | J0)"],
        ),
        (
            "type J0 = «Nope¦number»; let x: (symbol | J0);",
            &["(symbol | J0)"],
        ),
        (
            "type J0 = Set<«Nope¦number»>; let x: (symbol | J0);",
            &["(symbol | J0)"],
        ),
        (
            "let x: (string | React.X<symbol>); const zz = «nope¦1»;",
            &[],
        ),
        ("let x: React.X<symbol>; const zz = «nope¦1»;", &[]),
    ]);
}

#[test]
fn classes_that_stop_each_other_leave_a_valid_tree() {
    // A class whose static getter constructs another whose parameter reads it
    // (TS7022, TS7023): both stop, and no type names one of them.
    as_fixed(&[
        (
            "class C { static get s() { return new D(1); } }\nclass D { constructor(a = C.s) {} }",
            &[],
        ),
        (
            "class C { static get s() { return new D(1); } }\nclass D<T> { constructor(a = C.s) {} }",
            &[],
        ),
        (
            "class C { static get s() { return new D(«nope¦1»); } }\nclass D { constructor(a = C.s) {} }",
            &[],
        ),
        (
            "class C { static s() { return new D(1); } }\nclass D { constructor(a = C.s()) {} }",
            &[],
        ),
        (
            "class C { get s() { return new D(1); } }\nclass D { constructor(a = new C().s) {} }",
            &[],
        ),
        (
            "class C { static get s() { return [new D(«nope¦1»)]; } } class D { constructor(a = C.s) {} }",
            &[],
        ),
        (
            "class C { a() { return [«nope¦1», [$Y].slice()]; } } const z: C = null!;",
            &["a"],
        ),
        (
            "class C { a() { return [«nope¦1», [$Y].slice()]; } static get b() { return new D(1); } } class D { constructor(a = C.b) {} } const z: C = null!;",
            &["a"],
        ),
        (
            "class C { static get s() { return new D(1); } get t() { return C.s; } } class D { constructor(a = C.s) {} } new C().t;",
            &[],
        ),
    ]);
}

/// Asserts that the program of `body`, with its error, is decided within
/// `limit`.
fn decided_within(limit: Duration, body: &str) {
    let source = program(body, false);
    let started = Instant::now();
    let _ = refused(&source);
    let taken = started.elapsed();
    let head: String = source.chars().take(120).collect();
    assert!(taken < limit, "{taken:?}: {head}");
}

#[test]
fn the_walks_past_an_error_are_bounded() {
    let limit = Duration::from_secs(20);
    // An enum's members, each of the value of the one before.
    let mut members = "A0 = f(1)".to_string();
    for index in 1..4_000 {
        write!(members, ", A{index} = A{}", index - 1).unwrap();
    }
    decided_within(limit, &format!("enum E {{ {members} }}"));
    // Variables, each of the one before, read by an enum's member.
    let mut chain = "const v0 = f(1);\n".to_string();
    for index in 1..4_000 {
        writeln!(chain, "const v{index} = v{};", index - 1).unwrap();
    }
    decided_within(limit, &format!("{chain}enum E {{ A = v3999, B = v3998 }}"));
    // Functions, each of the result of the one before.
    let mut calls = "function g0(v: symbol) { return f(1); }\n".to_string();
    for index in 1..1_000 {
        writeln!(
            calls,
            "function g{index}(v: symbol) {{ return [g{}(null!)]; }}",
            index - 1
        )
        .unwrap();
    }
    decided_within(limit, &format!("{calls}const q = [g999(null!)];"));
    // Type parameters, each bound to the one before, of a written `any`.
    let mut bounds = "T0 extends «any¦number»[]".to_string();
    for index in 1..1_000 {
        write!(bounds, ", T{index} extends T{}", index - 1).unwrap();
    }
    let reads = "r[0]; ".repeat(1_000);
    decided_within(
        limit,
        &format!("function g<{bounds}>(r: T999) {{ {reads}}}"),
    );
    // A cast to a type of many members, a function the last.
    let mut fields = String::new();
    for index in 0..4_000 {
        write!(fields, "a{index}: {{ b{index}: number }}; ").unwrap();
    }
    decided_within(
        limit,
        &format!("const h = f(1) as unknown as {{ {fields}m: () => void }};"),
    );
    // Patterns of a `this`, down a chain of classes.
    let mut classes = "class C0 { m() { return 1; } x = f(1); }\n".to_string();
    for index in 1..400 {
        writeln!(
            classes,
            "class C{index} extends C{} {{ m() {{ return 1; }} n{index}() {{ const {{ m }} = this; }} }}",
            index - 1
        )
        .unwrap();
    }
    decided_within(limit, &classes);
    // A cast's operand of many operators, each the right operand of another.
    for operator in [
        "l =",
        "f(1) ||",
        "f(1) &&",
        "f(1),",
        "f(1) ??",
        "f(1) ? 1 :",
    ] {
        let operand = format!("({operator} ").repeat(60) + "f(1)" + &")".repeat(60);
        decided_within(
            limit,
            &format!("let l: unknown;\nconst q = {operand} as unknown as (() => void);"),
        );
    }
}

#[test]
fn the_walks_back_from_evolving_reads_are_bounded() {
    let limit = Duration::from_secs(20);
    // Many variables, each read past the assignments of all.
    let mut source = String::new();
    for index in 0..2_000 {
        writeln!(source, "let l{index}; l{index} = f(1);").unwrap();
    }
    for index in 0..2_000 {
        writeln!(source, "[l{index}]; l{index} = [Map];").unwrap();
    }
    decided_within(limit, &source);
    // One variable, read many times in joins and loops.
    let mut source = "let l; l = f(1);\n".to_string();
    for _ in 0..2_000 {
        writeln!(
            source,
            "while (f(1)) {{ if (f(1)) {{ [l]; }} else {{ l = l; }} }}"
        )
        .unwrap();
    }
    decided_within(limit, &source);
    // Many names of one head, each given what its whole source holds.
    let mut source = String::new();
    for index in 0..4_000 {
        writeln!(source, "let l{index}; l{index} = 1;").unwrap();
    }
    let names: Vec<String> = (0..4_000).map(|index| format!("l{index}")).collect();
    let values = vec!["[f(1)]"; 4_000].join(", ");
    let source = format!("{source}for ([{}] of [{values}]) {{ }}", names.join(", "));
    decided_within(limit, &source);
}

#[test]
fn the_defaults_references_leave_out_are_bounded() {
    let limit = Duration::from_secs(20);
    // References that each leave out the default of a merged interface of
    // many declarations.
    let mut merged = String::new();
    for index in 0..2_000 {
        writeln!(merged, "interface I<O, C = any> {{ m{index}: C; }}").unwrap();
        writeln!(merged, "interface R{index} {{ r: I<number>; }}").unwrap();
    }
    decided_within(limit, &merged);
    // References of a type of many type parameters of a default.
    let mut parameters = "P0 = any".to_string();
    for index in 1..100 {
        write!(parameters, ", P{index} = any").unwrap();
    }
    let mut members = String::new();
    for index in 0..2_000 {
        write!(members, "m{index}: W; ").unwrap();
    }
    decided_within(limit, &format!("interface W<{parameters}> {{ {members}}}"));
}

#[test]
fn what_many_types_name_of_an_alias_is_read_once() {
    let limit = Duration::from_secs(20);
    // Bounds and defaults that each name the last of a chain of aliases.
    let mut chain = "type A0 = { a: number };\n".to_string();
    for index in 1..4_000 {
        writeln!(chain, "type A{index} = {{ a: A{} }};", index - 1).unwrap();
    }
    for index in 0..2_000 {
        writeln!(
            chain,
            "function g{index}<T extends A3999 | any[]>(p: T) {{ p['length']; }}"
        )
        .unwrap();
        writeln!(chain, "interface I{index}<T = A3999> {{ p: T }}").unwrap();
        writeln!(chain, "interface R{index} {{ r: I{index} }}").unwrap();
    }
    decided_within(limit, &chain);
    // Applications of an alias of many members refused for its own body.
    let mut members = String::new();
    for index in 0..2_000 {
        write!(members, "a{index}: number; ").unwrap();
    }
    let mut applications = format!("type J<O> = {{ s: symbol; o: O; {members}}};\n");
    for index in 0..2_000 {
        writeln!(applications, "type Q{index} = J<$X>;").unwrap();
    }
    decided_within(limit, &applications);
    // A pattern of many levels, each of two elements.
    let levels = 100;
    decided_within(
        limit,
        &format!(
            "interface I {{ i: I; m(): any; v: any }}\nfunction g(p: I) {{ const {}{{ v, m }}{} = p; }}",
            "{ v: {}, i: ".repeat(levels),
            " }".repeat(levels)
        ),
    );
}
