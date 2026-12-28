//! What a condition's value tells of what it tested (PRF-035, D-1118), in
//! both modes: the same script gives the pin's types in `pin` mode, and in
//! `submilli` mode those of rows `and-assignment-narrowing` (O-210: the
//! value of an `a &&= b` read elsewhere than as a branch's condition, a
//! member read of it, and the value of a `??` whose left operand is an `a &&
//! b`, may be a falsy `a`'s), `assigned-condition-old-value` (O-211: the
//! right side of an assignment tests what the variable held before) and
//! `switch-true-truthy-case` (O-212: a `case` of a `switch (true)` that did
//! not run may be truthy).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::time::Duration;

use crate::left_way_hook_tests::{TEST, assigned, chained, kept_errors};
use crate::loop_condition_hook_tests::{changed, kept, timed};
use crate::profile_hook_tests::{pin, submilli};

// ---------------------------------------------------------------------
// The value of an `&&=` (O-210)

#[test]
fn the_false_value_of_an_and_assignment_read_elsewhere_narrows_nothing() {
    let assignment = format!("(ok &&= {TEST})");
    for body in [
        "const r = @; if (!r) { const probe = x; }",
        "const r = !@; if (r) { const probe = x; }",
        "const r = @; const s = !!r; if (!s) { const probe = x; }",
        "switch (true) { case @: break; default: { const probe = x; } }",
        "if (!(noted(), @)) { const probe = x; }",
        "sure(!@); const probe = x;",
    ] {
        changed(
            &assigned("boolean", &assignment, body),
            "number",
            "string | number",
        );
    }
    // Its true value ran the right side.
    for body in [
        "const r = @; if (r) { const probe = x; }",
        "switch (true) { case @: { const probe = x; } }",
        "sure(@); const probe = x;",
        "if (@) { const probe = x; }",
    ] {
        kept(&assigned("boolean", &assignment, body), "string");
    }
    // As a branch's condition its left side has a way of its own.
    kept(
        &assigned("boolean", &assignment, "if (!@) { const probe = x; }"),
        "string | number",
    );
    // One whose left side is never falsy ran the right one.
    kept(
        "function f(o: { a: number }, x: string | number): void { let k: { a: number } | null = o; let h: { a: number } = o; const r = (h &&= typeof x === \"string\" ? o : o); const s = (k && h); if (!r) { const probe = x; } }",
        "string | number",
    );
}

#[test]
fn a_member_read_of_an_and_assignment_may_be_read_of_its_falsy_left_side() {
    let program = |body: &str| {
        format!("function f(k0: \"\" | \"x\"): void {{ let k: \"\" | \"x\" = k0; {body} }}")
    };
    changed(
        &program("if ((k &&= \"x\")?.includes(\"\")) { const probe = k; }"),
        "\"x\"",
        "\"\" | \"x\"",
    );
    changed(
        &program("if (((k &&= \"x\"))?.concat(\"a\")?.length) { const probe = k; }"),
        "\"x\"",
        "\"\" | \"x\"",
    );
    // An `undefined` one is read no member of.
    kept(
        "function f(k0: undefined | \"x\"): void { let k: undefined | \"x\" = k0; if ((k &&= \"x\")?.includes(\"\")) { const probe = k; } }",
        "\"x\"",
    );
}

#[test]
fn a_negated_logical_operand_of_a_member_read_has_its_way() {
    // The value of `!(q || z)` is `false`, which has members, where `q` is
    // `"x"`: the operand's own ways lead past the `!`.
    let read = |test: &str, ty: &str| {
        format!(
            "function f(q: {ty}, z: string, b: boolean): void {{ if (({test})?.toString()) {{ const probe = q; }} }}"
        )
    };
    for test in [
        "b && !(q || z)",
        "b && !!!(q || z)",
        "b && (!(q || z))",
        "b && (b && !(q || z))",
        "b || !(q || z)",
    ] {
        let source = read(test, "\"\" | \"x\"");
        assert_eq!(
            submilli(&source).probes,
            vec!["\"\" | \"x\"".to_string()],
            "{source}"
        );
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
    }
    // What the operand tells soundly stays: a truthy `q` alone runs `z`.
    kept(
        "function f(q: { a: string } | null, z: string): void { if ((q && !(z || q === null))?.toString()) { const probe = q; } }",
        "{ a: string; }",
    );
}

