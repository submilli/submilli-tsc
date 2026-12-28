//! The checker's condition and loop hooks of PRF-026 in both modes: the
//! same script gives the pin's types in `pin` mode, and in `submilli` mode
//! those of rows `loop-incomplete-narrowing` (O-130: a read in or after a
//! loop has a finished analysis's type), `coalesce-condition-narrowing`
//! (O-128: a `??` in a condition narrows nothing) and
//! `case-test-assignment` (O-187: a variable a `case`'s test assigns has
//! its declared type past the test).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::profile_hook_tests::{Checked, has, pin, submilli};

/// The types of the declarations named `probe` in each mode, with no
/// error in `pin` mode.
pub(crate) fn probes(source: &str) -> (Vec<String>, Vec<String>) {
    let Checked {
        probes: pinned,
        diagnostics,
    } = pin(source);
    assert_eq!(diagnostics, Vec::<String>::new(), "pin: {source}");
    let Checked { probes, .. } = submilli(source);
    (pinned, probes)
}

/// Asserts that the probe of `source` is `pinned` in `pin` mode and
/// `finished` in `submilli` mode, with no error in either.
pub(crate) fn changed(source: &str, pinned: &str, finished: &str) {
    assert_eq!(
        probes(source),
        (vec![pinned.to_string()], vec![finished.to_string()]),
        "{source}"
    );
    assert_eq!(
        submilli(source).diagnostics,
        Vec::<String>::new(),
        "submilli: {source}"
    );
}

/// Asserts that the probe of `source` is `pinned` in both modes, with no
/// error in either.
pub(crate) fn kept(source: &str, pinned: &str) {
    changed(source, pinned, pinned);
}

/// `source` checked in `submilli` mode on a thread with the compiler's
/// stack (a walk of thousands of nested steps), and how long it took.
pub(crate) fn timed(source: String) -> (Checked, Duration) {
    let start = Instant::now();
    let checked = crate::compile_thread::run("loop-condition-hooks", move || submilli(&source))
        .expect("the compile thread runs");
    (checked, start.elapsed())
}

// ---------------------------------------------------------------------
// Loops (O-130)

#[test]
fn a_loops_cached_type_of_an_unfinished_enclosing_analysis_is_not_kept() {
    // Way (a): the inner loop's type is cached while the outer loop's
    // analysis is in progress, after `b = b` read its union so far: the
    // outer loop's second turn reads the `true` its first turn assigned.
    changed(
        "function f(p: number): string { let acc = \"\"; let b: boolean | string = \"q\"; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; b = b; let k3 = 0; while (k3 < 1) { k3 = k3 + 1; const probe = b; acc = acc.concat(String(b), \",\"); } if (p > 0) { b = true; } } return acc; }",
        "string",
        "string | true",
    );
    // With no assignment of a variable to itself.
    changed(
        "function f(): string { let a: string | boolean = false; let b: string | boolean = false; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; a = b; let k2 = 0; while (k2 < 2) { k2 = k2 + 1; if (a === b) { const probe = a; b = a; b = \"t\"; } } } return String(a).concat(String(b)); }",
        "false",
        "string | false",
    );
    // In one loop: `x`'s question, asked inside `w`'s analysis, read the
    // union so far of `w`'s loop.
    changed(
        "function h(c: boolean): string { let x: string | number | null = null; let w: string | number = 1; let acc = \"\"; let i = 0; while (i < 3) { i = i + 1; if (typeof w === \"number\") { } if (typeof x === \"number\") { } const v1: string | number = (x || 7); w = v1; if (c) { x = \"ab\"; } } const probe = w; return acc.concat(String(w)); }",
        "number",
        "string | number",
    );
}

#[test]
fn a_joins_type_kept_from_an_ended_analysis_is_asked_again() {
    // Way (b): the join after the `if` kept the type an unfinished pass
    // left there; the loop's second turn holds `5`.
    changed(
        "function f(c: boolean): string { let x: string | number | null = \"a\"; let acc = \"\"; let i = 0; while (i < 3) { i = i + 1; if (typeof x === \"string\") { acc = acc.concat(\"s\"); } const probe = x!; acc = acc.concat(String(x!), \",\"); if (c) { x = 5; } } return acc; }",
        "string",
        "string | number",
    );
}

#[test]
fn a_loops_type_found_in_an_inner_loops_first_pass_is_not_kept() {
    // Way (c): the innermost loop assigns `x` the number `y` holds.
    changed(
        "function f(): string { let x: string | number | null = \"a\"; let y: string | number | null = 2; let i = 0; while (i < 3) { i = i + 1; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; let k2 = 0; while (k2 < 3) { k2 = k2 + 1; x = y; } } if (typeof x === \"string\") { } } const probe = x; return String(x); }",
        "string",
        "string | number",
    );
    // At the head of the outer loop.
    changed(
        "function f(n: number, p: number | null): string { let acc = \"\"; let x: string | number | null = p === null ? n : p; let i = 0; while (i < 2) { i = i + 1; if (x) { const probe = x; acc = acc.concat(\"t\"); } let j = 0; while (j < 3) { j = j + 1; let k = 0; while (k < 3) { k = k + 1; x = acc; } } if (typeof x !== \"object\") { acc = acc.concat(\"o\"); } else { continue; } } return acc; }",
        "number",
        "string | number",
    );
}

#[test]
fn a_kept_type_that_read_a_frame_above_the_lowest_is_not_kept_past_it() {
    // The type at the false branch of `x === "q"` read `y`'s frame and,
    // above it, `x`'s, whose union grew after: held to `y`'s frame alone,
    // it was read again with `x` a `string`, and `y` a `string` where the
    // pin gives `string | true` (review round 2).
    let source = "function f(): string { let x: string | boolean = \"b\"; let y: string | boolean = \"b\"; let acc = \"\"; let k1 = 0; while (k1 < 4) { k1 = k1 + 1; if (k1 !== 2) { const s: string = y; acc = acc.concat(s.toUpperCase()); x = true; } else { let k7 = 0; L7: while (k7 < 3) { k7 = k7 + 1; let k9 = 0; while (k9 < 2) { k9 = k9 + 1; if ((x === \"q\")) { if (k1 > 99) { break L7; } } y = x; } x = y; } } } return acc; }";
    let pinned = pin(source);
    assert!(has(&pinned, "TS2322"), "{:?}", pinned.diagnostics);
    assert_eq!(submilli(source).diagnostics, pinned.diagnostics);
    // Way (b) through three loops.
    changed(
        "function f(): string { let x: string | boolean | null = null; let y: string | boolean | null = true; let z: string | boolean | null = true; let acc = \"\"; let k1 = 0; while (k1 < 1) { k1 = k1 + 1; x = x; x = \"\"; let k5 = 0; while (k5 < 2) { k5 = k5 + 1; z = (y || null); let k7 = 0; while (k7 < 3 - k5) { k7 = k7 + 1; y = z; z = (typeof x === \"string\" ? x : y); } x = y; } if (x !== true) { const probe = x; acc = acc.concat(String(x)); } } return acc; }",
        "string",
        "string | null",
    );
}

