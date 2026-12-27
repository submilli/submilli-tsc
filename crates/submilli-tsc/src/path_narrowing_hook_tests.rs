//! Row `path-narrowing-across-calls` (O-136 as amended by D-1015) in both
//! modes: a property path keeps TypeScript's narrowing past a call, past a
//! write of a property the path reads through another reference and past a
//! write by a key that is no literal, between the test (or the assignment)
//! and the read. The back end checks the value at the read's use
//! (`tests/lowering_structures.rs`, the parity scripts `1020_path_*` on).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::time::{Duration, Instant};

use crate::profile_hook_tests::{Checked, has, pin, submilli};

/// The types of the declarations named `probe` in each mode.
fn probes(source: &str) -> (Vec<String>, Vec<String>) {
    let Checked {
        probes: pinned,
        diagnostics,
    } = pin(source);
    assert_eq!(diagnostics, Vec::<String>::new(), "pin: {source}");
    let Checked { probes, .. } = submilli(source);
    (pinned, probes)
}

/// Asserts that the probes of `source` are `narrowed` in both modes (the
/// `submilli` mode's errors aside: another read's or another rule's).
fn kept_probes(source: &str, narrowed: &str) {
    assert_eq!(
        probes(source),
        (vec![narrowed.to_string()], vec![narrowed.to_string()]),
        "{source}"
    );
}

/// Asserts that the probes of `source` are `narrowed` in both modes, with
/// no error in either.
fn kept(source: &str, narrowed: &str) {
    kept_probes(source, narrowed);
    assert_eq!(
        submilli(source).diagnostics,
        Vec::<String>::new(),
        "submilli: {source}"
    );
}

const BOX: &str =
    "type Box = { v: number | null; w: number };\nfunction clear(b: Box): void { b.v = null; }\n";

/// `body` in a function of two boxes `o` and `p`, after [`BOX`].
fn boxed(body: &str) -> String {
    format!("{BOX}function f(o: Box, p: Box): void {{\n{body}\n}}\n")
}

// ---------------------------------------------------------------------
// The call

#[test]
fn the_rows_program_is_accepted_in_both_modes() {
    // `clear(b)` makes `b.v` null after the test: the read is a number to
    // TypeScript, and the run checks it.
    let source = format!(
        "{BOX}function f(b: Box): number {{\n  if (b.v !== null) {{\n    clear(b);\n    return b.v + 0;\n  }}\n  return 0;\n}}\n"
    );
    assert_eq!(pin(&source).diagnostics, Vec::<String>::new());
    assert_eq!(submilli(&source).diagnostics, Vec::<String>::new());
}

#[test]
fn a_call_between_a_test_and_a_read_keeps_the_narrowing() {
    kept_probes(
        &boxed("  if (o.v !== null) {\n    clear(p);\n    const probe = o.v;\n  }"),
        "number",
    );
    // A `new` and a tagged template are calls too.
    kept_probes(
        &format!(
            "class C {{}}\n{}",
            boxed("  if (o.v !== null) {\n    new C();\n    const probe = o.v;\n  }")
        ),
        "number",
    );
    kept_probes(
        &boxed(
            "  const tag = (s: TemplateStringsArray): string => s[0];\n  if (o.v !== null) {\n    tag`x`;\n    const probe = o.v;\n  }",
        ),
        "number",
    );
    // A call in the read's own expression, before the read.
    kept_probes(
        &boxed("  if (o.v !== null) {\n    const probe = (clear(p), o.v);\n  }"),
        "number",
    );
}

#[test]
fn a_call_after_an_assignment_of_the_path_keeps_its_narrowing() {
    kept_probes(
        &boxed("  o.v = 5;\n  clear(p);\n  const probe = o.v;"),
        "number",
    );
}