#[test]
fn an_argument_of_a_chain_that_is_no_condition_is_evaluated_of_a_falsy_left_operand_too() {
    for body in [
        "const t = (q && z)?.concat(only(q));",
        "(q && z)?.concat(only(q));",
        "return (q && z)?.concat(only(q));",
        "const t = [(q && (r && z))?.concat(only(q))];",
    ] {
        let source = chained(body).replace(": void {", ": string | undefined | void {")
            + "\nfunction only(q: \"x\"): string { return q; }";
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        let found = submilli(&source).diagnostics;
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(found[0].starts_with("TS2345: "), "{found:?}");
    }
    // One of an operand that is never falsy and there.
    kept_errors(
        "function f(q: \"x\" | undefined, z: string | undefined): string | undefined { return (q && z)?.concat(only(q)); }\nfunction only(q: \"x\"): string { return q; }",
    );
}

#[test]
fn the_value_of_a_coalescing_may_be_a_falsy_operand_of_its_left_one() {
    // Past a right side that never returns.
    let failing = |body: &str| {
        format!(
            "function fail(): never {{ throw new Error(\"a\"); }}\nfunction f(a: \"\" | \"x\", b: \"\" | \"y\" | undefined, c: string | null): void {{ {body} }}"
        )
    };
    for body in [
        "const t = (a && c) ?? (fail(), c); const probe = a;",
        "(a && c) ?? (fail(), c); const probe = a;",
        "const t = (a && c) ?? (fail(), \"d\"); const probe = a;",
        "const t = (a && (c && b)) ?? (fail(), c); const probe = a;",
        "const t = ((a && c) ?? (a && c)) ?? (fail(), c); const probe = a;",
    ] {
        changed(&failing(body), "\"x\"", "\"\" | \"x\"");
    }
    // The last operand, and one that a later one follows.
    changed(
        &failing("const t = (a && b) ?? (fail(), c); const probe = b;"),
        "\"y\"",
        "\"\" | \"y\" | undefined",
    );
    changed(
        &failing("const t = (c || b) ?? (fail(), c); const probe = b;"),
        "\"\" | \"y\" | undefined",
        "\"\" | \"y\" | undefined",
    );
    // One that assigns.
    for body in [
        "if ((b && held) ?? (held = typeof x === \"string\")) { return \"t\"; } const probe = held;",
        "(b && held) ?? (held = typeof x === \"string\"); const probe = held;",
    ] {
        let source = format!(
            "function f(x: string | number, b: boolean, c: boolean | null): string {{ let held: boolean | null = c; {body} return \"f\"; }}"
        );
        assert_eq!(submilli(&source).probes, ["boolean | null"], "{source}");
        assert_ne!(pin(&source).probes, ["boolean | null"], "{source}");
    }
    // A chain that reads the `??`, in a condition.
    changed(
        "function f(q: \"\" | \"x\", z: string | undefined, w: string): void { if (((q && z) ?? (q && w)?.concat(\"a\"))?.includes(\"\")) { const probe = q; } }",
        "\"x\"",
        "\"\" | \"x\"",
    );
    // An operand that is `null` or `undefined` where it is falsy goes to the
    // right side alone; so does one with no logical expression.
    kept(
        "function fail(): never { throw new Error(\"a\"); }\nfunction f(a: { n: number } | null, c: string | null): void { const t = (a && c) ?? (fail(), c); const probe = a; }",
        "{ n: number; }",
    );
    kept(
        "function fail(): never { throw new Error(\"a\"); }\nfunction f(a: \"\" | \"x\" | null, c: null): void { const t = a ?? (fail(), \"d\"); const probe = a; }",
        "\"\" | \"x\"",
    );
}

// ---------------------------------------------------------------------
// A test of the value before the assignment (O-211)

