//! The checker's path hook of PRF-025 in both modes (D-962): the same
//! script gives the pin's types in `pin` mode, and in `submilli` mode
//! those of row `path-narrowing-across-calls` (O-136): a property path's
//! narrowing ends at a call, at a write of a property the path reads
//! through another reference, or at a write by a key that is no literal,
//! between the test (or the assignment) and the read.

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

/// Asserts that the probes of `source` are `narrowed` in `pin` mode and
/// `declared` in `submilli` mode.
fn ended(source: &str, narrowed: &str, declared: &str) {
    assert_eq!(
        probes(source),
        (vec![narrowed.to_string()], vec![declared.to_string()]),
        "{source}"
    );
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

/// Asserts that `source` has no error in `pin` mode, and an error of
/// `code` in `submilli` mode.
fn refused(source: &str, code: &str) {
    let pinned = pin(source);
    assert_eq!(pinned.diagnostics, Vec::<String>::new(), "pin: {source}");
    let checked = submilli(source);
    assert!(has(&checked, code), "submilli: {source}\n{checked:#?}");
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
fn the_rows_program_is_refused_in_submilli_mode() {
    // `clear(b)` makes `b.v` null after the test: JavaScript gives 9.
    refused(
        &format!(
            "{BOX}function f(b: Box): number {{\n  if (b.v !== null) {{\n    clear(b);\n    return b.v + 0;\n  }}\n  return 0;\n}}\n"
        ),
        "TS18047",
    );
}

#[test]
fn a_call_between_a_test_and_a_read_ends_the_narrowing() {
    ended(
        &boxed("  if (o.v !== null) {\n    clear(p);\n    const probe = o.v;\n  }"),
        "number",
        "number | null",
    );
    // A `new` and a tagged template are calls too.
    ended(
        &format!(
            "class C {{}}\n{}",
            boxed("  if (o.v !== null) {\n    new C();\n    const probe = o.v;\n  }")
        ),
        "number",
        "number | null",
    );
    ended(
        &boxed(
            "  const tag = (s: TemplateStringsArray): string => s[0];\n  if (o.v !== null) {\n    tag`x`;\n    const probe = o.v;\n  }",
        ),
        "number",
        "number | null",
    );
    // A call in the read's own expression, before the read.
    ended(
        &boxed("  if (o.v !== null) {\n    const probe = (clear(p), o.v);\n  }"),
        "number",
        "number | null",
    );
}

#[test]
fn a_call_after_an_assignment_of_the_path_ends_its_narrowing() {
    ended(
        &boxed("  o.v = 5;\n  clear(p);\n  const probe = o.v;"),
        "number",
        "number | null",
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
fn a_call_on_one_branch_ends_the_narrowing_after_the_join() {
    ended(
        &boxed(
            "  if (o.v !== null) {\n    if (o.w > 0) {\n      clear(p);\n    }\n    const probe = o.v;\n  }",
        ),
        "number",
        "number | null",
    );
}

#[test]
fn a_member_of_this_holds_no_narrowing_past_a_call() {
    ended(
        "class C {\n  v: number | null = null;\n  log(): void {}\n  m(): void {\n    if (this.v !== null) {\n      this.log();\n      const probe = this.v;\n    }\n  }\n}\n",
        "number",
        "number | null",
    );
}

#[test]
fn a_destructured_property_holds_no_narrowing_past_a_call() {
    ended(
        &boxed(
            "  if (o.v !== null) {\n    clear(p);\n    const { v } = o;\n    const probe = v;\n  }",
        ),
        "number",
        "number | null",
    );
}

#[test]
fn a_path_by_a_constant_or_a_binding_key_holds_no_narrowing_past_a_call() {
    ended(
        &format!(
            "{BOX}const K = \"v\";\nfunction f(o: Box, p: Box): void {{\n  if (o[K] !== null) {{\n    clear(p);\n    const probe = o[K];\n  }}\n}}\n"
        ),
        "number",
        "number | null",
    );
    ended(
        "function f(o: Record<string, number | null>, k: string, g: () => void): void {\n  if (o[k] !== null) {\n    g();\n    const probe = o[k];\n  }\n}\n",
        "number",
        "number | null",
    );
}

// ---------------------------------------------------------------------
// Writes the flow walk does not match

#[test]
fn a_write_of_the_paths_property_through_another_reference_ends_the_narrowing() {
    ended(
        &boxed("  if (o.v !== null) {\n    p.v = null;\n    const probe = o.v;\n  }"),
        "number",
        "number | null",
    );
    // After an assignment of the path too.
    ended(
        &boxed("  o.v = 5;\n  p.v = null;\n  const probe = o.v;"),
        "number",
        "number | null",
    );
    // By a literal key, a destructuring and a compound assignment.
    for write in [
        "p[\"v\"] = null;",
        "({ v: p.v } = { v: null });",
        "[p.v] = [null];",
        "p.v ??= null;",
    ] {
        ended(
            &boxed(&format!(
                "  if (o.v !== null) {{\n    {write}\n    const probe = o.v;\n  }}"
            )),
            "number",
            "number | null",
        );
    }
}

#[test]
fn a_write_of_a_prefixs_property_through_another_reference_ends_the_narrowing() {
    ended(
        "type In = { v: number | null };\ntype Out = { p: In };\nfunction f(o: Out, q: Out): void {\n  if (o.p.v !== null) {\n    q.p = { v: null };\n    const probe = o.p.v;\n  }\n}\n",
        "number",
        "number | null",
    );
}

#[test]
fn a_write_by_a_key_that_is_no_literal_ends_the_narrowing() {
    ended(
        "type Box = { v: number | null };\nfunction f(o: Box, q: Record<string, number | null>, k: string): void {\n  if (o.v !== null) {\n    q[k] = null;\n    const probe = o.v;\n  }\n}\n",
        "number",
        "number | null",
    );
    // A key the binder makes no flow node for.
    ended(
        "type Box = { v: number | null };\nfunction f(o: Box, q: Record<string, number | null>, k: string): void {\n  if (o.v !== null) {\n    q[k + \"\"] = null;\n    const probe = o.v;\n  }\n}\n",
        "number",
        "number | null",
    );
}

#[test]
fn a_write_through_a_reference_the_binder_does_not_follow_ends_the_narrowing() {
    for write in [
        "(p as Box).v = null;",
        "(o.w > 0 ? p : o).v = null;",
        "[(p as Box).v] = [null];",
    ] {
        ended(
            &boxed(&format!(
                "  if (o.v !== null) {{\n    {write}\n    const probe = o.v;\n  }}"
            )),
            "number",
            "number | null",
        );
    }
}

#[test]
fn a_delete_through_another_reference_ends_the_narrowing() {
    for delete in ["delete p.v;", "delete p[\"v\"];", "delete (p.v);"] {
        ended(
            &format!(
                "type Box = {{ v?: number }};\nfunction f(o: Box, p: Box): void {{\n  if (o.v !== undefined) {{\n    {delete}\n    const probe = o.v;\n  }}\n}}\n"
            ),
            "number",
            "number | undefined",
        );
    }
}

#[test]
fn a_delete_of_the_path_by_a_key_keeps_typescripts_narrowing() {
    // Row `delete-element-narrowing` (`Proposed`): TypeScript's
    // behavior until the operator decides.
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
fn a_write_on_each_branch_is_judged_by_the_names_it_writes() {
    // Both branches of a test with no flow effect hold a write node: the
    // binder makes the walk's copies of them (`merge_past_calls`), each
    // still a write (`SUBMILLI_WRITE`), so a write of the path's name on
    // either branch ends it, and writes of other names keep it.
    let branches = |then: &str, other: &str| {
        boxed(&format!(
            "  if (o.v !== null) {{\n    if (n + 1 === 2) {{ (p as Box).{then} = 1; }} else {{ (p as Box).{other} = 1; }}\n    const probe = o.v;\n  }}"
        ))
        .replace("function f(", "declare let n: number;\nfunction f(")
    };
    ended(&branches("v", "w"), "number", "number | null");
    ended(&branches("w", "v"), "number", "number | null");
    kept(&branches("w", "w"), "number");
}

#[test]
fn a_type_query_of_a_path_reads_where_it_is_written() {
    // A type query's qualified name is a path (D-962): its walk starts at
    // the flow where the query is written, so a call, a write through
    // another reference or a `delete` through another reference before it
    // ends its narrowing (the query reads the declared type, which widens
    // the annotation: `null` is assignable, a sound acceptance), and a
    // `delete` of the path or of a prefix keeps TypeScript's narrowing.
    let query = |before: &str, path: &str| {
        format!(
            "type Box = {{ v?: number | null; a?: {{ v?: number | null }} }};\ndeclare function g(): void;\nexport function f(o: Box, p: Box): void {{\n  if (o.v !== undefined && o.v !== null && o.a !== undefined && o.a.v !== undefined && o.a.v !== null) {{\n    {before}\n    let x: typeof {path} = null;\n    void x;\n  }}\n}}\n"
        )
    };
    for (before, path) in [
        ("g();", "o.v"),
        ("(p as Box).v = undefined;", "o.v"),
        ("delete (p as Box)[\"v\"];", "o.v"),
    ] {
        let source = query(before, path);
        assert!(has(&pin(&source), "TS2322"), "pin: {source}");
        assert_eq!(
            submilli(&source).diagnostics,
            Vec::<String>::new(),
            "submilli: {source}"
        );
    }
    // (A query of two steps past a call reads both at their declared
    // types: `o.a` may be `undefined`.)
    let two = query("g();", "o.a.v");
    assert!(
        has(&pin(&two), "TS2322") && !has(&pin(&two), "TS2532"),
        "pin: {two}"
    );
    assert!(has(&submilli(&two), "TS2532"), "submilli: {two}");
    for (before, path) in [
        ("delete o[\"v\"];", "o.v"),
        ("delete o.a[\"v\"];", "o.a.v"),
        ("delete o[\"a\"];", "o.a.v"),
        ("(p as Box).a = undefined;", "o.v"),
    ] {
        let source = query(before, path);
        assert!(has(&pin(&source), "TS2322"), "pin: {source}");
        assert!(has(&submilli(&source), "TS2322"), "submilli: {source}");
    }
    // `this` of a type query is the root `this`: its own `delete` keeps the
    // narrowing, one through another reference ends it.
    let this = |before: &str| {
        format!(
            "export class C {{\n  v?: number;\n  m(p: C): void {{\n    if (this.v !== undefined) {{\n      {before}\n      let x: typeof this.v = undefined;\n      void x;\n    }}\n  }}\n}}\n"
        )
    };
    let own = this("delete this[\"v\"];");
    assert!(
        has(&pin(&own), "TS2322") && has(&submilli(&own), "TS2322"),
        "{own}"
    );
    for before in ["delete (p as C)[\"v\"];", "(p as C).v = undefined;"] {
        let source = this(before);
        assert!(has(&pin(&source), "TS2322"), "pin: {source}");
        assert_eq!(
            submilli(&source).diagnostics,
            Vec::<String>::new(),
            "submilli: {source}"
        );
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
fn an_arrays_length_and_its_elements_are_one_storage() {
    ended(
        "function f(a: (number | undefined)[], b: (number | undefined)[]): void {\n  if (a[0] !== undefined) {\n    b.length = 0;\n    const probe = a[0];\n  }\n}\n",
        "number",
        "number | undefined",
    );
    ended(
        "function f(a: { length: number }, b: number[]): void {\n  if (a.length === 0) {\n    b[0] = 1;\n    const probe = a.length;\n  }\n}\n",
        "0",
        "number",
    );
    kept(
        "function f(a: (number | undefined)[], b: (number | undefined)[]): void {\n  if (a[0] !== undefined) {\n    b[1] = undefined;\n    const probe = a[0];\n  }\n}\n",
        "number",
    );
}

#[test]
fn a_run_of_writes_the_pin_makes_no_node_for_is_searched_by_the_paths_names() {
    // Writes through an assertion are the binder's write nodes: a run of
    // them is indexed by the names they write (`PathRuns`).
    let run = |writes: &str, read: &str| {
        boxed(&format!(
            "  if ({read} !== null) {{\n{writes}    const probe = {read};\n  }}"
        ))
    };
    // A write of the path's name far down the run, past writes of others.
    ended(
        &run(
            "    (p as Box).v = 1;\n    (p as Box).w = 1;\n    (p as Box).w = 2;\n",
            "o.v",
        ),
        "number",
        "number | null",
    );
    // Writes of other names alone.
    kept(
        &run("    (p as Box).w = 1;\n    (p as Box).w = 2;\n", "o.v"),
        "number",
    );
    // A write by a key that names no one property, past others.
    ended(
        &format!(
            "{BOX}function f(o: Box, p: Record<string, number>, k: string): void {{\n  if (o.v !== null) {{\n    (p as Record<string, number>)[k] = 1;\n    (p as Box).w = 1;\n    const probe = o.v;\n  }}\n}}\n"
        ),
        "number",
        "number | null",
    );
    // A path's step by a key that names no one property: any write.
    ended(
        &format!(
            "{BOX}function f(o: Record<string, number | null>, p: Box, k: string): void {{\n  if (o[k] !== null) {{\n    (p as Box).w = 1;\n    const probe = o[k];\n  }}\n}}\n"
        ),
        "number",
        "number | null",
    );
    // `length` against an element, an element against `length`.
    ended(
        "function f(a: (number | undefined)[], b: (number | undefined)[]): void {\n  if (a[0] !== undefined) {\n    (b as number[]).length = 0;\n    const probe = a[0];\n  }\n}\n",
        "number",
        "number | undefined",
    );
    ended(
        "function f(a: { length: number }, b: number[]): void {\n  if (a.length === 0) {\n    (b as number[])[0] = 1;\n    const probe = a.length;\n  }\n}\n",
        "0",
        "number",
    );
    kept(
        "function f(a: (number | undefined)[], b: (number | undefined)[]): void {\n  if (a[0] !== undefined) {\n    (b as number[])[1] = 1;\n    const probe = a[0];\n  }\n}\n",
        "number",
    );
    // Two reads in one run, the later one's run joined to the earlier's:
    // both see the write of `v` at its end.
    let source = format!(
        "{BOX}function f(o: Box, p: Box): void {{\n  if (o.v !== null) {{\n    (p as Box).v = 1;\n    const probe = [((p as Box).w = 1, o.v), ((p as Box).w = 2, o.v)];\n  }}\n}}\n"
    );
    ended(&source, "number[]", "(number | null)[]");
}

#[test]
fn deletes_of_the_path_in_a_run_keep_typescripts_narrowing_for_each_read() {
    // Row `delete-element-narrowing` (`Proposed`): each `delete` of the
    // path is passed; a second read past them takes the first's answer.
    let source = "type Q = { v?: number; w?: number };\nfunction f(q: Q, p: Q): void {\n  if (q.v !== undefined) {\n    delete q[\"v\"];\n    delete (p as Q)[\"w\"];\n    delete q[\"v\"];\n    const probe = [q.v, q.v];\n  }\n}\n";
    kept(source, "number[]");
    // A `delete` through another reference below `delete`s of the path in
    // one run: the lookup steps past the excluded positions to it.
    ended(
        "type Q = { v?: number };\nfunction f(q: Q, p: Q): void {\n  if (q.v !== undefined) {\n    delete p[\"v\"];\n    delete q[\"v\"];\n    delete q[\"v\"];\n    const probe = q.v;\n  }\n}\n",
        "number",
        "number | undefined",
    );
    // The target's side of `is_matching_reference`: parentheses, `!` and a
    // comma's right are the path; an assignment's left is its own
    // reference.
    for target in ["q!", "(q)", "(i++, q)"] {
        kept(
            &format!(
                "type Q = {{ v?: number }};\nfunction f(q: Q): void {{\n  let i = 0;\n  if (q.v !== undefined) {{\n    delete {target}[\"v\"];\n    delete {target}[\"v\"];\n    const probe = q.v;\n  }}\n}}\n"
            ),
            "number",
        );
    }
    ended(
        "type Q = { v?: number };\nfunction f(q: Q, p: Q): void {\n  if (q.v !== undefined) {\n    delete (p = q)[\"v\"];\n    delete (p = q)[\"v\"];\n    const probe = q.v;\n  }\n}\n",
        "number",
        "number | undefined",
    );
    // A prefix's key whose `delete`s are in another run (past a join) is
    // skipped in this one.
    kept(
        "type V = { a?: { b?: number } };\nfunction f(q: V, c: boolean): void {\n  if (q.a !== undefined && q.a.b !== undefined) {\n    if (c) {\n      delete q[\"a\"];\n    }\n    delete q.a[\"b\"];\n    const probe = q.a.b;\n  }\n}\n",
        "number",
    );
    // A `delete` of the path's property through another reference ends it.
    ended(
        "type Q = { v?: number; w?: number };\nfunction f(q: Q, p: Q): void {\n  if (q.v !== undefined) {\n    delete q[\"v\"];\n    delete p[\"v\"];\n    const probe = [q.v, q.v];\n  }\n}\n",
        "number[]",
        "(number | undefined)[]",
    );
}

#[test]
fn deletes_of_a_prefix_by_length_or_an_index_keep_typescripts_narrowing() {
    // The `delete`s of a prefix `q["length"]` or `z["0"]` are passed by a
    // path that reads an element of it or its `length` (their positions
    // excluded from the `length` and index lists).
    kept(
        "type L = { length?: (number | undefined)[] };\nfunction f(q: L): void {\n  if (q.length !== undefined && q.length[0] !== undefined) {\n    delete q[\"length\"];\n    delete q[\"length\"];\n    const probe = q.length[0];\n  }\n}\n",
        "number",
    );
    kept(
        "type Z = { 0?: { length: number } };\nfunction f(z: Z): void {\n  if (z[0] !== undefined && z[0].length === 3) {\n    delete z[\"0\"];\n    delete z[\"0\"];\n    const probe = z[0].length;\n  }\n}\n",
        "3",
    );
}

#[test]
fn a_write_of_length_ends_only_the_paths_that_read_an_array_index() {
    // `length` and the array indices are one storage; `-1`, `01`, `NaN`,
    // `Infinity`, `1e+21` and `4294967295` are no index, and an index
    // write ends a path that reads `length`.
    let read = |key: &str| {
        format!(
            "type A = {{ [key: string]: number | undefined }};\nfunction f(a: A, b: number[]): void {{\n  if (a[{key}] !== undefined) {{\n    (b as number[]).length = 0;\n    const probe = a[{key}];\n  }}\n}}\n"
        )
    };
    for key in ["\"0\"", "\"1\"", "\"4294967294\""] {
        ended(&read(key), "number", "number | undefined");
    }
    for key in [
        "\"-1\"",
        "\"01\"",
        "\"NaN\"",
        "\"Infinity\"",
        "\"1e+21\"",
        "\"4294967295\"",
        "\"Name\"",
    ] {
        kept(&read(key), "number");
    }
    let written = |key: &str| {
        format!(
            "function f(a: {{ length: number }}, b: {{ [key: string]: number }}): void {{\n  if (a.length === 0) {{\n    (b as {{ [key: string]: number }})[{key}] = 1;\n    const probe = a.length;\n  }}\n}}\n"
        )
    };
    ended(&written("\"7\""), "0", "number");
    kept(&written("\"-1\""), "0");
    kept(&written("\"NaN\""), "0");
}

#[test]
fn deletes_of_one_reference_judge_each_path_by_its_own_reads() {
    // `new.target.s` and `new.target.s.z` have one reference key (a
    // reference that is no dotted name): the walk of `new.target.s`
    // passes the `delete` of itself, and that of `new.target.s.z` passes
    // it too (of a prefix) but ends at the write of `z` before it.
    let source = "interface Inner { y: string | null; z: string | null }\nexport class C {\n  static s?: Inner;\n  constructor(o: Inner) {\n    if (new.target.s !== undefined && new.target.s.z !== null) {\n      (o as Inner).z = null;\n      delete new.target[\"s\"];\n      (o as Inner).y = null;\n      const first = new.target.s;\n      const probe = new.target.s.z;\n      void first;\n    }\n  }\n}\n";
    ended(source, "string", "string | null");
    // Two prefixes of one path, each deleted in turn, then a write of
    // its property through another reference past them: the walk passes
    // both keys' `delete`s and ends at the write.
    let mut body = String::new();
    for _ in 0..50 {
        body.push_str("    delete q[\"v\"];\n    delete q.v[\"v\"];\n");
    }
    let path = |write: &str| {
        format!(
            "type V = {{ v?: {{ v?: number }} }};\nfunction f(q: V, p: {{ v?: number }}): void {{\n  if (q.v !== undefined && q.v.v !== undefined) {{\n{write}{body}    const probe = q.v.v;\n  }}\n}}\n"
        )
    };
    // (The reads of `q.v` in `delete q.v["v"]` past `delete q.v["v"]` are
    // refused, the row's: `q.v` may be `q`'s object.)
    kept_probes(&path(""), "number");
    ended(
        &path("    (p as { v?: number }).v = undefined;\n"),
        "number",
        "number | undefined",
    );
    // A path by an identifier key (a parameter never assigned): a `delete`
    // by the same key is of the path, by another key it ends the path.
    let keyed = |key: &str| {
        format!(
            "type R = {{ [key: string]: number | undefined }};\nfunction f(q: R, k: string, j: string): void {{\n  if (q[k] !== undefined) {{\n    delete q[{key}];\n    delete q[{key}];\n    const probe = q[k];\n  }}\n}}\n"
        )
    };
    kept(&keyed("k"), "number");
    ended(&keyed("j"), "number", "number | undefined");
}

#[test]
fn many_paths_past_deletes_of_their_prefix_are_walked_in_linear_time() {
    // 4,000 `delete`s of `o["v"]`, then 4,000 distinct paths `o.v[i]` in
    // one expression: each path passes every `delete` (of its prefix),
    // which a walk skips by the key of the reference they delete (about
    // 2.7 s and 2.2 GB at this size when each path judged each one).
    let count = 4_000;
    let deletes = "    delete o[\"v\"];\n".repeat(count);
    let reads: Vec<String> = (0..count).map(|i| format!("o.v[{i}]")).collect();
    let source = format!(
        "type Box = {{ v?: number[] }};\nfunction f(o: Box): number {{\n  if (o.v !== undefined) {{\n{deletes}    const ls: number[] = [{}];\n    return ls.length;\n  }}\n  return 0;\n}}\n",
        reads.join(", ")
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
}

#[test]
fn a_path_past_the_steps_a_walk_reads_reads_as_one_by_any_key() {
    // A path of `PATH_STEPS` (32) steps keeps its narrowing past a write of
    // another property and past a `delete` of a prefix; one of 33 steps
    // reads as one by a key that names no one property (D-968): both end
    // it.
    let path = |steps: usize, write: &str| {
        let chain = "!.n".repeat(steps.saturating_sub(1));
        format!(
            "type N = {{ n?: N; v?: number; w: number }};\nfunction f(o: N, p: N): void {{\n  if (o{chain}!.v !== undefined) {{\n    {write}\n    const probe = o{chain}!.v;\n  }}\n}}\n"
        )
    };
    kept(&path(32, "(p as N).w = 1;"), "number");
    ended(&path(33, "(p as N).w = 1;"), "number", "number | undefined");
    let prefix = format!("delete o{}![\"n\"];", "!.n".repeat(30));
    kept(&path(32, &prefix), "number");
    ended(&path(33, &prefix), "number", "number | undefined");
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
    // One of another reference ends it, at the same depth.
    ended(
        &source("o!.a!.a!.v").replace("delete (o!.a)", "delete (o.a!.a!.a)"),
        "number",
        "number | undefined",
    );
    // As written, each level below the reference is compared (a `delete`
    // by a key, which the pin makes no flow node for).
    kept(
        "type K = { v?: number };\ntype M = { b?: K };\ntype N = { a?: M };\nfunction f(o: N): void {\n  if (o.a !== undefined && o.a.b !== undefined && o.a.b.v !== undefined) {\n    delete o[\"a\"];\n    delete o.a[\"b\"];\n    const probe = o.a.b.v;\n  }\n}\n",
        "number",
    );
    // (With one name, `o.a` may be `o`'s object: `delete o.a["a"]` may
    // delete `o.a`, so the read of the prefix `o.a` is refused, the row's.)
    let aliased = "type N = { a?: N; v?: number };\nfunction f(o: N): void {\n  if (o.a !== undefined && o.a.a !== undefined && o.a.a.v !== undefined) {\n    delete o.a[\"a\"];\n    const probe = o.a.a.v;\n  }\n}\n";
    assert_eq!(pin(aliased).diagnostics, Vec::<String>::new());
    assert!(
        has(&submilli(aliased), "TS18048"),
        "{:?}",
        submilli(aliased)
    );
}

#[test]
fn a_write_the_binder_notes_where_no_flow_runs_keeps_the_pins_diagnostics() {
    // A write node of no reachable flow (after a `return`) and of none at
    // all (an ambient context): the pin's diagnostics in both modes.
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
fn a_paths_loop_cache_entries_are_apart_from_every_other_references() {
    // The path walk of `o.a` and the pinned walk of `o["a#"]` past a loop
    // with a call: each reads its own loop type, in either order (a byte
    // after the reference key made their keys one, D-968 (9)).
    let source = |first: &str, second: &str| {
        format!(
            "type O = {{ a: string | number; \"a#\": string | number }};\ndeclare function g(): void;\nexport function f(o: O, k: boolean): void {{\n  o[\"a#\"] = \"s\";\n  o.a = 1;\n  while (k) {{ g(); k = !k; }}\n  const {first};\n  const {second};\n}}\n"
        )
    };
    let probes_of = |source: &str| submilli(source).probes;
    assert_eq!(
        probes_of(&source("x = o[\"a#\"]", "probe = o.a")),
        vec!["string | number".to_string()]
    );
    assert_eq!(
        probes_of(&source("probe = o.a", "x = o[\"a#\"]")),
        vec!["string | number".to_string()]
    );
    // The pin's: `o.a` is `number` past the loop in both orders.
    let pinned = pin(&source("x = o[\"a#\"]", "probe = o.a")).probes;
    assert_eq!(pinned, vec!["number".to_string()]);
}

#[test]
fn a_loops_cached_type_keeps_the_pins_used_before_assigned_errors() {
    // The second read's walk takes the loop's type from the first's cache
    // (`WalkEnds`): it meets the call before the loop too, where the first
    // walk's loop ended, so it keeps the pin's `undefined`, and each read
    // is the pin's error.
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
    // (an auto type) reads no narrowing: the call after the assignment does
    // not end it.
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
fn a_case_test_that_runs_no_call_and_writes_nothing_keeps_the_narrowing() {
    // The binder makes each `case`'s test a call node of its range
    // (PRF-005), whatever it holds: a path's walk passes one that runs no
    // call and writes no property.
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
    // Two reads past one test: the second decides by the first's record.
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
fn a_case_test_that_runs_a_call_or_writes_a_property_ends_the_narrowing() {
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
        ended(&cased(test), "number", "number | null");
    }
    // A write of a property the path does not read ends nothing (I-838).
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
fn a_range_ends_the_paths_a_write_in_it_may_write_alone() {
    // Each code the binder notes as one node of its range, with a write of
    // another property and one of the path's (I-838).
    for range in [
        "try { {write} } catch { }",
        "try { {write} } catch { const probe = o.v; return; }",
        "try { {write} } finally { }",
        "try { try { {write} } finally { } } catch { }",
        "try { if (n > 1) { {write} } } catch { }",
        "class C { [({write}, \"m\")](): number { return 1; } } void C;",
        "class C { static x = ({write}); } void C;",
        "switch (n) { case ({write}, 1): break; }",
        "switch (n) { case 1: case ({write}, 2): break; default: }",
    ] {
        let program = |write: &str| {
            let write = if range.contains("({write}") {
                write.to_string()
            } else {
                format!("{write};")
            };
            let read = if range.contains("probe") {
                ""
            } else {
                "\n    const probe = o.v;"
            };
            tested(&format!("    {}{read}", range.replace("{write}", &write)))
        };
        kept(&program("p.w = 1"), "number");
        kept(&program("p.w++"), "number");
        ended(&program("p.v = null"), "number", "number | null");
        ended(&program("p.w = 1, p.v = null"), "number", "number | null");
    }
}

#[test]
fn a_key_a_flow_walk_types_names_no_one_property() {
    // The name of such a key would be of the union so far in a loop (`kk`
    // is `"v"` from the second turn on), or asked by the very walk that asks
    // for it.
    let types = "interface B { v: string | null; w: string | null }\n";
    let looped = |key: &str, write: &str| {
        format!(
            "{types}export function f(o: B, p: B, n: number): string {{\n  let kk: \"v\" | \"w\" = \"w\";\n  if (o.v === null) return \"\";\n  for (let i = 0; i < 3; i++) {{\n    {key}\n    kk = o.v === \"zz\" ? \"w\" : \"v\";\n    {write}\n  }}\n  return o.v;\n}}\n"
        )
    };
    for write in [
        "switch (n) { case (p[k] = null, 1): break; }",
        "(p[k] as string | null) = null; (p.w as string | null) = null;",
        "class C { static s: null = (p[k] = null); }",
        "p[k] = null;",
        "delete (p as Partial<B>)[k];",
    ] {
        refused(&looped("const k = kk;", write), "TS2322");
        // One its declaration names is of that property alone.
        for key in [
            "const k = \"w\";",
            "const j = \"w\"; const k = j;",
            "const k = \"w\" as const;",
            "const k: \"w\" = \"w\";",
            "type W = \"w\"; const k: W = \"w\";",
            "const k = (\"w\" satisfies string);",
            "const k = \"w\" as \"w\";",
            "const C = { V: \"v\", W: \"w\" } as const; const k = C.W;",
            "const C = ({ \"W\": \"w\" } as const) satisfies { W: string }; const k = (C.W);",
            "const q: { k: \"w\" } = { k: \"w\" }; const k = q.k;",
        ] {
            let source = looped(key, write);
            assert!(!has(&submilli(&source), "TS2322"), "{source}");
        }
    }
    // A member of an object that is no constant's, or that another form of
    // member may give.
    for key in [
        "const C: { W: \"v\" | \"w\" } = { W: \"w\" }; const k = C.W;",
        "const D = { W: \"v\" } as const; const C = { ...D } as const; const k = C.W;",
        "const C = { get W(): \"v\" { return \"v\"; } } as const; const k = C.W;",
    ] {
        refused(&looped(key, "p[k] = null;"), "TS2322");
    }
    // A parameter's written type, through a constant too, and a chain of
    // constants as long as it is read.
    for (declared, body, named) in [
        ("k: \"w\"", "", true),
        ("j: \"w\"", "const k = j;", true),
        ("k: \"v\" | \"w\"", "", false),
    ] {
        let source = format!(
            "{types}export function f(o: B, p: B, {declared}): string {{\n  if (o.v === null) return \"\";\n  {body}\n  p[k] = null;\n  return o.v;\n}}\n"
        );
        assert_eq!(!has(&submilli(&source), "TS2322"), named, "{source}");
    }
    // (Past it the flow walk names the key at an assignment of the pin's,
    // within a loop too, but not at the binder's node of a write through an
    // assertion.)
    for (constants, within, target, named) in [
        (31, "for (let i = 0; i < 3; i++) ", "p[k]", true),
        (32, "for (let i = 0; i < 3; i++) ", "p[k]", true),
        (32, "", "p[k]", true),
        (31, "", "(p[k] as string | null)", true),
        (32, "", "(p[k] as string | null)", false),
    ] {
        let target = target.replace("[k]", &format!("[k{constants}]"));
        let chain: String = (1..=constants)
            .map(|at| format!("const k{at} = k{};\n", at - 1))
            .collect();
        let source = format!(
            "{types}const k0 = \"w\";\n{chain}export function f(o: B, p: B): string {{\n  if (o.v === null) return \"\";\n  {within}{{ {target} = null; }}\n  return o.v;\n}}\n"
        );
        assert_eq!(
            !has(&submilli(&source), "TS2322"),
            named,
            "{constants} {within}{target}"
        );
    }
    // An enum's member, a number and a symbol of its own.
    for (key, write) in [
        (
            "function own(): \"w\" { return \"w\"; }\nconst k = own();",
            "p[k]",
        ),
        ("enum E { W = \"w\" }", "p[E.W]"),
        ("const n = 1;", "q[n]"),
        ("const n = -1;", "q[n]"),
        ("const s: unique symbol = Symbol(\"s\");", "r[s]"),
    ] {
        let source = format!(
            "{types}{key}\nexport function f(o: B, p: B, q: (string | null)[], r: {{ [k: symbol]: string | null }}): string {{\n  if (o.v === null) return \"\";\n  {write} = null;\n  return o.v;\n}}\n"
        );
        assert!(!has(&submilli(&source), "TS2322"), "{source}");
    }
    // The key's own question walks the range that holds its write: an
    // unrelated read before it changes nothing.
    for before in ["", "const x = o.v;"] {
        let source = format!(
            "interface B {{ v: string | null }}\nexport function f(o: B, q: B, p: Record<string, string | null>, n: number): string {{\n  if (o.v === null || q.v === null) return \"\";\n  for (let i = 0; i < 3; i++) {{\n    {before}\n    const k = q.v;\n    switch (n) {{ case (p[k] = null, 1): break; }}\n  }}\n  return q.v;\n}}\n"
        );
        let checked = submilli(&source);
        assert!(
            has(&checked, "TS2322") && has(&checked, "TS2538"),
            "{source}\n{checked:#?}"
        );
    }
}

#[test]
fn an_enums_member_is_a_key_of_its_value() {
    // The pin names a member with no initializer by the member itself.
    let program = |members: &str, test: &str, write: &str, read: &str| {
        format!(
            "enum E {{ {members} }}\nexport function f(a: (string | null)[], b: (string | null)[], n: number): string {{\n  if ({test} === null) return \"\";\n  {write}\n  return {read};\n}}\n"
        )
    };
    for members in ["A, B", "A = 0, B = 1", "Z = 1 - 2, A, B"] {
        for write in [
            "b[E.A] = null;",
            "switch (n) { case (b[E.A] = null, 1): break; }",
            "const k = E.A; try { b[k] = null; } finally { n; }",
        ] {
            refused(&program(members, "a[0]", write, "a[0]"), "TS2322");
        }
        for write in ["b[0] = null;", "b[n] = null;", "b.length = 0;"] {
            refused(&program(members, "a[E.A]", write, "a[E.A]"), "TS2322");
        }
        // The other member's.
        for (path, write) in [("a[0]", "b[E.B] = null;"), ("a[E.A]", "b[1] = null;")] {
            let source = program(members, path, write, path);
            assert_eq!(
                submilli(&source).diagnostics,
                Vec::<String>::new(),
                "{source}"
            );
        }
    }
    // `-0` is a key of `0`.
    refused(
        &program("A", "a[0]", "const k = -0; b[k] = null;", "a[0]"),
        "TS2322",
    );
}

#[test]
fn a_blocks_writes_of_the_path_itself_are_the_pins() {
    // The pin's flow has a node of each, on the way from it: the block
    // ends nothing for them, and does for another reference's. (The
    // binder notes the block for the write through an assertion in it.)
    kept(
        &tested("    try { (p as Box).w = 1; o.v = 5; } catch { }\n    const probe = o.v;"),
        "number",
    );
    kept(
        &tested("    try { (p as Box).w = 1; o.v = 5; } finally { const probe = o.v; }"),
        "number",
    );
    kept_probes(
        &tested("    try { (p as Box).w = 1; o.v = null; } catch { }\n    const probe = o.v;"),
        "number | null",
    );
    ended(
        &tested(
            "    try { o.v = 5; (p as Box).v = null; o.v = 6; } catch { }\n    const probe = o.v;",
        ),
        "number",
        "number | null",
    );
    // (Of a prefix: the declared type where the block ended in the
    // `catch`, as the pin's walk from the write.)
    let deep = |write: &str| {
        format!(
            "type Q = {{ b: {{ v: number | null }}; w: number }};\nfunction f(o: Q, p: Q): void {{\n  if (o.b.v !== null) {{\n    try {{ (p as Q).w = 1; {write} = {{ v: 1 }}; if (o.b.v === null) {{ return; }} }} catch {{ if (o.b.v === null) {{ return; }} }}\n    const probe = o.b.v;\n  }}\n}}\n"
        )
    };
    kept(&deep("o.b"), "number");
    // The pin has no node of a write through an assertion, nor joins one of
    // a nested `try` or of a class's static field to the outer `catch`.
    let thrown = |write: &str, read: &str| {
        format!(
            "{BOX}function f(o: Box, p: Box, b: boolean, e: Error, xs: (number | null)[]): void {{\n  if (o.v !== null) {{\n    try {{ {write} if (b) {{ throw e; }} }} {read}\n  }}\n}}\n"
        )
    };
    let caught = "catch { const probe = o.v; }";
    for write in [
        "(o.v as number | null) = null;",
        "(<number | null>o.v) = null;",
        "[(o.v as number | null)] = [null];",
        "({ v: (o.v as number | null) } = { v: null });",
        "for ((o.v as number | null) of xs) { b = false; }",
        "try { throw e; } catch { (o.v as number | null) = null; }",
        "try { (p as Box).w = 1; throw e; } catch { o.v = null; if (b) { throw e; } }",
    ] {
        ended(&thrown(write, caught), "number", "number | null");
    }
    for read in [
        "finally { const probe = o.v; }",
        "catch { b = true; } finally { const probe = o.v; }",
    ] {
        ended(
            &thrown("(o.v as number | null) = null;", read),
            "number",
            "number | null",
        );
    }
    // The pin's own nodes, wherever they are in the block.
    for write in [
        "(p as Box).w = 1; (o.v) = 5;",
        "(p as Box).w = 1; o!.v = 5;",
        "(p as Box).w = 1; [o.v] = [5];",
        "(p as Box).w = 1; if (b) { o.v = 5; }",
        "(p as Box).w = 1; while (b) { o.v = 5; b = false; }",
    ] {
        kept(&thrown(write, caught), "number");
    }
    // Past 16 merged writes the flow has one node, whose range is a block
    // that threw nothing.
    let many_writes = "(o.v as number | null) = null; ".repeat(12);
    ended(
        &tested(&format!(
            "    out: {{ if (o.w > 3) {{ {many_writes}break out; }} {many_writes}}}\n    const probe = o.v;"
        )),
        "number",
        "number | null",
    );
    // Past the bound the block is taken as one that ends the path.
    let many = |count: usize| {
        tested(&format!(
            "    try {{ (p as Box).w = 1; {} }} catch {{ }}\n    const probe = o.v;",
            "o.v = 5; ".repeat(count)
        ))
    };
    kept(&many(63), "number");
    ended(&many(64), "number", "number | null");
}

#[test]
fn an_unassigned_propertys_undefined_is_the_pins_past_any_number_of_ends() {
    // Each branch before the last ends the narrowing at a `??`; the last at
    // a call, past which the pin's type is the unassigned property's.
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
fn a_write_by_a_numbers_key_ends_only_the_paths_that_read_a_numeric_name() {
    // I-840: a key whose written type is a `number` names an index or
    // another numeric name.
    let program = |before: &str, key: &str| {
        format!(
            "{BOX}type Id = number;\ntype P = {{ at: number; name: string }};\nclass K {{ size = 0; }}\nfunction half(n: number): number {{ return n / 2; }}\nfunction name(): string {{ return \"v\"; }}\nfunction f(o: Box, xs: (number | null)[], n: number, s: string, id: Id, q: P, c: K, u: number | string): void {{\n  {before}\n  if (o.v !== null) {{\n    xs[{key}] = null;\n    const probe = o.v;\n  }}\n}}\n"
        )
    };
    for (before, key) in [
        ("", "n"),
        ("", "n + 1"),
        ("", "n - 1"),
        ("", "(n * 2) as number"),
        ("", "id"),
        ("", "q.at"),
        ("", "c.size"),
        ("", "xs.length - 1"),
        ("", "s.length"),
        ("", "n > 1 ? n : 0"),
        ("", "n || 1"),
        ("", "-n"),
        ("let i = 0;", "i"),
        ("let i = 0;", "i++"),
        ("let i = 0;", "(i = 2)"),
        ("const i = n + 1;", "i"),
        ("const i = half(n);", "i"),
        ("const i = Math.floor(n / 2);", "i"),
        ("const i = Number(s);", "i"),
    ] {
        kept(&program(before, key), "number");
    }
    // (A key of another type is refused at an array: a record's.)
    let record = |key: &str| {
        program("", key).replace(
            "xs: (number | null)[]",
            "xs: { [key: string]: number | null }",
        )
    };
    for key in [
        "s",
        "u",
        "q.name",
        "n + s",
        "n > 1 ? n : s",
        "`${n}`",
        "s || 1",
    ] {
        ended(&record(key), "number", "number | null");
    }
    kept(&record("n"), "number");
}

#[test]
fn a_numbers_key_ends_the_paths_that_read_an_index_a_numeric_name_or_length() {
    let program = |read: &str| {
        format!(
            "type A = {{ [key: string]: number | undefined }};\nfunction f(a: A, b: A, n: number): void {{\n  if ({read} !== undefined) {{\n    b[n] = undefined;\n    const probe = {read};\n  }}\n}}\n"
        )
    };
    for read in ["a[\"0\"]", "a[1]", "a[\"-1\"]", "a[\"NaN\"]", "a[\"1.5\"]"] {
        ended(&program(read), "number", "number | undefined");
    }
    for read in ["a[\"01\"]", "a[\"x\"]"] {
        kept(&program(read), "number");
    }
    // `length`, which an element's write may change.
    ended(
        "function f(a: number[], b: number[], n: number): void {\n  if (a.length === 0) {\n    b[n] = 1;\n    const probe = a.length;\n  }\n}\n",
        "0",
        "number",
    );
    // A `delete` by a number.
    let deleted = |read: &str| {
        format!(
            "type A = {{ [key: string]: number | undefined }};\nfunction f(a: A, b: A, n: number): void {{\n  if (a[{read}] !== undefined) {{\n    delete b[n];\n    delete b[n + 1];\n    const probe = a[{read}];\n  }}\n}}\n"
        )
    };
    kept(&deleted("\"x\""), "number");
    ended(&deleted("\"0\""), "number", "number | undefined");
}

#[test]
fn a_contextual_parameters_key_is_a_number_where_its_context_says_so() {
    let program = |parameters: &str, of: &str| {
        format!(
            "{BOX}declare function each(run: (value: number, key: {of}) => void): void;\nfunction f(o: Box, xs: {{ [key: string]: number | null }}): void {{\n  each(({parameters}) => {{\n    if (o.v !== null) {{\n      xs[i] = null;\n      const probe = o.v;\n    }}\n  }});\n}}\n"
        )
    };
    kept(&program("x, i", "number"), "number");
    ended(&program("x, i", "string"), "number", "number | null");
    ended(
        &program("x, i", "string | number"),
        "number",
        "number | null",
    );
    // (Its default does not say what a caller gives.)
    ended(
        &program("x, i = 0", "string | number"),
        "number",
        "number | null",
    );
}

#[test]
fn a_bare_write_of_a_namespaces_export_ends_its_qualified_path() {
    // Inside a namespace `g = null` writes `N.g` (I-841).
    let program = |body: &str| {
        format!(
            "namespace N {{\n  export let g: number | null = 1;\n  let h: number | null = 1;\n  export function main(): void {{\n    if (N.g !== null) {{\n      {body}\n      const probe = N.g;\n    }}\n    void h;\n  }}\n}}\nN.main();\n"
        )
    };
    ended(&program("g = null;"), "number", "number | null");
    ended(&program("[g] = [null];"), "number", "number | null");
    ended(&program("(g) = null;"), "number", "number | null");
    // Where a range runs it.
    let cased = |test: &str| {
        program(&format!(
            "switch (1 as number) {{ case ({test}, 1): {{ const probe = N.g; }} }}"
        ))
        .replace("      const probe = N.g;\n    }", "    }")
    };
    ended(&cased("g = null"), "number", "number | null");
    ended(
        &cased("(g as number | null) = null"),
        "number",
        "number | null",
    );
    kept(&cased("h = null"), "number");
    ended(
        &program("class K { static z: null = (g = null); }"),
        "number",
        "number | null",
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
fn a_bare_write_through_an_assertion_ends_a_namespaces_qualified_path() {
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
        ended(&program(write), "number", "number | null");
    }
    // Another export's, and a local's of the name.
    kept_probes(&program("(h as number | null) = null;"), "number");
    kept_probes(
        &program("{ let g: number | null = 1; (g as number | null) = null; void g; }"),
        "number",
    );
}

#[test]
fn a_write_in_a_loop_by_a_key_no_loop_changes_ends_only_the_paths_of_that_key() {
    // I-879: the key's type reads no union so far of the loops around it.
    let types = "interface B { v: string | null; w: string | null }\n";
    let looped = |path: &str, turn: &str| {
        format!(
            "{types}export function f(o: B, p: B, n: number): string {{\n  let kk: \"v\" | \"w\" = \"w\";\n  if ({path} === null) return \"\";\n  for (let i = 0; i < 3; i++) {{ {turn} }}\n  return {path};\n}}\n"
        )
    };
    for turn in [
        "const k = kk; p[k] = null;",
        "while (n > 1) { const k = kk; p[k] = null; }",
        "const k = kk; while (n > 1) { p[k] = null; }",
        "kk = \"w\"; const k = kk; p[k] = null;",
        "const k = kk; p[k] = null; if (n > i) { p[k] = \"a\"; }",
    ] {
        let kept = looped("o.v", turn);
        assert!(!has(&submilli(&kept), "TS2322"), "{kept}");
        refused(&looped("o.w", turn), "TS2322");
    }
    // One a loop changes, after the write, in the same loop or in the outer
    // one, or to what the read's own path has.
    for turn in [
        "const k = kk; p[k] = null; kk = \"v\";",
        "while (n > 1) { const k = kk; p[k] = null; } kk = \"v\";",
        "const k = kk; p[k] = null; if (o.v === \"z\") { kk = \"v\"; }",
        "const k = kk; p[k] = null; kk = o.v === \"z\" ? \"w\" : \"v\";",
        "for (const x of [1, 2]) { const k = kk; p[k] = null; if (x > 1) { kk = \"v\"; } }",
    ] {
        refused(&looped("o.v", turn), "TS2322");
        refused(&looped("o.w", turn), "TS2322");
    }
}

#[test]
fn a_write_by_a_key_a_test_narrowed_ends_only_the_paths_of_that_key() {
    // I-866: `k` holds the one key a test leaves of `kk`'s union, though
    // TypeScript's reference names no property by it.
    let program = |body: &str| {
        format!(
            "interface B {{ v: string | null; w: string | null }}\nfunction f(o: B, p: B, kk: \"v\" | \"w\", b: boolean): void {{\n  if (o.v !== null && o.w !== null) {{\n    {body}\n  }}\n}}\n"
        )
    };
    let narrowed = |path: &str| {
        program(&format!(
            "if (kk === \"w\") {{ const k = kk; p[k] = null; const probe = {path}; }}"
        ))
    };
    kept(&narrowed("o.v"), "string");
    ended(&narrowed("o.w"), "string", "string | null");
    // The whole union names both.
    let whole = |path: &str| program(&format!("const k = kk; p[k] = null; const probe = {path};"));
    ended(&whole("o.v"), "string", "string | null");
    ended(&whole("o.w"), "string", "string | null");
    // A key the initializer alone gives.
    let given = |path: &str| {
        program(&format!(
            "const k = b ? \"w\" : \"w\"; p[k] = null; const probe = {path};"
        ))
    };
    kept(&given("o.v"), "string");
    ended(&given("o.w"), "string", "string | null");
    // The read's own key.
    let read = |write: &str| {
        program(&format!(
            "if (kk === \"w\") {{ const k = kk; if (o[k] !== null) {{ {write} const probe = o[k]; }} }}"
        ))
    };
    kept(&read("p.v = null;"), "string");
    ended(&read("p.w = null;"), "string", "string | null");
    // A path with no name of its own asks for no written key's: the
    // question would be of the very type that is being resolved (TS7023).
    let map = "type M = { [x: string]: string | null };\nconst t: M = {};\n";
    for (write, k) in [
        ("o[k]", "reset({}, \"q\") ?? \"z\""),
        ("t[k]", "reset({ v: null }, \"q\") ? \"v\" : \"v\""),
    ] {
        kept(
            &format!(
                "{map}function reset(o: M, i: string) {{ if (o[i] !== null) {{ {write} = \"a\"; return o[i]; }} return \"c\"; }}\nconst k = {k};\nconst probe = typeof k;\n"
            ),
            "\"bigint\" | \"boolean\" | \"function\" | \"number\" | \"object\" | \"string\" | \"symbol\" | \"undefined\"",
        );
    }
}

#[test]
fn a_reads_key_is_typed_by_no_walk_the_pin_does_not_type_it_in() {
    // The key of the read is what the read is a part of (TS7022, TS7023,
    // TS7024): TypeScript asks its name only at an assignment node.
    for source in [
        "const cache: Record<string, number | null> = { a: 1 };\nfunction register<T>(run: () => T): string { run; return \"a\"; }\nconst id: string = register(() => cache[id] ?? 0);\nid;\n",
        "const reg: { names: Record<string, number | null>; add<T>(run: () => T): string } = { names: {}, add(run) { run; return \"a\"; } };\nconst id: string = reg.add(() => { const n = reg.names[id]; return n === null || n === undefined ? 0 : n; });\nid;\n",
        "const o: Record<string, string | null> = {};\nconst k: string = g();\nfunction g() { return o[k] ?? \"b\"; }\nk;\n",
        "const o: Record<string, string | null> = {};\nconst k: \"v\" | \"w\" = g();\nfunction g() { return o[k] === null ? \"v\" as const : \"w\" as const; }\nk;\n",
    ] {
        for checked in [pin(source), submilli(source)] {
            assert!(checked.diagnostics.is_empty(), "{source}\n{checked:#?}");
        }
    }
}

#[test]
fn a_paths_unnamed_keys_are_named_at_an_assignment_alone() {
    let program = |path: &str, write: &str| {
        format!(
            "interface B {{ v: string | null; w: string | null; n: {{ v: string | null }} }}\nfunction f(o: Record<\"a\" | \"b\", B>, p: B, kk: \"a\" | \"b\", kv: \"v\" | \"w\", key: string, q: Record<string, B>): void {{\n  if (kk === \"a\" && kv === \"v\") {{\n    const k = kk; const j = kv;\n    if ({path} !== null) {{ {write} const probe = {path}; }}\n  }}\n}}\nf;\n"
        )
    };
    // A key of a prefix, of both, and one no walk names either.
    for (path, write, stays) in [
        ("o[k].v", "p.w = null;", true),
        ("o[k].v", "p.v = null;", false),
        ("o[k][j]", "p.w = null;", true),
        ("o[k][j]", "p.v = null;", false),
        ("o[k][j]", "p[j] = null;", false),
        ("q[key].v", "key.length;", true),
        ("q[key].v", "p.w = null;", false),
        // (No node of the pin's: any key may be the read's.)
        ("o[k].v", "(p.w as string | null) = null;", false),
    ] {
        if stays {
            kept(&program(path, write), "string");
        } else {
            ended(&program(path, write), "string", "string | null");
        }
    }
}

#[test]
fn a_case_tests_class_is_searched_where_it_runs() {
    // A class evaluated in a `case`'s test runs its members' computed
    // names and its static fields' initializers, not its methods' bodies
    // or its instance fields' initializers.
    for test in [
        "[class { [g()](): number { return 1; } }].length",
        "[class { get [g()](): number { return 1; } }].length",
        "[{ [g()](): number { return 1; } }].length",
    ] {
        ended(&cased(test), "number", "number | null");
    }
    for test in [
        "[class { x = g(); }].length",
        "[class { constructor() { g(); } }].length",
        "[class { static m(): number { return g(); } }].length",
        "[class { static f = () => g(); }].length",
    ] {
        kept(&cased(test), "number");
    }
}

#[test]
fn a_static_fields_initializer_ends_the_narrowing_where_it_runs_a_call_or_writes() {
    // A static field's initializer runs where its class is evaluated: the
    // binder notes it on the enclosing flow, and its calls and writes end
    // a path's narrowing there, in a declaration or an expression.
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
        ended(&class(member), "number", "number | null");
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
    ended(
        &boxed(
            "  if (o.v !== null) {\n    const C = class { static x = clear(p); };\n    const probe = o.v;\n    void C;\n  }",
        ),
        "number",
        "number | null",
    );
    // At the top level, past an assignment of the path.
    ended(
        "type Box = { v: number | null };\nconst b: Box = { v: 1 };\nconst p: Box = b;\nb.v = 5;\nclass A { static x = (p.v = null); }\nconst probe = b.v;\nvoid A;\n",
        "number",
        "number | null",
    );
}

#[test]
fn a_try_blocks_calls_end_a_path_only_on_an_exceptions_way_into_the_finally_block() {
    // Tested after the try block's call and read past the `finally`
    // block: the block ended normally, so no call ran after the test.
    let source = |read: &str| {
        boxed(&format!(
            "  try {{\n    clear(p);\n    if (o.v === null) {{\n      throw new Error(\"x\");\n    }}\n  }} finally {{\n    {read}\n  }}\n  const probe = o.v;"
        ))
    };
    kept(&source(""), "number");
    // Read in the `finally` block, which an exception after the call may
    // reach: the declared type, in the finally block and past it.
    ended(
        &boxed(
            "  if (o.v !== null) {\n    try {\n      clear(p);\n    } finally {\n      const probe = o.v;\n    }\n  }",
        ),
        "number",
        "number | null",
    );
    // An outer `catch` past an inner `finally`: the exception's way.
    ended(
        &boxed(
            "  if (o.v !== null) {\n    try {\n      try {\n        clear(p);\n      } finally {\n        p.w = 1;\n      }\n    } catch {\n      const probe = o.v;\n    }\n  }",
        ),
        "number",
        "number | null",
    );
}

#[test]
fn a_methods_computed_name_ends_the_narrowing_where_it_runs_a_call() {
    // The binder notes a method's computed name as a call node of its
    // range (PRF-005), whatever it holds.
    let class = |name: &str| {
        boxed(&format!(
            "  if (o.v !== null) {{\n    class C {{ [{name}](): number {{ return 1; }} }}\n    const probe = o.v;\n    void C;\n  }}"
        ))
    };
    kept(&class("\"m\""), "number");
    ended(
        &format!("function k(): string {{ return \"m\"; }}\n{}", class("k()")),
        "number",
        "number | null",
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
    // a read of the path; then 3,000 reads past them all, whose walks end
    // at the last call and whose pin's walks pass the whole chain.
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
    // expression: each read's walk looks the run up (about 4 s at 20,000
    // when it stepped through each write).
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
fn a_long_path_past_deletes_of_each_prefix_is_walked_in_linear_time() {
    // A path of 400 steps of distinct names, tested, a `delete` of each
    // prefix's property, then a read: each prefix's walk passes the
    // `delete`s before it (about 79 s at 300 steps when each passed key
    // was looked up again; 36 s at 400 when each was judged).
    let count = 400;
    let mut types = String::new();
    for i in 0..count {
        types.push_str(&format!("type T{i} = {{ a{i}?: T{} }};\n", i + 1));
    }
    types.push_str(&format!("type T{count} = {{ v: number | null }};\n"));
    let step = |i: usize| (0..i).map(|j| format!("!.a{j}")).collect::<String>();
    let mut deletes = String::new();
    for i in 1..count {
        deletes.push_str(&format!("    delete o{}[\"a{i}\"];\n", step(i)));
    }
    let path = format!("o{}!.v", step(count));
    let source = format!(
        "{types}export function f(o: T0): number {{\n  if ({path} !== null) {{\n{deletes}    return {path};\n  }}\n  return 0;\n}}\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert!(
        checked.diagnostics.len() < count * 2,
        "{:?}",
        checked.diagnostics.first()
    );
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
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

#[test]
fn many_ranges_with_writes_are_searched_once() {
    // 1,000 `case`s whose tests write another property, each clause a read
    // of the path past every test before it (about 0.25 s in a release
    // build); and `try` blocks nested 400 deep that each write one, whose
    // `catch` reads the path.
    let clauses: String = (0..1_000)
        .map(|i| format!("      case (p.w = {i}): s = s + (o.v ?? 1); break;\n"))
        .collect();
    let cases = format!(
        "{BOX}function f(o: Box, p: Box, k: number): number {{\n  let s = 0;\n  if (o.v !== null) {{\n    switch (k) {{\n{clauses}    }}\n  }}\n  return s;\n}}\n"
    );
    let depth = 400;
    let nested = format!(
        "{BOX}function f(o: Box, p: Box): number {{\n  let s = 0;\n  if (o.v !== null) {{\n{}{}  }}\n  return s;\n}}\n",
        "try { (p as Box).w = 1;\n".repeat(depth),
        "(p as Box).w = 2; } catch { const n: number = o.v; s = s + n; }\n".repeat(depth)
    );
    for source in [cases, nested] {
        let start = Instant::now();
        let checked = submilli(&source);
        let elapsed = start.elapsed();
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    }
}
