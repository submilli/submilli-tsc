//! A generic mapped type that says `readonly`, at one that does not (PRF-388,
//! D-1965, D-1967): row `readonly-member-view` (O-22) before the members are known.
//! Each generic program stands beside the same of a concrete type, whose answer is
//! the row's own.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::rows::{accepted, checked, refused};

const READONLY_MEMBER_VIEW: &str = "readonly-member-view";

const TYPES: &str = "type RO<T> = { readonly [P in keyof T]: T[P] };
type Mut<T> = { -readonly [P in keyof T]: T[P] };
type Same<T> = { [P in keyof T]: T[P] };
interface Box<T> { v: T }
type Bag = { n: number };
";

/// `function f<T>(x: from): to { return x; }`, and the same of `Bag` for `T`.
fn both(from: &str, to: &str) -> [String; 2] {
    let of = |name: &str, ty: &str| {
        let (from, to) = (from.replace('@', ty), to.replace('@', ty));
        format!("{TYPES}function f{name}(x: {from}): {to} {{ return x; }}\n")
    };
    [of("<T>", "T"), of("", "Bag")]
}

/// The issue's program (I-3537), and what its error says.
#[test]
fn a_read_only_view_is_not_given_back_as_what_it_is_of() {
    let program = "function id<T>(x: Readonly<T>): T { return x; }
function main(): string { const s: { n: number } = { n: 1 }; id<{ n: number | null }>(s).n = null; return s.n.toFixed(1); }
";
    refused(program, &[("TS2322", "return", READONLY_MEMBER_VIEW)]);
    let found = checked(program, false);
    let text = format!("{:?}", found[0]);
    assert!(
        text.contains(
            "The type 'Readonly<T>' is 'readonly' and cannot be assigned to the mutable type 'T'."
        ),
        "{text}"
    );
}

#[test]
fn a_generic_view_is_refused_where_its_concrete_form_is() {
    for (from, to) in [
        ("Readonly<@>", "Same<@>"),
        ("Readonly<@>", "Mut<@>"),
        ("Readonly<Same<@>>", "Same<@>"),
        ("Readonly<Partial<@>>", "Partial<@>"),
        ("Readonly<@>", "@"),
        ("RO<@>", "@"),
        ("Same<Readonly<@>>", "@"),
        ("Readonly<@>[]", "@[]"),
        ("readonly Readonly<@>[]", "readonly @[]"),
        ("{ readonly a: Readonly<@> }", "{ readonly a: @ }"),
        ("Readonly<@> | null", "@ | null"),
        ("() => Readonly<@>", "() => @"),
        ("(x: @) => void", "(x: Readonly<@>) => void"),
    ] {
        for program in both(from, to) {
            refused(&program, &[("TS2322", "return", READONLY_MEMBER_VIEW)]);
        }
    }
    for program in [
        // By the names of some members.
        "function f<T, K extends keyof T>(x: Readonly<Pick<T, K>>): Pick<T, K> { return x; }\n",
        "function f<T, K extends keyof T>(x: Readonly<T>): Pick<T, K> { return x; }\n",
        "function f<K extends string>(x: Readonly<Record<K, number>>): Record<K, number> { return x; }\n",
    ] {
        refused(program, &[("TS2322", "return", READONLY_MEMBER_VIEW)]);
    }
    // Where it is given, assigned and stored.
    refused(
        "function g<T>(x: Readonly<T>, f: (y: T) => void): void { f(x); }\n",
        &[("TS2345", "x", READONLY_MEMBER_VIEW)],
    );
    refused(
        "function g<T>(x: Readonly<T>, y: T): void { y = x; const z: T = x; }\n",
        &[
            ("TS2322", "y", READONLY_MEMBER_VIEW),
            ("TS2322", "z", READONLY_MEMBER_VIEW),
        ],
    );
}