#[test]
fn the_right_side_of_a_condition_tells_nothing_of_what_the_assignment_writes() {
    let boolean = |body: &str| {
        format!(
            "interface O {{ on: boolean; in: O }}\nfunction f(b: boolean, o: O, other: O, c: boolean | null): void {{ {body} }}\nfunction noted(): void {{ }}"
        )
    };
    for (body, finished) in [
        ("if (b = !b) { const probe = b; }", "true"),
        ("if (!(b = !b)) { const probe = b; }", "false"),
        ("while (b = !b) { const probe = b; break; }", "true"),
        ("if ((b = !b) && c) { const probe = b; }", "true"),
        ("if (o.on = !o.on) { const probe = o.on; }", "true"),
        ("if (o[\"on\"] = !o.on) { const probe = o.on; }", "true"),
        ("if ((o.on)! = !o.on) { const probe = o.on; }", "true"),
        ("if (b = (noted(), !b)) { const probe = b; }", "true"),
        ("if (c = (b = !b)) { const probe = b; }", "true"),
    ] {
        changed(&boolean(body), "never", finished);
    }
    changed(
        "function f(b0: string | null): void { let b: string | null | boolean = b0; if (b = b === null) { const probe = b; } }",
        "never",
        "true",
    );
    // Of a logical assignment.
    changed(
        "function f(b0: boolean | null, c: boolean): void { let b: boolean | null = b0; if (b &&= b === null) { const probe = b; } }",
        "never",
        "true",
    );
    // A member of what it writes.
    changed(
        "interface N { v: string | null }\nfunction f(n: N, m: N | null): void { let at: N | null | false = n; if (at = (at.v === null && m)) { const probe = at.v; } }",
        "null",
        "string | null",
    );
}

#[test]
fn the_right_side_of_an_assignment_tells_of_what_it_does_not_write() {
    for (body, narrowed) in [
        (
            "if (b = typeof x === \"string\") { const probe = x; }",
            "string",
        ),
        (
            "if (!(b = typeof x === \"string\")) { const probe = x; }",
            "number",
        ),
        (
            "if (o.a = typeof x === \"string\") { const probe = x; }",
            "string",
        ),
        (
            "const r = (b = typeof x === \"string\"); if (r) { const probe = x; }",
            "string",
        ),
        // (The variable by its own truth.)
        ("if (s = t) { const probe = s; }", "string"),
        ("if ((s = t) !== null) { const probe = s; }", "string"),
        (
            "while ((s = next()) !== null) { const probe = s; }",
            "string",
        ),
        // (Another member of what is written, and the holder of one.)
        ("if (o.a = o.b === \"k\") { const probe = o.b; }", "\"k\""),
        ("if (o.a = !!o.c) { const probe = o.c; }", "string"),
    ] {
        kept(
            &format!(
                "function next(): string | null {{ return null; }}\nfunction f(x: string | number, b: boolean, o: {{ a: boolean; readonly b: \"k\" | \"l\"; readonly c: string | null }}, s: string | null, t: string | null): void {{ {body} }}"
            ),
            narrowed,
        );
    }
}

// ---------------------------------------------------------------------
// A `case` of a `switch (true)` (O-212)

/// `body` in a function of a `q` that may be `undefined`, with `@` the
/// `switch (true)` of `cases`.
fn cases(body: &str) -> String {
    format!(
        "interface R {{ kind: \"a\" | \"b\"; ok: boolean; name: string | true | null }}\nfunction isText(v: unknown): v is string {{ return typeof v === \"string\"; }}\nfunction f(x: string | number, b: boolean, q: \"x\" | undefined, m: true | \"x\" | null, r: R, n: number): void {{ switch (true) {{ {body} }} }}\nfunction noted(): void {{ }}"
    )
}

#[test]
fn a_case_whose_test_may_be_truthy_and_not_true_narrows_nothing_by_it_where_it_did_not_run() {
    for (body, pinned, finished) in [
        (
            "case (b || q): break; default: { const probe = q; }",
            "undefined",
            "\"x\" | undefined",
        ),
        (
            "case (b || q): break; case b: { const probe = q; }",
            "undefined",
            "\"x\" | undefined",
        ),
        (
            "case (b || q): break; case n > 2: { const probe = q; }",
            "undefined",
            "\"x\" | undefined",
        ),
        (
            "default: { const probe = q; break; } case (b || q): break;",
            "undefined",
            "\"x\" | undefined",
        ),
        (
            "case (noted(), (b || q)): break; default: { const probe = q; }",
            "undefined",
            "\"x\" | undefined",
        ),
        // The variable itself: not `true`.
        (
            "case m: break; default: { const probe = m; }",
            "null",
            "\"x\" | null",
        ),
        (
            "case (m)!: break; default: { const probe = m; }",
            "null",
            "\"x\" | null",
        ),
        (
            "case r.name: break; default: { const probe = r.name; }",
            "string | null",
            "string | null",
        ),
        // A test that a truthy value follows.
        (
            "case (b === true || (typeof x === \"string\" ? m : m)): break; default: { const probe = m; }",
            "\"x\" | true | null",
            "\"x\" | true | null",
        ),
        (
            "case (m = m === \"x\" ? null : m): break; default: { const probe = m; }",
            "null",
            "\"x\" | true | null",
        ),
        // An `||=` whose left side may be such a value.
        (
            "case (m ||= typeof x === \"string\" || null): break; default: { const probe = x; }",
            "number",
            "string | number",
        ),
        (
            "case (m ??= typeof x === \"string\" || null): break; default: { const probe = x; }",
            "number",
            "string | number",
        ),
    ] {
        changed(&cases(body), pinned, finished);
    }
    // Through a `const` that holds the test.
    changed(
        "function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; switch (true) { case c: break; default: { const probe = q; } } }",
        "undefined",
        "\"x\" | undefined",
    );
}