#[test]
fn a_loop_whose_pass_read_less_of_its_own_union_is_analysed_again() {
    // `z = x` takes `x`'s type, which `x = (z || "b")` found from `z`'s
    // union so far, `true`: the second pass, from `true | null`, finds
    // `"b"` (review round 2).
    changed(
        "function f(): string { let x: string | boolean | null = null; let y: string | boolean | null = null; let z: string | boolean | null = true; let acc = \"\"; let k1 = 0; while (k1 < 4) { k1 = k1 + 1; let k2 = 0; while (k2 < (k1 === 4 ? 1 : 0)) { k2 = k2 + 1; x = z; y = x; } if (y !== null && y !== true) { const probe = y; acc = acc.concat(String(y)); } if (k1 === 2) { x = (z || \"b\"); } else { z = x; } } return acc; }",
        "never",
        "string",
    );
}

#[test]
fn a_pass_whose_reads_saw_the_union_it_found_is_final() {
    // The read of `x` in the test saw `number`; the pass found `number`
    // and the `never` of the `continue`, the same union: no other pass.
    kept(
        "declare function c(): boolean; function f(): string { let x: string | number | boolean | null = 1; while (c()) { if (typeof x === \"boolean\") { continue; } } const probe = x; return String(x); }",
        "number",
    );
}

#[test]
fn a_union_that_grows_at_each_pass_is_analysed_until_it_holds_every_type() {
    // `next(x)` of the union so far gives one more literal at each pass:
    // eleven passes, the declared union (the pin's one pass: `0 | 1`).
    let source = counter(10, "const probe = x;");
    changed(&source, "0 | 1", "N");
}

/// A loop that steps `x` through the literals `0` to `n` by a type-level
/// counter, then `tail`.
fn counter(n: usize, tail: &str) -> String {
    let literals: Vec<String> = (0..=n).map(|i| i.to_string()).collect();
    let steps: Vec<String> = (0..=n)
        .map(|i| format!("{i}: {}", i.saturating_add(1).min(n)))
        .collect();
    format!(
        "type N = {}; type Next = {{ {} }}; declare function next<T extends N>(v: T): Next[T]; declare function c(): boolean; function f(): number {{ let x: N = 0; while (c()) {{ x = next(x); }} {tail} return x; }}",
        literals.join(" | "),
        steps.join("; ")
    )
}

#[test]
fn a_loop_whose_union_holds_the_declared_type_makes_no_other_pass() {
    // A fuzzed program (review round 2's generator) whose analysis of the
    // outer loop starts from the declared type an inner one left.
    kept(
        "declare function c(): boolean; function f(y: string | number | boolean | null): string { let x: string | number | boolean | null = 2; let z: string | number | boolean | null = false; L2: while (c()) { if (y) { L3: while (c()) { z = (z || true); L4: while (c()) { if (typeof z !== \"boolean\") { } L5: do { if (typeof y === \"boolean\") { continue L2; } } while (c()); } if (!x) { L6: for (; c();) { L7: while (c()) { z = (typeof x === \"string\" ? x : x); } } } } } x = false; if ((z === false)) { if (z === null) { z = \"b\"; } else { z = null; L8: while (c()) { } } } z = z; } const probe = z; return String(x); }",
        "string | number | boolean | null",
    );
}

#[test]
fn an_answer_kept_from_a_stack_alike_holds_where_the_frames_have_its_contents() {
    // A fuzzed program (review round 2's generator) whose shared nodes'
    // types are read again where the frames from the lowest to the highest
    // they read have the same contents, pushed by another pass.
    kept(
        "declare function c(): boolean; function f(y: string | number | boolean | null, k: number): string { let x: string | number | boolean | null = true; let z: string | number | boolean | null = 1; do { L2: for (; k < 4; k = k + 1) { do { if (c()) { if (y) { x = z; } z = (typeof y === \"string\" ? y : x); } if (typeof z === \"string\") { continue L2; } if (typeof y === \"string\") { if (z !== null) { break; } } } while (k < 2); } } while (k < 3); const probe = z; return String(x); }",
        "string | number | true",
    );
}

#[test]
fn a_loop_that_reads_no_enclosing_analysis_is_typed_as_the_pin_types_it() {
    kept(
        "function f(c: boolean): number { let x: string | number = 1; let i = 0; while (i < 3) { i = i + 1; if (c) { x = \"a\"; } } const probe = x; return 0; }",
        "string | number",
    );
    kept(
        "function f(c: boolean): number { let x: string | number = 1; let i = 0; while (i < 3) { i = i + 1; if (typeof x === \"number\") { const probe = x; } if (c) { x = \"a\"; } } return 0; }",
        "number",
    );
    // Nested loops whose inner one assigns only its own variable.
    kept(
        "function f(): number { let x: string | number = 1; let i = 0; while (i < 3) { i = i + 1; let j = 0; while (j < 2) { j = j + 1; x = \"s\"; } } const probe = x; return 0; }",
        "string | number",
    );
}

/// A function of `count` variables assigned in a loop one from the next
/// (`v0 = v1; …`), the last a string where `c` holds, back to the first
/// where `cycle`; then `v1` read after the loop.
fn chain_in_a_loop(count: usize, cycle: bool) -> String {
    let mut source = String::from("function f(c: boolean): string {\n");
    for i in 0..count {
        writeln!(source, "  let v{i}: string | number | boolean = {i};").unwrap();
    }
    let last = count.saturating_sub(1);
    source.push_str("  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n");
    writeln!(source, "    if (c) {{ v{last} = \"s\"; }}").unwrap();
    for (i, next) in (0..last).zip(1..) {
        writeln!(source, "    v{i} = v{next};").unwrap();
    }
    if cycle {
        writeln!(source, "    v{last} = v0;").unwrap();
    }
    source.push_str("  }\n  let acc = \"\";\n");
    for i in 0..count {
        writeln!(source, "  acc = acc.concat(String(v{i}));").unwrap();
    }
    source.push_str("  const probe = v1;\n  return acc;\n}\n");
    source
}

#[test]
fn a_chain_of_three_thousand_narrowings_in_a_loop_is_bounded() {
    // 3,000 variables assigned one from the next in a loop, then each read
    // after it (about 0.33 s, the pin 0.27 s; as a cycle 0.48 s, the pin
    // 0.26 s, in a release build).
    for cycle in [false, true] {
        let (checked, elapsed) = timed(chain_in_a_loop(3_000, cycle));
        assert_eq!(checked.probes, vec!["string | number".to_string()]);
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    }
}