#[test]
fn a_view_that_writes_no_more_than_its_value_is_accepted() {
    for (from, to) in [
        ("@", "Readonly<@>"),
        ("Same<@>", "@"),
        ("Mut<@>", "@"),
        ("@", "Same<@>"),
        ("Mut<@>", "Readonly<@>"),
        ("RO<@>", "Readonly<@>"),
        ("Readonly<Readonly<@>>", "RO<@>"),
        ("@[]", "readonly Readonly<@>[]"),
        ("(x: Readonly<@>) => void", "(x: @) => void"),
        // The members say it no more.
        ("Mut<Readonly<@>>", "@"),
    ] {
        for program in both(from, to) {
            accepted(&program);
        }
    }
    for program in [
        // Of a primitive alone.
        "function f<T extends string>(x: Readonly<T>): T { return x; }\n",
        "function f<T extends string | number>(x: Readonly<T>): T { return x; }\n",
        // Read, member by member.
        "function f<T, K extends keyof T>(x: Readonly<T>, k: K): T[K] { return x[k]; }\n",
        // A cast is the program's word.
        "function f<T>(x: Readonly<T>): T { return x as T; }\n",
    ] {
        accepted(program);
    }
}

/// The members' types are asked before what holds them, as of a concrete type.
#[test]
fn a_member_of_the_view_is_told_by_the_member_s_row() {
    for program in both("Box<Readonly<@>>", "Box<@>") {
        refused(
            &program,
            &[("TS2322", "return", "writable-member-invariance")],
        );
    }
}

/// A copy has members of its own, though TypeScript types it as the view.
#[test]
fn a_copy_is_given_back() {
    for body in [
        "return { ...x };",
        "return ({ ...x });",
        "const c = { ...x }; return c;",
        "const c = { ...x }; console.log(Object.keys(c).length); return c;",
        "let c = { ...x }; return c;",
        "const { ...c } = x; return c;",
        "return b ? { ...x } : y;",
        "return y ?? { ...x };",
        "let r: T = y; r = { ...x }; return r;",
        "return { v: { ...x } }.v;",
        "const g = () => ({ ...x }); return g();",
        "return id<T>({ ...x });",
        "return [x].map((e) => ({ ...e }))[0]!;",
    ] {
        accepted(&format!(
            "function id<T>(x: T): T {{ return x; }}
function f<T extends object>(x: Readonly<T>, y: T, b: boolean): T {{ {body} }}
"
        ));
    }
    for program in [
        "function f<T extends object>({ ...r }: Readonly<T>): T { return r; }\n",
        "function f<T extends { a: string }>(x: Readonly<T>): Omit<T, \"a\"> { const { a, ...rest } = x; return rest; }\n",
        "function f<T extends object>(x: Readonly<T>): T & { a: number } { return { ...x, a: 1 }; }\n",
        "function f<T extends object>(x: Readonly<T>): Partial<T> { return { ...x }; }\n",
        "function f<T, K extends keyof T>(x: Readonly<Pick<T, K>>): Pick<T, K> { return { ...x }; }\n",
        "function f<T extends object>(xs: readonly Readonly<T>[]): T[] { return xs.map((x) => ({ ...x })); }\n",
        "function f<T extends object>(x: Readonly<T> | null): T | null { return x === null ? null : { ...x }; }\n",
        "class Store<S extends object> { private s: Readonly<S>; constructor(s: S) { this.s = s; } get(): S { return { ...this.s }; } set(p: Partial<S>): void { this.s = { ...this.s, ...p }; } }\n",
    ] {
        accepted(program);
    }
}