#[test]
fn what_a_case_that_did_not_run_tells_soundly_stays() {
    for (body, narrowed) in [
        (
            "case typeof x === \"string\": break; default: { const probe = x; }",
            "number",
        ),
        (
            "case isText(x): break; default: { const probe = x; }",
            "number",
        ),
        (
            "case !(typeof x === \"string\"): break; default: { const probe = x; }",
            "string",
        ),
        (
            "case typeof x === \"string\" || b: break; default: { const probe = x; }",
            "number",
        ),
        ("case b: break; default: { const probe = b; }", "false"),
        (
            "case r.kind === \"a\": break; default: { const probe = r.kind; }",
            "\"b\"",
        ),
        (
            "case r.ok: break; default: { const probe = r.ok; }",
            "false",
        ),
        (
            "case !!(b || q): break; default: { const probe = q; }",
            "undefined",
        ),
        (
            "case (b || q) !== undefined: break; default: { const probe = b; }",
            "boolean",
        ),
        // The operands of a test that may be truthy: `x` is no string where
        // the first one is not `true`.
        (
            "case (typeof x === \"string\" || q): break; default: { const probe = x; }",
            "number",
        ),
        (
            "case (typeof x === \"string\" || q)!: break; default: { const probe = x; }",
            "number",
        ),
        // The clause that runs.
        (
            "case (typeof x === \"string\" && b): { const probe = x; }",
            "string",
        ),
        ("case m: { const probe = m; }", "\"x\" | true"),
    ] {
        kept(&cases(body), narrowed);
    }
    kept(
        "type S = { ok: true; v: string } | { ok: false; e: number };\nfunction f(s: S): void { switch (true) { case s.ok: break; default: { const probe = s.e; } } }",
        "number",
    );
    kept(
        "function f<T extends boolean>(t: T, x: string | number): void { switch (true) { case typeof x === \"string\" || t: break; default: { const probe = x; } } }",
        "number",
    );
}

// ---------------------------------------------------------------------
// The question of an operand's type (I-904)

#[test]
fn a_variables_first_value_tells_while_another_type_is_inferred() {
    // `b`'s type asks for `d`'s in the loop, whose way past `a ??= d` asks
    // what `a` may be.
    let program = |functions: &str, value: &str| {
        format!(
            "type C = {{ id: number }};\nfunction pass<T>(v: T): T {{ return v; }}\nfunction open(): C | null {{ return null; }}\n{functions}\nfunction f(n: number): void {{ let d: C | \"s\" | null = \"s\"; while (n > 0) {{ const b = pass(d); const t: \"s\" | null = b; d = open(); let a = {value}; if (a ??= d) {{ return; }} }} }}"
        )
    };
    for (functions, value) in [
        ("", "open()"),
        ("", "(open())"),
        ("", "open() as C | null"),
        ("const box: { c: C | null } = { c: null };", "box.c"),
        (
            "const box = { c: 1 }; declare const typed: C | null;",
            "typed",
        ),
        (
            "class K { static open(): C | null { return null; } }",
            "K.open()",
        ),
    ] {
        let source = program(functions, value);
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(
            submilli(&source).diagnostics,
            Vec::<String>::new(),
            "{source}"
        );
    }
    // Of a function with no written result, which may ask for `b` in turn,
    // no answer: the wider type, an error and no cycle.
    let source = program("function made() { return open(); }", "made()");
    assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
    let found = submilli(&source).diagnostics;
    assert!(
        found.iter().all(|error| error.starts_with("TS2322: ")),
        "{found:?}"
    );
}

