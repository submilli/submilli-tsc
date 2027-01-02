//! The ways of a condition's left operand that TypeScript's flow lacks
//! (PRF-033, D-1017, the checker's `left_ways`), in both modes: the same
//! script gives the pin's types in `pin` mode, and in `submilli` mode those
//! of rows `coalesce-assignment-narrowing` (O-205: the value of a `??=`, and
//! of a `||=` read elsewhere than as a branch's condition, may be the left
//! side's) and `optional-chain-condition-narrowing` (O-206: a member read of
//! an `a && b` may be read of a falsy `a`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::time::Duration;

use crate::loop_condition_hook_tests::{changed, kept, timed};
use crate::profile_hook_tests::{pin, submilli};

/// `(ok <operator> <test>)` in a function of an `x: string | number` and an
/// `ok` of the type `of`, whose body is `body` with `@` the assignment.
pub(crate) fn assigned(of: &str, assignment: &str, body: &str) -> String {
    format!(
        "function noted(): void {{ }}\nfunction sure(held: unknown): asserts held {{ }}\nfunction f(x: string | number, ok: {of}): void {{ noted(); {} }}",
        body.replace('@', assignment)
    )
}

pub(crate) const TEST: &str = "typeof x === \"string\"";

// ---------------------------------------------------------------------
// `??=` in a condition (O-205)

#[test]
fn the_false_branch_of_a_coalescing_assignment_has_its_falsy_left_side() {
    // In each condition, each way of an operator there.
    let assignment = format!("(ok ??= {TEST})");
    for body in [
        "if (@) { return; } const probe = x;",
        "if (!@) { const probe = x; }",
        "if (!!(@)) { noted(); } else { const probe = x; }",
        "while (@) { return; } const probe = x;",
        "do { noted(); } while (@); const probe = x;",
        "for (; @; ) { return; } const probe = x;",
        "const t = @ ? 1 : (() => { const probe = x; return 2; })();",
    ] {
        // (A closure reads an `x` nothing assigns at its flow.)
        changed(
            &assigned("boolean | null", &assignment, body),
            "number",
            "string | number",
        );
    }
    // An operand of a condition.
    for body in [
        "if (@ || x === 1) { return; } const probe = x;",
        "if (x === 1 || @) { return; } const probe = x;",
        "if (!@ && x !== 1) { const probe = x; }",
        "const t = @ || (() => { const probe = x; return 2; })();",
    ] {
        changed(
            &assigned("boolean | null", &assignment, body),
            "number",
            "string | number",
        );
    }
    // The true branch keeps the way of a truthy left side, as TypeScript has
    // it.
    kept(
        &assigned("boolean | null", &assignment, "if (@) { const probe = x; }"),
        "string | number",
    );
    // The assigned variable itself, whose value the left side's is.
    changed(
        "function two(): \"\" | 2 { return 2; }\nfunction f(p: 0 | 1 | \"\" | 2 | undefined): void { if (!(p ??= two())) { const probe = p; } }",
        "\"\"",
        "\"\" | 0",
    );
}