#[test]
fn what_is_no_copy_or_holds_the_view_is_refused() {
    for (body, at) in [
        ("let c = { ...x }; c = x; return c;", "return"),
        ("const c = x; return c;", "return"),
        ("const c = { v: x }; return c.v;", "return"),
        ("return b ? x : y;", "return"),
        ("return b ? { ...x } : x;", "return"),
    ] {
        let program = format!(
            "function f<T extends object>(x: Readonly<T>, y: T, b: boolean): T {{ {body} }}\n"
        );
        let found = checked(&program, false);
        assert!(checked(&program, true).is_empty(), "{program}");
        assert_eq!(found.len(), 1, "{program}: {found:?}");
        assert_eq!(found[0].rule, Some(READONLY_MEMBER_VIEW), "{program}");
        let start = usize::try_from(found[0].span.start).unwrap();
        assert!(
            program[start..].starts_with(at) || body.contains('?'),
            "{program}: {found:?}"
        );
    }
    refused(
        "class Store<S extends object> { private s: Readonly<S>; constructor(s: S) { this.s = s; } get(): S { return this.s; } }\n",
        &[("TS2322", "return", READONLY_MEMBER_VIEW)],
    );
    // What a copy holds is held elsewhere too.
    refused(
        "function f<T extends object>(x: { readonly v: Readonly<T> }): { v: T } { return { ...x }; }\n",
        &[("TS2322", "return", READONLY_MEMBER_VIEW)],
    );
}

/// D-1967: of a type and its read-only view, a union is the view, as of concrete
/// types.
#[test]
fn a_union_of_a_type_and_its_view_is_the_view() {
    for body in [
        "return c ? p : x;",
        "return c ? x : p;",
        "const r = c ? x : p; return r;",
        "return [x, p][0]!;",
    ] {
        for (generic, ty) in [("<T>", "T"), ("", "Bag")] {
            accepted(&format!(
                "{TYPES}function f{generic}(x: {ty}, p: Readonly<{ty}>, c: boolean): Readonly<{ty}> {{ {body} }}\n"
            ));
            let written = format!(
                "{TYPES}function f{generic}(x: {ty}, p: Readonly<{ty}>, c: boolean): {ty} {{ {body} }}\n"
            );
            let found = checked(&written, false);
            assert_eq!(found.len(), 1, "{written}: {found:?}");
            assert_eq!(found[0].rule, Some(READONLY_MEMBER_VIEW), "{written}");
        }
    }
    accepted("function f<T>(x: T, p?: Readonly<T>): Readonly<T> { return p ?? x; }\n");
}

#[test]
fn many_views_and_copies_are_checked_in_linear_time() {
    let time = |count: usize| {
        let mut program = String::new();
        for at in 0..count {
            writeln!(
                program,
                "function f{at}<T extends object>(x: Readonly<T>, c: boolean): T {{ const {{ ...r }} = x; const q = {{ ...x }}; return c ? {{ ...x }} : c ? r : q; }}"
            )
            .unwrap();
        }
        let start = Instant::now();
        accepted(&program);
        start.elapsed()
    };
    time(20);
    let (small, large) = (time(100), time(800));
    assert!(
        large < small * 8 * 4 + Duration::from_millis(500),
        "100: {small:?}, 800: {large:?}"
    );
}

/// A copy within a literal that spreads another value, which may hold a function of
/// its own, is one as elsewhere.
#[test]
fn a_copy_in_a_literal_beside_a_spread_is_given_back() {
    const TAKES: &str = "x: Readonly<T>, o: { k: T; vs: T[] }, c: boolean";
    for (result, copied, view) in [
        ("{ k: T; v: T }", "{ ...o, v: { ...x } }", "{ ...o, v: x }"),
        ("{ k: T; v: T }", "{ v: { ...x }, ...o }", "{ v: x, ...o }"),
        (
            "{ k: T; v: T }",
            "{ ...o, v: c ? { ...x } : { ...x } }",
            "{ ...o, v: c ? { ...x } : x }",
        ),
        (
            "{ v: { w: T[] } }",
            "{ ...o, v: { w: [{ ...x }] } }",
            "{ ...o, v: { w: [{ ...x }, x] } }",
        ),
        (
            "{ v: [T, number] }",
            "{ ...o, v: [{ ...x }, 1] }",
            "{ ...o, v: [x, 1] }",
        ),
        (
            "{ k: T; v: T }[]",
            "[{ ...o, v: { ...x } }]",
            "[{ ...o, v: x }]",
        ),
        ("T[]", "[...o.vs, { ...x }]", "[...o.vs, x]"),
        (
            "{ v: T[] }",
            "{ ...o, v: [...o.vs, { ...x }] }",
            "{ ...o, v: [...o.vs, x] }",
        ),
    ] {
        accepted(&format!(
            "function f<T extends object>({TAKES}): {result} {{ return {copied}; }}\n"
        ));
        let program =
            format!("function f<T extends object>({TAKES}): {result} {{ return {view}; }}\n");
        assert!(checked(&program, true).is_empty(), "pin: {program}");
        assert!(!checked(&program, false).is_empty(), "{program}");
    }
    accepted(&format!(
        "function f<T extends object>({TAKES}): {{ k: T; v: T }} {{ const q = {{ ...x }}; return {{ ...o, v: q }}; }}\n"
    ));
    accepted(
        "function f<T extends { v: { a: number } }>(x: Readonly<T>): T & { v: { a: number } } { return { ...x, v: { ...x.v } }; }\n",
    );
    // A later spread that may give the member gives a view.
    let spread = "function f<T extends object>(x: Readonly<T>, o: { v?: Readonly<T> }): { v: T } { return { v: { ...x }, ...o }; }\n";
    assert!(!checked(spread, false).is_empty());
}