#[test]
fn a_first_value_of_a_literal_constant_tells_the_widened_type() {
    // `a` is a `boolean`, which `false` is written to: the way past its right
    // side stays open (`got.toFixed` is of a `string` in JavaScript).
    for (declared, value) in [
        ("", "yes"),
        ("", "yes!"),
        ("const same = yes;", "same"),
        ("class K { static readonly k = true; }", "K.k"),
        (
            "class I { readonly k = true; } const i: I = new I();",
            "i.k",
        ),
    ] {
        for test in [
            "if (a ??= typeof q === \"string\") { return 1; } return q;",
            "const r = (a &&= typeof q === \"string\"); if (!r) { return q; } return 1;",
        ] {
            let source = format!(
                "const got = pick(false, \"s\"); const probe = got;\nfunction pick(from: boolean, q: string | number) {{ const yes = true; {declared} let a = {value}; a = from; {test} }}"
            );
            changed(&source, "number", "string | number");
        }
    }
}

#[test]
fn a_case_that_calls_an_inferred_guard_narrows_though_another_type_is_inferred() {
    let guard = "type Cat = { k: \"cat\"; c: number }; type Dog = { k: \"dog\"; d: number };\nfunction isDog(p: Cat | Dog) { return p.k === \"dog\"; }\nfunction big(n: number) { return n > 3; }\n";
    for test in [
        "isDog(p)",
        "(isDog(p))",
        "isDog(p) || b",
        "b || isDog(p)",
        "big(1) || p.k === \"dog\"",
    ] {
        kept(
            &format!(
                "{guard}export function f(p: Cat | Dog, b: boolean): number {{ switch (true) {{ case {test}: return 1; default: {{ const cat = p; const probe = cat; return cat.c; }} }} }}"
            ),
            "Cat",
        );
    }
    // With the result of `f` inferred before its body is checked.
    for test in ["isDog(p)", "isDog(p) || b"] {
        kept_errors(&format!(
            "{guard}const got = f({{ k: \"cat\", c: 1 }}, false);\nfunction f(p: Cat | Dog, b: boolean) {{ switch (true) {{ case {test}: return 1; default: return p.c; }} }}\nconst n: number = got;"
        ));
    }
    // An operand that is no guard and may be truthy leaves its own side.
    changed(
        &format!(
            "{guard}export function f(p: Cat | Dog, s: string | null): void {{ switch (true) {{ case s || isDog(p): break; default: {{ const probe = p; }} }} }}"
        ),
        "Cat",
        "Cat | Dog",
    );
}

#[test]
fn the_question_of_an_operands_members_makes_no_cycle() {
    // To ask for the members of an `A` asks for its base, the call whose
    // result is being inferred.
    let classes = "function mixed(n: number) { return class { m: number = n; }; }\ninterface I extends A { (): string }\nclass A extends mixed(size(1, null)) { q: number = 1 }\n";
    for body in [
        "let x = n > 0 ? \"a\" : null; if (c && (c() && y)?.concat(\"a\")) { return x === null ? 1 : 2; } return n;",
        "let x = n > 0 ? \"a\" : null; if ((c && y)?.concat(\"a\")) { return x === null ? 1 : 2; } return n;",
        "let x = n > 0 ? 1 : 2; const t = (c && y)?.concat(\"a\" + x); if (t) { return x; } return n;",
    ] {
        kept_errors(&format!(
            "{classes}function size(n: number, c: I | null, y?: string) {{ {body} }}"
        ));
    }
    for body in [
        "switch (true) { case c() || b: return x; default: return n; }",
        "let k = c; const r = (k &&= c); if (!r) { return x; } return n;",
        "let k = c; if (!(k ??= c)) { return x; } return n;",
    ] {
        let classes = classes.replace("size(1, null)", "size(1, null!)");
        kept_errors(&format!(
            "{classes}function size(n: number, c: I, b?: boolean) {{ let x = n > 0 ? 1 : 2; {body} }}"
        ));
    }
}

#[test]
fn the_question_of_an_operands_type_makes_no_cycle() {
    for source in [
        // A `case` whose test calls the function being inferred.
        "function a(x: string | number, q: \"x\" | undefined) { switch (true) { case (b(x) || q): return 1; default: return typeof q; } }\nfunction b(x: string | number) { return a(x, undefined) === 1; }",
        "class A { on = this.pick(\"a\"); pick(q: \"a\" | undefined) { switch (true) { case (this.on || q): return true; default: return q === undefined; } } }",
    ] {
        kept_errors(source);
    }
}