#[test]
fn a_test_or_an_assignment_after_the_call_narrows() {
    kept(
        &boxed("  clear(p);\n  if (o.v !== null) {\n    const probe = o.v;\n  }"),
        "number",
    );
    kept(
        &boxed("  clear(p);\n  o.v = 5;\n  const probe = o.v;"),
        "number",
    );
    // A read in a call's arguments is before the call.
    kept(
        &boxed(
            "  if (o.v !== null) {\n    const probe = o.v;\n    clear(probe === 0 ? p : o);\n  }",
        ),
        "number",
    );
}

#[test]
fn an_assertion_call_narrows_past_its_own_call() {
    kept(
        &boxed(
            "  if (o.v === null) { return; }\n  check(o.v);\n  const probe = o.v;\n}\nfunction check(n: unknown): asserts n is number {\n  if (typeof n !== \"number\") { throw new Error(\"n\"); }",
        ),
        "number",
    );
    kept(
        &format!(
            "{BOX}function check(n: unknown): asserts n is number {{\n  if (typeof n !== \"number\") {{ throw new Error(\"n\"); }}\n}}\nfunction f(o: Box): void {{\n  check(o.v);\n  const probe = o.v;\n}}\n"
        ),
        "number",
    );
}

#[test]
fn a_call_on_one_branch_keeps_the_narrowing_after_the_join() {
    kept_probes(
        &boxed(
            "  if (o.v !== null) {\n    if (o.w > 0) {\n      clear(p);\n    }\n    const probe = o.v;\n  }",
        ),
        "number",
    );
}

#[test]
fn a_member_of_this_keeps_its_narrowing_past_a_call() {
    kept_probes(
        "class C {\n  v: number | null = null;\n  log(): void {}\n  m(): void {\n    if (this.v !== null) {\n      this.log();\n      const probe = this.v;\n    }\n  }\n}\n",
        "number",
    );
}

#[test]
fn a_destructured_property_keeps_its_narrowing_past_a_call() {
    kept_probes(
        &boxed(
            "  if (o.v !== null) {\n    clear(p);\n    const { v } = o;\n    const probe = v;\n  }",
        ),
        "number",
    );
}

#[test]
fn a_path_by_a_constant_or_a_binding_key_keeps_its_narrowing_past_a_call() {
    kept_probes(
        &format!(
            "{BOX}const K = \"v\";\nfunction f(o: Box, p: Box): void {{\n  if (o[K] !== null) {{\n    clear(p);\n    const probe = o[K];\n  }}\n}}\n"
        ),
        "number",
    );
    kept_probes(
        "function f(o: Record<string, number | null>, k: string, g: () => void): void {\n  if (o[k] !== null) {\n    g();\n    const probe = o[k];\n  }\n}\n",
        "number",
    );
}

// ---------------------------------------------------------------------
// Writes the flow walk does not match

#[test]
fn a_write_of_the_paths_property_through_another_reference_keeps_the_narrowing() {
    kept_probes(
        &boxed("  if (o.v !== null) {\n    p.v = null;\n    const probe = o.v;\n  }"),
        "number",
    );
    // After an assignment of the path too.
    kept_probes(
        &boxed("  o.v = 5;\n  p.v = null;\n  const probe = o.v;"),
        "number",
    );
    // By a literal key, a destructuring and a compound assignment.
    for write in [
        "p[\"v\"] = null;",
        "({ v: p.v } = { v: null });",
        "[p.v] = [null];",
        "p.v ??= null;",
    ] {
        kept_probes(
            &boxed(&format!(
                "  if (o.v !== null) {{\n    {write}\n    const probe = o.v;\n  }}"
            )),
            "number",
        );
    }
}

#[test]
fn a_write_of_a_prefixs_property_through_another_reference_keeps_the_narrowing() {
    kept_probes(
        "type In = { v: number | null };\ntype Out = { p: In };\nfunction f(o: Out, q: Out): void {\n  if (o.p.v !== null) {\n    q.p = { v: null };\n    const probe = o.p.v;\n  }\n}\n",
        "number",
    );
}

