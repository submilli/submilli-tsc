//! What the targets of a pattern take (PRF-117, D-1342, I-2004), and which
//! values of one type a union drops (D-1343, I-2008), under rows
//! `writable-member-invariance` (O-21) and `array-invariance` (O-20). A
//! refused program throws in JavaScript, by a value that two places hold; an
//! accepted one gives what TypeScript says.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const ARRAY_INVARIANCE: &str = "array-invariance";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";

/// A value that the variable `s` holds.
const HELD: &str = "(s = { v: \"a\" })";

/// The diagnostics of `source`, the pin's where `pin`, else the product's.
fn checked(source: &str, pin: bool) -> Vec<Diagnostic> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    if pin {
        return submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    }
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error")
}

/// Asserts that `program` has the errors `errors`, each the text it is at and
/// its row, in `submilli` mode, and no diagnostic in `pin` mode.
fn checks_to(program: &str, errors: &[(&str, &str)]) {
    let pin = checked(program, true);
    assert!(pin.is_empty(), "pin: {program}\n{pin:#?}");
    let found = checked(program, false);
    let seen: Vec<_> = found
        .iter()
        .map(|error| {
            let start = usize::try_from(error.span.start).unwrap();
            let end = usize::try_from(error.span.end).unwrap();
            (&program[start..end], error.rule.unwrap_or_default())
        })
        .collect();
    assert_eq!(seen, errors, "{program}\n{found:#?}");
}

/// `statements` in a function, among variables of a `string` member (`s`, `t`
/// and `y`) and of a nullable one (`w`, `x` and `z`).
fn among_places(statements: &str) -> String {
    format!(
        "type N = {{ v: string }};\ntype V = {{ v: string | null }};\nexport function f(c: boolean, k: string) {{\n  let s: N = {{ v: \"s\" }}; let t: N[] = []; let y: N = s;\n  let w: V = {{ v: \"w\" }}; let x: V = w; let z: V = w; let n = 0;\n  {statements}\n  return {{ s, t, y, w, x, z, n, k, c }};\n}}\n"
    )
}