// ---------------------------------------------------------------------
// Bounds

#[test]
fn conditions_of_many_operands_are_walked_in_bounded_time() {
    let many = 400;
    let head = "function fail(): never { throw new Error(\"a\"); }\nfunction f(x: string | number, b: boolean, q: \"\" | \"x\", r: \"\" | \"y\" | undefined, s: string | null): void {";
    for (body, probed) in [
        // A chain of each operator, in a `case` and left of a `??`.
        (
            format!(
                "switch (true) {{ case ({}q): break; default: {{ const probe = q; }} }}",
                "b || ".repeat(many)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "switch (true) {{ case ({}q): break; default: {{ const probe = q; }} }}",
                "b && ".repeat(many)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "const t = ({}s) ?? (fail(), s); const probe = q;",
                "q && r && ".repeat(many)
            ),
            "\"\" | \"x\"",
        ),
        // Nested to the right, and one in another.
        (
            format!(
                "switch (true) {{ case {}q{}: break; default: {{ const probe = q; }} }}",
                "(b || (b && ".repeat(100),
                "))".repeat(100)
            ),
            "\"\" | \"x\"",
        ),
        (
            format!(
                "const t = {}(q && s){}; const probe = q;",
                "(".repeat(150),
                " ?? (r && s) ?? (fail(), s))".repeat(150)
            ),
            "\"\" | \"x\"",
        ),
        // Many of them, each read past all before it.
        (
            format!(
                "{} const probe = x;",
                "switch (true) { case (b || q): break; default: { x; } } ".repeat(300)
            ),
            "string | number",
        ),
        (
            format!("{} const probe = b;", "if (b = !b) { b; } ".repeat(400)),
            "boolean",
        ),
        (
            format!(
                "{} const probe = q;",
                "(q && s)?.concat(q); (q && s) ?? r; ".repeat(300)
            ),
            "\"\" | \"x\"",
        ),
    ] {
        let start: String = body.chars().take(80).collect();
        let (checked, elapsed) = timed(format!("{head} {body} }}"));
        assert_eq!(checked.probes, vec![probed.to_string()], "{start}");
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}: {start}");
    }
}

#[test]
fn an_operand_narrowed_before_the_condition_is_asked_of_its_own_type() {
    // What the operand is there, not what the program states for it
    // (I-1196): each keeps TypeScript's narrowing. (While no other type is
    // being inferred, as the function's own result is without its type.)
    let head = "type O = { m: boolean | \"x\" };\n";
    for source in [
        "function f(m: boolean | \"x\", x: string | number): string { if (typeof m === \"boolean\") { switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } } return \"\"; }",
        "function f(m: boolean | \"x\", x: string | number): string { if (m === \"x\") { return \"\"; } switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } return \"\"; }",
        "function f(m: Record<string, boolean>, k: string, x: string | number): string { switch (true) { case m[k] || typeof x === \"string\": break; default: { return x.toFixed(1); } } return \"\"; }",
    ] {
        let source = format!("{head}{source}");
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(
            submilli(&source).diagnostics,
            Vec::<String>::new(),
            "{source}"
        );
    }
    // One that may be truthy and not `true` where it stands still narrows
    // nothing; so does one that a function, or another name of its object,
    // may have written since the test, whose narrowing is stale, one that the
    // test writes, and one that may be an object of two types.
    for source in [
        "function f(m: boolean | \"x\", w: boolean | \"x\", x: string | number): string { if (m === (m = w, false)) { switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } } return \"\"; }",
        "function f(m: { a: number } | 0 | true, y: { b: number } | true, x: string | number): string { switch (m) { case y: { switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } } } return \"\"; }",
        "let m: boolean | \"x\" = false;\nfunction flip(): void { m = \"x\"; }\nfunction f(x: string | number): string { if (m === \"x\") { return \"\"; } flip(); switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } return \"\"; }",
        "function f(b: boolean | \"x\", x: string | number): string { let m: boolean | \"x\" = b; const flip = (): void => { m = \"x\"; }; if (m === \"x\") { return \"\"; } flip(); switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } return \"\"; }",
        "function f(o: O, x: string | number): string { if (typeof o.m !== \"boolean\") { return \"\"; } switch (true) { case o.m || typeof x === \"string\": break; default: { return x.toFixed(1); } } return \"\"; }",
        "function f(m: boolean | \"x\", x: string | number): string { switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } return \"\"; }",
        "function f(m: boolean | \"x\" | null, x: string | number): string { if (m !== null) { switch (true) { case m || typeof x === \"string\": break; default: { return x.toFixed(1); } } } return \"\"; }",
        "function f(o: O, p: O, x: string | number): string { if (typeof o.m !== \"boolean\") { return \"\"; } switch (true) { case p.m || typeof x === \"string\": break; default: { return x.toFixed(1); } } return \"\"; }",
    ] {
        let source = format!("{head}{source}");
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert!(
            matches!(submilli(&source).diagnostics.as_slice(), [one] if one.contains("toFixed")),
            "{source}\n{:?}",
            submilli(&source).diagnostics
        );
    }
}