#[test]
fn a_left_side_that_is_never_falsy_and_present_has_no_way() {
    // By the type stated for the left side: an object's, a true literal's, a
    // property's, a class's.
    let class = "class User { name: string = \"a\"; user: User | null = null; load(): User | null { return null; } \n";
    for source in [
        "interface C { id: string }\ndeclare function open(): C | null;\nfunction f(c: C | null): void { if (!(c ??= open())) { return; } const probe = c; }".to_string(),
        "interface C { id: string }\ndeclare function open(): C | null;\nfunction f(o: { c: C | null }): void { if (!(o.c ??= open())) { return; } const probe = o.c; }".to_string(),
    ] {
        kept(&source, "C");
    }
    kept(
        &format!(
            "{class} get(): void {{ if (!(this.user ??= this.load())) {{ return; }} const probe = this.user; }} }}"
        ),
        "User",
    );
    // The right side's test holds then too.
    for (of, pinned, ours) in [
        ("{ id: string }", "null", "null"),
        ("\"\" | \"a\"", "\"\" | null", "\"\" | \"a\" | null"),
    ] {
        changed(
            &format!(
                "function f(c: {of} | null, d: {of} | null): void {{ if (!(c ??= d)) {{ const probe = d; }} }}"
            ),
            pinned,
            ours,
        );
        changed(
            &format!(
                "function f(c: {of} | null, d: {of} | null): void {{ const r = (c ??= d); if (!r) {{ const probe = d; }} }}"
            ),
            pinned,
            ours,
        );
    }
    // Each type of a falsy value that is there, whatever else is of it.
    for of in [
        "0 | 1",
        "number",
        "\"\" | \"a\"",
        "string",
        "bigint",
        "0n",
        "false",
        "boolean",
    ] {
        changed(
            &format!(
                "type C = {{ id: string }};\nfunction f(c: {of} | C | null, d: C | null): void {{ if (!(c ??= d)) {{ const probe = d; }} }}"
            ),
            "null",
            "C | null",
        );
    }
    changed(
        "type C = { id: string };\nfunction f(c: unknown, d: C | null): void { if (!(c ??= d)) { const probe = d; } }",
        "null",
        "C | null",
    );
    // None of a type with none.
    for of in ["1", "\"a\"", "true", "1n", "symbol", "C[]", "(() => void)"] {
        kept(
            &format!(
                "type C = {{ id: string }};\nfunction f(c: {of} | C | null, d: C | null): void {{ if (!(c ??= d)) {{ const probe = d; }} }}"
            ),
            "null",
        );
    }
    // A left side of no stated type.
    changed(
        &assigned(
            "boolean | null",
            &format!("([ok][0] ??= {TEST})"),
            "if (!@) { const probe = x; }",
        ),
        "number",
        "string | number",
    );
}

#[test]
fn a_coalescing_assignment_elsewhere_than_in_a_condition_adds_no_way() {
    // The value alone is read, or the test is whether it is nullish.
    for body in [
        "const r = @; const probe = x;",
        "@; const probe = x;",
        "noted(), @; const probe = x;",
        "const r = @.valueOf(); const probe = x;",
    ] {
        kept(
            &assigned("boolean | null", &format!("(ok ??= {TEST})"), body),
            "string | number",
        );
    }
}

// ---------------------------------------------------------------------
// The value of a `||=` or a `??=` read elsewhere (O-205)

#[test]
fn the_value_of_an_assignment_read_elsewhere_narrows_nothing_by_its_right_side() {
    for operator in ["||=", "??="] {
        let assignment = format!("(ok {operator} {TEST})");
        for body in [
            "const r = @; if (r) { const probe = x; }",
            "const r = !@; if (!r) { const probe = x; }",
            "const r = @; const s = !!r; if (s) { const probe = x; }",
            "switch (true) { case @: { const probe = x; } }",
            "if ((noted(), @)) { const probe = x; }",
            "sure(@); const probe = x;",
        ] {
            changed(
                &assigned("boolean", &assignment, body),
                "string",
                "string | number",
            );
        }
    }
    // The false branch: of a `||=`, both sides are falsy; of a `??=`, one
    // is.
    let body = "const r = @; if (!r) { const probe = x; }";
    kept(
        &assigned("boolean", &format!("(ok ||= {TEST})"), body),
        "number",
    );
    changed(
        &assigned("boolean | null", &format!("(ok ??= {TEST})"), body),
        "number",
        "string | number",
    );
    // A `||=` within an `&&=` that is a branch's condition.
    changed(
        "function f(x: string | number, a: boolean, b: boolean): void { if (a &&= (b ||= typeof x === \"string\")) { const probe = x; } }",
        "string",
        "string | number",
    );
}