#[test]
fn a_write_by_a_key_that_is_no_literal_keeps_the_narrowing() {
    kept_probes(
        "type Box = { v: number | null };\nfunction f(o: Box, q: Record<string, number | null>, k: string): void {\n  if (o.v !== null) {\n    q[k] = null;\n    const probe = o.v;\n  }\n}\n",
        "number",
    );
    // A key the binder makes no flow node for.
    kept_probes(
        "type Box = { v: number | null };\nfunction f(o: Box, q: Record<string, number | null>, k: string): void {\n  if (o.v !== null) {\n    q[k + \"\"] = null;\n    const probe = o.v;\n  }\n}\n",
        "number",
    );
}

#[test]
fn a_write_through_a_reference_the_binder_does_not_follow_keeps_the_narrowing() {
    for write in [
        "(p as Box).v = null;",
        "(o.w > 0 ? p : o).v = null;",
        "[(p as Box).v] = [null];",
    ] {
        kept_probes(
            &boxed(&format!(
                "  if (o.v !== null) {{\n    {write}\n    const probe = o.v;\n  }}"
            )),
            "number",
        );
    }
}

#[test]
fn a_delete_through_another_reference_keeps_the_narrowing() {
    for delete in ["delete p.v;", "delete p[\"v\"];", "delete (p.v);"] {
        kept_probes(
            &format!(
                "type Box = {{ v?: number }};\nfunction f(o: Box, p: Box): void {{\n  if (o.v !== undefined) {{\n    {delete}\n    const probe = o.v;\n  }}\n}}\n"
            ),
            "number",
        );
    }
}

#[test]
fn a_delete_of_the_path_by_a_key_keeps_typescripts_narrowing() {
    // Row `delete-element-narrowing` (`Proposed`): TypeScript's behavior,
    // the value checked at its use.
    for delete in ["delete o[\"v\"];", "delete (o.v);"] {
        kept(
            &format!(
                "type Box = {{ v?: number }};\nfunction f(o: Box): void {{\n  if (o.v !== undefined) {{\n    {delete}\n    const probe = o.v;\n  }}\n}}\n"
            ),
            "number",
        );
    }
}

#[test]
fn a_type_query_of_a_path_keeps_typescripts_narrowing() {
    // A type query's qualified name is a path, narrowed where the query is
    // written: `null` is not assignable to it past a call or a write.
    let query = |before: &str, path: &str| {
        format!(
            "type Box = {{ v?: number | null; a?: {{ v?: number | null }} }};\ndeclare function g(): void;\nexport function f(o: Box, p: Box): void {{\n  if (o.v !== undefined && o.v !== null && o.a !== undefined && o.a.v !== undefined && o.a.v !== null) {{\n    {before}\n    let x: typeof {path} = null;\n    void x;\n  }}\n}}\n"
        )
    };
    for (before, path) in [
        ("g();", "o.v"),
        ("g();", "o.a.v"),
        ("p.v = undefined;", "o.v"),
        ("delete p[\"v\"];", "o.v"),
        ("delete o[\"v\"];", "o.v"),
        ("delete o.a[\"v\"];", "o.a.v"),
    ] {
        let source = query(before, path);
        assert!(has(&pin(&source), "TS2322"), "pin: {source}");
        assert!(has(&submilli(&source), "TS2322"), "submilli: {source}");
    }
}

#[test]
fn a_write_of_another_property_keeps_the_narrowing() {
    kept(
        &boxed("  if (o.v !== null) {\n    p.w = 1;\n    o.w = 2;\n    const probe = o.v;\n  }"),
        "number",
    );
    kept(
        &boxed("  if (o.v !== null) {\n    (p as Box).w = 1;\n    const probe = o.v;\n  }"),
        "number",
    );
    // A write of a variable is no write of a property.
    kept(
        &boxed("  let n = 0;\n  if (o.v !== null) {\n    n = 1;\n    const probe = o.v;\n  }"),
        "number",
    );
}