#[test]
fn an_operand_whose_walk_is_told_is_asked_while_another_type_is_inferred() {
    // The function's own result is inferred, or a `const`'s type within the
    // clause: the operand is what TypeScript narrows it to, where the walk
    // back to it asks for no type that is not told (I-1735).
    let head = "function note(s: string): void { }\nfunction yes(): boolean { return true; }\n";
    let clause = "switch (true) { case m || typeof x === \"string\": break; default: return x.toFixed(1); } return \"\";";
    let of = |body: &str| {
        format!(
            "{head}function f(m: boolean | \"x\", c: boolean, n: number, x: string | number) {{ {body} {clause} }}"
        )
    };
    for body in [
        "if (m === \"x\") return \"\";",
        "if (m == \"x\") { note(\"a\"); return \"\"; } note(\"b\");",
        "note(\"a\"); if (typeof m !== \"boolean\") return \"\";",
        "if (c && m === \"x\") return \"\"; if (!(m !== \"x\")) return \"\";",
        "const isX = m === \"x\"; if (isX) return \"\";",
        "switch (m) { case \"x\": return \"\"; }",
        "let q = 1; q = 2; if (q > 1) { q = 3; } if (m === \"x\") return \"\";",
    ] {
        let source = of(body);
        for checked in [pin(&source), submilli(&source)] {
            assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
        }
    }
    let within = format!(
        "{head}function f(m: boolean | \"x\", x: string | number): void {{ if (m === \"x\") return; switch (true) {{ case m || typeof x === \"string\": break; default: {{ const probe = x; }} }} }}"
    );
    assert_eq!(pin(&within).probes, ["number"]);
    assert_eq!(submilli(&within).probes, ["number"]);
    // One that may be `"x"` there; and one of a walk that is not told: a loop,
    // a `finally`, a comparison with another value or the function's own
    // result, a guard's call, an assertion's: the stated type, as before.
    for body in [
        "",
        "if (m === true) return \"\";",
        "while (n-- > 0) { note(\"\"); } if (m === \"x\") return \"\";",
        "try { note(\"\"); } finally { note(\"\"); } if (m === \"x\") return \"\";",
        "if (m === (c ? \"x\" : \"x\")) return \"\";",
        "if (((v: unknown): v is \"x\" => v === \"x\")(m)) return \"\";",
    ] {
        let source = of(body);
        let ours = submilli(&source).diagnostics;
        assert!(
            matches!(ours.as_slice(), [one] if one.contains("toFixed")),
            "{source}\n{ours:?}"
        );
    }
    // A cycle that TypeScript has not is none here.
    let source = "function g(m: boolean | \"x\") { return f(m, 1) + \"!\"; }\nfunction f(m: boolean | \"x\", x: string | number) { if (m === \"x\") return \"\"; if (m === (g(m) === \"!\")) return \"t\"; switch (true) { case m || typeof x === \"string\": break; default: return String(x); } return \"s\"; }";
    assert_eq!(pin(source).diagnostics, Vec::<String>::new());
    assert_eq!(submilli(source).diagnostics, Vec::<String>::new());
}

#[test]
fn operands_past_many_tests_are_read_in_bounded_time() {
    // Each of 300 clauses past 300 tests; the walk of each operand is read
    // so far, and once.
    let tests = "if (m === \"x\") { note(\"\"); } ".repeat(300);
    let clauses =
        "switch (true) { case m || typeof x === \"string\": break; default: break; } ".repeat(300);
    let source = format!(
        "function note(s: string): void {{ }}\nfunction f(m: boolean | \"x\", x: string | number) {{ {tests} {clauses} return 1; }}"
    );
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}