#[test]
fn deeply_nested_loops_are_bounded() {
    // 24 loops each in the one before, the innermost assigning `x` and
    // `y` one from the other: each loop's analysis reads the enclosing
    // ones' unions, and none is cached until the outermost ends.
    let depth = 24;
    let mut source = String::from(
        "function f(c: boolean): string {\n  let x: string | number | boolean = 1;\n  let y: string | number | boolean = \"a\";\n",
    );
    for d in 0..depth {
        writeln!(
            source,
            "  let k{d} = 0;\n  while (k{d} < 2) {{\n    k{d} = k{d} + 1;\n    x = y;"
        )
        .unwrap();
    }
    source.push_str("    y = x;\n    if (c) { y = true; }\n");
    for _ in 0..depth {
        source.push_str("  }\n");
    }
    source.push_str("  const probe = x;\n  return String(x);\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string | number | true".to_string()]);
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn nested_loops_whose_finally_blocks_break_out_are_bounded() {
    // 24 labeled loops each in the `finally` of the one before, the
    // innermost breaking out of each: many paths of one pass reach each
    // node, whose walk is kept while a frame of the same contents is on
    // the stack (about 0.02 s in a release build; with the entries held
    // to one analysis only, each level multiplied the time by four).
    let depth = 24;
    let mut source = String::from(
        "const XS: number[] = [1];\nfunction f(c: boolean): number {\n  let x: number | undefined = 0;\n  x = XS[5];\n",
    );
    for level in 1..=depth {
        write!(
            source,
            "L{level}: for (;;) {{ try {{ XS.length; }} finally {{ "
        )
        .unwrap();
    }
    for level in 1..=depth {
        write!(source, "if (c) {{ break L{level}; }} ").unwrap();
    }
    source.push_str(&"} } ".repeat(depth));
    source.push_str("\n  const probe = x;\n  return x ?? 1;\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["number".to_string()]);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn nested_finally_loops_in_many_functions_are_bounded() {
    // The program above, 32 loops deep, in 50 functions: each function's
    // walk keeps the shared nodes' types its finished and unfinished
    // analyses leave (about 0.06 s in a release build; with each walk's
    // entries that no longer held left in its list and walked again, 24 s).
    let (checked, elapsed) = timed(finally_loops(32, 50));
    assert_eq!(checked.probes, vec!["number".to_string()]);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn a_type_guard_past_a_loop_whose_union_is_reduced_is_typed_as_the_pin_types_it() {
    // A type guard in the loop reduces its union by subtypes (`B` of `A`):
    // the finished analysis's type is kept for good, as with no reduction.
    let guard = "interface A { a: number } interface B extends A { b: number } function isB(v: unknown): v is B { return typeof v === \"object\"; } ";
    kept(
        &format!(
            "{guard}function f(c: boolean, a: A): number {{ let x: number | A = 0; let i = 0; while (i < 3) {{ i = i + 1; if (isB(x)) {{ x = 1; }} if (c) {{ x = a; }} }} if (isB(x)) {{ const probe = x; }} return 0; }}"
        ),
        "B",
    );
    kept(
        &format!(
            "{guard}function f(c: boolean, a: A): number {{ let x: number | A = 0; let i = 0; while (i < 3) {{ i = i + 1; let j = 0; while (j < 2) {{ j = j + 1; if (isB(x)) {{ }} }} if (c) {{ x = a; }} }} const probe = x; return 0; }}"
        ),
        "number | A",
    );
}

#[test]
fn nested_finally_loops_with_a_type_guard_are_bounded() {
    // The loops of `finally_loops` with a type guard in each, whose unions
    // are reduced by subtypes: their finished analyses are kept for good
    // too (about 0.03 s in a release build; with reduced unions never kept
    // for good, past the flow loop work at 23 loops).
    let depth = 24;
    let mut source = String::from(
        "const XS: number[] = [1];\ninterface A { a: number } interface B extends A { b: number }\nfunction isB(v: unknown): v is B { return typeof v === \"object\"; }\nfunction f(c: boolean): number {\n  let x: number | A | undefined = 0;\n  x = XS[5];\n",
    );
    for level in 1..=depth {
        write!(
            source,
            "L{level}: for (;;) {{ if (isB(x)) {{ XS.length; }} try {{ XS.length; }} finally {{ "
        )
        .unwrap();
    }
    for level in 1..=depth {
        write!(source, "if (c) {{ break L{level}; }} ").unwrap();
    }
    source.push_str(&"} } ".repeat(depth));
    source.push_str("\n  const probe = x;\n  return typeof x === \"number\" ? x : 1;\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["number".to_string()]);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

/// `count` functions each holding `depth` labeled loops each in the
/// `finally` of the one before, breaking out of each, then a read.
fn finally_loops(depth: usize, count: usize) -> String {
    let mut source = String::from("const XS: number[] = [1];\n");
    for function in 0..count {
        write!(
            source,
            "function f{function}(c: boolean): number {{\n  let x: number | undefined = 0;\n  x = XS[5];\n"
        )
        .unwrap();
        for level in 1..=depth {
            write!(
                source,
                "L{level}: for (;;) {{ try {{ XS.length; }} finally {{ "
            )
            .unwrap();
        }
        for level in 1..=depth {
            write!(source, "if (c) {{ break L{level}; }} ").unwrap();
        }
        source.push_str(&"} } ".repeat(depth));
        source.push_str("\n  return x ?? 1;\n}\n");
    }
    source.push_str("const probe = f0(true);\n");
    source
}

#[test]
fn nested_finally_loops_past_the_flow_depth_are_bounded() {
    // The program above 36 loops deep, in 300 functions: the walk of each
    // function's read meets the pin's depth of 2,000 steps (TS2563), after
    // which the function's reads are of the error type and the notes are
    // read as in `pin` mode (D-974): about 0.2 s in a release build; with
    // the notes still read, the analyses the error cut short were walked
    // again, about 50 ms a function.
    let (checked, elapsed) = timed(finally_loops(36, 300));
    assert_eq!(
        checked
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.starts_with("TS2563:"))
            .count(),
        300
    );
    assert!(elapsed < Duration::from_secs(8), "{elapsed:?}");
}

#[test]
fn nested_loops_that_assign_from_one_another_are_bounded() {
    // 24 loops each in the one before, each ending in a branch that
    // assigns `x` and `y` one from the other: each loop's analysis reads
    // the enclosing ones' unions; its type is kept with the frames it read
    // and given again where they are the same (about 0.01 s in a release
    // build; with no loop type kept, each level multiplied the time by
    // 3.4, 19 s at 15 levels).
    let depth = 24;
    let mut body = String::new();
    for _ in 0..depth {
        body = format!("while (c()) {{ {body} if (c()) {{ x = y; }} else {{ y = x; }} }}");
    }
    let source = format!(
        "declare function c(): boolean;\nfunction f(): number | string {{\n  let x: number | string = 1;\n  let y: number | string = \"a\";\n  {body}\n  const probe = x;\n  return y;\n}}\n"
    );
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string | number".to_string()]);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn many_jumps_to_a_loops_start_are_bounded() {
    // 800 `continue`s in a loop, each after a test of the variable the
    // loop assigns: each back edge's walk is shared, and an entry walked
    // again takes the place of the one that no longer held (about 0.03 s
    // in a release build, as the pin; the first review of PRF-026 measured
    // the time growing with the fourth power of the count where each
    // walk's entry was added anew).
    let mut source = String::from(
        "declare function read(): string;\nfunction scan(limit: number): number {\n  let ch: string | undefined = read();\n  let i = 0;\n  while (i < limit) {\n    i = i + 1;\n",
    );
    for k in 0..800 {
        writeln!(source, "    if (ch === \"c{k}\") {{ continue; }}").unwrap();
    }
    source.push_str("    ch = read();\n  }\n  const probe = ch;\n  return i;\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string".to_string()]);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn nested_loops_that_break_out_and_narrow_are_bounded() {
    // A program of the first review of PRF-026, from a fuzz of nested
    // loops: 18 loops, some nested 6 deep, that break out to labels, narrow
    // by comparisons and assign three variables from one another, each
    // `q` declaration naming the type of its read (TS2322); with no loop
    // type kept the check did not end within the review's hour (about
    // 0.01 s in a release build).
    let source = r#"declare function rec(n: number, v: unknown): void;
function f(c1: boolean, c2: boolean, n: number): void { let x: "a" | "b" | "c" | 1 | 2 | null = "c"; let y: "a" | "b" | "c" | 1 | 2 | null = "a"; let z: "a" | "b" | "c" | 1 | 2 | null = "b"; let k1 = 0; while (k1 < 3) { k1 = k1 + 1; let k2 = 0; L2: while (k2 < 2) { k2 = k2 + 1; if (!(y === x)) { break; } let k3 = 0; L3: while (k3 < 1) { k3 = k3 + 1; if (!(y === y)) { break; } let k4 = 0; while (k4 < 3) { k4 = k4 + 1; let k5 = 0; L5: while (k5 < 2) { k5 = k5 + 1; if (!(y === 1)) { break; } let k6 = 0; while ((typeof x === "string") && k6 < 1) { k6 = k6 + 1; if (z === x) { break; } } const d1 = x; y = d1; z = z; const q2: never = x; rec(2, x); } } if (x === y) { break; } z = z; let k7 = 0; while ((x === z) && k7 < 3) { k7 = k7 + 1; let k8 = 0; while (k8 < 2) { k8 = k8 + 1; if (!(z === x)) { break; } let k9 = 0; while (k9 < 3) { k9 = k9 + 1; if (x === "c") { break; } const q3: never = z; rec(3, z); if (c1) { break; } } if (y === y) { continue; } } if (c2) { break; } let k10 = 0; L10: while (k10 < 1) { k10 = k10 + 1; if (!(z !== 1)) { break; } let k11 = 0; while (k11 < 2) { k11 = k11 + 1; const d4 = z; x = d4; } let k12 = 0; while (k12 < 1) { k12 = k12 + 1; if (!(c1)) { break; } if (c1) { break L2; } if (y === z) { break L2; } z = h(y, c1); if (x !== "a") { break; } } y = y; let k13 = 0; while ((y !== "b") && k13 < 1) { k13 = k13 + 1; if (c1) { break; } if (y !== "b") { break; } } } if (z !== "b") { break L3; } } } const q5: never = z; rec(5, z); x = x; if (z === z) { break; } } let k14 = 0; L14: while (k14 < 3) { k14 = k14 + 1; y = y; let k15 = 0; while (k15 < 3) { k15 = k15 + 1; if (typeof y === "string") { let k16 = 0; while (k16 < 3) { k16 = k16 + 1; const q6: never = x; rec(6, x); if (y === z) { break; } const d7 = z; z = d7; } if (x === 2) { continue; } } } let k17 = 0; while ((c2) && k17 < 1) { k17 = k17 + 1; z = z; } } if (z === "a") { continue; } } if (c1) { let k18 = 0; while (k18 < 3) { k18 = k18 + 1; if (!(z === "a")) { break; } if (y === y) { continue; } z = h(y, c1); } } const q8: never = x; rec(8, x); z = z; const q9: never = x; rec(9, x); }
function h(v: "a" | "b" | "c" | 1 | 2 | null, c: boolean) { let w = v; let k = 0; while (k < 2) { k = k + 1; if (w === "a") { w = 1; } else if (c) { w = "b"; } } return w; }
"#;
    let (checked, elapsed) = timed(source.to_string());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    // The `q` declarations, the comparisons of variables narrowed to
    // literals of no overlap, and the pin's circular `const`s.
    assert!(
        checked.diagnostics.iter().all(|diagnostic| {
            ["TS2322:", "TS2367:", "TS7022:"]
                .iter()
                .any(|code| diagnostic.starts_with(code))
        }),
        "{:?}",
        checked.diagnostics
    );
    assert!(has(&checked, "TS2322"));
}

// ---------------------------------------------------------------------
// Coalescing conditions (O-128)

#[test]
fn a_coalescing_condition_narrows_nothing_in_its_false_branch() {
    // `p ?? false` is false for `0` too.
    changed(
        "function f(p: number | null): number { if (p ?? false) { return 1; } else { const probe = p; return 2; } }",
        "null",
        "number | null",
    );
    // Under `!`.
    changed(
        "function f(p: number | null): number { if (!(p ?? false)) { const probe = p; return 1; } return 2; }",
        "null",
        "number | null",
    );
    // As an operand of `||`.
    changed(
        "function f(p: number | null, q: boolean): number { if (q || (p ?? false)) { return 1; } const probe = p; return 2; }",
        "null",
        "number | null",
    );
}

#[test]
fn a_coalescing_condition_in_loops_asks_nothing_for_a_note() {
    // Its operands read variables the loops assign: to ask of each at the
    // check's walk what TypeScript narrows would analyse the loops again
    // for each, and spend `Counter::FlowLoopWork`.
    let step = |from: &str, to: &str| format!("if (e ?? ({from} === {to})) {{ {to} = {from}; }} ");
    let steps = [step("x", "y"), step("y", "z"), step("z", "x")].concat();
    let nested = format!(
        "declare function c(): boolean;\nexport function f(e: boolean | null): unknown {{\n  let x: number | string | boolean | null = 1;\n  let y: number | string | boolean | null = \"a\";\n  let z: number | string | boolean | null = true;\n  {}{steps}x = y; y = z; z = x; }} while (c());{}\n  return [x, y, z];\n}}\n",
        "do { ".repeat(6),
        format!(" y = z; z = x; {steps}}} while (c());").repeat(5),
    );
    let count = 300usize;
    let mut chained = String::from(
        "declare function g(): void;\nexport function f(c: boolean | null): string | number | null {\n",
    );
    for index in 0..=count {
        chained.push_str(&format!(
            "  let x{index}: string | number | null = {index};\n"
        ));
    }
    chained.push_str("  while (c) {\n");
    for index in 0..count {
        chained.push_str(&format!(
            "    if (c ?? (x{index} === x{})) {{ g(); }}\n",
            index + 1
        ));
    }
    chained.push_str(&format!("    x{count} = null;\n  }}\n  return x0;\n}}\n"));
    for source in [nested, chained] {
        let start = std::time::Instant::now();
        assert_eq!(submilli(&source).diagnostics, Vec::<String>::new());
        let elapsed = start.elapsed();
        assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
    }
}

#[test]
fn a_coalescing_conditions_right_operand_narrows_nothing() {
    // `x` is not tested where `a` is not nullish.
    changed(
        "function f(a: number, x: number | undefined): string { if (a ?? !x) { return \"t\"; } const probe = x; return String(x); }",
        "number",
        "number | undefined",
    );
}

#[test]
fn a_coalescing_value_and_a_coalescing_operand_keep_the_pins_narrowing() {
    // The left operand of a `??`, which is tested by whether it is nullish.
    kept(
        "function f(p: number | null, q: number | null): number { const v = (p ?? q) ?? (() => { const probe = p; return 1; })(); return v; }",
        "null",
    );
    // A value read in a condition later narrows nothing in either mode.
    kept(
        "function f(p: number | null): number { const v = p ?? false; if (!v) { const probe = p; } return 2; }",
        "number | null",
    );
    // An assignment in the right operand runs where the left is nullish.
    kept(
        "function f(p: number | null): number { if (p ?? (p = 5)) { return 1; } const probe = p; return 2; }",
        "number",
    );
    // A conditional's and a loop's condition.
    kept(
        "function f(p: number | null): number { const v = p ?? false ? 1 : 2; const probe = p; return v; }",
        "number | null",
    );
    kept(
        "function f(p: number | null): number { while (p ?? false) { const probe = p; return 1; } return 2; }",
        "number | null",
    );
}

#[test]
fn a_coalescing_condition_narrows_nothing_in_a_conditional_or_a_framed_binding() {
    // A conditional's false branch.
    changed(
        "function f(p: number | null): number | null { const v = (p ?? false) ? 1 : p; const probe = v; return v; }",
        "1 | null",
        "number | null",
    );
    // A right operand that is itself a binary expression, which the binder
    // binds in frames.
    changed(
        "function f(p: number | null, k: number): number { if (p ?? (k === 1)) { return 1; } const probe = p; return 2; }",
        "null",
        "number | null",
    );
}

#[test]
fn a_logical_condition_keeps_the_pins_narrowing() {
    // `||` and `&&` are no `??`: their narrowing holds in both modes.
    kept(
        "function f(p: string | null): number { if (p || false) { const probe = p; return 1; } return 2; }",
        "string",
    );
    kept(
        "function f(p: string | null, q: boolean): number { if (q && p) { const probe = p; return 1; } return 2; }",
        "string",
    );
}

#[test]
fn a_long_chain_of_coalescing_conditions_is_bounded() {
    // 3,000 `??` in one condition, each operand of an `||`, and 1,500
    // conditions one after the other (a walk past each of their joins
    // takes a frame: 2,000 is the pin's limit, TS2563).
    let count = 3_000;
    let operands: Vec<String> = (0..count).map(|_| "(p ?? false)".to_string()).collect();
    let mut source = format!(
        "function f(p: number | null): number {{\n  if ({}) {{ return 1; }}\n",
        operands.join(" || ")
    );
    for _ in 0..count / 2 {
        source.push_str("  if (p ?? false) { p = null; }\n");
    }
    source.push_str("  const probe = p;\n  return 0;\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["number | null".to_string()]);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

// ---------------------------------------------------------------------
// Assignments in a `case`'s test (O-187)

/// `body` in a function of a number `k` with `let s: string | number = 1`.
fn cased(body: &str) -> String {
    format!("function f(k: number): number {{ let s: string | number = 1; {body} return 0; }}")
}

#[test]
fn a_variable_a_case_test_assigns_has_its_declared_type_past_the_switch() {
    changed(
        &cased("switch (k) { case (s = \"x\", 5): break; } const probe = s;"),
        "number",
        "string | number",
    );
    // An update, and through a function the test calls at once.
    changed(
        &cased("switch (k) { case (s++, 5): break; } const probe = s;"),
        "number",
        "string | number",
    );
    changed(
        &cased("switch (k) { case ((() => { s = \"x\"; return 5; })()): break; } const probe = s;"),
        "number",
        "string | number",
    );
    // A target through `!`.
    changed(
        &cased("switch (k) { case (s! = \"x\", 5): break; } const probe = s;"),
        "number",
        "string | number",
    );
    // In a test of a `switch` in a test.
    changed(
        &cased(
            "switch (k) { case ((() => { switch (k) { case (s = \"x\", 2): break; } return 5; })()): break; } const probe = s;",
        ),
        "number",
        "string | number",
    );
    // A narrowing after the switch narrows the declared type.
    changed(
        &cased(
            "switch (k) { case (s = \"x\", 5): break; } if (typeof s === \"string\") { const probe = s; }",
        ),
        "never",
        "string",
    );
}

#[test]
fn a_property_path_a_case_test_assigns_has_its_declared_type() {
    // (I-906.)
    let head = "interface O { s: \"\" | \"x\" | undefined; t: O; u: \"\" | \"x\" | undefined }\n";
    let path = |body: &str| {
        format!(
            "{head}const key = \"s\";\nfunction f(o: O, p: O, d: \"\" | \"x\" | undefined, i: \"s\" | \"u\"): void {{ {body} }}"
        )
    };
    let declared = "\"\" | \"x\" | undefined";
    for (write, read) in [
        ("o.s = d", "o.s"),
        ("(o.s) = d", "o.s"),
        ("o.s! = \"x\"", "o.s"),
        ("o[\"s\"] = d", "o.s"),
        ("o.s = d", "o[\"s\"]"),
        ("o[key] = d", "o.s"),
        ("o.s = d", "o[key]"),
        ("o[i] = \"x\"", "o[i]"),
        ("o.t.s = d", "o.t.s"),
        ("p.s = d, o.s = d", "o.s"),
        // What the path goes through.
        ("o.t = p", "o.t.s"),
        ("o = p", "o.t.s"),
    ] {
        changed(
            &path(&format!(
                "switch (true) {{ case !{read} && !!({write}): {{ const probe = {read}; }} }}"
            )),
            if !write.ends_with("= p") {
                "never"
            } else {
                "\"\" | undefined"
            },
            declared,
        );
    }
    // Another path, or a member of what is read, keeps its type.
    for write in ["o.u = d", "p.s = d", "o.t.s = d", "o.s.length"] {
        kept(
            &path(&format!(
                "if (o.s) {{ switch (true) {{ case !!({write}): {{ const probe = o.s; }} }} }}"
            )),
            "\"x\"",
        );
    }
    // Of `this`; past the `switch`.
    changed(
        "class A { s: \"\" | \"x\" = \"\"; m(d: \"\" | \"x\"): void { if (this.s) { switch (true) { case !!(this.s = d): break; } const probe = this.s; } } }",
        "\"x\"",
        "\"\" | \"x\"",
    );
}

#[test]
fn many_paths_that_case_tests_assign_are_asked_of_in_bounded_time() {
    let count = 1500;
    let members: String = (0..count).map(|at| format!("p{at}: 0 | 1; ")).collect();
    let cases: String = (0..count)
        .map(|at| format!("case !!(o.p{at} = 1): {{ if (o.q) {{ break; }} break; }}\n"))
        .collect();
    let source = format!(
        "interface O {{ {members} q: 0 | 1 }}\nfunction f(o: O): void {{ if (o.q) {{ switch (true) {{\n{cases} }} const probe = o.q; }} }}"
    );
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["1".to_string()]);
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_path_of_the_name_of_many_others_that_case_tests_assign_is_told_from_them() {
    // Each of them ends in `.s`, or has a key told by a constant.
    for count in [64, 65, 200] {
        let members: String = (0..count).map(|at| format!("p{at}: P; ")).collect();
        let keys: String = (0..count)
            .map(|at| format!("const k{at} = \"p{at}\"; "))
            .collect();
        for write in ["o.pN.s", "o[kN].s", "o[\"pN\"].s"] {
            let cases: String = (0..count)
                .map(|at| {
                    let target = write.replace('N', &at.to_string());
                    format!("case !!({target} = \"x\"): break; ")
                })
                .collect();
            let program = |last: &str| {
                format!(
                    "interface P {{ s: string | null }}\ninterface O {{ {members} q: P }}\nfunction f(o: O): void {{ {keys} const q = \"q\"; if (o[q].s) {{ switch (true) {{ {cases} {last} }} const probe = o[q].s; }} }}"
                )
            };
            kept(&program(""), "string");
            changed(
                &program("case (o.q.s = null, o.p0.s === null): break;"),
                "string",
                "string | null",
            );
        }
    }
}

#[test]
fn the_key_of_a_write_of_a_cases_test_makes_no_cycle() {
    // The key's type asks for the result being inferred, whose walk meets
    // the write.
    let r = "interface R { a: string | null; b: string | null; q: string | null }\n";
    for source in [
        "const k = size({ a: null, b: null, q: \"a\" }, 1) ? \"a\" : \"b\";\nfunction size(o: R, n: number) { if (o.q) { switch (n) { case (o[k] = \"x\", 1): break; } return o.q; } return null; }",
        "function key(o: R) { return size(o, 1) ? \"a\" as const : \"b\" as const; }\nfunction size(o: R, n: number) { if (o.q) { const k = key(o); switch (n) { case (o[k] = \"x\", 1): break; } return o.q; } return null; }",
        "class K { o: R = { a: null, b: null, q: null }; key() { return this.size(1) ? \"a\" as const : \"b\" as const; } size(n: number) { if (this.o.q) { const k = this.key(); switch (n) { case (this.o[k] = \"x\", 1): break; } return this.o.q; } return null; } }",
        // (The type written with a literal.)
        "const k: keyof ReturnType<typeof load> = \"a\";\nfunction load(o: R, n: number) { if (o.q) { switch (n) { case (o[k] = \"x\", 1): break; } return { a: o.q }; } return { a: \"\" }; }",
        "declare const k: keyof ReturnType<typeof load>;\nfunction load(o: R, n: number) { if (o.q) { switch (n) { case (o[k] = \"x\", 1): break; } return { a: o.q }; } return { a: \"\" }; }",
        "const k = \"a\" satisfies keyof ReturnType<typeof load>;\nfunction load(o: R, n: number) { if (o.q) { switch (n) { case (o[k] = \"x\", 1): break; } return { a: o.q }; } return { a: \"\" }; }",
        "interface S { [k: string]: string | null; q: string | null }\ntype Z = ReturnType<typeof size>; const k: Z & string = \"a\";\nfunction size(o: S, n: number) { if (o.q) { switch (n) { case (o[k] = \"x\", 1): break; } return o.q; } return null; }",
    ] {
        let source = format!("{r}{source}");
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(
            submilli(&source).diagnostics,
            Vec::<String>::new(),
            "{source}"
        );
    }
    // A literal's name is told while the result is inferred.
    for key in [
        "const k = \"q\";",
        "const k = (\"q\" as const);",
        "const k = \"q\" satisfies string;",
        "const k: keyof R = \"q\";",
    ] {
        changed(
            &format!(
                "{r}const got = size({{ a: null, b: null, q: \"a\" }}, 1); const probe = got;\nfunction size(o: R, n: number) {{ {key} if (o.q) {{ switch (n) {{ case (o[k] = null, 1): break; }} return o.q; }} return \"\"; }}"
            ),
            "string",
            "string | null",
        );
    }
}

#[test]
fn a_write_by_a_key_not_told_yet_is_one_of_every_property_of_its_object() {
    // The key asks for the result being inferred, or is a `const` of a loop
    // whose types are: which property the write is of is not told, so each
    // of the object's has its declared type past it (I-1198).
    let r = "interface R { a: string | null; b: string | null; q: string | null; n: R }\n";
    for source in [
        "function key(o: R) { return size(o, 1) ? \"q\" as const : \"b\" as const; }\nfunction size(o: R, n: number) { if (o.q) { const k = key(o); switch (n) { case (o[k] = null, 1): break; } return o.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, 1); }",
        "function pick(): \"q\" { return \"q\"; }\nfunction size(o: R, n: number) { if (o.q) { const k = pick(); switch (n) { case (o[k] = null, 1): break; } return o.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, 1); }",
        // The object the path goes through.
        "function key(o: R) { return size(o, 1) ? \"q\" as const : \"b\" as const; }\nfunction size(o: R, n: number) { if (o.n.q) { const k = key(o); switch (n) { case (o.n[k] = null, 1): break; } return o.n.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, 1); }",
        // A type written with a literal is told before the first value.
        "function pick(): \"q\" { return \"q\"; }\nfunction size(o: R, n: number) { if (o.q) { const k: \"q\" = pick(); switch (n) { case (o[k] = null, 1): break; } return o.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, 1); }",
        "function f(o: R, n: number): string { if (!o.q) { return \"\"; } while (n > 0) { const probe = o.q; const k = probe === \"z\" ? \"q\" : \"q\"; switch (n) { case (o[k] = null, 1): break; } n--; } return \"\"; }",
    ] {
        changed(&format!("{r}{source}"), "string", "string | null");
    }
    // A write of another object's, and a key told to be another property's, by
    // a literal type written with it or as the result it calls for.
    for source in [
        "function pick(): \"b\" { return \"b\"; }\nfunction size(o: R, n: number) { if (o.q) { const k = pick(); switch (n) { case (o[k] = null, 1): break; } return o.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, 1); }",
        "function key(o: R) { return size(o, o, 1) ? \"q\" as const : \"b\" as const; }\nfunction size(o: R, p: R, n: number) { if (o.q) { const k = key(o); switch (n) { case (p[k] = null, 1): break; } return o.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, o, 1); }",
        "function key(o: R) { return size(o, 1) ? \"q\" as const : \"b\" as const; }\nfunction size(o: R, n: number) { if (o.q) { const k = key(o); switch (n) { case (o.n[k] = null, 1): break; } return o.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, 1); }",
        "function pick(): \"b\" { return \"b\"; }\nfunction size(o: R, n: number) { if (o.q) { const k: \"b\" = pick(); switch (n) { case (o[k] = null, 1): break; } return o.q; } return \"\"; }\nfunction use(o: R) { const probe = size(o, 1); }",
    ] {
        kept(&format!("{r}{source}"), "string");
    }
}

#[test]
fn a_key_written_as_literals_is_told_while_its_type_is_not() {
    // What the key may be is read off what is written (I-1198): no `q`.
    let r = "interface R { a: string | null; b: string | null; q: string | null }\nconst KEY = \"a\";\nconst KEYS = { first: \"a\", second: \"b\" } as const;\nenum E { A = \"a\", B = \"b\" }\ntype Key = \"a\" | \"b\";\n";
    let within = |key: &str| {
        format!(
            "{r}function size(o: R, n: number) {{ if (o.q) {{ const k{key}; switch (n) {{ case (o[k] = null, 1): break; }} return o.q; }} return \"\"; }}\nfunction use(o: R) {{ const probe = size(o, 1); }}"
        )
    };
    for key in [
        ": Key = n > 1 ? \"a\" : \"b\"",
        " = KEY",
        " = KEYS.first",
        " = KEYS[\"first\"]",
        " = E.A",
        " = (n > 1 ? \"a\" : \"b\") as Key",
        " = n > 1 ? KEY : (\"b\" satisfies Key)",
    ] {
        kept(&within(key), "string");
    }
    let looped = |key: &str| {
        format!(
            "{r}function f(o: R, n: number): string {{ if (!o.q) {{ return \"\"; }} while (n > 0) {{ const probe = o.q; const k = probe === \"z\" ? {key}; switch (n) {{ case (o[k] = null, 1): break; }} n--; }} return \"\"; }}"
        )
    };
    kept(&looped("\"a\" : \"b\""), "string");
    kept(&looped("KEYS[\"first\"] : KEYS[\"second\"]"), "string");
    // The key's one name is `q`.
    changed(&looped("\"q\" : \"q\""), "string", "string | null");
    for key in [" = n > 1 ? \"q\" : \"q\"", " = \"q\" as \"q\""] {
        changed(&within(key), "string", "string | null");
    }
}

#[test]
fn reads_past_many_writes_by_keys_not_told_yet_are_checked_in_bounded_time() {
    let count = 1500;
    let members: String = (0..count)
        .map(|at| format!("p{at}: string | null; "))
        .collect();
    let cases: String = (0..count)
        .map(|at| format!("case (o.n{}[k] = null, {at}): break; ", at % 3))
        .collect();
    let reads: String = (0..count).map(|at| format!("o.p{at}; ")).collect();
    let source = format!(
        "interface R {{ {members} q: string | null; n0: R; n1: R; n2: R }}\nfunction key(o: R) {{ return size(o, 1) ? \"q\" as const : \"p1\" as const; }}\nfunction size(o: R, n: number) {{ if (o.q) {{ const k = key(o); switch (n) {{ {cases} case (o[k] = null, -1): break; }} {reads} return o.q; }} return \"\"; }}\nfunction use(o: R) {{ const probe = size(o, 1); }}"
    );
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string | null".to_string()]);
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn reads_past_many_writes_by_an_assigned_key_are_checked_in_bounded_time() {
    let cases = "case (o[m] = \"x\"): break; ".repeat(1500);
    let reads = "o.r, ".repeat(40);
    let source = format!(
        "interface T {{ r: string | number; [k: string]: string | number }}\nconst first = f(\"\", {{ r: 1 }}, \"\");\nfunction f(z: string, o: T, kk: string) {{ if (typeof o.r !== \"string\") {{ return null; }} let m = kk; m = m + \"a\"; switch (z) {{ {cases} default: }} const probe = o.r; return [{reads}]; }}"
    );
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string".to_string()]);
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn reads_past_many_keyed_writes_of_case_tests_are_checked_in_bounded_time() {
    let keys: String = (0..63).map(|at| format!("k{at}: string, ")).collect();
    let cases: String = (0..63)
        .map(|at| format!("case (o.a[k{at}] = \"x\"): break; "))
        .collect();
    let switches = format!("switch (z) {{ {cases} default: }}\n").repeat(20);
    let source = format!(
        "interface T {{ a: T; r: string | number; [k: string]: T | string | number }}\nfunction f(o: T, z: string, {keys}): void {{ if (typeof o.a.r !== \"string\") {{ return; }}\n{switches}{} const probe = o.a.r; }}",
        "o.a.r;\n".repeat(800)
    );
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string".to_string()]);
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn an_unreachable_flow_past_a_switch_whose_tests_assign_is_the_pins() {
    // Every clause returns: the flow past the `switch` is unreachable, and
    // no reset node is made there; the read has the pin's errors.
    let source =
        cased("switch (k) { case (s = \"x\", 1): return 1; default: return 2; } return s.length;");
    let pinned = pin(&source);
    assert!(has(&pinned, "TS7027"), "{:?}", pinned.diagnostics);
    assert_eq!(submilli(&source).diagnostics, pinned.diagnostics);
}

#[test]
fn a_variable_a_case_test_assigns_has_its_declared_type_in_the_clauses_and_later_tests() {
    changed(
        &cased("switch (k) { case (s = \"x\", 5): { const probe = s; break; } }"),
        "number",
        "string | number",
    );
    changed(
        &cased(
            "switch (k) { case (s = \"x\", 5): break; case (typeof s === \"number\" ? 6 : 7): { const probe = s; break; } }",
        ),
        "number",
        "string | number",
    );
    // A `default` before a `case` runs after every test.
    changed(
        &cased("switch (k) { default: { const probe = s; break; } case (s = \"x\", 5): break; }"),
        "number",
        "string | number",
    );
    // The switch's own narrowing of the variable it tests is of the value
    // before the test assigned it.
    changed(
        "function f(s: string | number): number { if (typeof s === \"number\") { switch (s) { case (s = 5, 1): { const probe = s; break; } } } return 0; }",
        "1",
        "string | number",
    );
}

#[test]
fn reads_before_a_case_tests_write_keep_the_pins_narrowing() {
    // A clause before the test that writes, and the test's own read before
    // its write.
    kept(
        &cased("switch (k) { case 1: { const probe = s; break; } case (s = \"x\", 5): break; }"),
        "number",
    );
    kept(
        &cased(
            "switch (k) { case (s.toFixed().length): { break; } case (s = \"x\", 5): break; } const probe = 1;",
        ),
        "1",
    );
    // A clause or a test before the test that writes `s`, past one that
    // writes another variable.
    kept(
        &cased(
            "let t: string | number = 1; switch (k) { case (t = \"y\", 1): break; case 2: { const probe = s; break; } case (s = \"x\", 5): break; }",
        ),
        "number",
    );
    kept(
        &cased(
            "let t: string | number = 1; switch (k) { case (t = \"y\", 1): break; case (s.toFixed().length): break; case (s = \"x\", 5): { const probe = 1; break; } }",
        ),
        "1",
    );
    // A `default` after the tests that write sees them all, one before a
    // `case` too, and a clause after it only those before it.
    changed(
        &cased("switch (k) { case (s = \"x\", 5): break; default: { const probe = s; break; } }"),
        "number",
        "string | number",
    );
    kept(
        &cased(
            "let t: string | number = 1; switch (k) { default: { break; } case (t = \"y\", 1): { const probe = s; break; } case (s = \"x\", 5): break; }",
        ),
        "number",
    );
    // Another variable.
    kept(
        &cased(
            "let t: string | number = 1; switch (k) { case (s = \"x\", 5): break; } const probe = t;",
        ),
        "number",
    );
    // A `switch` in a clause resets its own writes only.
    changed(
        &cased(
            "switch (k) { case 1: { switch (k + 1) { case (s = \"x\", 2): break; } if (typeof s === \"number\") { break; } const q = s; break; } } const probe = s;",
        ),
        "number",
        "string | number",
    );
}

#[test]
fn a_property_of_a_variable_a_case_test_assigns_has_its_declared_type() {
    // The pin narrows `o.a` before the `switch`; the test assigns `o`.
    changed(
        "function f(k: number): number { let o: { a: string | number } = { a: 1 }; if (typeof o.a === \"number\") { switch (k) { case (o = { a: \"x\" }, 5): break; } const probe = o.a; } return 0; }",
        "number",
        "string | number",
    );
    // A write of a property in a test writes no variable: the pin's types.
    kept(
        "function f(k: number): number { const o: { a: string | number } = { a: 1 }; let s: string | number = 1; switch (k) { case (o.a = \"x\", 5): break; } const probe = s; return 0; }",
        "number",
    );
    // A target in parentheses is the variable's write.
    changed(
        &cased("switch (k) { case ((s) = \"x\", 5): break; } const probe = s;"),
        "number",
        "string | number",
    );
}

#[test]
fn a_switch_whose_tests_write_nothing_keeps_the_pins_narrowing() {
    // A `default` alone has no test; one before a `case` covers tests that
    // write nothing; a clause's own statements are on the flow as in the pin.
    kept(
        &cased("switch (k) { default: { const probe = s; break; } }"),
        "number",
    );
    kept(
        &cased("switch (k) { default: { const probe = s; break; } case 1: break; }"),
        "number",
    );
    kept(
        &cased("switch (k) { case 1: { s = \"x\"; break; } } const probe = s;"),
        "string | number",
    );
    // A read of `this` past a test that writes a variable.
    kept(
        "class C { a: string | number = 1; m(k: number): number { let s: string | number = 1; if (typeof this.a === \"number\") { switch (k) { case (s = \"x\", 5): break; } const probe = this.a; } return 0; } }",
        "number",
    );
}

#[test]
fn a_variable_typed_by_its_assignments_that_a_case_test_assigns_cannot_be_typed_past_it() {
    // The variable has no declared type: the read is one the walk cannot
    // type, `unknown` (row `evolving-variable-fallback`, O-186).
    let source = "function f(k: number): number { let s; s = 1; switch (k) { case (s = \"x\", 5): break; } const probe = s; return 0; }";
    assert_eq!(pin(source).probes, vec!["number".to_string()]);
    let checked = submilli(source);
    assert_eq!(checked.probes, ["unknown"], "{checked:#?}");
    assert!(!has(&checked, "TS7005"), "{checked:#?}");
}

#[test]
fn many_case_tests_that_assign_are_bounded() {
    // 3,000 clauses each assigning its own variable in its test, then each
    // read after the switch: every reset node asks one lookup.
    let count = 3_000;
    let mut source = String::from("function f(k: number): number {\n");
    for i in 0..count {
        writeln!(source, "  let v{i}: string | number = {i};").unwrap();
    }
    source.push_str("  switch (k) {\n");
    for i in 0..count {
        writeln!(source, "    case (v{i} = \"x\", {i}): k = k + 1; break;").unwrap();
    }
    source.push_str("  }\n  let n = 0;\n");
    for i in 0..count {
        writeln!(source, "  n = n + String(v{i}).length;").unwrap();
    }
    source.push_str("  const probe = v1;\n  return n;\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string | number".to_string()]);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn switches_nested_in_case_tests_are_bounded() {
    // 300 switches each in a function its enclosing switch's test calls,
    // each test assigning its own variable, then each read after the
    // outermost: one tree, indexed once.
    let depth = 300;
    let mut source = String::from("function f(k: number): number {\n");
    for i in 0..depth {
        writeln!(source, "  let v{i}: string | number = {i};").unwrap();
    }
    for i in 0..depth {
        write!(source, "switch (k) {{ case (v{i} = \"x\", (() => {{ ").unwrap();
    }
    for _ in 0..depth {
        source.push_str("return 1; })()): break; } ");
    }
    source.push_str("\n  let n = 0;\n");
    for i in 0..depth {
        writeln!(source, "  n = n + String(v{i}).length;").unwrap();
    }
    source.push_str("  const probe = v1;\n  return n;\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.probes, vec!["string | number".to_string()]);
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

/// A function of `depth` nested loops, each turn `pre`, then `ifs`
/// statements that write only the counter, then `post` and the next
/// loop; the innermost ends with `tail`; `x` read after the loops.
pub(crate) fn plain_loops(depth: usize, ifs: usize, [pre, post, tail]: [&str; 3]) -> String {
    let mut source = String::from(
        "function f(c: boolean, k: number): string {\n  let x: string | number | boolean = 1;\n  let y: string | number | boolean = \"a\";\n",
    );
    for level in 0..depth {
        writeln!(source, "  while (k > {level}) {{\n    {pre}").unwrap();
        for i in 0..ifs {
            writeln!(source, "    if (c) {{ k = k + {i}; }}").unwrap();
        }
        writeln!(source, "    {post}").unwrap();
    }
    writeln!(source, "    {tail}").unwrap();
    source.push_str(&"} ".repeat(depth));
    source.push_str("\n  const probe = x;\n  return String(x);\n}\n");
    source
}

#[test]
fn nested_loops_the_pin_types_in_one_pass_meet_no_limit() {
    // Loops with many joins that assign one variable from another, or
    // narrow one by `typeof`: their analyses are analysed again only where
    // the pin would have cached a result, and none meets the flow loop
    // work (each about 0.2 s at most in a release build; charging every
    // analysis, each met it).
    let assigned = ["", "x = y;", "y = x; if (c) { y = true; }"];
    let narrowed = [
        "if (typeof x === \"number\") { x = \"s\"; } else if (typeof x === \"string\") { x = true; }",
        "",
        "",
    ];
    let shapes = [
        plain_loops(3, 400, assigned),
        plain_loops(8, 100, assigned),
        plain_loops(16, 25, assigned),
        plain_loops(16, 160, narrowed),
        plain_loops(48, 5, narrowed),
    ];
    for source in shapes {
        let (checked, elapsed) = timed(source);
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert_eq!(checked.probes.len(), 1);
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    }
}

#[test]
fn loops_in_case_tests_meet_no_limit() {
    // 500 switches each with a loop in the clause of a test that assigns
    // `x`, each nested in the one before (about 0.25 s in a release build;
    // charging every analysis, it met the flow loop work).
    let depth = 500;
    let mut source = String::from(
        "function c(): boolean { return false; }\nfunction f(k: number): number {\n  let x: number | string = 1;\n",
    );
    for i in 0..depth {
        write!(source, "switch (k) {{ case (x = {i}, 1): while (c()) {{ ").unwrap();
    }
    source.push_str(&"} } ".repeat(depth));
    source.push_str("\n  const probe = x;\n  return 0;\n}\n");
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert_eq!(checked.probes, vec!["string | number".to_string()]);
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}
