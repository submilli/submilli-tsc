//! What TypeScript's own check says of a read in a default of its own
//! destructuring pattern, asked again once the pattern's names have their
//! types (`pattern_rules::again`; INT-104, D-1656): each program states its
//! diagnostics, each by a part of its message and the text it is at. None of them is the
//! lowering's own refusal (INT-026).

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// `circular-pattern-read` (O-171).
const REJECTED: &str = "is read in a default of its own pattern";
/// `any-ban` (O-04).
const ANY: &str = "'any' is excluded from this language profile";

/// The diagnostics of `source`: each one's message and the text it is at.
fn found(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.message.clone(),
                source.get(start..end).unwrap_or_default().to_string(),
            )
        })
        .collect()
}

const PRELUDE: &str = "function id<T>(x: T): T { return x; }
function num(x: number): number { return x; }
";

/// Holds each program, after the prelude, to its diagnostics.
fn check(programs: &[(&str, &[(&str, &str)])]) {
    let mut failures = String::new();
    for (program, expected) in programs {
        let source = format!("{PRELUDE}{program}\nfunction main(): void {{}}\n");
        let found = found(&source);
        let is_expected = found.len() == expected.len()
            && found
                .iter()
                .zip(*expected)
                .all(|((message, text), (part, at))| message.contains(part) && text == at);
        if !is_expected {
            writeln!(
                failures,
                "{program}\n  expected {expected:?}\n  found    {found:?}"
            )
            .unwrap();
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
fn a_target_of_a_write_is_checked_at_the_names_types() {
    check(&[
        // A logical assignment's.
        (
            "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };\nconst [s, t = id((w[s] ??= 2))] = id([\"a\" as const]);",
            &[],
        ),
        (
            "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };\nconst [s, t = id((w[s] ||= 5))] = id([\"a\" as const]);",
            &[(REJECTED, "s")],
        ),
        // A destructuring assignment's elements, its keys and its defaults.
        (
            "const o = [1, 2];\nconst [s, t = id([o[s]] = [4])] = id([0]);",
            &[],
        ),
        (
            "const o: { a: string; [k: string]: number | string } = { a: \"x\" };\nconst [s, t = id([o[s]] = [4])] = id([\"a\" as const]);",
            &[(REJECTED, "s")],
        ),
        (
            "const r: { [k: string]: number } = { a: 1 };\nconst { s, t = ({ [s]: r.a } = r) } = { s: \"b\" };",
            &[],
        ),
        (
            "const r = { a: 1 };\nconst { s, t = ({ [s]: r.a } = { b: \"x\" }) } = { s: \"b\" as const };",
            &[("cannot be used as an index type", "s"), (REJECTED, "s")],
        ),
        // The value a pattern takes, whose error is at the pattern.
        (
            "const r = { a: 1 };\nconst [s, u, t = id((-s, ([r.a] = u)))] = [1, 2];",
            &[("Left side of comma", "-s"), (REJECTED, "u")],
        ),
        // A compound assignment's right operand.
        (
            "let n = 1;\nconst [s, t = id((n += s))] = id([2]);",
            &[(ANY, "s")],
        ),
        (
            "let n = 1;\nconst [s, t = id((n += s))] = id([\"x\"]);",
            &[(REJECTED, "s")],
        ),
        // The variable of the pattern itself, written.
        ("let [s, t = ([s] = [2])] = [1];", &[]),
        (
            "let { s, t = ({ q: s } = { q: \"x\" }) } = { s: 1 };",
            &[("is not assignable to type", "s")],
        ),
    ]);
}

#[test]
fn a_computed_key_is_checked_at_the_names_types() {
    check(&[
        // Of an object literal: a member of its name (`TS1117`), or an
        // index signature the literal had of the `any`, which stays.
        (
            "const { s, t = { a: 1, [s]: 2 } } = { s: \"b\" as const };",
            &[],
        ),
        (
            "const { s, t = { a: 1, [s]: 2 } } = { s: \"a\" as const };",
            &[(REJECTED, "s")],
        ),
        // (Row `computed-key-over-member`, O-993.)
        (
            "const { s, t = { a: 1, [s]: s } } = { s: \"b\" };",
            &[("`[s]` may be `a`, whose type stays `number`", "[s]")],
        ),
        ("const { s, t = { a: 1, [s]: 2 } } = { s: \"b\" };", &[]),
        (
            "const { s, t = { [s]: 1 } } = { s: { k: 1 } };",
            &[(REJECTED, "s")],
        ),
        // Of a member whose value is a function (I-499).
        (
            "const [s, t = id({ b: 1, [s]: () => 1 })] = id([\"b\" as const]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = id({ b: 1, [s]: function () { return 1; } })] = id([\"b\" as const]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = id({ b: 1, [s]() { return 1; } })] = id([\"b\" as const]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = id({ b: 1, [s]: () => 1 })] = id([\"c\" as const]);",
            &[],
        ),
        // A later spread writes the member again (TS2783).
        (
            "const { s, t = { a: 1, ...{ [s]: \"x\" } } } = { s: \"a\" as const };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = { a: 1, ...{ [s]: \"x\" } } } = { s: \"b\" as const };",
            &[],
        ),
        // A property its target does not name is no value of another type.
        (
            "const { s, t = id<{ b: number }>({ b: 1, [s]: () => 1 }) } = { s: \"c\" as const };",
            &[],
        ),
        // Of a pattern's element: the element, and the rest after it.
        (
            "const o = { a: 1, b: \"x\" };\nconst { s, t = (() => { const { [s]: v }: { a: number; b: string } = o; return 1; })() } = { s: \"a\" as const };",
            &[
                (
                    "Function implicitly has return type",
                    "() => { const { [s]: v }: { a: number; b: string } = o; return 1; }",
                ),
                ("used before", "s"),
            ],
        ),
        (
            "const { s, [s]: v, t = 1 } = { s: \"q\" as const, q: 2 };",
            &[
                ("cannot be used as an index type", "s"),
                ("implicitly has an 'any' type", "v"),
            ],
        ),
        // Of a parameter's pattern, whose implied type is asked for as the
        // key is resolved.
        (
            "const r: { [k: string]: number } = { a: 1 };\nfunction g({ u, t = ({ [u]: r.a } = r) } = { u: \"b\" }): unknown { return t; }",
            &[],
        ),
    ]);
}

#[test]
fn a_cast_is_checked_at_the_names_types() {
    check(&[
        ("const { s, t = !(s as string | number) } = { s: 1 };", &[]),
        // (Its comparison waits for the end of the file, and the pattern's
        // implied type is asked for in between.)
        (
            "const { s, t = !(s as string | number) } = { s: true };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = { k: s as string | number } } = { s: true };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = id({ k: (s || \"d\") as string }) } = { s: \"a\" };",
            &[],
        ),
        (
            "const { s, t = id({ k: (s || \"d\") as string }) } = { s: true };",
            &[],
        ),
        (
            "const { s, t = id({ k: s as string }) } = { s: true };",
            &[(REJECTED, "s")],
        ),
        ("const { s, t = id(s as unknown) } = { s: true };", &[]),
        (
            "const { s, t = id([s] as const) } = { s: 1 };",
            &[(ANY, "s")],
        ),
    ]);
}

#[test]
fn an_argument_is_checked_at_the_names_types() {
    check(&[
        ("const { a, b = new Map([[a, a]]) } = { a: 1 };", &[]),
        ("const { a, b = new Set([a]) } = { a: 1 };", &[]),
        (
            "const { a, b = new Map<string, number>([[a, a]]) } = { a: 1 };",
            &[(REJECTED, "a")],
        ),
        (
            "const [s, t = id<{ k: number }>(s).k] = id([\"x\"]);",
            &[(REJECTED, "s")],
        ),
        // Past a spread, whose tuple moves the arguments after it.
        (
            "function f(...c: (number | string)[]): number { return 1; }\nconst [s, u, t = id(f(...s, u))] = [[1, 2] as [number, number], \"x\"];",
            &[],
        ),
        (
            "function f(...c: number[]): number { return 1; }\nconst [s, u, t = id(f(...s, u))] = [[1] as [number], \"x\"];",
            &[(REJECTED, "u")],
        ),
        (
            "function f(...c: number[]): number { return 1; }\nconst [s, t = id(f(...s))] = [[\"x\"]];",
            &[(REJECTED, "s")],
        ),
        // A template's, and a tag's.
        ("const [s, t = id(`${s}`)] = [1];", &[]),
        (
            "function g(a: readonly string[], b: number): number { return b; }\nconst [s, t = id(g`${s}`)] = [1];",
            &[],
        ),
        (
            "function g(a: readonly string[], b: number): number { return b; }\nconst [s, t = id(g`${s}`)] = [\"x\"];",
            &[(REJECTED, "s")],
        ),
    ]);
}

#[test]
fn a_comparison_that_is_never_true_is_no_place_of_another_type() {
    // TypeScript reports it (TS2367) of values of these types, and nothing
    // of another type reaches any place.
    check(&[
        ("const { s, t = id(s === \"a\") } = { s: 1 };", &[]),
        ("const { s, u, t = id(s !== u) } = { s: 1, u: \"x\" };", &[]),
        (
            "const { s, t = id(s < 2) } = { s: { k: 1 } };",
            &[(REJECTED, "s")],
        ),
    ]);
}

#[test]
fn a_name_read_in_a_pattern_of_a_function_called_on_the_spot_has_its_value() {
    // TypeScript takes it for one read before it is assigned (TS2454), for
    // the pattern around it is not the name's.
    check(&[
        (
            "const [s, t = (({ k = s }: { k?: number }) => k)({})] = [1];",
            &[],
        ),
        ("const [s, t = (([k = s]: number[]) => k)([])] = [1];", &[]),
        (
            "const [s, t = (() => { const { k = s }: { k?: number } = {}; return k; })()] = [1];",
            &[],
        ),
        (
            "const [s, t = (({ k = s }: { k?: number }) => k)({})] = [\"x\"];",
            &[(REJECTED, "s")],
        ),
    ]);
}

#[test]
fn a_type_that_stands_of_the_any_is_the_reads_any() {
    check(&[
        (
            "const { a, b = (() => a + a)() } = { a: 1 };",
            &[(ANY, "a")],
        ),
        (
            "const n = [1];\nconst { a, b = n.map((q) => q + a) } = { a: 1 };",
            &[(ANY, "a")],
        ),
        (
            "const { a, b = [a].map((q) => q) } = { a: 1 };",
            &[(ANY, "a")],
        ),
        ("const { a, b = id([a]) } = { a: 1 };", &[(ANY, "a")]),
        ("const { a, b = id({ a }) } = { a: 1 };", &[(ANY, "a")]),
        ("const { a, b = id({ a }).a } = { a: 1 };", &[(ANY, "a")]),
        ("const { a, b = [id({ k: a })] } = { a: 1 };", &[(ANY, "a")]),
        ("const { a, b = a.toFixed() } = { a: 1 };", &[(ANY, "a")]),
        (
            "const { a, b = new Set([a.toFixed()]).size } = { a: 1 };",
            &[(ANY, "a")],
        ),
        (
            "const { a, b = new Set([(() => a + a)()]).size } = { a: 1 };",
            &[(ANY, "a")],
        ),
        // The value, and not what a condition tests.
        (
            "const { a, c, b = id(c ? a : 1) } = { a: 1, c: true };",
            &[(ANY, "a")],
        ),
        (
            "const { a, c, b = [1].map((q) => (c ? a : 1)) } = { a: 1, c: true };",
            &[(ANY, "a")],
        ),
        // A written result, or a type argument, is no `any`.
        ("const { a, b = ((): number => a + a)() } = { a: 1 };", &[]),
        (
            "const n = [1];\nconst { a, b = n.map<number>((q) => q + a) } = { a: 1 };",
            &[(ANY, "a")],
        ),
        ("const { a, b = id<number[]>([a]) } = { a: 1 };", &[]),
        // What is made of that `any` where nothing keeps it: the read's
        // error alone, none of the lowering's own beside it.
        (
            "const { a, b = id<unknown>([a].map((q) => q)) } = { a: 1 };",
            &[(ANY, "a")],
        ),
        (
            "const { a, b = new Set([id<unknown>([a].map((q) => q))]).size } = { a: 1 };",
            &[(ANY, "a")],
        ),
        (
            "const { a, b = `${id([a]) || 1}` } = { a: 1 };",
            &[(ANY, "a")],
        ),
    ]);
}

#[test]
fn an_error_of_the_any_is_the_only_one() {
    // TypeScript's own implicit `any` of a declaration that takes the read,
    // or an error of the callee, is the place's one error.
    check(&[
        // Of two reads of an `any` operator, the one whose key is rejected.
        (
            "const r: { [k: string]: number } = { a: 5 };\nconst [s, u, t = id<unknown>((r[s] += u))] = id([{ k: 1 }, true]);",
            &[(REJECTED, "s")],
        ),
        (
            "const { a, b = (() => a)() } = { a: 1 };",
            &[("Function expression, which lacks", "() => a")],
        ),
        (
            "const { a, b = (() => { const z = a; return z; })() } = { a: 1 };",
            &[("Variable 'z' implicitly", "z")],
        ),
        (
            "const { a, b = ((z = a) => z)() } = { a: 1 };",
            &[("Parameter 'z' implicitly", "z = a")],
        ),
        (
            "const { a, b = { m() { return a; } }.m() } = { a: 1 };",
            &[("'m', which lacks", "m")],
        ),
        (
            "const { a, b = new Set([(() => a)()]).size } = { a: 1 };",
            &[("Function expression, which lacks", "() => a")],
        ),
        (
            "const { a, b = id(a.nope(a)) } = { a: 1 };",
            &[(REJECTED, "a")],
        ),
        // What reads the name of a rejected default lowers as of its type.
        (
            "const [s, v = id<number>(s), t = v] = [{ k: 1 }];",
            &[(REJECTED, "s")],
        ),
    ]);
}

#[test]
fn a_member_of_a_class_named_by_a_read_is_the_classs() {
    // (A class in an expression is the lowering's refusal, O-68, so the
    // count of the rule's own errors is what is asked.)
    let rejected = |member: &str, key: &str| {
        let source = format!(
            "{PRELUDE}class B {{ m(): number {{ return 1; }} get g(): number {{ return 1; }} p = 1; }}\nconst [s, t = class extends B {{ {member} }}] = id([\"{key}\" as const]);\nfunction main(): void {{}}\n"
        );
        found(&source)
            .iter()
            .filter(|(message, _)| message.contains(REJECTED))
            .count()
    };
    for (member, key, expected) in [
        // Another member of its name, static ones apart; a pair is one.
        ("a = 1; [s]() { return 1; }", "a", 1),
        ("a = 1; [s]() { return 1; }", "b", 0),
        ("static a = 1; [s]() { return 1; }", "a", 0),
        ("static a = 1; static [s]() { return 1; }", "a", 1),
        ("get [s]() { return 1; } set [s](v) {}", "a", 0),
        ("get [s]() { return 1; } get [s]() { return 1; }", "a", 1),
        ("get a() { return 1; } set [s](v) {}", "a", 0),
        ("get a() { return 1; } get [s]() { return 1; }", "a", 1),
        // The one it overrides: its kind and its type.
        ("[s]() { return 1; }", "m", 0),
        ("[s]() { return \"x\"; }", "m", 1),
        ("get [s]() { return 1; }", "g", 0),
        ("[s]() { return 1; }", "g", 1),
        ("get [s]() { return 1; }", "m", 1),
        ("[s]() { return 1; }", "p", 1),
    ] {
        assert_eq!(rejected(member, key), expected, "{member} of {key}");
    }
}

#[test]
fn a_misfit_is_at_the_read_whose_value_it_is() {
    check(&[
        (
            "const { c, a, b = id<string>(c ? a : \"x\") } = { c: true, a: 1 };",
            &[(REJECTED, "a")],
        ),
        (
            "const { u, s, t = id({ b: 1, k: u, [s]: 2 }) } = { u: 1, s: \"b\" as const };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, u, t = num(s) + num(u) } = { s: 1, u: \"x\" };",
            &[(REJECTED, "u")],
        ),
        (
            "const { s, u, t = num(s) + num(u) } = { s: \"y\", u: \"x\" };",
            &[(REJECTED, "s"), (REJECTED, "u")],
        ),
        // An error at a member's name is of the read before it, not of the
        // next one.
        (
            "const { s, u, t = id<unknown>([s.zz, u.k]) } = { s: { k: 1 }, u: { k: 1 } };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, u, t = id<unknown>({ a: s.zz, b: u.zz }) } = { s: { k: 1 }, u: { k: 1 } };",
            &[(REJECTED, "s"), (REJECTED, "u")],
        ),
        (
            "const { s, u, t = id<unknown>([(u ? s : u).zz, u]) } = { s: { k: 1 }, u: { zz: 1 } };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, u, t = id<unknown>([s[5], u]) } = { s: [1, 2] as [number, number], u: 1 };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, u, t = id<unknown>([(s.k = 2), u]) } = { s: { k: 1 } as { readonly k: number }, u: 1 };",
            &[("names a read-only property", "s")],
        ),
        // One at the later of two members is of the key before it.
        (
            "const { s, u, t = id<unknown>({ [s]: 1, b: u }) } = { s: \"b\" as const, u: 1 };",
            &[(REJECTED, "s")],
        ),
    ]);
}

#[test]
fn a_literal_that_names_nothing_of_its_target_is_no_misfit() {
    // TypeScript's TS2353 of it is no rejection (D-1658), whatever else its
    // target may be; the value of a read that names nothing of it is one.
    check(&[
        (
            "const [s, t = id<{ b?: string }>({ [s]: 5 })] = id([\"zz\" as const]);",
            &[],
        ),
        (
            "const [s, t = id<{ b?: string } | number>({ [s]: 5 })] = id([\"zz\" as const]);",
            &[],
        ),
        (
            "const [s, t = id<{ c: { b?: string } }>({ c: { [s]: 5 } })] = id([\"zz\" as const]);",
            &[],
        ),
        (
            "const [s, t = ((q: { b?: string } = { [s]: 5 }): number => 1)()] = id([\"zz\" as const]);",
            &[],
        ),
        (
            "const [s, t = id<{ b?: string }>({ [s]: 5 })] = id([\"b\" as const]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = id<{ b?: string }>(s)] = id([{ zz: 5 }]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = id<{ b?: string }>({ ...s })] = id([{ zz: 5 }]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = id<{ b?: string }>({ zz: s })] = id([5]);",
            &[("Object literal may only specify known properties", "zz")],
        ),
    ]);
}

#[test]
fn a_key_that_may_hide_a_misfit_is_rejected() {
    const UNNAMED: &str = "names a property its target does not declare";
    // TypeScript's TS2353 of a literal says nothing of the other values of the
    // argument, which are of another type here, by the profile's strict
    // relation (O-20) or by a type the relation is the first to resolve.
    const TYPES: &str = "interface E { b?: string; e?: string | number }
interface Q { c: { b?: string }; d: { e: string | number } }
function rest<T>(x: T, ...q: E[]): E[] { return q; }
interface P1 { zz: number }
interface P2 { zz: number }
interface Lazy<T> { e: T extends { b?: string } ? string : number }
interface L { c: { b?: string }; d: { e: string } }
const p1: Lazy<P1> = { e: 1 };
const p2: Lazy<P2> = p1;
";
    let source = "{ k: \"zz\" as const, s: { e: 1 } }";
    for (default, given, expected) in [
        (
            "id<Q>({ c: { [k]: 5 }, d: s })",
            source,
            &[(UNNAMED, "k")][..],
        ),
        ("id<Q>({ d: s, c: { [k]: 5 } })", source, &[(UNNAMED, "k")]),
        (
            "((q: Q = { c: { [k]: 5 }, d: s }): number => 1)()",
            source,
            &[(UNNAMED, "k")],
        ),
        (
            "id<E[]>([{ b: \"q\", [k]: 5 }, s])",
            source,
            &[(UNNAMED, "k")],
        ),
        (
            "id<E[]>([{ b: \"q\", [k]() { return 1; } }, s])",
            source,
            &[(UNNAMED, "k")],
        ),
        (
            "id<L>({ c: { [k]: 5 }, d: s })",
            "{ k: \"zz\" as const, s: p2 }",
            &[(UNNAMED, "k"), (REJECTED, "s")],
        ),
        // With no such key, and where the value's own relation tells of it.
        ("id<Q>({ c: { b: k }, d: s })", source, &[(REJECTED, "s")]),
        (
            "rest(1, { b: \"q\", [k]: 5 }, s)",
            source,
            &[(REJECTED, "s")],
        ),
        // Nothing else is read there, or the value fits.
        ("[id<E[]>([{ b: \"q\", [k]: 5 }]).length, s.e]", source, &[]),
        ("rest(1, { b: \"q\", [k]: 5 })", source, &[]),
        (
            "id<Q>({ c: { b: \"q\", [k]: 5 }, d: { e: s.e } })",
            source,
            &[],
        ),
    ] {
        let program = format!("{TYPES}const {{ k, s, t = {default} }} = {given};");
        check(&[(&program, expected)]);
    }
}

#[test]
fn a_read_in_the_pattern_of_a_method_or_a_loop_is_checked_at_the_names_types() {
    let mut programs = Vec::new();
    for (value, expected) in [("1", None), ("\"x\"", Some((REJECTED, "s")))] {
        for program in [
            format!("class C {{ m([s, t = id<number>(s)] = id([{value}])): void {{}} }}"),
            format!("class C {{ constructor([s, t = id<number>(s)] = id([{value}])) {{}} }}"),
            format!("for (let [s, t = id<number>(s)] = id([{value}]); t < 0; ) {{ break; }}"),
        ] {
            programs.push((program, expected));
        }
    }
    for (program, expected) in &programs {
        check(&[(program, expected.as_slice())]);
    }
    // The value of a `for`-`of` has its type before the pattern.
    check(&[
        (
            "for (const [s, t = id<number>(s)] of [id([1])]) { t; }",
            &[],
        ),
        (
            "for (const [s, t = id<number>(s)] of [id([\"x\"])]) { t; }",
            &[(
                "'string' is not assignable to parameter of type 'number'",
                "s",
            )],
        ),
    ]);
}

#[test]
fn every_rule_reads_a_sound_read_at_its_names_type() {
    // The rules of the profile after the check, as of a read of the name
    // after the declaration.
    check(&[(
        "const { s, t = id(s < s) } = { s: { k: 1 } };",
        &[("'<' compares", "s < s")],
    )]);
}

/// The time to check `source`, which has `count` errors of the message `part`.
fn timed(source: &str, part: &str, count: usize) -> Duration {
    let start = Instant::now();
    let found = found(source);
    let elapsed = start.elapsed();
    let errors = found
        .iter()
        .filter(|(message, _)| message.contains(part))
        .count();
    assert_eq!(errors, count, "{:?}", found.first());
    elapsed
}

/// Holds the time of `program`, given 8 times the parts, to linear.
fn is_linear(small: usize, part: &str, program: impl Fn(usize) -> (String, usize)) {
    let time = |parts: usize| {
        let (source, count) = program(parts);
        timed(&format!("{PRELUDE}{source}"), part, count)
    };
    let few = time(small);
    let many = time(small * 8);
    assert!(
        many <= few * 24 + Duration::from_millis(200),
        "{small}: {few:?}, {}: {many:?}",
        small * 8
    );
}

#[test]
fn many_rejected_reads_beside_many_errors_are_bounded() {
    is_linear(250, REJECTED, |parts| {
        let mut source = String::new();
        for index in 0..parts {
            writeln!(source, "const e{index}: string = {index};").unwrap();
            writeln!(
                source,
                "const [s{index}, t{index} = id(num(s{index}))] = [\"x\"];"
            )
            .unwrap();
        }
        (source, parts)
    });
}

#[test]
fn many_reads_in_one_part_are_bounded() {
    is_linear(250, REJECTED, |parts| {
        let mut source = String::from("const { s, t = id<number[]>([");
        for _ in 0..parts {
            source.push_str("s, ");
        }
        source.push_str("]) } = { s: \"x\" };\n");
        (source, parts)
    });
    is_linear(100, REJECTED, |parts| {
        let source = format!(
            "const {{ s, t = id<string>({}s) }} = {{ s: 1 }};\n",
            "s ? s : ".repeat(parts)
        );
        (source, 1)
    });
}

#[test]
fn many_keys_of_one_pattern_are_bounded() {
    is_linear(50, REJECTED, |parts| {
        let mut source = String::from(
            "function f(o: { [k: string]: number }): number {\n  const { s, t = (() => { const { ",
        );
        for index in 0..parts {
            write!(source, "[s]: v{index}, ").unwrap();
        }
        source.push_str("...rest } = o; return 1; })() } = { s: \"b\" };\n  return t;\n}\n");
        (source, 0)
    });
}

#[test]
fn many_functions_of_a_default_are_bounded() {
    is_linear(40, ANY, |parts| {
        let source = format!(
            "const {{ s, t = [1].map({}s + s) }} = {{ s: 1 }};\n",
            "() => ".repeat(parts)
        );
        (source, 0)
    });
}

#[test]
fn many_keys_beside_a_rest_element_are_bounded() {
    is_linear(150, REJECTED, |parts| {
        let mut source = String::from("function f(): number {\n  const { s, ");
        for index in 0..parts {
            write!(source, "k{index}, [s]: v{index}, ").unwrap();
        }
        source.push_str(
            "...rest } = id({ s: \"a\" } as { [k: string]: string });\n  return Object.keys(rest).length;\n}\n",
        );
        (source, 0)
    });
}

#[test]
fn a_value_is_held_at_its_place_as_the_profile_holds_any_other() {
    // The rows of the strict relations (O-20, O-21, O-22, O-30, O-31),
    // whose sites wait for the end of a file's check.
    check(&[
        (
            "const [s, t = new Map<string, { v: string | number }>([[\"a\", s]])] = id([{ v: 1 }]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = new Map<string, { v: string | number }>([[\"a\", s]])] = id([{ v: 1 as string | number }]);",
            &[],
        ),
        (
            "const [s, t = id<{ v: string | number }[]>([{ v: s }])] = id([1]);",
            &[],
        ),
        (
            "const os: (string | number)[][] = [[]];\nconst [s, t = id<unknown>(([os[0]] = [s]))] = id([[1]]);",
            &[(REJECTED, "s")],
        ),
        (
            "function add(xs: (string | number)[]): number { return xs.push(\"q\"); }\nconst [s, t = id(add(s))] = id([[1]]);",
            &[(REJECTED, "s")],
        ),
        (
            "function add(xs: (string | number)[]): number { return xs.push(\"q\"); }\nconst [s, t = id(add([s]))] = id([1]);",
            &[],
        ),
        (
            "function set(x: { a: number }): number { x.a = 2; return 1; }\nconst [s, t = id(set(s))] = id([{ a: 1 } as { readonly a: number }]);",
            &[(REJECTED, "s")],
        ),
        (
            "enum E { A = 1, B = 2 }\nconst [s, t = id<E[]>([s])] = id([7]);",
            &[(REJECTED, "s")],
        ),
        (
            "enum E { A = 1, B = 2 }\nconst [s, t = id<E[]>([s])] = id([E.A]);",
            &[],
        ),
        (
            "class A { x = 1; }\nclass B { x = 2; }\nconst [s, t = id<A[]>([s])] = id([new B()]);",
            &[(REJECTED, "s")],
        ),
        (
            "class A { x = 1; }\nconst [s, t = id<A[]>([s])] = id([new A()]);",
            &[],
        ),
        // A literal just written that no member of a union takes.
        (
            "function f(o: { a: number } | { b: string }): number { return 1; }\nconst [s, t = id(f({ b: \"x\", [s]: \"y\" }))] = id([\"a\" as const]);",
            &[(REJECTED, "s")],
        ),
        // A property no member names, which is no value of another type.
        (
            "function f(o: { k: \"a\"; a?: number } | { k: \"b\"; b: number }): number { return 1; }\nconst [s, t = id(f({ k: s, b: 2 }))] = id([\"a\" as const]);",
            &[],
        ),
    ]);
}

#[test]
fn a_loose_comparison_of_unlike_types_is_rejected() {
    // Row `loose-eq-as-strict`: `==` runs as `===`, and JavaScript finds
    // `1 == "1"`.
    check(&[
        (
            "const [s, t = id(s == \"1\")] = id([1]);",
            &[(REJECTED, "s")],
        ),
        (
            "const [s, t = id<number>(s != \"1\" ? 1 : 2)] = id([1]);",
            &[(REJECTED, "s")],
        ),
        ("const [s, t = id(s == 1)] = id([1]);", &[]),
        ("const [s, t = id(s !== \"1\")] = id([1]);", &[]),
        (
            "const [s, t = id([s].length === 1 || s === \"1\")] = id([1]);",
            &[],
        ),
    ]);
}

#[test]
fn a_default_of_a_declaration_of_a_written_type_is_of_that_type() {
    check(&[
        (
            "const { s, t = ((q: number = s): number => q)() } = { s: 3 };",
            &[],
        ),
        (
            "const { s, t = ((q: number = s): number => q)() } = { s: \"3\" };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = (function (q: number[] = [s]) { return q; })() } = { s: 3 };",
            &[],
        ),
        ("const { s, t = (q: number = s) => q } = { s: 3 };", &[]),
    ]);
}

#[test]
fn a_name_in_the_type_of_a_satisfies_gives_no_value() {
    check(&[
        ("const { s, t = 5 satisfies typeof s } = { s: 1 };", &[]),
        (
            "const [s, t = id<unknown>({ k: [5] } satisfies { k: (typeof s)[] })] = id([1]);",
            &[],
        ),
        (
            "const [s, t = id<unknown>(\"x\" satisfies typeof s)] = id([1]);",
            &[(REJECTED, "s")],
        ),
        // TypeScript keeps the type a cast is written of.
        ("const [s, t = id(5 as typeof s)] = id([1]);", &[(ANY, "s")]),
    ]);
}

#[test]
fn an_error_typescript_gives_once_for_a_name_is_met_again() {
    // TS2339 of a name the check met before, in a call beside the literal
    // whose member the default reads.
    check(&[
        (
            "const { s, t = { a: id<number>(s.g = 4) }.a } = { s: \"x\" };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = { a: id<number>(s.g = 4) }.a } = { s: [1, 2] };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = { a: id<number>(s.g = 4) }.a } = { s: [1, 2] as [number, number] };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = [1, num(s.g)].length } = { s: { k: 1 } };",
            &[(REJECTED, "s")],
        ),
        (
            "const { s, t = [1, num(s.k)].length } = { s: { k: 1 } };",
            &[],
        ),
    ]);
}

#[test]
fn a_write_of_the_constant_is_rejected_for_it() {
    for write in ["(s = 5)", "s++"] {
        let source = format!(
            "{PRELUDE}const {{ s, t = id<number>({write}) }} = {{ s: 1 }};\nfunction main(): void {{}}\n"
        );
        let found = found(&source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].0.ends_with("the default writes it, a constant"),
            "{found:?}"
        );
    }
}

#[test]
fn a_flow_past_typescripts_limit_is_that_functions_alone() {
    let deep = |levels: usize| {
        format!(
            "function f(): number {{ const {{ s, t = id<number>({}s) }} = {{ s: 1 }}; return t; }}\n",
            "s ? s : ".repeat(levels)
        )
    };
    let other = "function h(p0: { k: string | null }): number { const { p, q = id<string>(p.k ?? \"a\"), r = id<number>(p.k ?? 1) } = { p: p0 }; return r; }\n";
    let of = |levels: usize| {
        let source = format!(
            "{PRELUDE}{}{other}function main(): void {{}}\n",
            deep(levels)
        );
        found(&source)
    };
    let few = of(5);
    assert_eq!(few.len(), 1, "{few:?}");
    assert_eq!(few[0].1, "p");
    let many = of(2_500);
    assert_eq!(many.len(), 2, "{many:?}");
    assert!(
        many[0]
            .0
            .ends_with("too large for TypeScript to analyze at its type"),
        "{many:?}"
    );
    assert_eq!(many[1], few[0]);
}