#[test]
fn a_branch_of_an_assignment_and_what_its_left_side_tells_stay() {
    // The condition of a branch, whose left side has its own way.
    let assignment = format!("(ok ||= {TEST})");
    kept(
        &assigned("boolean", &assignment, "if (!@) { const probe = x; }"),
        "number",
    );
    kept(
        &assigned("boolean", &assignment, "if (!(!(@))) { const probe = x; }"),
        "string | number",
    );
    // The truth of the assigned variable, wherever the value is read.
    for operator in ["||=", "??="] {
        kept(
            &format!(
                "function f(s: string | null, d: string | null): void {{ if ((noted(), (s {operator} d))) {{ const probe = s; }} }}\nfunction noted(): void {{ }}"
            ),
            "string",
        );
    }
    // The true branch of an `&&=` has both sides' tests, wherever its value
    // is read (row `and-assignment-narrowing`).
    kept(
        &assigned(
            "boolean",
            &format!("(ok &&= {TEST})"),
            "const r = @; if (r) { const probe = x; }",
        ),
        "string",
    );
}

// ---------------------------------------------------------------------
// A chain of an `a && b` in a condition (O-206)

/// A function of a `q` that may be `""`, whose body is `body`.
pub(crate) fn chained(body: &str) -> String {
    format!(
        "function noted(s: string): void {{ }}\nfunction f(q: \"x\" | \"\" | undefined, r: \"y\" | \"\" | undefined, z: string | undefined, c: boolean): void {{ {body} }}"
    )
}

#[test]
fn a_member_read_of_a_logical_and_may_be_read_of_its_falsy_left_operand() {
    for body in [
        "if ((q && z)?.includes(\"\")) { const probe = q; }",
        "if (!(q && z)?.includes(\"\")) { return; } const probe = q;",
        "if (((q && z))?.includes(\"\")) { const probe = q; }",
        "if ((q && z)?.concat(\"a\").length) { const probe = q; }",
        "if ((q && z)?.concat(\"a\")?.length) { const probe = q; }",
        "if ((q && z)?.[0]) { const probe = q; }",
        "if (c && (q && z)?.includes(\"\")) { const probe = q; }",
        "while ((q && z)?.includes(\"\")) { const probe = q; break; }",
        "const t = (q && z)?.includes(\"\") ? (() => { const probe = q; return 1; })() : 2;",
        "if ((q && (r && z))?.includes(\"\")) { const probe = q; }",
        "if ((q && r && z)?.includes(\"\")) { const probe = q; }",
        // (An argument, which the chain evaluates where the value is
        // there.)
        "if ((q && z)?.includes(((): string => { const probe = q; return probe; })())) { return; }",
    ] {
        changed(&chained(body), "\"x\"", "\"\" | \"x\"");
    }
    // Each operand but the last, whose value the `&&`'s is where it is
    // truthy.
    for body in [
        "if ((q && (r && z))?.includes(\"\")) { const probe = r; }",
        "if ((q && r && z)?.includes(\"\")) { const probe = r; }",
    ] {
        changed(&chained(body), "\"y\"", "\"\" | \"y\" | undefined");
    }
}

#[test]
fn a_chain_whose_left_operand_is_never_falsy_and_present_is_as_typescript_has_it() {
    kept(
        "function f(q: \"x\" | undefined, z: string | undefined): void { if ((q && z)?.includes(\"\")) { const probe = q; } }",
        "\"x\"",
    );
    kept(
        "function f(u: { s?: string } | null): void { if ((u && u.s)?.length) { const probe = u; } }",
        "{ s?: string | undefined; }",
    );
    kept(
        "function f(n: number | null, z: string): void { if ((n && z)?.toString()) { const probe = n; } }",
        "number",
    );
    // An operand that a chain reads itself: what it reads is there.
    kept(
        "function f(u: { s: string } | null, z: string): void { if ((u?.s && z)?.includes(\"\")) { const probe = u; } }",
        "{ s: string; }",
    );
    // A left operand that is never false, and a condition no run comes to.
    kept(
        &chained("if ((true && q)?.includes(\"\")) { const probe = q; }"),
        "\"\" | \"x\" | undefined",
    );
    kept_errors(&chained(
        "return; if ((q && z)?.includes(\"\")) { const probe = q; } if (!(c ??= true)) { return; }",
    ));
    // The branch where the member is falsy, or not read.
    kept(
        &chained("if ((q && z)?.includes(\"\")) { return; } const probe = q;"),
        "\"\" | \"x\" | undefined",
    );
    // A chain that is no condition; an `||`, which reads the member of a
    // truthy left operand; a chain of no logical expression.
    kept(
        &chained("const t = (q && z)?.includes(\"\"); const probe = q;"),
        "\"\" | \"x\" | undefined",
    );
    kept(
        &chained("if ((q || z)?.includes(\"\")) { const probe = q; }"),
        "\"\" | \"x\" | undefined",
    );
    kept(
        &chained("if (q?.includes(\"\")) { const probe = q; }"),
        "\"\" | \"x\"",
    );
    kept(
        &chained("if (q && z?.includes(\"\")) { const probe = q; }"),
        "\"x\"",
    );
}