/// I-2004: a target of a pattern takes what an assignment beside it holds.
#[test]
fn a_target_of_a_pattern_takes_a_value_that_an_assignment_holds() {
    for (pattern, value) in [
        ("[x]", format!("[{HELD}]")),
        ("{ a: x }", format!("{{ a: {HELD} }}")),
        ("{ a: x }", format!("{{ [\"a\"]: {HELD} }}")),
        ("{ [\"a\"]: x }", format!("{{ a: {HELD} }}")),
        // Nested, with a default at each level.
        ("[[x]]", format!("[[{HELD}]]")),
        ("{ a: [x] }", format!("{{ a: [{HELD}] }}")),
        ("[x = { v: null }]", format!("[{HELD}]")),
        ("[[x] = [w]]", format!("[[{HELD}]]")),
        // A rest's own pattern, and what follows a spread.
        ("[z, ...[x]]", format!("[{{ v: \"b\" }}, {HELD}]")),
        ("[x]", format!("[...[{HELD}]]")),
        ("{ a: x }", format!("{{ ...{{ a: {HELD} }} }}")),
        // The ways out of the value.
        ("[x]", format!("c ? [{HELD}] : [{{ v: \"b\" }}]")),
        ("[x]", format!("(n++, [{HELD}])")),
        ("[x]", format!("[c ? {HELD} : {{ v: \"b\" }}]")),
        ("[x]", format!("[{HELD}] as const")),
        // What holds the array of it, or a variable that TypeScript types by
        // its assignment.
        ("[x]", "(t = [{ v: \"b\" }])".to_owned()),
        ("[x]", "[(y = s = { v: \"b\" })]".to_owned()),
    ] {
        checks_to(
            &among_places(&format!("({pattern} = {value});")),
            &[("x", WRITABLE_MEMBER_INVARIANCE)],
        );
        checks_to(
            &among_places(&format!("for ({pattern} of [{value}]) {{ n++; }}")),
            &[("x", WRITABLE_MEMBER_INVARIANCE)],
        );
    }
    for (statements, at, row) in [
        (
            "for (x of [{ v: \"b\" }, (s = { v: \"a\" })]) { n++; }",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "let e; e = { v: \"a\" }; [x] = [e]; e;",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // The default of a pattern within.
        (
            "[[x] = [(s = { v: \"a\" })]] = c ? [] : [[w]];",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // A member as the target; a literal around the assignment.
        (
            "const o = { x: w }; [o.x] = [(s = { v: \"a\" })]; o;",
            "o.x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "let q: { o: V } = { o: w }; [q] = [{ o: (s = { v: \"a\" }) }]; q;",
            "q",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "let a: number[] = []; let b: (number | string)[] = []; [b] = [(a = [1])]; a; b;",
            "b",
            ARRAY_INVARIANCE,
        ),
        // What a spread copies of an assignment's value holds its objects.
        (
            "let q = { o: s }; let r: { o: V } = { o: w }; [r] = [{ ...(q = { o: { v: \"a\" } }) }]; q; r;",
            "r",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "let r: V[] = []; [r] = [[...(t = [{ v: \"a\" }])]]; r;",
            "r",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "[z, x] = [...[{ v: \"b\" }, (s = { v: \"a\" })]];",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "[x satisfies V] = [s];",
            "satisfies",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // A spread that may give the member.
        (
            "({ a: x } = { a: { v: \"b\" }, ...(c ? { a: (s = { v: \"a\" }) } : {}) });",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
    ] {
        checks_to(&among_places(statements), &[(at, row)]);
    }
}

/// A target whose value nothing else holds, or that holds it at its own type,
/// takes it as before, beside one that does not.
#[test]
fn a_target_of_a_pattern_takes_a_value_that_is_its_own() {
    for statements in [
        "[x] = [{ v: \"a\" }];",
        "[y, x] = [(s = { v: \"a\" }), { v: \"b\" }];",
        "({ x, y } = { x: { v: \"a\" }, y: (s = { v: \"b\" }) });",
        "[y, ...[x]] = [(s = { v: \"a\" }), { v: \"b\" }];",
        "[y, x] = c ? [(s = { v: \"a\" }), { v: \"b\" }] : [s, { v: \"d\" }];",
        "for ([y, x] of [[(s = { v: \"a\" }), { v: \"b\" }]]) { n++; }",
        "for (x of [{ v: \"a\" }, { v: \"b\" }]) { n++; }",
        // Both hold it at one type, or the target only reads it.
        "[x] = [(w = { v: \"a\" })];",
        "let r: { readonly v: string | null } = w; [r] = [(s = { v: \"a\" })]; r;",
        "let a: number[] = []; let b: readonly (number | string)[] = []; [b] = [(a = [1])]; a; b;",
        // A copy.
        "let u: string | number = 0; [u] = [(k = \"a\")]; u;",
        "[x] = [{ v: (s = { v: \"a\" }).v }];",
        "x = { v: (s = { v: \"a\" }).v };",
        "let q = { o: s }; x = { v: (q = { o: { v: \"a\" } }).o.v }; q;",
        // A default is no part of the value, nor the value one of it.
        "({ a: x = { v: \"d\" }, b: y } = { a: (w = { v: \"a\" }), b: s });",
        "[x = { v: \"d\" }] = [{ v: (s = { v: \"a\" }).v }];",
        "for ([x = { v: null }] of [[{ v: \"b\" }]]) { n++; }",
        "for ({ a: x = { v: null } } of [{ a: { v: \"b\" } }]) { n++; }",
        "let b: (number | string)[] = []; [b = [1]] = [[2]]; ({ b = [1] } = { b: [3] }); b;",
        // A key of one name.
        "const K = \"k\"; ({ [K]: x, y } = { [K]: { v: \"a\" }, y: (s = { v: \"b\" }) });",
        "[w, x] = [x, w];",
        // A primitive of a variable that TypeScript types by its assignment, and
        // of an assignment past an operator.
        "let v; v = \"a\"; [x] = [{ v }];",
        "let m; m = \"a\"; if (c) { m = \"b\"; } ({ a: x } = { a: { v: m } });",
        "const parts = []; parts.push(\"a\"); ({ x, n } = { x: { v: parts[0]! }, n: 3 });",
        "[x] = [{ v: (k = \"a\") || null }];",
        "[x] = [{ v: (k = \"a\")! }];",
        // A spread copies; what is written after it is the member's value.
        "[x] = [{ ...(s = { v: \"a\" }) }];",
        "let e; e = { v: \"a\" }; [x] = [{ ...e }]; e;",
        "let a = [1]; let b: (number | string)[] = []; [b] = [[...(a = [3])]]; a; b;",
        "let q = { o: s }; let r: { o: V } = { o: w }; [r] = [{ ...(q = { o: s }), o: { v: \"b\" } }]; q; r;",
        // The left operand of an `&&` gives no object.
        "[x] = [(s = { v: \"a\" }) && { v: \"b\" }];",
        // A known element of a spread literal.
        "[x, y] = [...[{ v: \"a\" }, (s = { v: \"b\" })]];",
        // One past a spread of a known length: a tuple's, a call's, a literal's
        // in a literal, and one of two ways of the same length.
        "const one: [V] = [{ v: \"o\" }]; [x, y] = [...one, (s = { v: \"a\" })];",
        "const one: [V] = [{ v: \"o\" }]; [x, ...[y]] = [...one, (s = { v: \"a\" })];",
        "const one: [V] = [{ v: \"o\" }]; [[x, y]] = [[...one, (s = { v: \"a\" })]];",
        "const one: [number] = [1]; [n, x, y] = [...one, { v: \"k\" }, (s = { v: \"a\" })];",
        "const one: [number] = [1]; [n, y, x] = [...one, (s = { v: \"a\" }), { v: \"k\" }];",
        "const one = [1, 2] as const; [n, , x, y] = [...one, { v: \"k\" }, (s = { v: \"a\" })];",
        "const one = (): [V] => [{ v: \"o\" }]; [x, y] = [...one(), (s = { v: \"a\" })];",
        "[x, y] = [...([{ v: \"p\" }] as const), (s = { v: \"a\" })];",
        "[x, y] = [...[{ v: \"p\" }, ...[(s = { v: \"a\" })]]];",
        "[x, y] = [...[...[{ v: \"p\" }], (s = { v: \"a\" })]];",
        "[x, y] = [...(c ? [{ v: \"k\" }, (s = { v: \"a\" })] : [{ v: \"l\" }, (s = { v: \"b\" })])];",
        // One whose type names `null` too, which a spread does not pass.
        "const one: [V] = [{ v: \"o\" }]; const g = (a: [V] | null) => { [x, y] = [...(a ?? one), (s = { v: \"a\" })]; }; g(null);",
        "const g = (a: [V] | null) => { [x, y] = [...a!, (s = { v: \"a\" })]; }; g([w]);",
        // One that a spread of no known length surely gives.
        "const one: [V, V?] = [w]; let u: N | V | undefined; [x, u] = [...one, (s = { v: \"a\" })]; u;",
        "const g = (a: [V] | [V, V]) => { [x] = [...a, (s = { v: \"a\" })]; }; g([w]);",
        // An element by its index, and an array's length.
        "({ 0: x, 1: y } = [{ v: \"k\" }, (s = { v: \"a\" })]);",
        "({ \"1\": x } = [(s = { v: \"a\" }), { v: \"k\" }]);",
        "({ length: n, 0: x } = [{ v: \"k\" }, (s = { v: \"a\" })]);",
        // A part of a default beside the outer value's.
        "[[x] = [c ? w : (z = w)]] = [[{ v: \"a\" }]];",
        "({ a: { b: x } = { b: c ? w : (z = w) } } = { a: { b: { v: \"a\" } } });",
        // An object held at its own type, in a literal of a wider member.
        "let r: { o: N; v: string | null } = { o: s, v: null }; [r] = [{ o: c ? (s = { v: \"a\" }) : s, v: \"b\" }]; r;",
    ] {
        checks_to(&among_places(statements), &[]);
    }
    // What a member of an object type is of an assignment's value is held there.
    checks_to(
        &among_places("let q = { o: s }; x = (q = { o: { v: \"a\" } }).o; q;"),
        &[("x", WRITABLE_MEMBER_INVARIANCE)],
    );
}

/// I-2004: a value past a spread, and one taken by its index, is found where it
/// may be the target's.
#[test]
fn a_target_past_a_spread_takes_a_value_that_an_assignment_holds() {
    for (statements, at, rule) in [
        // One past a spread, of a known length and of any.
        (
            "const one: [V] = [{ v: \"o\" }]; [z, x] = [...one, (s = { v: \"a\" })];",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const one: [number] = [1]; [n, x, z] = [...one, (s = { v: \"a\" }), { v: \"k\" }];",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "[z, x] = [...[{ v: \"p\" }, ...[(s = { v: \"a\" })]]];",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const one: [V] = [{ v: \"o\" }]; let q: [V, V]; [q] = [[...one, (s = { v: \"a\" })]]; q;",
            "q",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const one: [V] = [{ v: \"o\" }]; const g = (a: [V] | null) => { [z, x] = [...(a ?? one), (s = { v: \"a\" })]; }; g(null);",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // One of a tuple that may be shorter, of two lengths, and of a string.
        (
            "const one: [V, V?] = [w]; let u: V | undefined; [z, u] = [...one, (s = { v: \"a\" }), { v: \"k\" }]; u;",
            "u",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const g = (a: [V] | [V, V]) => { [z, x] = [...a, (s = { v: \"a\" }), { v: \"k\" }]; }; g([w]);",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "let q: string | V = \"\"; for ([q] of [[...(k && [{ v: \"b\" }]), (s = { v: \"a\" })]]) { n++; } q;",
            "q",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // An element by its index.
        (
            "({ 1: x } = [{ v: \"k\" }, (s = { v: \"a\" })]);",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
    ] {
        checks_to(&among_places(statements), &[(at, rule)]);
    }
}

/// A target is followed to each of many values; past the bound, it is told by
/// the part's type in the value that the pattern takes apart, held elsewhere.
#[test]
fn a_target_of_many_values_is_told_by_each_or_by_the_whole() {
    const FRESH: &str = "{ v: \"b\" }";
    let elements = |count: usize, last: &str| {
        let values = format!("{FRESH}, ").repeat(count);
        among_places(&format!("for (x of [{values}{last}]) {{ n++; }}"))
    };
    let rows = |count: usize, last: &str| {
        let values = format!("[{FRESH}, {FRESH}], ").repeat(count);
        among_places(&format!(
            "for ([x, y] of [{values}[{last}, (s = {{ v: \"c\" }})]]) {{ n++; }}"
        ))
    };
    let members = |count: usize, last: &str| {
        let values = format!("{{ a: {FRESH} }}, ").repeat(count);
        among_places(&format!(
            "for ({{ a: x }} of [{values}{{ a: {last} }}]) {{ n++; }}"
        ))
    };
    let ways = |count: usize, last: &str| {
        let ways = format!("c ? [{FRESH}, s] : ").repeat(count);
        among_places(&format!("[x, y] = {ways}[{last}, (s = {{ v: \"c\" }})];"))
    };
    let held = HELD.to_owned();
    for count in [2, 40, 300] {
        for form in [&elements as &dyn Fn(usize, &str) -> String, &rows, &members] {
            checks_to(&form(count, &held), &[("x", WRITABLE_MEMBER_INVARIANCE)]);
            checks_to(&form(count, FRESH), &[]);
        }
    }
    for count in [2, 40] {
        checks_to(&ways(count, &held), &[("x", WRITABLE_MEMBER_INVARIANCE)]);
        checks_to(&ways(count, FRESH), &[]);
    }
    // More values that an assignment holds than are followed.
    for count in [40, 300] {
        let ways = |last: &str| {
            let ways = "c ? [(z = w), s] : ".repeat(count);
            among_places(&format!("[x, y] = {ways}[{last}, s];"))
        };
        checks_to(&ways(FRESH), &[]);
        checks_to(&ways("(z = w)"), &[]);
        let program = ways(&held);
        assert!(checked(&program, true).is_empty(), "{program}");
        let found = checked(&program, false);
        assert!(!found.is_empty(), "{program}");
        for error in found {
            assert_eq!(error.rule, Some(WRITABLE_MEMBER_INVARIANCE), "{program}");
        }
    }
}

/// A `bigint` key of a pattern or of its value is TypeScript's error alone, and
/// one of a spread literal too.
#[test]
fn a_bigint_key_is_typescripts_error() {
    for statements in [
        "({ 1n: x } = { 1n: s });",
        "({ 1n: x } = w);",
        "for ({ 1n: n } of [{ a: 1 }]) {}",
        "({ a: k } = { a: \"q\", 1n: 1 });",
        "({ a: x } = { a: w, 1n() {} });",
        "x = { v: \"a\", ...{ 1n: 2 } };",
    ] {
        let program = among_places(statements);
        let codes = |pin: bool| -> Vec<String> {
            let found = checked(&program, pin);
            found.iter().map(|error| error.code.to_string()).collect()
        };
        assert!(!codes(true).is_empty(), "{program}");
        for code in codes(true) {
            assert!(
                codes(false).contains(&code),
                "{program}\n{:?}",
                codes(false)
            );
        }
    }
}

/// I-2008: the fresh value that a call makes by an object literal vouches for no
/// other value of the literal's type.
#[test]
fn what_makes_a_literal_vouches_for_no_other_value_of_its_type() {
    const MADE: &str = "type P = { v: string | null };\nconst mk = () => ({ v: \"b\" });\nconst o = mk();\nconst p: P = { v: null };\nconst c = o.v === \"b\";\nc;\n";
    for held in [
        "export const r = [mk(), o, p];",
        "export const r = [o, mk(), p];",
        "export const r = c ? mk() : c ? o : p;",
        "export function h(n: number) { if (n > 1) return mk(); if (n > 0) return o; return p; }",
        "export const h = (n: number) => { if (n > 1) return mk(); if (n > 0) return o; return p; };",
        "const xs = []; xs.push(mk()); xs.push(o); xs.push(p); export const r = xs;",
        "export const r = [mk(), ...[o], p];",
        // The literal is written in the function, and is none of its returns.
        "const kept: { v: string }[] = [];\nexport function h(n: number) { const m = () => ({ v: \"b\" }); const o = m(); kept.push(o); if (n > 1) return m(); if (n > 0) return o; return p; }",
    ] {
        checks_to(
            &format!("{MADE}{held}\np;\n"),
            &[(
                if held.contains("...[o]") {
                    "...[o]"
                } else {
                    "o"
                },
                WRITABLE_MEMBER_INVARIANCE,
            )],
        );
    }
    for made in [
        "export const r = [mk(), mk(), p];",
        "export const r = [{ v: \"a\" }, ({ v: \"b\" }), p];",
        "export const r = [mk(), o];",
        "export function h(n: number) { if (n > 1) return mk(); if (n > 0) return mk(); return p; }",
        "export function h(n: number) { const m = () => ({ v: \"b\" }); if (n > 1) return m(); if (n > 0) return m(); return p; }",
        "const xs = []; xs.push({ v: \"a\" }); xs.push({ v: \"b\" }); xs.push(p); export const r = xs;",
        // What a call gives is taken for made there (I-1862).
        "export const r = [...[\"1\"].map((q) => ({ v: q })), p];",
        "export const r = [p, ...[\"1\"].map((q) => ({ v: q })).filter((q) => q.v)];",
        "export const r = [\"1\"].map((q) => ({ v: q })).find((q) => q.v) ?? p;",
        "export const r = [mk(), ...[\"1\"].map(mk), ...[mk()], ...(c ? [mk()] : []), p];",
        "let s = o; export const r = [((s = mk()) && { v: \"l\" }), p]; s;",
    ] {
        checks_to(&format!("{MADE}{made}\np;\n"), &[]);
    }
}

/// The text that `part` gives of each number below `count`, with `between`.
fn each(count: usize, between: &str, part: impl Fn(usize) -> String) -> String {
    (0..count).map(part).collect::<Vec<_>>().join(between)
}

/// A pattern is followed once a target, and a value once: many targets, many
/// ways, many elements past a spread, patterns within patterns, and many
/// literals beside many unions.
#[test]
fn many_targets_and_many_values_are_told_in_linear_time() {
    let elements = |count: usize| {
        let targets = each(count, ", ", |_| "y".to_owned());
        let values = each(count, ", ", |_| HELD.to_owned());
        among_places(&format!("[{targets}] = [{values}];"))
    };
    let members = |count: usize| {
        let targets = each(count, ", ", |at| format!("m{at}: y"));
        let values = each(count, ", ", |at| format!("m{}: {HELD}", count - at - 1));
        among_places(&format!("({{ {targets} }} = {{ {values} }});"))
    };
    let past_a_spread = |count: usize| {
        let targets = each(count, ", ", |_| "y".to_owned());
        let values = each(count, ", ", |_| HELD.to_owned());
        among_places(&format!(
            "const one: [N] = [s]; [y, {targets}] = [...one, {values}];"
        ))
    };
    let spreads = |count: usize| {
        let targets = each(count, ", ", |at| format!("m{at}: y"));
        let named = each(count, ", ", |at| format!("m{at}: {HELD}"));
        let open = each(count / 10, ", ", |at| {
            format!("...(c ? {{ m{at}: {HELD} }} : {{}})")
        });
        among_places(&format!("({{ {targets} }} = {{ {named}, {open} }});"))
    };
    let ways = |count: usize| {
        let targets = each(count, ", ", |_| "y".to_owned());
        let values = each(count, ", ", |_| HELD.to_owned());
        let ways = "c ? ps : ".repeat(count / 10);
        among_places(&format!(
            "const ps: N[] = [s]; [{targets}] = {ways}[{values}];"
        ))
    };
    let loops = |count: usize| {
        let values = each(count, ", ", |_| HELD.to_owned());
        among_places(&format!("for (y of [{values}]) {{ n++; }}"))
    };
    let unions = |count: usize| {
        let literals = each(count, " ", |at| format!("xs.push({{ v: \"{at}\" }});"));
        let either = each(count, " ", |_| "xs.push(c ? { v: \"a\" } : w);".to_owned());
        among_places(&format!(
            "const xs = []; {literals} {either} const r = xs; r;"
        ))
    };
    let forms: [(&str, &(dyn Fn(usize) -> String + Sync)); 7] = [
        ("elements", &elements),
        ("members", &members),
        ("past a spread", &past_a_spread),
        ("spreads", &spreads),
        ("ways", &ways),
        ("loops", &loops),
        ("unions", &unions),
    ];
    for (name, form) in forms {
        costs_little_more_than_values_held_by_none(name, &form(500));
    }
}

/// Asserts that the check of `source`, which has no error, takes a small
/// multiple of the time that it takes with no assignment in the pattern's
/// value: the check of a wide pattern grows by a square with neither (I-555).
fn costs_little_more_than_values_held_by_none(name: &str, source: &str) {
    let time = |source: &str| {
        let started = Instant::now();
        assert!(checked(source, false).is_empty(), "{name}");
        started.elapsed()
    };
    let plain = time(&source.replace(HELD, "{ v: \"a\" }"));
    let held = time(source);
    eprintln!("{name}: {plain:?} held by none, {held:?}");
    assert!(
        held < plain * 3 + Duration::from_millis(500),
        "{name}: {plain:?} held by none, {held:?}"
    );
}

/// Patterns within patterns are followed once each.
#[test]
fn patterns_within_patterns_are_told_in_linear_time() {
    let program = |depth: usize| {
        let targets = "[y, ".repeat(depth);
        let values = format!("[{HELD}, ").repeat(depth);
        let ends = "]".repeat(depth);
        among_places(&format!("{targets}y{ends} = {values}s{ends};").repeat(10))
    };
    costs_little_more_than_values_held_by_none("nested", &program(100));
}