#[test]
fn a_delete_of_any_prefix_keeps_typescripts_narrowing() {
    // Row `delete-element-narrowing` (`Proposed`): of each prefix, through
    // `!` too (I-841).
    let source = |path: &str| {
        format!(
            "type N = {{ a?: N; v?: number }};\nfunction f(o: N): void {{\n  if ({path} !== undefined) {{\n    delete (o!.a);\n    const probe = {path};\n  }}\n}}\n"
        )
    };
    kept(&source("o!.a!.v"), "number");
    kept(&source("o!.a!.a!.v"), "number");
    kept(&source("o!.a!.a!.a!.v"), "number");
    // One of another reference too, at the same depth.
    kept_probes(
        &source("o!.a!.a!.v").replace("delete (o!.a)", "delete (o.a!.a!.a)"),
        "number",
    );
    // As written, each level below the reference is compared (a `delete`
    // by a key, which the pin makes no flow node for).
    kept(
        "type K = { v?: number };\ntype M = { b?: K };\ntype N = { a?: M };\nfunction f(o: N): void {\n  if (o.a !== undefined && o.a.b !== undefined && o.a.b.v !== undefined) {\n    delete o[\"a\"];\n    delete o.a[\"b\"];\n    const probe = o.a.b.v;\n  }\n}\n",
        "number",
    );
    let aliased = "type N = { a?: N; v?: number };\nfunction f(o: N): void {\n  if (o.a !== undefined && o.a.a !== undefined && o.a.a.v !== undefined) {\n    delete o.a[\"a\"];\n    const probe = o.a.a.v;\n  }\n}\n";
    kept(aliased, "number");
}

#[test]
fn a_write_where_no_flow_runs_keeps_the_pins_diagnostics() {
    // A write of no reachable flow (after a `return`) and of none at all
    // (an ambient context): the pin's diagnostics in both modes.
    let source = "type Box = { v: number | null; w: number };\nexport function f(o: Box, p: Box): number {\n  if (o.v !== null) {\n    return o.v;\n    (p as Box).w = 1;\n    delete (p as Box)[\"w\"];\n  }\n  return 0;\n}\ndeclare const q: { v: number };\ndeclare class D {\n  static x: number = ((q as { v: number }).v = 1);\n}\n";
    let pinned = pin(source).diagnostics;
    assert_eq!(submilli(source).diagnostics, pinned);
}

// ---------------------------------------------------------------------
// The pin's checks of a property's initialization

#[test]
fn a_call_keeps_the_pins_used_before_assigned_error() {
    let source = "class C {\n  x: number;\n  constructor(g: () => void) {\n    g();\n    this.x.toFixed();\n    this.x = 1;\n  }\n}\n";
    assert!(has(&pin(source), "TS2565"));
    assert!(has(&submilli(source), "TS2565"), "{:?}", submilli(source));
    // Assigned before the call: no error in either mode.
    let source = "class C {\n  x: number;\n  constructor(g: () => void) {\n    this.x = 1;\n    g();\n    this.x.toFixed();\n  }\n}\n";
    assert_eq!(pin(source).diagnostics, Vec::<String>::new());
    assert_eq!(submilli(source).diagnostics, Vec::<String>::new());
}

#[test]
fn a_loops_cached_type_keeps_the_pins_used_before_assigned_errors() {
    // The second read's walk takes the loop's type from the first's cache:
    // each read is the pin's error.
    let source = "function g(): void {}\nclass C {\n  x: number;\n  constructor(a: number[]) {\n    g();\n    for (const v of a) { a[0] = v; }\n    const b = this.x;\n    const c = this.x;\n    this.x = b + c;\n  }\n}\n";
    let count = |checked: &Checked| {
        checked
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.contains("TS2565"))
            .count()
    };
    assert_eq!(count(&pin(source)), 2);
    assert_eq!(count(&submilli(source)), 2, "{:?}", submilli(source));
}