// ---------------------------------------------------------------------
// What a way leaves as it is

#[test]
fn an_array_that_evolves_does_past_a_way_of_a_left_operand() {
    // A condition of each kind, before the first `push`, after it and in a
    // loop: the array is of what is pushed past it too.
    for condition in ["!(k ??= b)", "(q && z)?.length"] {
        for (body, ty) in [
            (
                "const xs = []; if (@) { noted(); } xs.push(1); const probe = xs;",
                "number[]",
            ),
            (
                "const xs = []; xs.push(1); if (@) { noted(); } xs.push(\"a\"); const probe = xs;",
                "(string | number)[]",
            ),
            (
                "const xs = []; for (const w of [1, 2]) { if (@) { xs.push(w); } } const probe = xs;",
                "number[]",
            ),
            (
                "const xs = []; while (@) { xs.push(1); } xs.push(\"a\"); const probe = xs;",
                "(string | number)[]",
            ),
            (
                "let one; if (@) { one = 1; } else { one = \"a\"; } const probe = one;",
                "string | number",
            ),
        ] {
            kept(
                &format!(
                    "function noted(): void {{ }}\nfunction f(k: boolean | null, b: boolean, q: string, z: string): void {{ {} }}",
                    body.replace('@', condition)
                ),
                ty,
            );
        }
    }
}

// ---------------------------------------------------------------------
// The question of a left side's type

#[test]
fn the_type_stated_for_a_left_side_is_read_where_one_is() {
    let object = "interface C { id: string; next: C | null; c: C | null }\ndeclare function open(): C | null;\n";
    // A path as long as is read has its object's type.
    let path = |accesses: usize| format!("n{}", ".next!".repeat(accesses));
    let long = |accesses: usize| {
        format!(
            "{object}function f(n: C, x: string | number): void {{ if (!({}.c ??= typeof x === \"string\" ? null : null)) {{ return; }} const probe = x; }}",
            path(accesses)
        )
    };
    for accesses in [1, 15, 16, 40] {
        kept(&long(accesses), "string | number");
    }
    let tested = |place: &str, member: &str| {
        format!(
            "{object}class K {{ {member} }}\nconst made = new K();\nfunction outer(): void {{ {place} }}"
        )
    };
    // A private name, whose type is not read: it may be of any value.
    changed(
        &tested(
            "",
            "#c: C | null = null; m(z: C | null): void { if (!(this.#c ??= z)) { const probe = z; } }",
        ),
        "null",
        "C | null",
    );
    // Its declared one, a `this` of an instance; another `this` is none's.
    kept(
        &tested(
            "",
            "c: C | null = null; m(z: C | null): void { if (!(this.c ??= z)) { const probe = z; } }",
        ),
        "null",
    );
    for member in [
        "static c: C | null = null; static { const z = open(); if (!(this.c ??= z)) { const probe = z; } }",
        "static c: C | null = null; static m(z: C | null): void { if (!(this.c ??= z)) { const probe = z; } }",
        "m(this: { c: C | null }, z: C | null): void { if (!(this.c ??= z)) { const probe = z; } }",
    ] {
        changed(&tested("", member), "null", "C | null");
    }
    changed(
        &format!(
            "{object}const o = {{ c: null as C | null, m(z: C | null): void {{ if (!(this.c ??= z)) {{ const probe = z; }} }} }};"
        ),
        "null",
        "C | null",
    );
}