/// A copy that an operator, a method of an array or a function gives, and one that
/// other literals are around, is followed there as at the site itself.
#[test]
fn a_copy_is_followed_wherever_a_literal_beside_a_spread_makes_it() {
    const HEAD: &str = "function cp<T extends object>(x: Readonly<T>) { return { ...x }; }
function pick<T extends object>(x: Readonly<T>, c: boolean) { return c ? { ...x } : x; }
";
    const TAKES: &str = "x: Readonly<T>, y: T, u: T | undefined, o: { k: K; vs: T[] }, xs: Readonly<T>[], c: boolean";
    for (result, copied, view) in [
        (
            "{ v: T }",
            "{ ...o, v: u ?? { ...x } }",
            "{ ...o, v: u ?? x }",
        ),
        (
            "{ v: T }",
            "{ ...o, v: u || { ...x } }",
            "{ ...o, v: u || x }",
        ),
        ("{ v: T }", "{ ...o, v: cp(x) }", "{ ...o, v: pick(x, c) }"),
        (
            "{ vs: T[] }",
            "{ ...o, vs: o.vs.map((e) => (c ? { ...x } : e)) }",
            "{ ...o, vs: o.vs.map((e) => (c ? x : e)) }",
        ),
        (
            "{ vs: T[] }",
            "{ ...o, vs: [...o.vs, ...xs.map((e) => ({ ...e }))] }",
            "{ ...o, vs: [...o.vs, ...xs.map((e) => e)] }",
        ),
        (
            "{ v: { v: T } }",
            "{ ...o, v: { ...o, v: { ...x } } }",
            "{ ...o, v: { ...o, v: x } }",
        ),
        (
            "{ v: { v: T }[] }",
            "{ ...o, v: [{ ...o, v: cp(x) }] }",
            "{ ...o, v: [{ ...o, v: x }] }",
        ),
        (
            "{ v: { v: T } }[]",
            "[{ ...o, v: { ...o, v: { ...x } } }, { ...o, v: { ...o, v: y } }]",
            "[{ ...o, v: { ...o, v: x } }, { ...o, v: { ...o, v: y } }]",
        ),
    ] {
        for kind in ["T", "() => void", "number"] {
            let program = |value: &str| {
                format!(
                    "{HEAD}function f<T extends object>({TAKES}): {result} {{ return {value}; }}\n"
                )
                .replace("k: K;", &format!("k: {kind};"))
            };
            accepted(&program(copied));
            assert!(checked(&program(view), true).is_empty(), "pin: {view}");
            assert!(!checked(&program(view), false).is_empty(), "{kind}: {view}");
        }
    }
    // By a name, past later spreads.
    accepted(
        "function f<T extends object>(x: Readonly<T>, y: T, o: { k: number }, c: boolean): { v: { v: { v: T } } } { const r = { v: { v: { v: c ? y : { ...x } }, ...o }, ...o }; return r; }\n",
    );
}