#[test]
fn a_propertys_type_inferred_from_its_constructor_is_the_pins() {
    // The walk that infers `x`'s type from its constructor's assignments
    // (an auto type), past the call after it.
    kept(
        "class C {\n  x;\n  constructor(g: () => void) {\n    this.x = 1;\n    g();\n  }\n}\nconst probe = new C(() => {}).x;\n",
        "number",
    );
}

#[test]
fn a_call_keeps_the_pins_property_initialization_check() {
    let source = "class C {\n  x: number;\n  constructor(g: () => void) {\n    if (g.length > 0) { this.x = 1; }\n    g();\n  }\n}\n";
    assert!(has(&pin(source), "TS2564"));
    assert!(has(&submilli(source), "TS2564"), "{:?}", submilli(source));
    let source = "class C {\n  x: number;\n  constructor(g: () => void) {\n    this.x = 1;\n    g();\n  }\n}\n";
    assert_eq!(pin(source).diagnostics, Vec::<String>::new());
    assert_eq!(submilli(source).diagnostics, Vec::<String>::new());
}

/// A `switch` of `n` whose one `case` tests `test`, in which the probe
/// reads `o.v`, narrowed before the `switch`.
fn cased(test: &str) -> String {
    format!(
        "{BOX}type Q = {{ w?: number }};\nclass K {{}}\nfunction g(): number {{ return 1; }}\nfunction f(o: Box, p: Box, q: Q, n: number): void {{\n  if (o.v !== null) {{\n    switch (n) {{\n      case {test}:\n        const probe = o.v;\n    }}\n  }}\n}}\n"
    )
}

#[test]
fn a_case_test_that_runs_no_call_keeps_the_narrowing() {
    // The binder makes each `case`'s test a call node of its range
    // (PRF-005), whatever it holds: a path's walk passes it.
    for test in [
        "1",
        "n + 1",
        "n++",
        "[() => g()].length",
        "[class { m(): number { return g(); } }].length",
    ] {
        kept(&cased(test), "number");
    }
    // A `default` clause past `case`s of constants: the pin's `never`.
    kept(
        "declare function never(value: never): never;\nconst enum E { a = 1, b = 2 }\ntype U = { type: E.a } | { type: E.b };\nexport function f(value: Partial<U>): void {\n  if (value.type !== undefined) {\n    switch (value.type) {\n      case E.a:\n        break;\n      case E.b:\n        break;\n      default:\n        const probe = value.type;\n        never(value.type);\n    }\n  }\n}\n",
        "never",
    );
    // Two reads, past one test each.
    let source = format!(
        "{BOX}function f(o: Box, n: number): void {{\n  if (o.v !== null) {{\n    switch (n) {{\n      case 1:\n        const probe = o.v;\n    }}\n    switch (n) {{\n      case 2:\n        const probe = o.v;\n    }}\n  }}\n}}\n"
    );
    assert_eq!(
        probes(&source),
        (
            vec!["number".to_string(), "number".to_string()],
            vec!["number".to_string(), "number".to_string()]
        )
    );
}

#[test]
fn a_case_test_that_runs_a_call_or_writes_a_property_keeps_the_narrowing() {
    for test in [
        "g()",
        "(new K(), 1)",
        "(p.v = null, 1)",
        "(p.w = 1, p.v = 2)",
        "([p.v] = [1], 1)",
        "(({ v: p.v } = p), 1)",
        "(delete (q as { v?: number }).v, 1)",
        "((p as { [key: string]: number | null })[String(n)] = 1, 1)",
        "[class { static w = g(); }].length",
        "[class { static { g(); } }].length",
        "[class { static w = (p.v = null); }].length",
    ] {
        kept_probes(&cased(test), "number");
    }
    // Nor does a write of a property the path does not read end it.
    for test in [
        "(p.w = 1)",
        "p.w++",
        "--p.w",
        "([p.w] = [1], 1)",
        "(delete q.w, 1)",
        "((p as { [key: string]: number | null })[\"w\"] = 1, 1)",
        "[class { static w = (p.w = 1); }].length",
        // What runs only where the function is called.
        "[() => { p.v = null; }].length",
        "[class { w = (p.v = null); }].length",
    ] {
        kept(&cased(test), "number");
    }
}