#[test]
fn the_question_of_a_left_sides_type_makes_no_cycle() {
    // The type of the member the left side reads is inferred from the
    // function whose result the walk is asked for: TypeScript asks for the
    // reference alone.
    for source in [
        "class A { user = this.load(); load() { return this.pick(\"a\") === \"a\" ? \"x\" : null; } pick(q: \"a\" | \"\" | null) { if ((this.user && q)?.includes(\"a\")) { return q; } return \"b\"; } }",
        "class A { user = this.load(); load() { return this.pick(\"a\") === \"a\" ? \"x\" : null; } pick(q: \"a\" | \"\" | null) { if (!(this.user ??= null)) { return q; } return \"b\"; } }",
        "function g(x: string | number) { if (!(o.p ??= typeof x === \"string\")) { return x; } return null; }\nfunction h() { return g(1) === null ? true : null; }\nconst o = { p: h() };",
        // (Of a class whose base is asked for by the question's function: by
        // a variable, a parameter, a property.)
        "function mixed<T>(n: T) { return class { m = n; }; }\nfunction mk(x: string | number, a: A) { a; if (!(a.s ??= typeof x === \"string\")) { return x; } return null; }\nclass A extends mixed(mk(1, null as unknown as A)) { s: boolean | null = null; }",
        "declare let known: A;\nknown;\nfunction mixed<T>(n: T) { return class { m = n; }; }\nclass A extends mixed(size(1)) { s: boolean | null = null; }\nfunction size(x: string | number) { if (!(known.s ??= typeof x === \"string\")) { return x; } return null; }",
        "declare let o: { a: A };\no.a;\nfunction mixed<T>(n: T) { return class { m = n; }; }\nclass A extends mixed(size(1)) { s: boolean | null = null; }\nfunction size(x: string | number) { if ((o.a.s && x)?.toString()) { return x; } return null; }",
        "function mixed(n: number) { return class { m = n; }; }\nclass A extends mixed(size(1)) { s: boolean | null = null; }\nfunction size(x: string | number) { const a: A | null = null; if (!((a as unknown as A).s ??= typeof x === \"string\")) { return 1; } return 2; }",
        // (Of a union's property, which asks for the type of each member's:
        // of three members, of two, by a holder, of a generic class, of a
        // getter, of a setter's parameter, of an intersection.)
        "class A { t = 0 as const; s = g(\"a\", null as unknown as O, \"z\"); }\ninterface I { t: 1; s: string | null; }\ninterface J { t: 2; s: string | null; }\ntype O = A | I | J;\nfunction g(y: string | null, o: O, z: string | null) { if ((o.s && z)?.length) { return y; } return null; }",
        "class A { t = 0 as const; s = g(\"a\", null as unknown as A | I, \"z\"); }\ninterface I { t: 1; s: string | null; }\nfunction g(y: string | null, o: A | I, z: string | null) { if ((o.s && z)?.length) { return y; } return null; }",
        "class A { t = 0 as const; s = g(\"a\", null as unknown as H, \"z\"); }\ninterface I { t: 1; s: string | null; }\ninterface H { o: A | I; }\nfunction g(y: string | null, h: H, z: string | null) { if ((h.o.s && z)?.length) { return y; } return null; }",
        "class A<T> { constructor(public v: T) {} s = g(\"a\", null as unknown as A<number> | I, \"z\"); }\ninterface I { t: 1; s: string | null; }\nfunction g(y: string | null, o: A<number> | I, z: string | null) { if ((o.s && z)?.length) { return y; } return null; }",
        "class A { get s() { return g(\"a\", null as unknown as A | I, \"z\"); } }\ninterface I { t: 1; s: string | null; }\nfunction g(y: string | null, o: A | I, z: string | null) { if ((o.s && z)?.length) { return y; } return null; }",
        "const a: string | null = (null as unknown as A).s;\ninterface I { t: 1; s: string | null }\nclass A { t = 0 as const; get s(): string | null { return null; } set s(v: typeof q) { } }\nconst q = g(\"a\", null as unknown as A | I, \"z\");\nfunction g(y: string | null, o: A | I, z: string | null) { if ((o.s && z)?.length) { return y; } return null; }",
        "class A { s = g(\"a\", null as unknown as A & I, \"z\"); }\ninterface I { t: 1; s: string | null; }\nfunction g(y: string | null, o: A & I, z: string | null) { if ((o.s && z)?.length) { return y; } return null; }",
    ] {
        kept_errors(source);
    }
    // Asked while a function's result is, a written type tells, and so does
    // a variable's known by then.
    kept(
        "interface C { id: string }\nclass P { c: C | null = null; q(x: C | null) { if ((this.c && x && this.c)?.id) { const probe = this.c; return probe; } return null; } r = this.q(null); }",
        "C",
    );
    kept(
        "function open() { return { id: \"a\" }; }\nfunction use(d: { id: string } | null) { let k: { id: string } | null = d; if (!(k ??= open())) { return null; } const probe = k; return probe; }\nconst u = use(null);",
        "{ id: string; }",
    );
    // (And the property of a union, by each member's.)
    kept(
        "interface C { id: string }\ninterface I { t: 1; s: C | null }\ninterface J { t: 2; s: C | null }\ninterface K { t: 3; s: C | null }\nclass P { constructor(public o: I | J | K) {} q(x: C | null) { if ((this.o.s && x && this.o.s)?.id) { const probe = this.o.s; return probe; } return null; } r = this.q(null); }",
        "C",
    );
}

