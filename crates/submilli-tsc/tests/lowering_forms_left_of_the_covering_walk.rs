//! What a program with an error refuses is what it refuses once fixed: the
//! forms INT-109 to INT-116 left (INT-117; I-543, I-553, I-2307).
//!
//! A case is a body and the places the lowering refuses (`beside_an_error`).

mod beside_an_error;
mod common;

use std::fmt::Write as _;
use std::time::Duration;

use beside_an_error::{as_fixed, decided_within, program, refused};

#[test]
fn a_narrowing_through_a_finally_is_told_as_once_fixed() {
    // What a `try` proves stays past its `finally`, whichever way it is left.
    as_fixed(&[
        (
            "function isK(u: unknown): asserts u is keyof «Nope¦{ a: 1 }» { } function g(u: unknown) { try { isK(u); } finally { } const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { try { if (!isK(u)) { throw 1; } } finally {} const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { try { if (!isK(u)) { return; } } finally { const o = [u]; } const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { try { if (!isK(u)) { return; } } finally { f2(); } const o = [u]; } function f2() {}",
            &[],
        ),
    ]);
}

#[test]
fn a_condition_that_a_call_asserts_is_told_as_once_fixed() {
    // The predicate stands in the condition of the prelude's `assert`, or of a
    // function that asserts one, alone or beside another test (PRF-134).
    as_fixed(&[
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { assert(isK(u)); const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function chk(c: boolean): asserts c { if (!c) throw new Error('no'); } function g(u: unknown) { chk(isK(u)); const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { assert(typeof u === 'string' || isK(u)); const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function chk(c: boolean): asserts c { if (!c) throw new Error('no'); } function g(u: unknown) { chk(typeof u === 'string' || isK(u)); const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { assert(!isK(u)); const o = [u, $Y]; }",
            &["$Y"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function chk(c: boolean): asserts c { if (!c) throw new Error('no'); } function g(u: unknown) { chk(isK(u)); const o = [u, $Y]; const p = [u]; }",
            &["[u, $Y]"],
        ),
    ]);
}

#[test]
fn a_predicate_called_as_a_member_or_of_an_element_guards_its_argument() {
    // A predicate of a member, a parameter or a name, one of an element or of a
    // member by its key, and an assertion.
    as_fixed(&[
        (
            "function isK(u: unknown): asserts u is keyof «Nope¦{ a: 1 }» { } isK([$Y]); isK($Y);",
            &["$Y", "[$Y]"],
        ),
        (
            "function g(k: (u: unknown) => u is keyof «Nope¦{ a: 1 }», u: unknown) { if (k(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "type P = (u: unknown) => u is keyof «Nope¦{ a: 1 }»; function g(k: P, u: unknown) { if (k(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "const k = (u: unknown): u is keyof «Nope¦{ a: 1 }» => true; function g(u: unknown) { if (k(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "interface K { isK: (u: unknown) => u is keyof «Nope¦{ a: 1 }»; } function g(k: K, u: unknown) { if (k.isK(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: unknown[]) { if (isK(o[0])) { const w = [o[0]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: unknown[]) { if (isK(o[0])) { const w = [o[\"0\"]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: [unknown]) { if (isK(o[0])) { const w = [o[\"0\"]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: { a: unknown }) { if (isK(o.a)) { const w = [o[\"a\"]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: { a: unknown }) { if (isK(o[\"a\"])) { const w = [o[\"a\"]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): asserts u is keyof «Nope¦{ a: 1 }» { } function g(u: unknown) { if (typeof u !== 'string') { isK(u); } const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: { p: unknown[] }) { if (isK(o.p[0])) { const w = [o.p[0]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: { a: unknown }) { if (typeof o.a === 'string' || isK(o.a)) { const w = [o[\"a\"]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { const r = { f: isK }; if (r.f(u) === true) { const o = [u]; } if (r.f(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: unknown[], p: unknown[]) { if (isK(o[0]) && isK(p[1])) { const w = [o[0]]; const x = [p[0]]; const y = [p[1]]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): asserts u is keyof «Nope¦{ a: 1 }» { } function g(u: unknown) { isK(u); const o = [u, $Y]; }",
            &["[u, $Y]"],
        ),
        (
            "class K { isK(): this is «Nope¦K» { return true; } } function g(k: K) { if (k.isK()) { const o = [k, $Y]; const p = [k]; } }",
            &["[k, $Y]"],
        ),
        (
            "interface K { isK(u: unknown): u is keyof «Nope¦{ a: 1 }»; } function g(k: K, u: unknown) { if (k.isK(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "class K { isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } } function g(k: K, u: unknown) { if (k.isK(u)) { const o = [u]; } }",
            &[],
        ),
    ]);
}

#[test]
fn a_covered_predicates_call_refuses_its_own_argument() {
    // A call of a covered predicate stops at its callee, and its argument is
    // refused where the fixed program refuses it.
    as_fixed(&[
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { isK(u); } }",
            &["u"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } isK([$Y]); isK($Y); const o = [isK($Y)]; if (isK(1)) { const o = [$Y]; }",
            &["$Y", "$Y", "[$Y]", "[$Y]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } const u: unknown = 1; if (typeof u === 'symbol') { if (isK(u)) {} const o = [u]; }",
            &["u", "[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { if (isK(u)) {} const o = [u]; } }",
            &["u", "[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { const o = [u]; if (isK(u)) {} } }",
            &["u", "[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { if (isK(u)) { const o = [u]; } } }",
            &["u"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { const b = isK(u); const o = [u]; } }",
            &["u", "[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { if (!isK(u)) { return; } const o = [u]; } }",
            &["u"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { if (isK(u)) { const z = 1; } const o = { u }; } }",
            &["u", "{ u }"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'symbol') { if (isK(u)) {} } if (typeof u === 'symbol') { const o = [u]; } }",
            &["u", "[u]"],
        ),
        (
            "function isK(u: unknown, n = $Y): u is keyof «Nope¦{ a: 1 }» { return true; } isK([$Y]); ",
            &["n = $Y"],
        ),
    ]);
}

#[test]
fn a_read_is_guarded_past_two_predicates_and_a_name_of_a_test() {
    // Two predicates joined, a loop, the clauses of a switch and a name of a
    // test.
    as_fixed(&[
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { while (typeof u === 'string' || isK(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { const b = typeof u === 'string' || isK(u); if (b) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { for (;;) { if (typeof u !== 'string' && !isK(u)) { break; } const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { switch (true) { case typeof u === 'string': case isK(u): { const o = [u]; } } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown, c: boolean) { const b = c && (typeof u === 'string' || isK(u)); if (b) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function isS(u: unknown): u is symbol { return true; } function g(u: unknown) { if (isK(u) && isS(u)) { const o = [u]; } }",
            &["u is symbol"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function isS(u: unknown): u is symbol { return true; } function g(u: unknown) { if (isS(u) && isK(u)) { const o = [u]; } }",
            &["u is symbol"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { let v: unknown = u; if (typeof v === 'string' || isK(v)) { const o = [v]; } v = $Y; const o = [v]; }",
            &["$Y"],
        ),
    ]);
}

#[test]
fn a_read_is_guarded_on_each_way_to_it() {
    // A predicate on one way of a test and another narrowing on the other.
    as_fixed(&[
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return u === \"a\"; } function g(w: unknown) { if (isK(w)) { const c = w || true; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return u === \"a\"; } function g(w: unknown, b: boolean) { if (isK(w)) { if (w || b) { } } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'string' || isK(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (isK(u) || typeof u === 'string') { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'string' || isK(u)) { const q1 = { a: u }; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { const v = typeof u === 'string' || isK(u) ? u : 1; const o = [v]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return u === \"a\"; } function g(w: unknown, b: boolean) { if (isK(w)) { const c = w || b; const d = [c]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown, b: boolean) { if (typeof u === 'string' || isK(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown, x: (unknown)[]) { if (typeof u === 'string' || isK(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown, o: { a: unknown }) { if (typeof u === 'string' || isK(u)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (typeof u === 'string') { } else if (isK(u)) { } else { return; } const o = [u]; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: symbol) { if (isK(u)) {} const o = [u]; }",
            &["symbol"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if (isK(u)) { const o = [u]; const p = [$Y]; } }",
            &["[$Y]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: string | symbol) { if (isK(u)) { } else { const o = [u]; } }",
            &["string | symbol"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return u === \"a\"; } function g(w: unknown) { const c = isK(w) && (w || 1); }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { const v = isK(u) ? u : 1; const o = [v]; }",
            &[],
        ),
        (
            "function isK<T>(u: T, k: T): u is keyof «Nope¦{ a: 1 }» & T { return true; } function g(u: unknown) { if (isK(u, 1)) { const o = [u]; } }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return u === \"a\"; } function g(w: unknown) { if (isK(w) && (w || 1)) { return; } }",
            &[],
        ),
    ]);
}

#[test]
fn a_member_written_again_is_no_part_of_the_literal() {
    // A property, a method or an accessor that a later member writes again is a
    // part of the literal it is written in alone.
    as_fixed(&[
        ("const w = { ...{ a: $Y }, a: f(1) };", &["{ a: $Y }"]),
        (
            "const v = { ...{ a: $Y, b: «nope¦1» } };",
            &["{ ...{ a: $Y, b: «nope¦1» } }"],
        ),
        (
            "const w = { ...{ a: $Y, b: 1 }, a: f(1) };",
            &["{ a: $Y, b: 1 }"],
        ),
        (
            "const w = { ...{ a: $Y, b: f(1) }, a: 1 };",
            &["{ a: $Y, b: f(1) }"],
        ),
        (
            "const v = { ...{ a: $Y, b: f(1) }, a: 1 };",
            &["{ a: $Y, b: f(1) }"],
        ),
        (
            "const v = { ...{ a: $Y, b: 1 }, a: f(1) };",
            &["{ a: $Y, b: 1 }"],
        ),
        (
            "const v = { ...{ a: $Y, b: f(1) }, a: f(1) };",
            &["{ a: $Y, b: f(1) }"],
        ),
        (
            "const v = { ...{ a: $Y, b: «nope¦1» }, a: 1 };",
            &["{ a: $Y, b: «nope¦1» }"],
        ),
        (
            "const v = { ...{ a: $Y, b: «nope¦1» }, a: [1] };",
            &["{ a: $Y, b: «nope¦1» }"],
        ),
        (
            "const v = { ...{ a: $Y, b: [«nope¦1»] }, a: 1 };",
            &["{ a: $Y, b: [«nope¦1»] }"],
        ),
        (
            "const v = [...([«nope¦1», $Y] satisfies unknown[])];",
            &["[...([«nope¦1», $Y] satisfies unknown[])]"],
        ),
        (
            "const w = { get a() { return $Y; }, ...{ a: f(1) } };",
            &["get a() { return $Y; }"],
        ),
        (
            "const v = { a: { ...{ a: $Y, b: «nope¦1» }, a: 1 } };",
            &["{ a: $Y, b: «nope¦1» }"],
        ),
        ("const o = { ...({ x: f(1) } as const) };", &[]),
    ]);
}

#[test]
fn a_class_value_an_operator_gives_beside_an_error_is_refused() {
    // A class's own value that an operator or a literal gives beside a part an
    // error decides.
    as_fixed(&[
        (
            "function g(u: unknown) { const w = f(1) || u || Map; const o = [w]; const { a } = { a: f(1) || u || Map }; }",
            &[],
        ),
        (
            "function g(u: unknown) { const w = f(1) ?? u ?? Map; const o = [w]; }",
            &["Map"],
        ),
        ("const w = f ?? Map;", &["Map"]),
        ("const w = [f ?? Map];", &["Map"]),
        ("const w = f(1) || Map;", &["Map"]),
        ("const w = f(1) ?? Map;", &["Map"]),
        ("const w = (f(1), Map);", &["(f(1), Map)"]),
        ("const w = [(f ?? Map)];", &["Map"]),
        ("const w = [f(1) || Map];", &["[f(1) || Map]"]),
        ("const w = [f(1) && Map];", &["[f(1) && Map]"]),
        ("const w = [f(1) ?? Map];", &["Map"]),
        ("const w = f(1) ? Map : f(1);", &["f(1) ? Map : f(1)"]),
        ("const w = { a: f(1) || Map };", &["{ a: f(1) || Map }"]),
        ("const w = [f(1) ? Map : f(1)];", &["[f(1) ? Map : f(1)]"]),
        ("const w = { a: (f(1) || Map) };", &["{ a: (f(1) || Map) }"]),
        (
            "const g = () => [«nope¦1», Map];",
            &["() => [«nope¦1», Map]"],
        ),
        (
            "const w = [(f(1) ? Map : f(1))];",
            &["[(f(1) ? Map : f(1))]"],
        ),
        ("const w = f(1) || Map; const v = [w];", &["Map", "[w]"]),
        (
            "const w = f(1) && Map; const v = [w];",
            &["[w]", "f(1) && Map"],
        ),
        ("const h = f || Map; const w = [f || Map];", &["Map", "Map"]),
        (
            "const w = [f(1) ? Map : f(1)] as unknown;",
            &["[f(1) ? Map : f(1)]"],
        ),
        ("function g() { return f(1) ? Map : f(1); }", &["g"]),
        (
            "const w = f(1) ? Map : f(1); const v = [w];",
            &["[w]", "f(1) ? Map : f(1)"],
        ),
        (
            "let w; w = f(1) ? Map : f(1); const v = [w];",
            &["Map", "[w]"],
        ),
        (
            "const g = () => f(1) || Map; const v = [g()];",
            &["[g()]", "() => f(1) || Map"],
        ),
        (
            "function g(p = f(1) ? Map : f(1)) { return 1; }",
            &["p = f(1) ? Map : f(1)"],
        ),
        ("const w = [f(1), Map];", &["[f(1), Map]"]),
    ]);
}

#[test]
fn a_value_that_holds_a_part_of_its_own_is_refused() {
    // A `symbol` beside a part an error decides, in a literal, a `const`
    // assertion or a variable narrowed by what it is given.
    as_fixed(&[
        ("const o = [[$Y, f(1)].at(0)];", &["[[$Y, f(1)].at(0)]"]),
        ("const o = [[$Y, f(1)].pop()];", &["[[$Y, f(1)].pop()]"]),
        ("const g = () => [«nope¦1», $Y];", &["() => [«nope¦1», $Y]"]),
        ("function g([a = $Y] = [f(1)]) { return 1; }", &["a = $Y"]),
        (
            "let v: symbol | number = f(1); const o = [v];",
            &["symbol | number"],
        ),
        (
            "const v = [[$Y], f(1)]; const o = [[v].at(0)];",
            &["[[v].at(0)]", "[[$Y], f(1)]"],
        ),
        ("const n = <const>{ a: f(1) }; const o2 = [n]; ", &[]),
        (
            "const v: symbol | number = f(1); const o = [v];",
            &["symbol | number"],
        ),
        (
            "const w = [1 as «Nope¦number», $Y] as unknown[];",
            &["[1 as «Nope¦number», $Y]"],
        ),
        ("const n = { a: f(1) } as const; const o2 = [n]; ", &[]),
        (
            "enum E { A = «nope¦1», B = «zork¦1» + [1].length }",
            &["B = «zork¦1» + [1].length"],
        ),
        ("const n = [{ a: f(1) }] as const; const o2 = [n]; ", &[]),
        (
            "const c = ([a = $Y] = [f(1)]) => a; const o = [c()];",
            &["[c()]", "([a = $Y] = [f(1)]) => a"],
        ),
        ("const w = [f ?? $Y];", &["$Y"]),
        ("const w = f(1) ?? $Y;", &["$Y"]),
        ("const w = [f(1) || $Y];", &["[f(1) || $Y]"]),
        ("const w = [f(1) && $Y];", &["[f(1) && $Y]"]),
        ("const w = [f(1) ?? $Y];", &["$Y"]),
        ("const n = { a: () => f(1) } as const; n;", &[]),
        ("const o2 = [{ a: () => f(1) } as const]; ", &[]),
        ("const n = { a: f(1) } as const; const p = n;", &[]),
        ("const n = [[f(1)]] as const; const o2 = [n]; ", &[]),
        ("const n = [() => f(1)] as const; const o2 = [n]; ", &[]),
    ]);
}

#[test]
fn a_loops_pattern_is_of_each_row() {
    // A `for…of` over rows, a reference, a spread or both, of a declaration or an
    // assignment.
    as_fixed(&[
        (
            "for (const [a = $Y] of [[f(1)], [2]]) { const o = { a }; }",
            &["{ a }", "a = $Y"],
        ),
        (
            "for (const { a = $Y } of [{ a: f(1) }]) { const o = { a }; }",
            &["{ a }", "a = $Y"],
        ),
        (
            "let a: unknown; for ([a = $Y] of [[f(1)]]) { const o = [a]; }",
            &["$Y"],
        ),
        (
            "let a; let b; for ([a, b] of [[$Y, f(1)]]) { const o = { a }; }",
            &["{ a }", "[a, b]", "[[$Y, f(1)]]"],
        ),
        (
            "let a: unknown; for ({ a } of [{ a: f(1) }]) { const o = [a]; }",
            &[],
        ),
        (
            "const rows = [[$Y, f(1)]]; for (const [a, b] of rows) { const o = { a }; }",
            &["{ a }", "[a, b]", "[[$Y, f(1)]]"],
        ),
        (
            "const s = $Y; for (const [a = s,, b] of [[f(1), 1, 2]]) { const o = { a }; }",
            &["a = s", "{ a }", "$Y"],
        ),
        (
            "const rows = [[$Y, f(1)]]; for (const [a, b] of [...rows]) { const o = { a }; }",
            &["{ a }", "[a, b]", "[...rows]", "[[$Y, f(1)]]"],
        ),
        (
            "for (const [[a], b] of [[[$Y], [f(1)]], [[$Y], [1], [2]]]) { const o = { a }; }",
            &["{ a }", "[[a], b]", "[[[$Y], [f(1)]], [[$Y], [1], [2]]]"],
        ),
        (
            "for (const [[a], [b]] of [[[$Y], [f(1)]]]) { const o = { a }; const p = { b }; }",
            &["{ a }", "{ b }", "[[a], [b]]", "[[[$Y], [f(1)]]]"],
        ),
        (
            "const v = f(1) ? { get a() { return 1; } } : f(1); for (const [n = $Y] of [[v]]) { }",
            &["get a() { return 1; }", "n = $Y"],
        ),
    ]);
}

#[test]
fn a_patterns_default_of_its_own_part_is_refused() {
    // An element of a default is of the default too; one an error is in decides
    // nothing of the others.
    as_fixed(&[
        ("const [[a = $Y]] = [[f(1)]];", &["a = $Y"]),
        ("const [a, ...[b = $Y]] = [f(1)];", &["b = $Y"]),
        ("const [p, q = «nope¦1»] = [$Y, 1];", &["[$Y, 1]"]),
        (
            "const [[a] = [$Y]] = [[f(1)]]; const o = { a };",
            &["{ a }", "[a] = [$Y]"],
        ),
        (
            "const { a: p, b: q = «nope¦1» } = { a: $Y, b: 1 };",
            &["{ a: $Y, b: 1 }"],
        ),
        (
            "const { b: [b = «nope¦1»], a } = { b: [2], a: $Y };",
            &["{ b: [2], a: $Y }"],
        ),
        (
            "const { a = $Y } = «nope3¦{ a: 1 }»; const o = { a };",
            &["{ a }", "a = $Y"],
        ),
        (
            "const s = $Y; const [a = s] = [f(1)]; const o = { a };",
            &["a = s", "{ a }", "$Y"],
        ),
        (
            "const { p: [a = $Y] } = { p: [f(1)] }; const o = { a };",
            &["{ a }", "a = $Y"],
        ),
        (
            "function g({ a = $Y } = { a: f(1) }) { const o = { a }; }",
            &["{ a }", "a = $Y"],
        ),
        (
            "const { a: n } = { a: { ...{ a: $Y, b: «nope¦1» }, a: 1 } };",
            &["{ a: $Y, b: «nope¦1» }"],
        ),
        (
            "const s = $Y; const { a = s } = { a: f(1) }; const o = { a };",
            &["a = s", "{ a }", "$Y"],
        ),
        (
            "const { p: { a = $Y } } = { p: { a: f(1) } }; const o = { a };",
            &["{ a }", "a = $Y"],
        ),
        (
            "function g({ b = «nope¦1», a } = { b: 2, a: $Y }) { return a; }",
            &["{ b = «nope¦1», a } = { b: 2, a: $Y }"],
        ),
        (
            "const v0 = [$Y, 1]; const [p, q = «nope¦1»] = v0; const o = [p];",
            &["[p]", "[$Y, 1]"],
        ),
        (
            "const t: [symbol] = [$Y]; const [a, b] = [...t, f(1)]; const o = { a };",
            &["{ a }", "[symbol]", "[...t, f(1)]"],
        ),
        (
            "const [[a = $Y, b]] = [[f(1), f(2)]]; const o = { a }; const p = { b };",
            &["{ a }", "a = $Y"],
        ),
        (
            "const { a, b = $Y } = { a: 1, b: { get a() { return \"s\"; }, b: f(1) } };",
            &["$Y", "get a() { return \"s\"; }"],
        ),
        (
            "const [a = $Y] = [f(1)]; const [q = (1 as unknown)] = [a]; const o1 = [q];",
            &["[a]", "a = $Y"],
        ),
        (
            "function g(n: «Nope¦{ a?: number }») { const { a = $Y } = n; const o = { a }; }",
            &["{ a }", "a = $Y"],
        ),
        ("const [a = [$Y][0]] = [f(1)];", &["a = [$Y][0]"]),
        ("const { b: n = $Y } = { b: f(1) };", &["b: n = $Y"]),
        (
            "const o = [f(1), $Y]; const [a = $Y] = o;",
            &["$Y", "[f(1), $Y]"],
        ),
        (
            "const t2 = [f(1), Map]; const [n = $Y] = t2;",
            &["[f(1), Map]", "$Y"],
        ),
        (
            "const { b: n = $Y } = { b: { a: 1, b: f(1) } };",
            &["b: n = $Y"],
        ),
        (
            "const s = 2; const { a = s } = { a: f(1) }; const o = { a };",
            &[],
        ),
    ]);
}

#[test]
fn a_patterns_element_is_of_what_its_value_gives_it() {
    // An element is linked to the value's parts it takes, through rows, spreads
    // and names.
    as_fixed(&[
        (
            "const [{ a } = { a: $Y }] = [{ a: f(1) }];",
            &["{ a } = { a: $Y }"],
        ),
        (
            "const v = { ...({ a: $Y, b: f(1) }), a: 1 };",
            &["{ a: $Y, b: f(1) }"],
        ),
        (
            "const [a, b] = [...'ab', f(1)]; const o = { a };",
            &["[...'ab', f(1)]"],
        ),
        (
            "const { a: { a } } = { a: { a: (f(1) || Map) } };",
            &["{ a: { a: (f(1) || Map) } }"],
        ),
        (
            "const [{ a } = { a: $Y }] = [{ a: f(1) }]; const o = { a };",
            &["{ a }", "{ a } = { a: $Y }"],
        ),
        (
            "const xs = [f(1)]; const [a, b] = [...xs, 2]; const o = { a };",
            &["[...xs, 2]"],
        ),
        (
            "const xs = [1, 2]; const [a, b] = [...xs, f(1)]; const o = { a };",
            &["[...xs, f(1)]"],
        ),
        (
            "const xs: number[] = []; const [a, b] = [f(1), ...xs]; const o = { a };",
            &["[f(1), ...xs]"],
        ),
        (
            "const { a: n } = { a: 1 }; const v = { ...{ a: $Y, b: n }, a: 1 as $X };",
            &["{ a: $Y, b: n }"],
        ),
        (
            "const t = [$Y, f(1)]; const [a, b] = t; const o = { a }; const p = { b };",
            &["{ a }", "{ b }", "[$Y, f(1)]"],
        ),
        (
            "function g(t: (symbol | «Nope¦number»)[]) { const [a, b] = t; const o = { a }; }",
            &["(symbol | «Nope¦number»)[]"],
        ),
        (
            "const t = [$Y, f(1)] as const; const [a, b] = t; const o = { a }; const p = { b };",
            &["{ a }", "[$Y, f(1)]"],
        ),
        (
            "function g(u: unknown) { const w = [[$Y, u, f(1)]]; const [a] = w; const o = [a]; }",
            &["$Y"],
        ),
        (
            "const t = [{ a() { return f(1); }, b: 1 }] as const; const [n] = t; const o2 = [n]; ",
            &[],
        ),
        (
            "const { a: p, b: q = f(1) } = { a: $Y, b: 1 };",
            &["{ a: $Y, b: 1 }"],
        ),
        ("const { a } = { a: f || Map };", &[]),
        ("const { a } = { a: (f(1) ?? Map) };", &[]),
        ("const n = ({ a: f(1) }); const o2 = [n]; ", &[]),
        (
            "const [{ a } = { a: 2 }] = [{ a: f(1) }]; const o = { a };",
            &[],
        ),
        (
            "const { b: { a: n752807 } } = { b: { a: (f(1) ?? Map) } };",
            &[],
        ),
    ]);
}

#[test]
fn a_generic_call_is_of_the_arguments_its_result_names() {
    // A call's type is made of the arguments whose type parameters its result
    // names, and a class's value it infers is refused at the call.
    as_fixed(&[
        (
            "const pr = <T, U>(x: T, y: U) => y; const r = pr(Map, f(1));",
            &["pr(Map, f(1))"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return 1; } const r = pr(Map, f(1));",
            &["pr(Map, f(1))"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return y; } const r = pr(Map, [«nope¦1»]);",
            &["pr(Map, [«nope¦1»])"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return y; } for (const q of pr(Map, [f(1)])) { }",
            &["pr(Map, [f(1)])"],
        ),
        (
            "function k3<T, U>(x: T, y: U) { return x; } const v = k3(f(1), $Y); const o = { v };",
            &["$Y"],
        ),
        (
            "function k3<T>(x: T, y: symbol[]) { return x; } const v = k3(f(1), [$Y]); const o = { v };",
            &["symbol[]"],
        ),
        (
            "const k3: <T>(x: T, y: symbol[]) => T = (x) => x; const v = k3(f(1), [$Y]); const o = { v };",
            &["<T>(x: T, y: symbol[]) => T"],
        ),
        (
            "const r: { k: <T>(x: T, y: symbol[]) => T } = null!; const v = r.k(f(1), [$Y]); const o = { v };",
            &["{ k: <T>(x: T, y: symbol[]) => T }"],
        ),
        (
            "function k3<T>(x: T, y: symbol[]): T { return x; } const k = k3; const v = k(f(1), [$Y]); const o = { v };",
            &["symbol[]"],
        ),
        (
            "function k3<T>(x: T, y: symbol[]): T { return x; } const k = k3; const j = k; const v = j(f(1), [$Y]); const o = { v };",
            &["symbol[]"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return y; } const r = pr($Y, f(1));",
            &["$Y"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return y; } const r = pr(Map, f(1));",
            &["pr(Map, f(1))"],
        ),
        (
            "function pr<T, U>(x: U, y: T) { return x; } const r = pr(f(1), Map);",
            &["pr(f(1), Map)"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return y; } const r = pr([Map], f(1));",
            &["[Map]"],
        ),
        (
            "function pr<T, U>(x: U, y: T[]) { return x; } const r = pr(f(1), [Map]);",
            &["[Map]"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return y; } const r = pr(Map, [$Y, f(1)]);",
            &["[$Y, f(1)]"],
        ),
    ]);
}

#[test]
fn an_application_of_a_covered_default_keeps_its_own_refusal() {
    // A default an error is in, or a refused one that an application leaves out.
    as_fixed(&[
        (
            "type A0 = { a: symbol | null; b: string }[\"a\"]; const u1 = (p: A0 | $X) => $Y;",
            &[
                "{ a: symbol | null; b: string }[\"a\"]",
                "(p: A0 | $X) => $Y",
            ],
        ),
        (
            "type J5<O = J5<string>, C = «any¦unknown»> = { a: symbol | null; b: C };",
            &["J5<string>"],
        ),
        (
            "type J<O = symbol> = { a?: O }; function g(p: J<number> | $X) { return [$Y]; }",
            &["symbol"],
        ),
        (
            "type J<O = symbol> = { a?: O }; const g = (p: J<number>| $X) => Map; const h = f(1);",
            &["symbol"],
        ),
        (
            "type J<O = symbol> = { a?: O }; type A = J<string> | null; const g = (p: A | $X) => Map;",
            &["symbol"],
        ),
        (
            "type J<O = symbol> = { a?: O }; type A = J<typeof f> | null; const g = (p: A | $X) => $Y;",
            &["symbol"],
        ),
        (
            "type J<O = symbol> = { a?: O }; type A = J<typeof f> | null; const g = (p: A | $X) => Map;",
            &["symbol"],
        ),
        (
            "type J5<O = J5<string>, C = «any¦unknown»> = { a: { x: { a: symbol; b: C }[\"a\"] } | null };",
            &["J5<string>"],
        ),
        (
            "type J<O = symbol> = { a?: O }; type A = J<() => number> | null; const g = (p: A | $X) => Map;",
            &["symbol"],
        ),
    ]);
}

#[test]
fn a_conditional_type_beside_an_error_keeps_what_the_error_does_not_decide() {
    // A conditional type or alias an error is in: what it asks is no part of it, and
    // a branch the error may choose is none for certain.
    as_fixed(&[
        (
            "type T = Exclude<(new () => $X) | number, number>;",
            &["Exclude<(new () => $X) | number, number>"],
        ),
        (
            "type C<X> = { p: symbol } extends X ? $X : 1; function g<X>(a: C<X>) {}",
            &["{ p: symbol } extends X ? $X : 1"],
        ),
        (
            "type Cd<T> = T extends string ? «any¦unknown» : symbol; function g(x: Cd<string>) { const y = [x, 1]; }",
            &["T extends string ? «any¦unknown» : symbol"],
        ),
        (
            "type Cd<T> = T extends string ? { a: $X } : symbol; function g(): Cd<string> { return null!; } const y = [g()];",
            &["T extends string ? { a: $X } : symbol"],
        ),
        (
            "type Cd<T> = T extends string ? { a: $X } : symbol; function k(p: Cd<string>) { return p; } const z = [k(null!)];",
            &["T extends string ? { a: $X } : symbol"],
        ),
        (
            "type Cd<T> = T extends string ? { a: $X, b: symbol } : 1; function k(p: Cd<string>) { return p; } const z = [k(null!)];",
            &[
                "Cd<string>",
                "[k(null!)]",
                "T extends string ? { a: $X, b: symbol } : 1",
            ],
        ),
        (
            "type A0<T> = T extends $X ? { a: symbol } : 1;",
            &["T extends $X ? { a: symbol } : 1"],
        ),
        ("type A0 = (string extends $X ? { a: symbol } : 1);", &[]),
        ("type A0 = (string extends $X ? { a: symbol } : 1); ", &[]),
        (
            "type A1 = symbol extends $X ? 1 : null; let x: A1 = null!;",
            &[],
        ),
        (
            "function g(x: Extract<symbol | number, $X>) { const w = [x]; }",
            &[],
        ),
    ]);
}

#[test]
fn a_type_written_beside_an_error_keeps_what_the_error_does_not_decide() {
    // An alias, a union or a function type an error is in: refused for the part
    // no error decides.
    as_fixed(&[
        (
            "type A0 = symbol | null; const u1 = (p: A0 | $X) => $Y;",
            &["symbol | null"],
        ),
        (
            "type A0 = symbol | null; const u1 = (p: $X | A0) => $Y;",
            &["symbol | null"],
        ),
        (
            "type A0 = symbol | null; const u1 = (p: A0 | $X) => [Map];",
            &["symbol | null"],
        ),
        (
            "type A = { a: symbol } | null; const g = (p: A | $X) => Map;",
            &["{ a: symbol } | null"],
        ),
        (
            "type A = { a: symbol } | null; const g = (p: A | $X) => [$Y];",
            &["{ a: symbol } | null"],
        ),
        (
            "type A0 = symbol | null; const u1 = (p: A0 | $X, q: symbol) => 1;",
            &["symbol | null"],
        ),
        (
            "type N = «Nope¦{ a?: number }»; function g(n: N) { const { a = $Y } = n; const o = { a }; }",
            &["{ a }", "a = $Y"],
        ),
        (
            "function id<T>(x: T): T { return x; } const h: (k: keyof $X) => void = id((k) => { const o = [k]; });",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const h: (k: keyof $X) => void = id((k) => { const o = [$Y]; });",
            &["[$Y]"],
        ),
        (
            "type N = «Nope¦{ a?: number }»; function g(n: N) { const s = $Y; const { a = s } = n; const o = { a }; }",
            &["a = s", "{ a }", "$Y"],
        ),
        (
            "function id<T>(x: T): T { return x; } const h: { a: (k: keyof $X) => void } = { a: id((k) => { const o = [$Y]; }) };",
            &["[$Y]"],
        ),
        (
            "type A0 = symbol; const u1 = (p: A0 | $X) => 1;",
            &["symbol"],
        ),
        (
            "type A0 = symbol; const u1 = (p: A0 | $X) => $Y;",
            &["symbol", "(p: A0 | $X) => $Y"],
        ),
        (
            "type A0 = symbol; const u1 = (p: A0, q: $X) => $Y;",
            &["symbol", "(p: A0, q: $X) => $Y"],
        ),
        (
            "type A0 = typeof Map; const u1 = (p: A0 | $X) => $Y;",
            &["typeof Map", "(p: A0 | $X) => $Y"],
        ),
        (
            "type A = { a: symbol }; const g = (p: A | $X) => Map;",
            &["{ a: symbol }", "(p: A | $X) => Map"],
        ),
        (
            "interface I { a(): $X } function g(x: I) { return [x.a]; }",
            &[],
        ),
        (
            "const h: (k: keyof $X) => void = (k) => { const o = [k]; };",
            &[],
        ),
        // A union written with an `any` is an `unknown`'s, which takes in the
        // others.
        (
            "const u0 = (p: { a: symbol } | «any¦unknown») => $Y;",
            &["(p: { a: symbol } | «any¦unknown») => $Y"],
        ),
        ("function g(p: symbol | «any¦unknown») { return [p]; }", &[]),
    ]);
}

#[test]
fn a_parameters_or_a_loops_pattern_reads_a_method_as_once_fixed() {
    // A method read by the pattern of a parameter or of a loop.
    as_fixed(&[
        (
            "class C { a = f(1); m() { return 1; } g({ m } = this) { return 1; } }",
            &["m"],
        ),
        (
            "class C { a = f(1); m() { return 1; } } function g({ m }: C) { return 1; }",
            &["m"],
        ),
        (
            "class C { a = f(1); m() { return 1; } } const g: (c: C) => number = ({ m }) => 1;",
            &["m"],
        ),
        (
            "class A { a() { return f(1); } } for (const { a } of [new A()]) { const o = [a]; }",
            &["a"],
        ),
        (
            "class C { a = f(1); m() { return 1; } } const cs: C[] = []; for (const { m } of cs) {}",
            &["m"],
        ),
        (
            "class A { a = 1; b(p: $X) { return [p]; } } for (const { b } of [new A()]) { const o = [b]; }",
            &["b"],
        ),
        (
            "class A { a() { return f(1); } g({ a } = this) { return 1; } } class B extends A {} const o0 = [new B().a];",
            &["a", "new B().a"],
        ),
    ]);
}

#[test]
fn a_pattern_reads_a_method_of_a_covered_class_as_once_fixed() {
    // A method a pattern reads off a class an error is in, wherever the pattern
    // is.
    as_fixed(&[
        (
            "class C { a = f(1); m() { return 1; } } const [{ m }] = [new C()];",
            &["m"],
        ),
        (
            "class A { a() { return f(1); } h() { const { a } = this; return [a]; } }",
            &["a"],
        ),
        (
            "class A { a() { return f(1); } h() { const { a: q } = this; return q; } }",
            &["a: q"],
        ),
        (
            "class A { a() { return f(1); } h() { const { a: q } = this; return [q]; } }",
            &["a: q"],
        ),
        (
            "class A { a() { return f(1); } h(x: A) { const { a: q } = x; return [q]; } }",
            &["a: q"],
        ),
        (
            "class C { a = f(1); m() { return 1; } g() { const { m, ...r } = this; return r; } }",
            &["m"],
        ),
        (
            "class A { a = f(1); b() { return 1; } } const [{ b: m0 }] = [new A()]; const o = [m0];",
            &["b: m0"],
        ),
        (
            "class C { a = f(1); m() { return 1; } } function g<T extends C>(t: T) { const { m } = t; }",
            &["m"],
        ),
        (
            "class C { a = f(1); m() { return 1; } } const q = { c: new C() }; const { c: { m } = q.c } = q;",
            &["m"],
        ),
        (
            "class C { a = f(1); m() { return 1; } } function g<T extends C>(t: T) { const z = t; const { m } = z; }",
            &["m"],
        ),
        (
            "class C { a = f(1); m() { return 1; } } function g<T extends C>(t: T) { const { m } = t; const z = [$Y]; }",
            &["m", "[$Y]"],
        ),
        (
            "class A { a() { return f(1); } } const { a } = new A();",
            &["a"],
        ),
        (
            "class A { a() { return f(1); } } const { q: { a } } = { q: new A() };",
            &["a"],
        ),
        (
            "class A { a() { return f(1); } } const { q: { a: m0 } } = { q: new A() };",
            &["a: m0"],
        ),
        (
            "class A { c = f(1); g() { const { c } = this; return [c]; } }",
            &[],
        ),
        (
            "class A { c = () => f(1); g() { const { c: d } = this; return [d]; } }",
            &[],
        ),
        (
            "class A { c = f(1); } function g(x: A) { const { c } = x; return [c]; }",
            &[],
        ),
        (
            "class A { a = f(1); b() { return 1; } } const { q: { a: m0 } } = { q: new A() }; const o = [m0];",
            &[],
        ),
    ]);
}

#[test]
fn a_member_of_a_class_beside_an_error_is_read_as_once_fixed() {
    // A method read as a value by an access, whatever an error makes of the
    // class or of what the method returns.
    as_fixed(&[
        (
            "class K { a = 1; } const w = [f(1) || K];",
            &["[f(1) || K]"],
        ),
        (
            "class A { a() { return f(1); } } const o = new A().a;",
            &["new A().a"],
        ),
        (
            "function g(o?: «any¦unknown») { class P {} return P; }",
            &["g"],
        ),
        (
            "class A { a() { return f(1); } b = new A().a.length; }",
            &["new A().a"],
        ),
        (
            "class A { a() { return f(1); } } const o = [new A().a];",
            &["new A().a"],
        ),
        (
            "class A { a() { return f(1); } g() { return [this.a]; } }",
            &["this.a"],
        ),
        (
            "class A { a(p: $X) { return 1; } } const o = [new A().a];",
            &["new A().a"],
        ),
        (
            "class A { #a() { return f(1); } b() { return [this.#a]; } }",
            &["this.#a"],
        ),
        (
            "class A { a() { return 1; } } const v = [new A(«nope¦»).a];",
            &["new A(«nope¦»).a"],
        ),
        (
            "class A { a() { return f(1); } } function g(x: A) { return x.a; }",
            &["x.a"],
        ),
        (
            "class A { a() { return f(1); } h() { const q = this.a; return [q]; } }",
            &["this.a"],
        ),
        (
            "class A { a() { return f(1); } } function g(x: A) { const y = x.a; return y; }",
            &["x.a"],
        ),
        (
            "class A { constructor(x: unknown) {} a() { return 1; } } const v = [new A(f(1)).a];",
            &["new A(f(1)).a"],
        ),
        (
            "class A { constructor(x: unknown) {} a() { return f(1); } } const v = new A([$Y]).a;",
            &["new A([$Y]).a"],
        ),
        (
            "class J<P = «Nope¦number»> { a: (J extends number ? J<number> | J : { a: typeof Map }) | null = null; }",
            &["(J extends number ? J<number> | J : { a: typeof Map }) | null"],
        ),
        (
            "class A { a() { return f(1); } } class B extends A { b() { return super.a; } c() { return super.a(); } }",
            &["super.a"],
        ),
        (
            "const v: symbol | number = f(1); class J<O = typeof f, C = typeof v> { a: O | null = null; b: C | null = null; }",
            &["symbol | number"],
        ),
        (
            "type Cd<T> = T extends string ? { a: $X } : symbol; class K { a: Cd<string> | null = null; b: symbol | null = null; }",
            &["symbol | null", "T extends string ? { a: $X } : symbol"],
        ),
        ("class K { a = 1; } const w = [f(1), K];", &["[f(1), K]"]),
        (
            "class A { a = f(1); b() { return 1; } } const o = [new A().b];",
            &["new A().b"],
        ),
        (
            "class A { a() { return 1; } } const o = [new A().a]; const z = f(1);",
            &["new A().a"],
        ),
        ("class A { a?(): $X; } const v = [new A().a];", &[]),
        (
            "class A { static a() { return f(1); } } const v = [A.a];",
            &[],
        ),
    ]);
}

#[test]
fn a_pattern_of_a_value_that_reads_a_refused_name_is_searched_alone() {
    // The fixed program stops at the read of a name refused for a part of its own, and
    // so refuses no element of a pattern the value is of, but its default.
    as_fixed(&[
        (
            "const v0 = f(1) || Map; const t = [v0]; const [n = $Y] = t; const o = [n];",
            &["Map", "[v0]", "$Y", "[n]"],
        ),
        (
            "const v0 = f(1) || Map; const t = { a: 1, b: [v0] }; const { a: m = f(1), b: [n = Map] } = t;",
            &["Map", "{ a: 1, b: [v0] }"],
        ),
        (
            "const v0 = f(1) || Map; const t = () => v0; const [n = $Y] = [t];",
            &["Map", "() => v0", "$Y", "[t]"],
        ),
        (
            "const v0 = f(1) || Map; const t = () => { return v0; }; const [n = $Y] = [t];",
            &["Map", "() => { return v0; }", "$Y", "[t]"],
        ),
        (
            "const v0 = f(1) || Map; const t = () => { const q = v0; return 1; }; const [n = $Y] = [t];",
            &["Map", "n = $Y"],
        ),
        (
            "const v0 = f(1) || Map; const t = v0 && f(1); const [n = $Y] = [t];",
            &["Map", "$Y"],
        ),
        (
            "const v0 = f(1) || Map; const t = (v0, f(1)); const [n = $Y] = [t];",
            &["Map", "n = $Y"],
        ),
        (
            "const v0 = f(1) || Map; const a = v0, b = f(1); const [n = $Y] = [b];",
            &["Map", "$Y"],
        ),
        (
            "function g() { const v0 = f(1) || Map; const t = [v0]; const [n = $Y] = t; const o = [n]; }",
            &["Map", "[v0]", "$Y", "[n]"],
        ),
        (
            "const t2 = { a: f(1), b: Map }; const { a: n = $Y } = { a: t2.a };",
            &["{ a: f(1), b: Map }", "$Y"],
        ),
        (
            "const v = f(1) || { get a() { return 1; } }; const { a: n = $Y } = { a: v };",
            &["get a() { return 1; }", "$Y"],
        ),
        (
            "function g(x: symbol) { return f(1); } const { a: n = $Y } = { a: g($Y) };",
            &["symbol", "$Y"],
        ),
        (
            "const v = f(1) || { get a() { return 1; } }; const { a: n = $Y } = { a: () => v };",
            &["get a() { return 1; }", "$Y"],
        ),
        (
            "const v = f(1) || { get a() { return 1; } }; const { a: n = $Y } = { a: [f(1), v] };",
            &["get a() { return 1; }", "$Y"],
        ),
        (
            "const t2 = id(f(1), [$Y]); function id<T>(x: T, y: unknown[]) { return x; } const [n = Map] = [t2];",
            &["[$Y]"],
        ),
        (
            "const v = f(1) ? { get a() { return 1; } } : f(1); const { a: { b: n = $Y } } = { a: { b: v } };",
            &["get a() { return 1; }", "$Y"],
        ),
    ]);
}

#[test]
fn a_name_a_pattern_assigns_is_of_what_the_literal_writes_for_it() {
    // A name of no written type that a pattern assigns is of its own part of the
    // literal, whatever is beside that.
    as_fixed(&[
        (
            "let a, b; [a, b] = [«nope¦1», 1 as unknown as symbol]; const o = [a];",
            &["[«nope¦1», 1 as unknown as symbol]"],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», 1 as unknown as symbol]; const o = [b];",
            &["[«nope¦1», 1 as unknown as symbol]", "[b]"],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», 1 as unknown as symbol]; const o = [a, b];",
            &["[«nope¦1», 1 as unknown as symbol]", "[a, b]"],
        ),
        (
            "let a, b; ({ a, b } = { a: «nope¦1», b: 1 as unknown as symbol }); const o = [a];",
            &["{ a: «nope¦1», b: 1 as unknown as symbol }"],
        ),
        (
            "let a, b; ({ a, b } = { a: «nope¦1», b: 1 as unknown as symbol }); const o = [b];",
            &["{ a: «nope¦1», b: 1 as unknown as symbol }", "[b]"],
        ),
        (
            "let a, b; [[a, b]] = [[«nope¦1», 1 as unknown as symbol]]; const o = [b];",
            &["[[«nope¦1», 1 as unknown as symbol]]", "[b]"],
        ),
        (
            "let a, b; [[a, b]] = [[«nope¦1», 1 as unknown as symbol]]; const o = [a];",
            &["[[«nope¦1», 1 as unknown as symbol]]"],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», Map]; const o = [a];",
            &["[«nope¦1», Map]"],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», Map]; const o = [b];",
            &["[«nope¦1», Map]", "[b]"],
        ),
        (
            "let a; [a] = [[«nope¦1», 1 as unknown as symbol]]; const o = [a];",
            &["[[«nope¦1», 1 as unknown as symbol]]", "[a]"],
        ),
        (
            "let a; [a] = [{ x: «nope¦1», y: 1 as unknown as symbol }]; const o = { a };",
            &["[{ x: «nope¦1», y: 1 as unknown as symbol }]", "{ a }"],
        ),
        (
            "let a, b; [a, b] = [1 as unknown as symbol, «nope¦1»]; const o = [a];",
            &["[1 as unknown as symbol, «nope¦1»]", "[a]"],
        ),
        (
            "let a, b; [a, b] = [1 as unknown as symbol, «nope¦1»]; const o = [b];",
            &["[1 as unknown as symbol, «nope¦1»]"],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», 1 as unknown as symbol]; const o = () => a;",
            &["[«nope¦1», 1 as unknown as symbol]"],
        ),
        (
            "let a, r; [a, ...r] = [«nope¦1», 1 as unknown as symbol]; const o = [a]; const p = [r];",
            &["[«nope¦1», 1 as unknown as symbol]", "[r]"],
        ),
        (
            "let a, b; ({ x: a, y: b } = { x: «nope¦1», y: 1 as unknown as symbol }); const o = [a]; const p = [b];",
            &["{ x: «nope¦1», y: 1 as unknown as symbol }", "[b]"],
        ),
        (
            "let a, b; ({ x: { z: a }, y: b } = { x: { z: «nope¦1» }, y: 1 as unknown as symbol }); const o = { a };",
            &["{ x: { z: «nope¦1» }, y: 1 as unknown as symbol }"],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», 1 as unknown as symbol]; b = 1; const o = [a, b];",
            &["[«nope¦1», 1 as unknown as symbol]"],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», 1 as unknown as symbol]; a = 1 as unknown as symbol; const o = [a];",
            &[
                "[«nope¦1», 1 as unknown as symbol]",
                "1 as unknown as symbol",
                "[a]",
            ],
        ),
        (
            "let a, b; [a, b] = [«nope¦1», ...[1 as unknown as symbol]]; const o = [a];",
            &["[«nope¦1», ...[1 as unknown as symbol]]"],
        ),
        (
            "let a, b; [a, b] = [...[1 as unknown as symbol], «nope¦1»] as const; const o = [a];",
            &["[...[1 as unknown as symbol], «nope¦1»]", "[a]"],
        ),
        (
            "let a, b; const t = [«nope¦1», 1 as unknown as symbol] as const; [a, b] = t; const o = [a];",
            &["[«nope¦1», 1 as unknown as symbol]"],
        ),
        (
            "let a; if (f(1)) { [a] = [«nope¦1»]; } else { [a] = [1 as unknown as symbol]; } const o = [a];",
            &["[1 as unknown as symbol]", "[a]"],
        ),
    ]);
}

#[test]
fn a_name_a_pattern_assigns_past_a_spread_literal_is_of_its_part() {
    // A literal spread in the object writes its members as the object does.
    as_fixed(&[
        (
            "function f(x: number) { return x; } let a, b; ({ a, b } = { ...{ a: «nope¦1» }, b: 1 as unknown as symbol }); const o = [a];",
            &["{ ...{ a: «nope¦1» }, b: 1 as unknown as symbol }"],
        ),
        (
            "function f(x: number) { return x; } let a, b; ({ a, b } = { ...{ a: «nope¦1» }, b: 1 as unknown as symbol }); if (a) { const o = [a]; }",
            &["{ ...{ a: «nope¦1» }, b: 1 as unknown as symbol }"],
        ),
        (
            "function f(x: number) { return x; } let a, b; ({ a, b } = { ...{ a: «nope¦1» }, b: 1 as unknown as symbol }); const g = () => [a];",
            &["{ ...{ a: «nope¦1» }, b: 1 as unknown as symbol }"],
        ),
        (
            "let a, b; ({ a, b } = { ...{ a: 1, b: 1 as unknown as symbol }, a: «nope¦1» }); const o = [a];",
            &["{ ...{ a: 1, b: 1 as unknown as symbol }, a: «nope¦1» }"],
        ),
        (
            "let a; ({ a } = { ...{ a: «nope¦1» }, ...{ a: [1 as unknown as symbol] } }); const o = [a];",
            &[
                "{ ...{ a: «nope¦1» }, ...{ a: [1 as unknown as symbol] } }",
                "[a]",
            ],
        ),
    ]);
}

#[test]
fn a_name_whose_value_hides_a_refusal_is_read_as_a_refused_one() {
    // A literal an error is in, with a part refused for itself, is refused in the fixed
    // program, and so is what reads its name.
    as_fixed(&[
        (
            "function id<T>(x: T): T { return x; } const v0 = id({ get a() { return f(1); }, b: 1 }); const t1 = { a: 1, b: [v0] }; const { b: [n = Map] } = t1;",
            &["get a() { return f(1); }"],
        ),
        (
            "const v0 = { get a() { return f(1); }, b: 1 }; const [n = Map] = [v0];",
            &["get a() { return f(1); }"],
        ),
        (
            "const v0 = { get a() { return f(1); }, b: 1 }; const t = { b: [v0] }; const { b: [n = Map] } = t;",
            &["get a() { return f(1); }"],
        ),
        (
            "const t = { b: [{ get a() { return f(1); }, b: 1 }] }; const { b: [n = Map] } = t;",
            &["get a() { return f(1); }"],
        ),
        (
            "const t = [f(1), { get a() { return 1; }, b: 1 }]; const [n = Map] = t;",
            &["get a() { return 1; }"],
        ),
        (
            "const t = [{ get a() { return f(1); }, b: 1 }]; for (const n of t) { const o = [n]; }",
            &["get a() { return f(1); }"],
        ),
        (
            "const t = [[{ get a() { return f(1); }, b: 1 }]]; for (const [n = Map] of t) { const o = [n]; }",
            &["get a() { return f(1); }", "n = Map", "[n]"],
        ),
        (
            "const t = [{ get a() { return f(1); }, b: 1 }]; function g([n = Map] = t) { return 1; }",
            &["get a() { return f(1); }", "n = Map"],
        ),
        (
            "const t = [{ get a() { return f(1); }, b: 1 }]; let n: unknown; [n = Map] = t;",
            &["get a() { return f(1); }"],
        ),
        (
            "const t = [{ get a() { return f(1); }, b: 1 }]; const u = [t]; const [n = $Y] = u;",
            &["get a() { return f(1); }", "$Y"],
        ),
        (
            "const t = [{ get a() { return f(1); }, b: 1 }]; class C { m() { return t; } n: symbol | null = null; } function g(c: C) { return [c]; }",
            &["get a() { return f(1); }", "symbol | null"],
        ),
        (
            "let t = [{ get a() { return f(1); }, b: 1 }]; t = []; const [n = Map] = t;",
            &["get a() { return f(1); }"],
        ),
        (
            "function g() { const t = [{ get a() { return f(1); }, b: 1 }]; const [n = Map] = t; }",
            &["get a() { return f(1); }"],
        ),
        (
            "const t: { a: number, b: symbol }[] = [{ a: f(1), b: $Y }]; const [n = Map] = t;",
            &["{ a: number, b: symbol }[]"],
        ),
        (
            "const v = [f(1), () => { const z = [$Y]; }]; const { a: n = $Y } = { a: v[0] };",
            &["[$Y]", "a: n = $Y"],
        ),
    ]);
}

#[test]
fn an_alias_whose_header_holds_an_error_keeps_what_its_body_refuses() {
    // An `any` a bound or a default writes decides nothing of the alias; one in what a
    // conditional body asks, nothing of a shape it writes.
    as_fixed(&[
        (
            "type BuildTuple<L extends number, T extends «any¦unknown»[] = [«any¦unknown»]> = T['length'] extends L ? T : BuildTuple<L, [...T, ...T]>;",
            &["T['length'] extends L ? T : BuildTuple<L, [...T, ...T]>"],
        ),
        (
            "type B<L extends number, T extends «any¦unknown»[]> = T['length'] extends L ? T : B<L, [...T, ...T]>;",
            &["T['length'] extends L ? T : B<L, [...T, ...T]>"],
        ),
        (
            "type B<L extends number, T extends «any¦unknown»[]> = T['length'] extends L ? T : 1;",
            &[],
        ),
        (
            "type B<T extends «any¦unknown»[]> = T extends [1] ? T : B<[...T, ...T]>;",
            &["T extends [1] ? T : B<[...T, ...T]>"],
        ),
        (
            "type B<L extends number, T extends unknown[] = [«any¦unknown»]> = T['length'] extends L ? T : B<L, [...T, ...T]>;",
            &["T['length'] extends L ? T : B<L, [...T, ...T]>"],
        ),
        (
            "type Tu<T, N extends number, P extends «any¦unknown»[] = []> = number extends N ? Array<T> : N extends 0 ? [] : N extends 1 ? [T] : [P];",
            &[],
        ),
        (
            "type GE<A extends Array<«any¦unknown»>, N extends number, P extends Array<Array<«any¦unknown»>>> = [...A, ...A][N] extends undefined ? GE<[...A, ...A], N, [A, ...P]> : P;",
            &["[...A, ...A][N] extends undefined ? GE<[...A, ...A], N, [A, ...P]> : P"],
        ),
        (
            "type F<T> = {} & (T extends [«any¦unknown», ...«any¦unknown»[]] ? { [K in keyof T]?: F<T[K]> } : T extends «any¦unknown»[] ? F<T[number]>[] : T extends { [K: string]: «any¦unknown» } ? { [K in keyof T]?: F<T[K]> } : { x: string });",
            &[
                "{} & (T extends [«any¦unknown», ...«any¦unknown»[]] ? { [K in keyof T]?: F<T[K]> } : T extends «any¦unknown»[] ? F<T[number]>[] : T extends { [K: string]: «any¦unknown» } ? { [K in keyof T]?: F<T[K]> } : { x: string })",
            ],
        ),
        (
            "type F<T> = T extends [«any¦unknown», ...«any¦unknown»[]] ? { [K in keyof T]?: 1 } : 2;",
            &["T extends [«any¦unknown», ...«any¦unknown»[]] ? { [K in keyof T]?: 1 } : 2"],
        ),
        (
            "type S1<T extends unknown[]> = T extends [infer B, ...«any¦unknown»[]] ? B : never;",
            &["T extends [infer B, ...«any¦unknown»[]] ? B : never"],
        ),
        (
            "type Check<T> = T extends (this: infer U, ...args: «any¦unknown»[]) => «any¦unknown» ? string : unknown;",
            &[
                "T extends (this: infer U, ...args: «any¦unknown»[]) => «any¦unknown» ? string : unknown",
            ],
        ),
        (
            "type Ret<T> = T extends (...args: «any¦unknown»[]) => infer U ? U : unknown;",
            &[],
        ),
        (
            "type AP<T> = T extends { (...a: infer A1): «any¦unknown», (...a: infer A2): «any¦unknown» } ? A1 | A2 : never;",
            &[
                "T extends { (...a: infer A1): «any¦unknown», (...a: infer A2): «any¦unknown» } ? A1 | A2 : never",
            ],
        ),
        (
            "type G<T extends «any¦unknown»> = T extends string ? T : 1;",
            &[],
        ),
        (
            "type G<T extends «any¦unknown»[]> = { [K in keyof T]: T[K] };",
            &[],
        ),
        (
            "type B<T extends «any¦unknown»[]> = T extends [1] ? T : [...T, ...T];",
            &["T extends [1] ? T : [...T, ...T]"],
        ),
        (
            "type C<X> = { x: X }; type B<T extends «any¦unknown»[]> = T extends [1] ? T : C<[...T, ...T]>;",
            &["T extends [1] ? T : C<[...T, ...T]>"],
        ),
        (
            "type B<T extends «any¦unknown»[]> = T extends [1] ? T : { a: B<[...T, ...T]> };",
            &["T extends [1] ? T : { a: B<[...T, ...T]> }"],
        ),
        (
            "type B<T extends «any¦unknown»[]> = [...T, ...T];",
            &["[...T, ...T]"],
        ),
        (
            "type C<X extends «any¦unknown»[]> = X extends [1] ? 1 : { x: X }; type B<T extends unknown[]> = T extends [1] ? T : C<[...T, ...T]>;",
            &["T extends [1] ? T : C<[...T, ...T]>"],
        ),
        (
            "type C<X extends «any¦unknown»[]> = X extends [1] ? 1 : { x: X }; type B<T extends unknown[]> = C<[...T, ...T]>;",
            &["C<[...T, ...T]>"],
        ),
    ]);
}

#[test]
fn an_application_of_an_any_takes_no_branch_for_certain() {
    // A conditional alias applied to an `any` is of every branch: which one the fixed
    // program's takes is not told.
    as_fixed(&[
        (
            "type F<T> = T extends [symbol] ? T : 1; type A = F<«any¦[1]»>;",
            &["T extends [symbol] ? T : 1"],
        ),
        (
            "type F<T> = T extends [1] ? T : symbol; type A = F<«any¦[1]»>;",
            &["T extends [1] ? T : symbol"],
        ),
        (
            "type F<T extends unknown[]> = T extends [1, ...unknown[]] ? T[0] : 1; type A = F<«any¦[1]»>;",
            &["T extends [1, ...unknown[]] ? T[0] : 1"],
        ),
        (
            "type F<T extends unknown[]> = { a: T[0]; b: symbol }; let x: F<«any¦[1]»>;",
            &["{ a: T[0]; b: symbol }"],
        ),
    ]);
}

#[test]
fn a_place_written_any_takes_a_class_as_an_unknown_does() {
    // The class is refused only where a value beside it makes the place's type.
    as_fixed(&[
        ("const m: «any¦unknown» = Map;", &[]),
        ("function g(x«¦: unknown») { return 1; } g(Map);", &[]),
        ("const g = (x«¦: unknown») => 1; g(Map);", &[]),
        ("const xs: «any¦unknown»[] = [Map];", &["[Map]"]),
        (
            "const o: { c: «any¦unknown» } = { c: Map };",
            &["{ c: Map }"],
        ),
        ("function g(): «any¦unknown» { return Map; }", &[]),
        ("const g = (): «any¦unknown» => Map;", &[]),
        ("let v: «any¦unknown»; v = Map;", &[]),
        ("const m = Map as «any¦unknown»;", &[]),
        ("const m = <«any¦unknown»>Map;", &[]),
        ("const xs: «any¦unknown»[] = []; xs.push(Map);", &[]),
        (
            "const m = new Map<string, «any¦unknown»>(); m.set(\"a\", Map);",
            &[],
        ),
        ("class A { v: «any¦unknown» = Map; }", &[]),
        (
            "class A { constructor(v: «any¦unknown») {} } new A(Error);",
            &[],
        ),
        ("function g(...xs: «any¦unknown»[]) {} g(1, Map);", &[]),
        ("function g(x: «any¦unknown» = Map) {}", &[]),
        (
            "function g(o: { a?: «any¦unknown» }) { const { a = Map } = o; }",
            &[],
        ),
        (
            "function g({ a = Map }: { a?: «any¦unknown» }) { return 1; } g({});",
            &[],
        ),
        (
            "function g({ a = Map }: { a: «any¦unknown» }) { return 1; }",
            &[],
        ),
        (
            "function g({ a = $Y }: { a?: «any¦unknown» }) { return 1; }",
            &["$Y"],
        ),
        (
            "function g({ a = $Y }: { a?: «any¦number» }) { return 1; }",
            &["$Y"],
        ),
        ("function g([a = Map]: [«any¦unknown»?]) { return 1; }", &[]),
        ("function g([a = Map]: «any¦unknown»[]) { return 1; }", &[]),
        (
            "function g(o: «any¦unknown»[]) { const [a = Map] = o; }",
            &[],
        ),
        (
            "function g(o: { a?: «any¦unknown» }) { const { a = f(1) ? Map : 1 } = o; } function f(x: number) { return x; }",
            &["f(1) ? Map : 1"],
        ),
        (
            "interface I { a?: «any¦unknown» } function g(o: I) { const { a = Map } = o; }",
            &[],
        ),
        (
            "function g(o: { b?: { a?: «any¦unknown» } }) { const { b: { a = Map } = {} } = o; }",
            &[],
        ),
        (
            "function h(): { a?: «any¦unknown» } { return {}; } const { a = Map } = h();",
            &[],
        ),
        (
            "const { a = [Map] } = {} as { a?: «any¦unknown» };",
            &["[Map]"],
        ),
        (
            "const f = («x¦x: number») => x; const { a = Map } = { a: f(1) };",
            &["a = Map"],
        ),
        (
            "const f = («x¦x: number») => x; const [a = Map] = [f(1)];",
            &["a = Map"],
        ),
        (
            "const f = («x¦x: number») => x; const t = [f(1)]; const [a = Map] = t;",
            &["a = Map"],
        ),
    ]);
}

#[test]
fn a_name_that_is_of_itself_ends_the_search_for_its_source() {
    // The checker reports each; the search of where its `any` is of ends too.
    let f = "function f(n) { return n; }";
    for (body, places) in [
        ("const [a] = [a]; const K = a ?? Map;", vec![]),
        ("const [a = Map] = [a]; const K = a ?? Map;", vec![]),
        (
            "const { a: a } = { a: a }; const { k = Map } = { k: a };",
            vec![],
        ),
        ("const [a] = [a]; let v; v = a || Map;", vec!["Map"]),
        (
            "const { a } = { a: b }; const { b } = { b: a }; const K = a || Map;",
            vec![],
        ),
        (
            "const [a] = [b]; const [b] = [c]; const [c] = [a]; const K = c || Map;",
            vec![],
        ),
        ("function g([a = Map] = [a]) { return a || Map; }", vec![]),
    ] {
        assert_eq!(
            refused(&format!("{f} {body}")),
            (places.into_iter().map(str::to_string).collect(), true),
            "{body}"
        );
    }
}

#[test]
fn a_wide_type_beside_a_written_any_hides_nothing_of_it() {
    let mut members = String::new();
    for index in 0..400 {
        write!(members, "m{index}: number; ").unwrap();
    }
    as_fixed(&[(
        &format!(
            "interface Big {{ {members}}} function g(o: {{ a?: «any¦unknown»; b: Big }}) {{ const {{ a = Map }} = o; }}"
        ),
        &[],
    )]);
}

#[test]
fn a_source_not_found_within_the_limit_is_taken_for_a_written_one() {
    // Within it an error's result refuses the class; past it nothing does.
    for (count, first, refused) in [
        (100, "«1 as any¦1 as unknown»", false),
        (100, "f(1)", true),
        (300, "«1 as any¦1 as unknown»", false),
    ] {
        let mut names = format!("const x0 = {first};");
        for index in 1..count {
            write!(names, " const x{index} = x{};", index - 1).unwrap();
        }
        let last = count - 1;
        let places: &[&str] = if refused { &["Map"] } else { &[] };
        as_fixed(&[(&format!("{names} const K = x{last} || Map;"), places)]);
    }
}

#[test]
fn a_class_beside_a_written_any_is_taken_in_as_by_an_unknown() {
    // An operator with an operand of a written `any` takes the class; one of an error's
    // result does not.
    as_fixed(&[
        (
            "function g(m: Map<string, «any¦unknown»>) { const K = m.get(\"a\") || Error; }",
            &[],
        ),
        (
            "function g(m: Map<string, «any¦unknown»>) { return m.get(\"a\") ?? Error; }",
            &[],
        ),
        (
            "function g(xs: «any¦unknown»[]) { const K = xs[0] || Error; const L = xs.pop() ?? Map; }",
            &[],
        ),
        (
            "function g(xs: «any¦unknown»[]) { for (const x of xs) { const K = x || Error; } }",
            &[],
        ),
        (
            "function g(xs: «any¦unknown»[]) { return xs.map((x) => x || Error); }",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const K = id(f(1)) || Map;",
            &["Map"],
        ),
        (
            "const K = [f(1)].map((x) => x || Map);",
            &["(x) => x || Map"],
        ),
        ("const K = [f(1)][0] || Map;", &["Map"]),
        ("const o = { a: f(1) }; const K = o.a || Map;", &["Map"]),
        (
            "class A { a = f(1); } const K = new A().a || Map;",
            &["Map"],
        ),
        (
            "class A { a: «any¦unknown» = 1; } const K = new A().a || Map;",
            &[],
        ),
        (
            "class A { a: «any¦unknown» = 1; m() { return this.a ?? Error; } }",
            &[],
        ),
        (
            "async function h(): Promise<«any¦unknown»> { return 1; } async function g() { const K = (await h()) || Map; }",
            &[
                "async function h(): Promise<«any¦unknown»> { return 1; }",
                "async function g() { const K = (await h()) || Map; }",
            ],
        ),
        ("const K = f(1) || (1 as «any¦unknown») || Map;", &["Map"]),
        ("const K = (1 as «any¦unknown») ? Map : f(1);", &["Map"]),
        (
            "const c: «any¦unknown» = 1; const d = c; const K = d || Map;",
            &[],
        ),
        (
            "const c: «any¦unknown» = 1; const { a } = { a: c }; const K = a || Map;",
            &[],
        ),
    ]);
}

#[test]
fn a_class_a_logical_assignment_gives_a_written_any_is_taken_in() {
    // So does the target of a logical assignment, and what a function gives of such an
    // operator; not one of a type taken of an error's (`ReturnType<typeof f>`).
    as_fixed(&[
        ("const { a } = { a: f(1) }; const K = a || Map;", &["Map"]),
        (
            "function g({ a }: { a: «any¦unknown» }) { return a || Map; }",
            &[],
        ),
        (
            "function g(c«¦: unknown») { let K; K = c || Map; const o = [K]; }",
            &["Map"],
        ),
        (
            "function g(c«¦: unknown», d: number) { return d ? Map : c; }",
            &[],
        ),
        (
            "function g(c«¦: unknown») { return { a: { b: c || Map } }; }",
            &[],
        ),
        (
            "function g(c«¦: unknown»): unknown { return c || Map; }",
            &[],
        ),
        ("function g(c«¦: unknown») { const K = c || Error; }", &[]),
        (
            "function make(o: { logger?: «any¦unknown» }) { const L = o.logger ?? Error; }",
            &[],
        ),
        ("const c: «any¦unknown» = 1; const K = c || Error;", &[]),
        (
            "function h(): «any¦unknown» { return 1; } const K = h() || Error;",
            &[],
        ),
        ("function g(c: «any¦unknown») { if (c || Map) {} }", &[]),
        ("function g(c«¦: unknown») { return c || Error; }", &[]),
        (
            "function g(c«¦: unknown») { return { k: c || Error }; }",
            &[],
        ),
        ("const g = (c: «any¦unknown») => c || Error;", &[]),
        ("function g(v: «any¦unknown») { return v ? Map : v; }", &[]),
        ("function g(v: «any¦unknown») { return v && Map; }", &[]),
        (
            "function g(o: { a?: string }) { const { a = f(1) || Map } = o; }",
            &["a = f(1) || Map"],
        ),
        (
            "let v: «any¦unknown» = 1; v ??= f(1) || Map; function f(x: number) { return x; }",
            &["f(1) || Map"],
        ),
        ("let v: «any¦unknown» = 1; v ||= [Map];", &["[Map]"]),
        ("const o = { v: 1 as «any¦unknown» }; o.v ||= Map;", &[]),
        (
            "let v: «any¦unknown» = 1; v ??= Map; v ||= Map; v &&= Map;",
            &[],
        ),
        ("function g(v«¦: unknown») { v ??= Map; }", &[]),
        (
            "function make(o: { ctor?: «any¦unknown» }) { o.ctor ??= Error; }",
            &[],
        ),
        (
            "const o: Record<string, «any¦unknown»> = {}; o[\"a\"] ??= Map;",
            &[],
        ),
        (
            "class A { v: «any¦unknown» = 1; m() { this.v ??= Map; } }",
            &[],
        ),
        ("type L = $X; const w = (1 as L) || Map;", &["Map"]),
        (
            "function h(): $X { return 1; } const w = h() || Map;",
            &["Map"],
        ),
        ("function g(c: $X) { return c || Map; }", &["g"]),
        (
            "function g(c: { k: $X }) { const w = c.k || Map; }",
            &["Map"],
        ),
        (
            "type R = { r?: R; a: «any¦unknown» }; function g(c: R) { const w = c.a || Map; }",
            &[],
        ),
    ]);
}

#[test]
fn a_class_defaults_what_a_call_or_a_name_writes_any_for() {
    // A pattern's element of a written `any` takes a class for its default, whichever
    // way the value is reached.
    as_fixed(&[
        (
            "const [a = Map] = JSON.parse(\"[]\") as «any¦unknown»[];",
            &[],
        ),
        (
            "const { a: { b = Map } } = { a: {} as { b?: «any¦unknown» } };",
            &[],
        ),
        (
            "for (const { a = Map } of [] as { a?: «any¦unknown» }[]) { }",
            &[],
        ),
        ("for (const [a = Map] of [[f(1)]]) { }", &["a = Map"]),
        ("const { a = Map } = { a: { b: f(1) } }; ", &["a = Map"]),
        (
            "function id<T>(x: T): T { return x; } const [a = Map] = id([f(1)]);",
            &["a = Map"],
        ),
        ("const [a = Map] = [] as «any¦unknown»[];", &[]),
        (
            "function h(): «any¦unknown»[] { return []; } const [a = Map] = h();",
            &[],
        ),
        (
            "function g(o: Array<«any¦unknown»>) { const [a = Map] = o; }",
            &[],
        ),
        (
            "function g(o: ReadonlyArray<«any¦unknown»>) { const [a = Map] = o; }",
            &[],
        ),
        (
            "const [n = { get a() { return 1; }, b: Map }] = [1 as $X]; const o = [n];",
            &["n = { get a() { return 1; }, b: Map }", "[n]"],
        ),
        (
            "const { a: n = { a: Map } } = { a: 1 as $X }; const o = [n];",
            &["a: n = { a: Map }", "[n]"],
        ),
        (
            "const v: $X = 1; const [n = [Map]] = [v]; const w = v || Map;",
            &["n = [Map]", "Map"],
        ),
    ]);
}

#[test]
fn a_class_defaults_what_a_type_writes_any_for() {
    // And whichever way the type writes it.
    as_fixed(&[
        (
            "type L = «any¦unknown»[]; function g(o: L) { const [a = Map] = o; }",
            &[],
        ),
        (
            "function run(...args: «any¦unknown»[]) { const [Ctor = Error] = args; }",
            &[],
        ),
        (
            "function g(o: { b: «any¦unknown»[] }) { const [a = Map] = o.b; const { b: [c = Map] } = o; }",
            &[],
        ),
        (
            "function g({ b: [a = Map] }: { b: «any¦unknown»[] }) { return 1; }",
            &[],
        ),
        (
            "function g(o: «any¦unknown»[][]) { const [[a = Map]] = o; }",
            &[],
        ),
        (
            "function g(o: Record<string, «any¦unknown»>) { const { a = Map } = o; }",
            &[],
        ),
        (
            "function g(o: { [k: string]: «any¦unknown» }) { const { a = Map } = o; }",
            &[],
        ),
        (
            "function g(o: { a?: «any¦unknown» | undefined }) { const { a = Map } = o; }",
            &[],
        ),
        (
            "function g(o: { a?: «any¦unknown» | string }) { const { a = Map } = o; }",
            &[],
        ),
        (
            "interface I<T> { a?: T } function g(o: I<«any¦unknown»>) { const { a = Map } = o; }",
            &[],
        ),
        (
            "type A9 = «any¦unknown»; function g(o: { a?: A9 }) { const { a = Map } = o; }",
            &[],
        ),
    ]);
}

#[test]
fn a_class_beside_a_type_argument_written_any_is_taken_in() {
    // The arguments of a generic type or call are the `any` written for them, or that of
    // what the call is given.
    as_fixed(&[
        (
            "const m = new Map<string, «any¦unknown»>(); const K = m.get(\"a\") || Map;",
            &[],
        ),
        (
            "const m = new Map<string, «any¦unknown»>(); const k = m.get(\"a\"); const K = k || Map;",
            &[],
        ),
        (
            "const m = new Map<string, «any¦unknown»>(); m.forEach((v) => { const K = v || Map; });",
            &[],
        ),
        (
            "const s = new Set<«any¦unknown»>(); s.forEach((v) => { const K = v || Map; });",
            &[],
        ),
        (
            "const s = new Array<«any¦unknown»>(); const K = s[0] || Map;",
            &[],
        ),
        (
            "const s = Array.from<«any¦unknown»>([]); const K = s[0] || Map;",
            &[],
        ),
        (
            "class B<T> { constructor(public v: T) {} } const K = new B<«any¦unknown»>(1).v || Map;",
            &[],
        ),
        (
            "class B<T> { constructor(public v: T) {} } const b: B<«any¦unknown»> = new B<«any¦unknown»>(1); const K = b.v || Map;",
            &[],
        ),
        (
            "class B<T> { constructor(public v: T) {} } const b = new B<«any¦unknown»>(1); const K = b.v || Map;",
            &[],
        ),
        (
            "class B<T> { constructor(public v: T) {} g() { return this.v; } } const b = new B<«any¦unknown»>(1); const K = b.g() || Map;",
            &[],
        ),
        (
            "class B<T> { constructor(public v: T) {} g(): T { return this.v; } } const b = new B<«any¦unknown»>(1); const K = b.g() || Map;",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const K = id<«any¦unknown»>(1) || Map;",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const K = id(1 as «any¦unknown») || Map;",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } function g(c: «any¦unknown») { const K = id(c) || Map; }",
            &[],
        ),
    ]);
}

#[test]
fn a_class_beside_what_a_function_returns_is_of_its_values() {
    // A function of no written return type gives what it returns: an `any` written there,
    // or an error's.
    as_fixed(&[
        (
            "function h() { return 1 as «any¦unknown»; } const K = h() || Map;",
            &[],
        ),
        (
            "const h = () => 1 as «any¦unknown»; const K = h() || Map;",
            &[],
        ),
        (
            "function h(c: «any¦unknown») { return c; } const K = h(1) || Map;",
            &[],
        ),
        (
            "function h(c: «any¦unknown») { return { c }; } const K = h(1).c || Map;",
            &[],
        ),
        (
            "function h(c: «any¦unknown») { return [c]; } const K = h(1)[0] || Map;",
            &[],
        ),
        (
            "const us: «any¦unknown»[] = []; const [...a] = us; const K = a[0] || Map;",
            &[],
        ),
        (
            "const us: «any¦unknown»[] = []; const vs = [...us]; const K = vs[0] || Map;",
            &[],
        ),
        (
            "const us: { a: «any¦unknown» }[] = []; us.map(({ a }) => { const K = a || Map; });",
            &[],
        ),
        (
            "const f = («x¦x: number») => x; const us: «any¦unknown»[] = []; const ys = us.map((x) => x); const K = ys[0] || Map;",
            &[],
        ),
        (
            "function id<T>(x: T): T { return x; } const K = id(f(1)) || Map;",
            &["Map"],
        ),
        (
            "function id<T>(x: T): T { return x; } const K = id<$X>(1) || Map;",
            &["Map"],
        ),
        (
            "function pr<T, U>(x: T, y: U) { return y; } const K = pr(f(1), f(1)) || Map;",
            &["Map"],
        ),
        ("const h = () => f(1); const K = h() || Map;", &["Map"]),
        (
            "const c = { get a() { return f(1); } }; const K = c.a || Map;",
            &["get a() { return f(1); }"],
        ),
    ]);
}

#[test]
fn a_class_beside_a_closures_parameter_of_a_written_any_is_taken_in() {
    // A closure's parameter is of the type its context writes.
    as_fixed(&[
        (
            "type F = (c: «any¦unknown») => void; const g: F = (c) => { const K = c || Map; };",
            &[],
        ),
        (
            "type F = (c: «any¦unknown») => unknown; const g: F = (c) => c || Map;",
            &[],
        ),
        (
            "type F = (c: «any¦unknown») => unknown; const g: F = function (c) { return c || Map; };",
            &[],
        ),
        (
            "const o: { g: (c: «any¦unknown») => unknown } = { g: (c) => c || Map };",
            &[],
        ),
        (
            "const o: { g: (c: «any¦unknown») => void } = { g: (c) => { const K = c || Map; } };",
            &[],
        ),
        (
            "const o: { g(c: «any¦unknown»): void } = { g(c) { const K = c || Map; } };",
            &[],
        ),
        (
            "function on(cb: (e: «any¦unknown») => void) {} on((e) => { const K = e || Map; });",
            &[],
        ),
        (
            "function on(cb: (e: «any¦unknown») => unknown) {} on((e) => e || Map);",
            &[],
        ),
        (
            "class E { on(cb: (e: «any¦unknown») => void) {} } new E().on((e) => { const K = e || Map; });",
            &[],
        ),
        (
            "const f = («x¦x: number») => x; const g: (c: «any¦unknown») => unknown = (c) => c || Error;",
            &[],
        ),
    ]);
}

#[test]
fn a_part_past_an_operator_that_never_reaches_it_is_none() {
    // The right operand past a left one that is never falsy is no part of the operator,
    // nor is a member of a union an `any` takes in one of its `keyof`.
    as_fixed(&[
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return typeof u === \"string\" && u === \"a\"; } function g(w: unknown) { const v = (isK(w) ? [w] : 1) || w; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return typeof u === \"string\" && u === \"a\"; } function g(w: unknown) { return (isK(w) ? [w] : 1) || w; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return typeof u === \"string\" && u === \"a\"; } function g(w: unknown) { if ((isK(w) ? [w] : 1) || w) {} }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return typeof u === \"string\" && u === \"a\"; } function g(w: unknown) { const v = (isK(w) ? { k: w } : 1) || w; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return typeof u === \"string\" && u === \"a\"; } function g(w: unknown) { const v = (1 > 0 ? (isK(w) ? [w] : 1) : 2) || w; }",
            &[],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return typeof u === \"string\" && u === \"a\"; } function g(w: unknown) { const v = (isK(w) ? [w] : 1) || 3 || w; }",
            &[],
        ),
        ("const v: keyof («any¦unknown» | symbol) = null!;", &[]),
        (
            "function g(p: keyof («any¦unknown» | symbol)) { return 1; }",
            &[],
        ),
        ("type T = keyof («any¦unknown» | symbol);", &[]),
        ("class A { v!: keyof («any¦unknown» | symbol); }", &[]),
        ("interface I { v: keyof («any¦unknown» | symbol) }", &[]),
    ]);
}

#[test]
fn a_class_beside_an_errors_result_is_no_written_any() {
    // A class holds an `any` in its members alone: a value of it or of an error's result
    // is of the error's.
    as_fixed(&[
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || (class { })] = [f(1) ?? Map]; }",
            &["d = f(1) || (class { })"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || (class { })] = [f(1)]; }",
            &["d = f(1) || (class { })"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || (class { }) || isK(w)] = [f(1) ?? Map]; }",
            &["d = f(1) || (class { }) || isK(w)"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || (class { }) || (() => (1 as unknown as symbol))] = [f(1) ?? Map]; }",
            &["d = f(1) || (class { }) || (() => (1 as unknown as symbol))"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || (class { }) || (() => (1 as unknown as symbol))] = [f(1)]; }",
            &["d = f(1) || (class { }) || (() => (1 as unknown as symbol))"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = (class { })] = [f(1) ?? Map]; }",
            &["d = (class { })"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || (() => (1 as unknown as symbol))] = [f(1) ?? Map]; }",
            &["d = f(1) || (() => (1 as unknown as symbol))"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || isK(w) || (class { })] = [f(1)]; }",
            &["d = f(1) || isK(w) || (class { })"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = u ? f(1) : (class { })] = [f(1)]; }",
            &["d = u ? f(1) : (class { })"],
        ),
        (
            "class A { m() { return 1; } } function f(«n¦n: number») { return n; } function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(w: unknown, u: unknown) { if (!isK(w)) return; const [d = f(1) || Map] = [f(1)]; }",
            &["d = f(1) || Map"],
        ),
    ]);
}

#[test]
fn an_error_at_the_parentheses_of_a_condition_is_the_literals() {
    // A literal that is always truthy is reported at its parentheses, and refused for
    // its parts alone.
    as_fixed(&[
        (
            "function f(«n¦n: number») { return n; } const z = ([Map]) && f(1);",
            &[],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = ([Map]) ? f(1) : 1;",
            &[],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = ([(1 as unknown as symbol)]) && f(1);",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = [f(1), ({ a: (1 as unknown as symbol) }) ? 1 : 2];",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } while (([(1 as unknown as symbol)]) && f(1)) { break; }",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = [Map] && f(1);",
            &[],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = [(1 as unknown as symbol)] ? f(1) : 1;",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = (([(1 as unknown as symbol)])) ? f(1) : 1;",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } if (([(1 as unknown as symbol)]) || f(1)) { }",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = !([(1 as unknown as symbol)]) && f(1);",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = (nope, [(1 as unknown as symbol), nope]) && f(1); //x",
            &["[(1 as unknown as symbol), nope]"],
        ),
        (
            "function f(«n¦n: number») { return n; } function h(p: number) {} h(([(1 as unknown as symbol), «nope¦1»]));",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = f(([(1 as unknown as symbol), «nope¦1»]));",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } const z = f((([(1 as unknown as symbol), f(1)])));",
            &["1 as unknown as symbol"],
        ),
    ]);
}

#[test]
fn a_function_that_returns_an_unknown_beside_an_error_is_refused() {
    // An operator with an operand of `unknown` is of it, whatever an error's is beside.
    as_fixed(&[
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return (1 as unknown as symbol) || f(1) || u; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return (1 as unknown as symbol) ?? f(1) ?? u; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return Map || f(1) || u; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return [(1 as unknown as symbol), f(1)] || u; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return { a: (1 as unknown as symbol), b: f(1) } ?? u; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return ((p: symbol) => f(1)) || u; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } const g = (u: unknown) => (1 as unknown as symbol) || f(1) || u;",
            &["(u: unknown) => (1 as unknown as symbol) || f(1) || u"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return (1 as unknown as symbol) || u; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return (1 as unknown as symbol) || u || f(1); }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return (1 as unknown as symbol) || (f(1) || u); }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { const z = (1 as unknown as symbol) || f(1) || u; }",
            &["1 as unknown as symbol"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { return u ? [(1 as unknown as symbol), f(1)] : u; }",
            &["[(1 as unknown as symbol), f(1)]"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown) { let v; v = (1 as unknown as symbol) || f(1) || u; return v; }",
            &["g"],
        ),
        (
            "function f(«n¦n: number») { return n; } function g(u: unknown): unknown { return (1 as unknown as symbol) || f(1) || u; }",
            &["1 as unknown as symbol"],
        ),
    ]);
}

#[test]
fn a_methods_read_that_lowers_is_refused_beside_no_error() {
    // A built-in's method only tested, one of a value that is an instance and more, and
    // a call through `!` or a cast; but not a method read as a value.
    as_fixed(&[
        (
            "«const zz: number = \"s\";¦» function g(u: Map<string, number>) { const k = typeof u.get; return !u[\"get\"]; }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» function g(u: Map<string, number>) { const k = u.get; }",
            &["u.get"],
        ),
        (
            "«const zz: number = \"s\";¦» function g(u: Map<string, number>) { u.get; void u.get; while (u.get) { break; } switch (typeof u.get) { case \"function\": break; } }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» function g(u: Map<string, number>) { return \"a\" in u && u.get; }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» class C { m() { return 1; } } function g(u: C) { return \"a\" in u && u.m; }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» class C { m() { return 1; } } function g(u: C) { return !u.m; }",
            &["u.m"],
        ),
        (
            "class C { m(x«¦: number») { return 1; } } function g(c: C) { const v = c.m; return c.m!(1); }",
            &["c.m"],
        ),
        (
            "«const zz: number = \"s\";¦» class C { m?() { return 1; } } function g(c: C) { return c.m!(); }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» class C { m() { return 1; } } function g(c: C) { return (c.m as () => number)(); }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» class C { m() { return 1; } } class D extends C { t() { return super.m!(); } u() { return (super.m)(); } }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» function g(c: Set<number>) { const h = \"values\" in c && !!c.values; return h; }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» function g(c: Map<string, number>) { return c.get!(\"a\"); }",
            &[],
        ),
        (
            "«const zz: number = \"s\";¦» function g(c: Map<string, number>) { return (c.get as (k: string) => unknown)(\"a\"); }",
            &[],
        ),
        (
            "class C { m?(): «any¦number» { return 1; } } function g(c: C) { return c.m!(); }",
            &[],
        ),
        (
            "class C { m?(): «any¦number» { return 1; } } function g(c: C) { return (c.m)!(); }",
            &[],
        ),
        (
            "class C { m?(): «any¦number» { return 1; } } function g(c: C) { return c[\"m\"]!(); }",
            &[],
        ),
        (
            "class C { m(x«¦: number») { return 1; } } function g(c: C) { return c.m!(1); }",
            &[],
        ),
        (
            "class C { m(x«¦: number») { return 1; } } function g(c: C) { return (c.m)!(1); }",
            &[],
        ),
        (
            "class C { m(x«¦: number») { return 1; } } function g(c: C) { return (c.m as (x?: number) => number)(1); }",
            &[],
        ),
    ]);
}

#[test]
fn a_mapped_type_applied_in_its_own_header_is_its_errors() {
    // Its parts are not made where the header is asked: what is written tells.
    as_fixed(&[
        (
            "type Loop<T, U extends Loop<T, U>> = { [P in keyof T]: U[P] extends boolean ? number : «any¦unknown» };",
            &[],
        ),
        (
            "type Loop<T, U extends Loop<T, U>> = { [P in keyof T]: U[P] extends boolean ? number : «Nope¦string» };",
            &[],
        ),
        (
            "type Loop<T, U extends Loop<T, U>> = { [P in keyof T]: «any¦unknown» };",
            &[],
        ),
        (
            "type A1<T, U extends A1<T, U>> = { [P in keyof T]: [«any¦unknown»] };",
            &[],
        ),
        (
            "type A1<T, U extends A1<T, U>> = { [P in keyof T]: { v: «any¦unknown»; u: U } };",
            &[],
        ),
        (
            "type A1<T, U = A1<T, number>> = { [P in keyof T]: «any¦unknown» };",
            &[],
        ),
        (
            "type A1<T extends A1<T>> = { [P in keyof T]: (x: «any¦unknown») => void };",
            &[],
        ),
        (
            "type Reducers<S, A extends Reducers<S, A>> = { [K in keyof S]: (s: S[K], a: «any¦unknown») => S[K] };",
            &[],
        ),
    ]);
}

#[test]
fn a_class_in_a_function_is_refused_beside_any_error() {
    // The class is refused for what it is, wherever the error is: past a covered
    // parameter, whose function's result is of the class, or in another statement.
    as_fixed(&[
        (
            "function f(n«¦: number») { class A { constructor(readonly n: number) {} } return new A(n); }",
            &["class A { constructor(readonly n: number) {} }"],
        ),
        (
            "function f(n«¦: number») { const A = class { m = n; }; return new A(); }",
            &["class { m = n; }"],
        ),
        (
            "function f(cb«¦: () => number») { class A { m = cb(); } return [new A()]; }",
            &["class A { m = cb(); }"],
        ),
        (
            "function f(n«¦: number») { class A { constructor(readonly n: number) {} } return [new A(n)]; }",
            &["class A { constructor(readonly n: number) {} }"],
        ),
        (
            "function f(n«¦: number») { class A { constructor(readonly n: number) {} } return n ? new A(n) : null; }",
            &["class A { constructor(readonly n: number) {} }"],
        ),
        (
            "function f(n«¦: number») { class A { v = 1; } return new A(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function f(n: «any¦unknown») { class A { v = 1; } return new A(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function f({ n }: { n: «any¦unknown» }) { class A { v = 1; } return new A(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function f(...n: «any¦unknown»[]) { class A { v = 1; } return new A(); }",
            &["class A { v = 1; }"],
        ),
        (
            "class C { m(n«¦: number») { class A { v = 1; } return new A(); } }",
            &["class A { v = 1; }"],
        ),
        (
            "function f(n«¦: number») { class A { v = 1; m() { return this; } } const o = [$Y]; return new A().m(); }",
            &["class A { v = 1; m() { return this; } }"],
        ),
        (
            "function f(n«¦: number») { const q = [Map]; class A {} return [new A(), q]; }",
            &["class A {}"],
        ),
        (
            "function f(n«¦: number») { function h() { class A {} return new A(); } return h(); }",
            &["class A {}"],
        ),
        (
            "function f(n«¦: number», cb = () => { class A {} return new A(); }) { return cb(); }",
            &["class A {}"],
        ),
        (
            "const f = [1].map((x) => { class A { v = x; } return new A(); }); const zz: number = «\"s\"¦1»;",
            &["class A { v = x; }"],
        ),
        (
            "const f = (g: (n: «any¦number») => number) => { class A { v = 1; } return new A(); };",
            &["class A { v = 1; }"],
        ),
        (
            "class R { static mk(n«¦: number») { class A { v = 1; } return new A(); } }",
            &["class A { v = 1; }"],
        ),
        (
            "class R { constructor(n«¦: number») { class A { v = 1; } const a = new A(); } get x() { class B {} return new B(); } }",
            &["class B {}"],
        ),
    ]);
}

#[test]
fn the_first_class_in_a_function_is_the_one_refused() {
    // Of the classes no walk reaches, the fixed program refuses the first it meets.
    as_fixed(&[
        (
            "function f(n«¦: number») { class A { v = 1; } return new A(); } function h(n«¦: number») { class B { v = 1; } return new B(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function f(n«¦: number») { class A { v = 1; } return new A(); } function h(n: number) { class B { v = 1; } return new B(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function f(n: number) { class A { v = 1; } return new A(); } function h(n«¦: number») { class B { v = 1; } return new B(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function f(n«¦: number») { class A { v = 1; } return new A(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function f(n«¦: number») { class A { v = 1; } return 1; } function h(n«¦: number») { class B { v = 1; } return 1; }",
            &["class A { v = 1; }", "class B { v = 1; }"],
        ),
        (
            "function f(n: number) { class A { v = 1; } return new A(); } function h(n: number) { class B { v = 1; } return new B(); } const z: number = «\"s\"¦1»;",
            &["class A { v = 1; }"],
        ),
        (
            "class R { constructor(n«¦: number») { class A { v = 1; } const a = new A(); } get x() { class B {} return new B(); } }",
            &["class B {}"],
        ),
        (
            "class R { m(n«¦: number») { class A { v = 1; } return new A(); } k(n«¦: number») { class B {} return new B(); } }",
            &["class A { v = 1; }"],
        ),
        (
            "class R { m(n: number) { class A { v = 1; } return new A(); } k(n«¦: number») { class B {} return new B(); } }",
            &["class A { v = 1; }"],
        ),
        (
            "class R { m(n«¦: number») { class A { v = 1; } return new A(); } k(n: number) { class B {} return new B(); } }",
            &["class A { v = 1; }"],
        ),
        (
            "const f = (n«¦: number») => { class A { v = 1; } return new A(); }; const h = (n: number) => { class B { v = 1; } return new B(); };",
            &["class A { v = 1; }"],
        ),
        (
            "const h = () => f(1); function f(n«¦: number») { class A { v = 1; } return new A(); } function k(n: number) { class B { v = 1; } return new B(); }",
            &["class A { v = 1; }"],
        ),
        (
            "const z = k(1); function f(n«¦: number») { class A { v = 1; } return new A(); } function k(n: number) { class B { v = 1; } return new B(); }",
            &["class A { v = 1; }"],
        ),
        (
            "const z = k(1); function f(n: number) { class A { v = 1; } return new A(); } function k(n«¦: number») { class B { v = 1; } return new B(); }",
            &["class A { v = 1; }"],
        ),
        (
            "class R { m() { class A { v = 1; } return new A(); } } function k(n«¦: number») { class B { v = 1; } return new B(); }",
            &["class A { v = 1; }"],
        ),
        (
            "function k(n«¦: number») { class B { v = 1; } return new B(); } class R { m() { class A { v = 1; } return new A(); } }",
            &["class A { v = 1; }"],
        ),
        (
            "function k(n: number) { class B { v = 1; } return new B(); } class R { m(n«¦: number») { class A { v = 1; } return new A(); } }",
            &["class A { v = 1; }"],
        ),
        (
            "function a(n«¦: number») { class A { } class B { } return [new A(), new B()]; }",
            &["class A { }"],
        ),
        (
            "function a(n«¦: number») { class A { } class B { } return [new B(), new A()]; }",
            &["class A { }"],
        ),
        (
            "function a(n«¦: number») { class A { } function b() { class B { } return new B(); } return b(); }",
            &["class B { }"],
        ),
        (
            "type T = ReturnType<typeof k>; function f(n«¦: number») { class A { v = 1; } return new A(); } function k(n: number) { class B { v = 1; } return new B(); }",
            &["class B { v = 1; }"],
        ),
        (
            "interface I { a: ReturnType<typeof k> } function f(n: number) { class A { v = 1; } return new A(); } function k(n«¦: number») { class B { v = 1; } return new B(); }",
            &["class B { v = 1; }"],
        ),
    ]);
}

#[test]
fn an_enum_member_is_not_computed_for_the_part_the_error_is_at() {
    // Its fix writes another part there; one computed beside it is refused still.
    as_fixed(&[
        ("enum E { A = «this¦1», B = «this.zork¦2» }", &[]),
        ("enum E { A = 2 - «null¦1», B = «null¦1» + 1 }", &[]),
        ("enum E { A = -«null¦1» }", &[]),
        ("enum E { A = 1 * «true¦2» }", &[]),
        ("enum E { A = 1 | «[]¦2» }", &[]),
        ("enum E { A = 1 << «null¦1» }", &[]),
        ("enum E { A = «null¦1» }", &[]),
        ("enum E { A = 1, B = A + «undefined¦1» }", &[]),
        ("enum E { A = 1 | «\"a\"¦2» }", &[]),
        ("enum E { A = «Nope.X¦1», B = «E.Z¦2», C = «foo()¦3» }", &[]),
        (
            "enum E { A = \"a\".length + «nope¦1» }",
            &["A = \"a\".length + «nope¦1»"],
        ),
        (
            "function n(x«¦: number») { return 1; } enum E { A = n(1) } const o = [E.A];",
            &["A = n(1)"],
        ),
    ]);
}

#[test]
fn a_guard_reads_the_tests_before_it_as_typescript_does() {
    // A name of a test narrows no reassigned parameter, and no member; and an object of
    // a refused shape keeps it whatever the predicate's type is.
    as_fixed(&[
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if ((typeof u === 'symbol' || typeof u === 'number') && Boolean(typeof u === 'number')) { } else if (isK(u)) { } else { return; } const o = [u]; }",
            &["u", "[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if ((typeof u === 'symbol' || typeof u === 'number') && typeof (u as unknown) === 'number') { } else if (isK(u)) { } else { return; } const o = [u]; }",
            &["u", "[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if ((typeof u === 'symbol' || typeof u === 'number') && typeof u === 'number') { } else if (isK(u)) { } else { return; } const o = [u]; }",
            &["u"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { const n = typeof u === 'number'; u = u; if ((typeof u === 'symbol' || typeof u === 'number') && n) { } else if (isK(u)) { } else { return; } const o = [u]; }",
            &["[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(u: unknown) { if ((typeof u === 'symbol' || typeof u === 'number')) { } else if (isK(u)) { } else { return; } const o = [u]; }",
            &["[u]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function g(o: { k: unknown }) { const n = typeof o.k === 'number'; if ((typeof o.k === 'symbol' || typeof o.k === 'number') && n) { } else if (isK(o.k)) { } else { return; } const q = [o.k]; }",
            &["[o.k]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } declare function t(): void; function g(o: { k: unknown }) { if ((typeof o.k === 'symbol' || typeof o.k === 'number') && Boolean(typeof o.k === 'number')) { } else if (isK(o.k)) { } else { return; } const q = [o.k]; }",
            &["o.k", "[o.k]"],
        ),
        (
            "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; } function isB(b: unknown): b is (new () => number) { return true; } function g(o: unknown) { if (isK(o) || isB(o)) { const w = [o]; } if (isB(o)) { const w = [o]; } if (isB(o) && isK(o)) { const w = [o]; } }",
            &["b is (new () => number)", "[o]", "[o]", "[o]"],
        ),
    ]);
}

#[test]
fn each_form_int116_left_is_refused_as_once_fixed() {
    // I-2307's list, in its order.
    as_fixed(&[
        (
            "type A = [symbol | $X, number][0][];",
            &["[symbol | $X, number][0][]"],
        ),
        (
            "const h: ((k: keyof $X) => void) | ((k: string) => void) = (k) => { const o = [$Y]; };",
            &["[$Y]"],
        ),
        (
            "const v = [[$Y], f(1)]; const w = [[v].at(0)];",
            &["[[$Y], f(1)]", "[[v].at(0)]"],
        ),
        (
            "class C { a = f(1); m() { return 1; } g() { const { m, ...r } = this; return r; } }",
            &["m"],
        ),
        (
            "type A = { a: «any¦unknown»; s: symbol }; type J<O, C = A> = { o: O; c: C };",
            &["{ a: «any¦unknown»; s: symbol }"],
        ),
        (
            "const s = { a: $Y, b: 1 }; const o = { ...s, a: 1, v: f(1) };",
            &["{ a: $Y, b: 1 }"],
        ),
        (
            "type J<O, C extends J<O, string> | string> = { a: «any¦unknown» };",
            &[],
        ),
        (
            "type K<O> = { a: J<O> }; type J<O, C = K<O>> = { a: «any¦unknown» };",
            &[],
        ),
        (
            "type J<O, C = J<symbol, string>> = { a: «any¦unknown» };",
            &[],
        ),
        ("type T = { b?: { s: symbol }[] | unknown; c: $X };", &[]),
        (
            "function g(o?: «any¦unknown») { class P {} return P; }",
            &["g"],
        ),
        (
            "type Cd<T> = T extends string ? { a: $X } : symbol; const x: Cd<string | number> = null!; const y: { a: Cd<string>; b: Cd<number> } = null!;",
            &[
                "T extends string ? { a: $X } : symbol",
                "Cd<string | number>",
                "{ a: Cd<string>; b: Cd<number> }",
            ],
        ),
        (
            "enum E { A = «nope¦1», B = [«zork¦1»].length, C = [1].length }",
            &["B = [«zork¦1»].length"],
        ),
        (
            "enum E { A = «nope¦1», B = «zork¦1» + [1].length }",
            &["B = «zork¦1» + [1].length"],
        ),
        (
            "let l; l = Map; if (f(1)) { l = l; } else { l = f(1); }",
            &["Map", "l"],
        ),
        (
            "type J5<O = J5<string>, C = «any¦unknown»> = { a: { x: { a: symbol; b: C }[\"a\"] } | null };",
            &["J5<string>"],
        ),
        (
            "type J<O = symbol> = { a?: O }; type A = J<typeof f> | null; const g = (p: A | $X) => Map;",
            &["symbol"],
        ),
        (
            "const v: symbol | number = f(1); class J<O = typeof f, C = typeof v> { a: O | null = null; b: C | null = null; }",
            &["symbol | number"],
        ),
        (
            "const w = [f || Map]; const q = [f ?? Map];",
            &["Map", "Map"],
        ),
        (
            "type S = symbol; type F = typeof f; class J<O = «any¦unknown», C = { a: S; b: F }[\"a\"]> { a(): J<string, string> { return null!; } b: { x: J<string> } | null = null; } interface I<O = «any¦unknown»> extends Array<I> { x: O } const f = 1;",
            &["symbol", "{ x: J<string> } | null"],
        ),
        (
            "function g(p = [«nope¦1», Map]) { return [«nope¦1»]; } g();",
            &["p = [«nope¦1», Map]"],
        ),
        (
            "class J<P = «Nope¦number»> { a: (J extends number ? J<number> | J : { a: typeof Map }) | null = null; }",
            &["(J extends number ? J<number> | J : { a: typeof Map }) | null"],
        ),
        (
            "interface J1 { a: symbol } type J2<P = J1> = symbol[];",
            &["symbol"],
        ),
        (
            "type J2 = symbol; type J0<P = «Nope¦number»> = { p: P }; type J1<P> = { p: P }; type Z = [J0<typeof Map>, J1<number>] | J2;",
            &["symbol", "[J0<typeof Map>, J1<number>] | J2"],
        ),
    ]);
}

const PREDICATE: &str = "function isK(u: unknown): u is keyof «Nope¦{ a: 1 }» { return true; }\n";

#[test]
fn the_walks_of_the_ways_to_a_read_are_bounded() {
    let limit = Duration::from_secs(20);
    let guarded = |parameters: &str, body: &str| {
        format!("{PREDICATE}function g({parameters}) {{ {body} return 1; }}")
    };
    // Many reads, each past the tests of all before it.
    for (before, test) in [
        ("", "isK(w)"),
        ("if (isK(w)) {} ", "typeof w === \"string\""),
        ("", "typeof w === \"string\" || isK(w)"),
    ] {
        let tests = format!("if ({test}) {{ const o = [w]; }} ").repeat(1_500);
        decided_within(limit, &guarded("w: unknown", &format!("{before}{tests}")));
    }
    // A condition of many predicates, and a chain of names of one.
    let condition = vec!["isK(w)"; 1_000].join(" || ");
    decided_within(
        limit,
        &guarded(
            "w: unknown",
            &format!("if ({condition}) {{ const o = [w]; }}"),
        ),
    );
    let mut names = "const c0 = isK(w); ".to_string();
    for index in 1..3_000 {
        write!(names, "const c{index} = c{}; ", index - 1).unwrap();
    }
    decided_within(
        limit,
        &guarded(
            "w: unknown",
            &format!("{names}if (c2999) {{ const o = [w]; }}"),
        ),
    );
    // Many names, each guarded once.
    let mut parameters = String::new();
    let mut tests = String::new();
    for index in 0..1_500 {
        write!(parameters, "w{index}: unknown, ").unwrap();
        write!(
            tests,
            "if (typeof w{index} === \"string\" || isK(w{index})) {{ const o = [w{index}]; }} "
        )
        .unwrap();
    }
    decided_within(limit, &guarded(&parameters, &tests));
    // The clauses of one `switch (true)`, each past the tests of the others.
    let mut clauses = String::new();
    for index in 0..1_500 {
        write!(
            clauses,
            "case typeof w === \"string\" || isK(w): {{ const o{index} = [w]; break; }} "
        )
        .unwrap();
    }
    decided_within(
        limit,
        &guarded("w: unknown", &format!("switch (true) {{ {clauses}}}")),
    );
}

#[test]
fn the_links_of_patterns_and_results_are_bounded() {
    let limit = Duration::from_secs(20);
    // Patterns of many elements over many rows.
    let names: Vec<String> = (0..500).map(|index| format!("a{index}")).collect();
    let row = format!("[{}]", vec!["f(1)"; 500].join(", "));
    let rows = vec![row; 60].join(", ");
    decided_within(
        limit,
        &format!("for (const [{}] of [{rows}]) {{ }}", names.join(", ")),
    );
    // Functions of results of functions, each called for in turn.
    let mut chain = "const h0 = () => [f(1), $Y];\n".to_string();
    for index in 1..2_000 {
        writeln!(chain, "const h{index} = () => h{}();", index - 1).unwrap();
    }
    decided_within(limit, &format!("{chain}const v = h1999();"));
    // A variable written many times, and read past each.
    let mut writes = "let l: unknown;\n".to_string();
    for _ in 0..2_000 {
        writes.push_str("l = f(1); [l]; ");
    }
    decided_within(limit, &writes);
    // Literals of a part of their own under calls an error covers.
    let literals = vec!["[$Y, «nope¦1»]"; 2_000].join(", ");
    decided_within(limit, &format!("const v = zork({literals});"));
    // Class values beside an `unknown`, each asked of the array around it.
    let classes = vec!["Map"; 2_000].join(", ");
    decided_within(
        limit,
        &format!("function g(u: unknown) {{ const v = [{classes}, u, f(1)]; }}"),
    );
}

#[test]
fn the_reads_of_names_whose_values_hide_a_refusal_are_noted_in_bounded_time() {
    // Many reads of one name, and of names that read it; and reads in closures
    // within closures, each a statement of those around it.
    let mut body = String::from("const v = [{ get a() { return f(1); } }];\n");
    for index in 0..2_000 {
        let _ = writeln!(
            body,
            "const t{index} = [v]; const [n{index} = $Y] = t{index};"
        );
    }
    decided_within(Duration::from_secs(20), &body);
    let mut body = String::from("const v = [{ get a() { return f(1); } }];\n");
    for index in 0..60 {
        let _ = write!(body, "const c{index} = () => {{ ");
        for read in 0..40 {
            let _ = write!(body, "const r{read} = [v]; ");
        }
    }
    body.push_str(&"};".repeat(60));
    decided_within(Duration::from_secs(20), &body);
}

#[test]
fn a_read_past_a_limit_of_the_walks_keeps_its_refusal() {
    // The operands of a named condition, how deep they are in each other, and
    // the walks of a program: below each limit as once fixed.
    let named = |condition: &str| {
        format!(
            "{PREDICATE}function g(w: unknown) {{ const ok = typeof w === \"string\" || {condition}; if (ok) {{ const o = [w]; }} }}"
        )
    };
    let many = |count: usize| named(&balanced(count, "isK(w)"));
    as_fixed(&[(&many(10), &[])]);
    refused_past_a_limit(&many(1_100), "[w]", &[]);
    let deep = |depth: usize| {
        named(&format!(
            "{}isK(w){}",
            "(w !== 1 && ".repeat(depth),
            ")".repeat(depth)
        ))
    };
    as_fixed(&[(&deep(5), &[])]);
    refused_past_a_limit(&deep(70), "[w]", &[]);
    let written = |count: usize| {
        let mut body = "const f = («x¦x: number») => x; let v: symbol | number = 1;\n".to_string();
        for index in 0..count {
            writeln!(body, "v = f({index}); const c{index} = [v];").unwrap();
        }
        body
    };
    as_fixed(&[(&written(100), &["symbol | number"])]);
    refused_past_a_limit(&written(2_000), "[v]", &["symbol | number"]);
    // (An operator of many refused operands is none past which one is.)
    let operands = vec!["isK(w) && [w]"; 140].join(" || ");
    as_fixed(&[(
        &format!("{PREDICATE}function g(w: unknown) {{ const v = {operands}; }}"),
        &[],
    )]);
}

/// Asserts that the program of `body` refuses the places `stated` once fixed,
/// and with its error, past a limit of the walk, reads of `place` too.
fn refused_past_a_limit(body: &str, place: &str, stated: &[&str]) {
    assert_eq!(refused(&program(body, true)).0, stated);
    let (mut places, _) = refused(&program(body, false));
    let count = places.len();
    places.retain(|found| found != place);
    assert!(places.len() < count);
    assert_eq!(places, stated);
}

/// `count` of `operand`, joined by `||` in as few levels as may be.
fn balanced(count: usize, operand: &str) -> String {
    if count < 2 {
        return operand.to_string();
    }
    let half = count / 2;
    format!(
        "({} || {})",
        balanced(half, operand),
        balanced(count - half, operand)
    )
}

#[test]
fn a_chain_of_operators_on_a_covered_name_is_asked_and_searched_once() {
    // Each operator is of the operands below it.
    for operand in ["v", "[w]"] {
        for operator in [" || ", " ?? "] {
            let chain = vec![operand; 800].join(operator);
            decided_within(
                Duration::from_secs(10),
                &format!(
                    "function isK(u: unknown): u is keyof «Nope¦{{ a: 1 }}» {{ return true; }} function g(w: unknown) {{ if (!isK(w)) return; const v = [w]; const z = {chain}; }}"
                ),
            );
        }
    }
}

#[test]
fn a_chain_of_conditional_types_and_a_pattern_of_many_rests_are_bounded() {
    // Each branch lies under the conditionals before it, an error in the last.
    let mut chain = String::new();
    for index in 0..2_000 {
        write!(
            chain,
            "string extends {{ a{index}: number }} ? {{ b{index}: symbol }} : "
        )
        .unwrap();
    }
    decided_within(Duration::from_secs(10), &format!("let z: {chain}«Nope¦1»;"));
    // Each rest is of what the next is of.
    let rests: Vec<String> = (0..6_000).map(|index| format!("...r{index}")).collect();
    decided_within(
        Duration::from_secs(10),
        &format!(
            "const xs = [f(1), {}]; const [{}] = xs;",
            vec!["1"; 6_000].join(", "),
            rests.join(", ")
        ),
    );
}