/// `body` in a function of two boxes, a number and a record, where `o.v`
/// is a number.
fn tested(body: &str) -> String {
    format!(
        "{BOX}function f(o: Box, p: Box, n: number): void {{\n  if (o.v !== null) {{\n{body}\n  }}\n}}\n"
    )
}

#[test]
fn an_unassigned_propertys_undefined_is_the_pins_past_any_number_of_ends() {
    // Each branch before the last ends the narrowing at a `??`; the last
    // is the unassigned property's.
    let program = |branches: usize| {
        let branches: String = (0..branches)
            .map(|index| {
                format!(
                    "if (n === {index}) {{ this.v = \"a\"; if (this.v ?? a) {{ throw new Error(\"x\"); }} }} else "
                )
            })
            .collect();
        format!(
            "function g(): void {{}}\nexport class C {{\n  v: string | null;\n  constructor(n: number, a: string) {{\n    {branches}{{ g(); }}\n    const s: string | null = this.v;\n    this.v = s;\n  }}\n}}\n"
        )
    };
    for branches in [1, 7, 8, 9, 20] {
        let source = program(branches);
        assert!(has(&pin(&source), "TS2565"), "{branches}");
        assert!(has(&submilli(&source), "TS2565"), "{branches}");
    }
}

#[test]
fn a_bare_write_of_a_namespaces_export_keeps_its_qualified_paths_narrowing() {
    // Inside a namespace `g = null` writes `N.g` (I-841).
    let program = |body: &str| {
        format!(
            "namespace N {{\n  export let g: number | null = 1;\n  let h: number | null = 1;\n  export function main(): void {{\n    if (N.g !== null) {{\n      {body}\n      const probe = N.g;\n    }}\n    void h;\n  }}\n}}\nN.main();\n"
        )
    };
    kept_probes(&program("g = null;"), "number");
    kept_probes(&program("[g] = [null];"), "number");
    kept_probes(&program("(g) = null;"), "number");
    // Where a range runs it.
    let cased = |test: &str| {
        program(&format!(
            "switch (1 as number) {{ case ({test}, 1): {{ const probe = N.g; }} }}"
        ))
        .replace("      const probe = N.g;\n    }", "    }")
    };
    kept_probes(&cased("g = null"), "number");
    kept_probes(&cased("(g as number | null) = null"), "number");
    kept(&cased("h = null"), "number");
    kept_probes(
        &program("class K { static z: null = (g = null); }"),
        "number",
    );
    kept(
        &program("class K { static z: null = (h = null); }"),
        "number",
    );
    kept(&program("h = null;"), "number");
    kept(
        &program("{ let g: number | null = 1; g = null; void g; }"),
        "number",
    );
}

#[test]
fn a_bare_write_through_an_assertion_keeps_a_namespaces_qualified_paths_narrowing() {
    // I-863.
    let program = |body: &str| {
        format!(
            "namespace N {{\n  export let g: number | null = 1;\n  export let h: number | null = 1;\n  export function main(): void {{\n    if (N.g !== null) {{\n      {body}\n      const probe = N.g;\n    }}\n  }}\n}}\nN.main();\n"
        )
    };
    for write in [
        "(g as number | null) = null;",
        "(<number | null>g) = null;",
        "(g satisfies number | null) = null;",
        "((g as number | null)) = null;",
        "[(g as number | null)] = [null];",
        "for ((g as number | null) of [null]) { }",
    ] {
        kept_probes(&program(write), "number");
    }
    // Another export's, and a local's of the name.
    kept_probes(&program("(h as number | null) = null;"), "number");
    kept_probes(
        &program("{ let g: number | null = 1; (g as number | null) = null; void g; }"),
        "number",
    );
}