#[test]
fn a_super_call_in_the_right_side_has_not_run_where_the_left_one_is_the_value() {
    let program = |of: &str, condition: &str| {
        format!(
            "class B {{ v = 1; }}\nclass D extends B {{ constructor(k: {of} | null) {{ let h = k; if ({condition}) {{ this.v = 3; }} else {{ super(); }} }} }}"
        )
    };
    // Only where a run takes the way of the left side.
    for condition in [
        "!(h ??= (super(), null))",
        "(h && (super(), \"a\"))?.toString()",
    ] {
        kept_errors(&program("{ a: number }", condition));
        let source = program("boolean", condition);
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        let found = submilli(&source).diagnostics;
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(found[0].contains("super"), "{found:?}");
    }
}

/// Asserts that `source` has the pin's errors alone in `submilli` mode.
pub(crate) fn kept_errors(source: &str) {
    assert_eq!(
        submilli(source).diagnostics,
        pin(source).diagnostics,
        "{source}"
    );
}

// ---------------------------------------------------------------------
// Bounds

#[test]
fn many_conditions_of_assignments_and_of_chains_are_walked_in_bounded_time() {
    // Each step reads `x` past all the ones before it.
    let steps = 300;
    let head = "function f(x: string | number, a: boolean | null, q: \"x\" | \"\" | undefined, z: string): void {\n";
    for step in [
        "  if (!(a ??= typeof x === \"string\")) { a = null; }\n",
        "  { const r = (a ||= typeof x === \"string\"); if (r) { a = null; } }\n",
        "  if ((q && typeof x === \"string\" && z || null)?.length) { a = null; }\n",
        "  if ((q && z)?.length) { a = null; }\n",
    ] {
        let source = format!("{head}{}  const probe = x;\n}}\n", step.repeat(steps));
        let (checked, elapsed) = timed(source);
        assert_eq!(
            checked.probes,
            vec!["string | number".to_string()],
            "{step}"
        );
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}: {step}");
    }
}

#[test]
fn a_left_side_of_a_large_union_is_asked_of_once() {
    // Each read's walk meets each condition, which asks whether its left
    // side may be falsy: once, while the function's result is inferred too.
    let members: Vec<String> = (0..900).map(|value| value.to_string()).collect();
    for (condition, result) in [
        ("!(k ??= pick())", ""),
        ("(k && z)?.toString()", ""),
        ("(k && z)?.toString()", ": (string | number)[]"),
    ] {
        let source = format!(
            "type K = {} | null;\nconst got = f(\"a\", null, \"\");\nfunction pick(): 1 | null {{ return null; }}\nfunction noted(): void {{ }}\nfunction f(y: string | number, k: K, z: string){result} {{\n{}  const probe = y;\n  return [{}];\n}}\n",
            members.join(" | "),
            format!("  if ({condition}) {{ noted(); }}\n").repeat(150),
            "y, ".repeat(2000)
        );
        let (checked, elapsed) = timed(source);
        assert_eq!(checked.probes, vec!["string | number".to_string()]);
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert!(
            elapsed < crate::time_limits::time_limit(Duration::from_secs(12)),
            "{elapsed:?}: {condition}"
        );
    }
}