#[test]
fn a_static_fields_initializer_keeps_the_narrowing() {
    // A static field's initializer runs where its class is evaluated, in a
    // declaration or an expression.
    let class = |member: &str| {
        boxed(&format!(
            "  if (o.v !== null) {{\n    class C {{ {member} }}\n    const probe = o.v;\n    void C;\n  }}"
        ))
    };
    for member in [
        "static x = clear(p);",
        "static x = (p.v = null);",
        "static x = ((p as Box).v = null);",
        "static x = [clear(p)];",
        "static x = (p.w = 1, p.v = null);",
    ] {
        kept_probes(&class(member), "number");
    }
    for member in [
        "static x = 1;",
        "static x = (p.w = 1);",
        "static y = 1; static x = C.y;",
        "static x = () => clear(p);",
        "x = clear(p);",
        "static m(): void { clear(p); }",
    ] {
        kept(&class(member), "number");
    }
    kept_probes(
        &boxed(
            "  if (o.v !== null) {\n    const C = class { static x = clear(p); };\n    const probe = o.v;\n    void C;\n  }",
        ),
        "number",
    );
    // At the top level, past an assignment of the path.
    kept_probes(
        "type Box = { v: number | null };\nconst b: Box = { v: 1 };\nconst p: Box = b;\nb.v = 5;\nclass A { static x = (p.v = null); }\nconst probe = b.v;\nvoid A;\n",
        "number",
    );
}

#[test]
fn a_try_blocks_calls_keep_a_paths_narrowing() {
    // Tested after the try block's call and read past the `finally`
    // block: the block ended normally, so no call ran after the test.
    let source = |read: &str| {
        boxed(&format!(
            "  try {{\n    clear(p);\n    if (o.v === null) {{\n      throw new Error(\"x\");\n    }}\n  }} finally {{\n    {read}\n  }}\n  const probe = o.v;"
        ))
    };
    kept(&source(""), "number");
    // Read in the `finally` block, which an exception after the call may
    // reach.
    kept_probes(
        &boxed(
            "  if (o.v !== null) {\n    try {\n      clear(p);\n    } finally {\n      const probe = o.v;\n    }\n  }",
        ),
        "number",
    );
    // An outer `catch` past an inner `finally`: the exception's way.
    kept_probes(
        &boxed(
            "  if (o.v !== null) {\n    try {\n      try {\n        clear(p);\n      } finally {\n        p.w = 1;\n      }\n    } catch {\n      const probe = o.v;\n    }\n  }",
        ),
        "number",
    );
}

#[test]
fn a_methods_computed_name_keeps_the_narrowing() {
    let class = |name: &str| {
        boxed(&format!(
            "  if (o.v !== null) {{\n    class C {{ [{name}](): number {{ return 1; }} }}\n    const probe = o.v;\n    void C;\n  }}"
        ))
    };
    kept(&class("\"m\""), "number");
    kept_probes(
        &format!("function k(): string {{ return \"m\"; }}\n{}", class("k()")),
        "number",
    );
}