#[test]
fn a_left_side_not_told_yet_does_not_ask_a_whole_union_at_each_walk() {
    let each = |member: fn(usize) -> String| -> String { (0..900).map(member).collect() };
    let one = each(|at| format!("interface I{at} {{ t: {at}; s: boolean | null; }}\n"));
    let two = each(|at| format!("interface I{at} {{ t: {at}; a: A; }}\n"));
    let names = each(|at| format!(" | I{at}"));
    let based = "function mixed<T>(n: T) { return class { m = n; }; }\nclass A extends mixed(f(\"a\", null as unknown as O, \"s\")) { s: boolean | null = null; }\n";
    for (declared, members, first, read) in [
        // The base of `A`, a member of the union, is what is being resolved.
        (based, &one, "A", "o.s"),
        // The type of `A`'s property is.
        (
            "class A { s = (f(\"a\", null as unknown as O, \"s\"), null as boolean | null); }\n",
            &one,
            "A",
            "o.s",
        ),
        // Each is told, and the type of the union's property not made yet.
        (
            "const got = f(\"a\", make(), \"s\");\nfunction make(): O { return { t: 0, s: null }; }\n",
            &one,
            "never",
            "o.s",
        ),
        // The union's property is told, and the one read of it is not.
        (based, &two, "never", "o.a.s"),
    ] {
        let source = format!(
            "function noted(): void {{ }}\n{declared}{members}type O = {first}{names};\nfunction f(y: string | number, o: O, z: string) {{\n{}  const probe = y;\n  return [{}];\n}}\n",
            format!("  if (({read} && z)?.toString()) {{ noted(); }}\n").repeat(400),
            "y, ".repeat(4000)
        );
        let (checked, elapsed) = timed(source);
        assert_eq!(checked.probes, vec!["string | number".to_string()]);
        assert!(elapsed < Duration::from_secs(6), "{elapsed:?}: {declared}");
    }
}

#[test]
fn a_long_chain_of_operands_is_walked_in_bounded_time_and_keeps_every_way() {
    for operands in [3, 15, 16, 17, 400] {
        let source = chained(&format!(
            "if ((q{} && z)?.length) {{ const probe = q; }}",
            " && r".repeat(operands)
        ));
        let (checked, elapsed) = timed(source);
        let expected = "\"\" | \"x\"";
        assert_eq!(checked.probes, vec![expected.to_string()], "{operands}");
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}: {operands}");
    }
    // Nested to the right: past a falsy `r`, `q` is not tested.
    let depth = 200;
    let source = chained(&format!(
        "if ({}(q && z){}?.length) {{ const probe = q; }}",
        "(r && ".repeat(depth),
        ")".repeat(depth)
    ));
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["\"\" | \"x\" | undefined".to_string()]);
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_left_operand_narrowed_before_the_condition_has_no_way_it_cannot_take() {
    // `a` is no `0` there: the chain's truth is its right side's (I-1196).
    let program = |test: &str| {
        format!(
            "function f(a: 0 | 1 | null, v: string | null) {{ {test} if ((a && v)?.toString()) {{ const one: 1 = a; return one; }} return 0; }}"
        )
    };
    for test in [
        "if (a === 0) { return 0; }",
        "if (!a && a !== null) { return 0; }",
    ] {
        let source = program(test);
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        kept_errors(&source);
    }
    // One that may be `0` there still has its way. (So has the target of an
    // assignment, asked of its stated type alone.)
    let assigned = "function f(ok: boolean | null, x: string | number) { if (ok === false) { return \"\"; } if (!(ok ??= typeof x === \"string\")) { return x.toFixed(1); } return \"\"; }";
    for source in [program(""), assigned.to_string()] {
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(submilli(&source).diagnostics.len(), 1, "{source}");
    }
}

#[test]
fn a_way_that_asks_for_the_function_being_inferred_makes_no_cycle() {
    // (I-1196: TS7023 at `g` alone, before.)
    let source = "function g(): 1 | null { return 1; }\nfunction f(n: number) { let y: 0 | 1 | null = f(n); if ((y &&= g())?.toString()) { return y; } return null; }";
    assert_eq!(pin(source).diagnostics, Vec::<String>::new());
    assert_eq!(submilli(source).diagnostics, Vec::<String>::new());
}

#[test]
fn a_value_that_asks_for_the_function_being_inferred_within_it_makes_no_cycle() {
    // The call is an operand of the value, or one of a method (I-1735:
    // TS7023 before, where TypeScript has no error).
    let flag = "function flag(n: number): \"a\" | \"\" | null { return n > 1 ? \"a\" : null; }\n";
    let rest = "if ((y &&= flag(n))?.toString()) { return y; } return null;";
    for source in [
        format!(
            "function f(n: number) {{ if (n < 0) return null; let y: \"a\" | \"\" | null = n > 0 ? f(n - 1) : null; {rest} }}"
        ),
        format!(
            "function f(n: number) {{ if (n < 0) return null; let y: \"a\" | \"\" | null; y = f(n - 1) ?? null; {rest} }}"
        ),
        format!(
            "class C {{ f(n: number) {{ if (n < 0) return null; let y: \"a\" | \"\" | null = this.f(n - 1); {rest} }} }}"
        ),
        format!(
            "class C {{ static f(n: number) {{ if (n < 0) return null; let y: \"a\" | \"\" | null = C.f(n - 1); {rest} }} }}"
        ),
        // A function within the value asks for what it returns.
        format!(
            "function f(n: number) {{ if (n < 0) return null; const g = (h: () => \"a\" | \"\" | null): \"a\" | \"\" | null => h(); let y: \"a\" | \"\" | null = g(() => f(n - 1)); {rest} }}"
        ),
    ] {
        let source = format!("{flag}{source}");
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(
            submilli(&source).diagnostics,
            Vec::<String>::new(),
            "{source}"
        );
    }
    // Through another function it is a cycle still.
    let source = format!(
        "{flag}function h(n: number) {{ return f(n - 1); }}\nfunction f(n: number) {{ if (n < 0) return null; let y: \"a\" | \"\" | null = h(n); {rest} }}"
    );
    assert_eq!(pin(&source).diagnostics, Vec::<String>::new());
    let ours = submilli(&source).diagnostics;
    assert!(
        !ours.is_empty() && ours.iter().all(|one| one.contains("implicitly")),
        "{ours:?}"
    );
}

#[test]
fn a_long_value_before_a_way_is_read_in_bounded_time() {
    let value = "g(1) + ".repeat(3_000);
    let source = format!(
        "function g(n: number): string {{ return \"\"; }}\nfunction f(n: number) {{ let y: string | null = {value} \"\"; {} return null; }}",
        "if ((y &&= g(n))?.toString()) { return y; } ".repeat(200)
    );
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_value_assigned_before_a_way_is_asked_in_any_order_of_the_functions() {
    // `h` has no written result: its call is asked, though nothing has asked
    // for it before.
    let main = "function main(): string { const r = f(\"a\", \"b\"); return String(r); }";
    let h = "function h() { return \"s\"; }";
    for f in [
        "function f(a: string, b: string | null) { let z: string | null = h(); if ((a && b)?.toString()) { return z.length; } return 0; }",
        "function f(a: string | null, b: string | null) { let z: string | null = h(); let k: string | boolean | null = a; if (!(k ??= typeof b === \"string\")) { return z.length; } return 0; }",
        "function f(a: string, b: string | null) { let z: string | null; z = h(); if ((a && b)?.toString()) { return z.length; } return 0; }",
    ] {
        for source in [format!("{main}\n{f}\n{h}"), format!("{h}\n{f}\n{main}")] {
            assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
            assert_eq!(
                submilli(&source).diagnostics,
                Vec::<String>::new(),
                "{source}"
            );
        }
    }
}