#[test]
fn a_variable_narrowed_by_its_discriminant_keeps_typescripts_narrowing_past_a_call() {
    // The narrowing of `s` itself, by a test of its property, is the
    // pin's past a call, so `s.v` is the `"n"` member's `number` in both
    // modes, also where a call writes the discriminant through an alias
    // (`Object.assign(t, u)` with `t` an alias of `s`): the program type
    // checks in `submilli` mode, and JavaScript throws a `TypeError` at
    // `s.v.toFixed` (row `discriminant-narrowing-across-calls`, Proposed,
    // D-968; TypeScript's behavior until the operator decides).
    // (`flip(s)` is refused by O-21, `writable-member-invariance`.)
    kept_probes(
        "type S = { k: \"n\"; v: number } | { k: \"s\"; v: string };\nfunction flip(o: { k: string; v: unknown }): void { o.k = \"s\"; o.v = \"x\"; }\nfunction f(s: S): void {\n  if (s.k === \"n\") {\n    flip(s);\n    const probe = s.v;\n  }\n}\n",
        "number",
    );
    let assigned = "type S = { k: \"n\"; v: number } | { k: \"s\"; v: string };\nexport function f(s: S): number {\n  const t: S = s;\n  if (s.k === \"n\") {\n    const u: S = { k: \"s\", v: \"x\" };\n    Object.assign(t, u);\n    const probe = s.v;\n    return probe.toFixed(0).length;\n  }\n  return 0;\n}\n";
    kept(assigned, "number");
    assert_eq!(submilli(assigned).diagnostics, Vec::<String>::new());
}

// ---------------------------------------------------------------------
// Bounds

#[test]
fn a_long_chain_of_calls_and_writes_between_paths_is_walked_in_linear_time() {
    // After a test, 3,000 steps of a call, a write of another property and
    // a read of the path; then 3,000 reads past them all, whose walks pass
    // the whole chain.
    let count = 3_000;
    let mut body = String::new();
    for i in 0..count {
        body.push_str(&format!(
            "    clear(p);\n    p.w = {i};\n    const n{i} = o.v ?? {i};\n"
        ));
    }
    let reads = vec!["(o.v ?? 0)"; count].join(" + ");
    let source = format!(
        "{BOX}function f(o: Box, p: Box): number {{\n  if (o.v !== null) {{\n{body}    return {reads};\n  }}\n  return 0;\n}}\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_long_run_of_writes_or_case_tests_is_passed_in_linear_time() {
    // 40,000 writes the pin makes no node for, then 40,000 reads in one
    // expression.
    let count = 40_000;
    let writes = "    (p as Box).w = 1;\n".repeat(count);
    let reads = vec!["o.v + 0"; count].join(", ");
    let source = format!(
        "{BOX}function f(o: Box, p: Box): number {{\n  if (o.v !== null) {{\n{writes}    const ls = [{reads}];\n    return ls.length;\n  }}\n  return 0;\n}}\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    // 40,000 `case`s of constants, each reading the path (about 2 s at
    // 20,000 when it stepped through each test).
    let clauses: String = (0..count)
        .map(|i| format!("      case {i}:\n        r = o.v + {i};\n        break;\n"))
        .collect();
    let source = format!(
        "{BOX}function f(o: Box, n: number): number {{\n  let r = 0;\n  if (o.v !== null) {{\n    switch (n) {{\n{clauses}    }}\n  }}\n  return r;\n}}\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn a_long_chain_of_calls_in_a_constructor_keeps_the_pins_checks() {
    // 3,000 calls between the assignment of a property and its read in a
    // constructor, whose walk keeps the uninitialized `undefined`.
    let count = 3_000;
    let calls = "    g();\n".repeat(count);
    let source = format!(
        "class C {{\n  x: number;\n  y: number;\n  constructor(g: () => void) {{\n    this.x = 1;\n{calls}    this.y = this.x;\n  }}\n}}\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_long_path_is_read_in_linear_time_per_step() {
    // A path of 3,000 steps, tested, then read past a call and past
    // writes through another reference, in both modes.
    let depth = 3_000;
    let path = format!("o{}.v", ".n".repeat(depth));
    let source = format!(
        "type N = {{ n: N; v: number | null }};\nfunction f(o: N, p: N, g: () => void): number {{\n  if ({path} !== null) {{\n    p.n = p;\n    p.v = 1;\n    g();\n    return {path} ?? 0;\n  }}\n  return 0;\n}}\n"
    );
    let start = Instant::now();
    assert_eq!(pin(&source).diagnostics, Vec::<String>::new());
    assert_eq!(submilli(&source).diagnostics, Vec::<String>::new());
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}
