//! The checker's narrowing hooks of PRF-005 in both modes (D-954): the
//! same script gives the pin's types in `pin` mode, and in `submilli` mode
//! those of rows `narrowing-across-calls` (O-127, with
//! `captured-reassignment`, O-36), a read of a variable that a container
//! other than the reading one assigns holds no narrowing, and
//! `narrowing-across-own-calls` (O-132), the narrowing of a variable of
//! the top level that only the reading function assigns ends at a call
//! that may run that function again.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::profile_hook_tests::{Checked, has, pin, submilli};

/// Asserts that `source` has no error in `pin` mode, and an error of
/// `code` in `submilli` mode.
fn refused(source: &str, code: &str) {
    let pinned = pin(source);
    assert_eq!(pinned.diagnostics, Vec::<String>::new(), "pin: {source}");
    let checked = submilli(source);
    assert!(has(&checked, code), "submilli: {source}\n{checked:#?}");
}

/// Asserts that `source` has no error in either mode.
fn kept(source: &str) {
    assert_eq!(
        pin(source).diagnostics,
        Vec::<String>::new(),
        "pin: {source}"
    );
    assert_eq!(
        submilli(source).diagnostics,
        Vec::<String>::new(),
        "submilli: {source}"
    );
}

/// The types of the declarations named `probe` in each mode.
fn probes(source: &str) -> (Vec<String>, Vec<String>) {
    let Checked { probes: pinned, .. } = pin(source);
    let Checked { probes, .. } = submilli(source);
    (pinned, probes)
}

const LENGTH: &str = "TS2339";

// ---------------------------------------------------------------------
// O-127: a variable another container assigns

#[test]
fn a_global_another_function_assigns_holds_no_narrowing_in_submilli_mode() {
    // The row's program: `set()` makes `g` a number after the test.
    refused(
        "let g: string | number = \"a\";\nfunction set(): void { g = 5; }\nfunction main(): number {\n  if (typeof g === \"string\") {\n    set();\n    return g.length;\n  }\n  return 0;\n}\nmain();\n",
        LENGTH,
    );
    // An assignment narrows it no more than a test does.
    refused(
        "let g: string | number = 1;\nfunction set(): void { g = 5; }\nfunction main(): number {\n  g = \"a\";\n  set();\n  return g.length;\n}\nmain();\n",
        LENGTH,
    );
    // Nor with no call between: the rule is the variable's.
    refused(
        "let g: string | number = 1;\nfunction set(): void { g = 5; }\nfunction main(): number {\n  g = \"a\";\n  return g.length;\n}\nset();\nmain();\n",
        LENGTH,
    );
}

#[test]
fn a_read_of_the_top_level_has_the_declared_type_where_a_function_assigns_it() {
    let source = "let done = false;\nfunction finish(): void { done = true; }\nfinish();\nconst probe = done;\n";
    assert_eq!(
        probes(source),
        (vec!["false".to_string()], vec!["boolean".to_string()])
    );
}

#[test]
fn a_local_a_closure_reassigns_holds_no_narrowing_in_submilli_mode() {
    // Row `captured-reassignment` (O-36), O-127's case.
    refused(
        "function main(): number {\n  let r: string | undefined = \"a\";\n  const clear = (): void => { r = undefined; };\n  if (r !== undefined) {\n    clear();\n    return r.length;\n  }\n  return 0;\n}\nmain();\n",
        "TS18048",
    );
    // A parameter too.
    refused(
        "function main(p: string | number): number {\n  const set = (): void => { p = 1; };\n  if (typeof p === \"string\") {\n    set();\n    return p.length;\n  }\n  return 0;\n}\nmain(\"a\");\n",
        LENGTH,
    );
    // And in a closure that reads what another one assigns.
    refused(
        "function main(): number {\n  let r: string | number = \"a\";\n  const set = (): void => { r = 1; };\n  const read = (): number => {\n    if (typeof r === \"string\") {\n      set();\n      return r.length;\n    }\n    return 0;\n  };\n  return read();\n}\nmain();\n",
        LENGTH,
    );
}

#[test]
fn the_declaring_function_and_the_one_writer_keep_their_narrowings() {
    // A local only its declaring function assigns: its closures' reads
    // keep TypeScript's narrowing, and so do its own.
    kept(
        "function main(): number {\n  let x: string | number = \"a\";\n  const read = (): number => (typeof x === \"string\" ? x.length : 0);\n  x = 5;\n  if (typeof x === \"number\") {\n    return x + read();\n  }\n  return 0;\n}\nmain();\n",
    );
    // A global only the top level assigns, read in a function.
    kept(
        "let g: string | number = \"a\";\ng = 1;\nfunction main(): number {\n  if (typeof g === \"string\") {\n    return g.length;\n  }\n  return 0;\n}\nmain();\n",
    );
    // A global only the reading function assigns, with no call that runs
    // it again.
    kept(
        "let cache: string | null = null;\nfunction get(): string {\n  if (cache === null) {\n    cache = \"v\";\n  }\n  return cache;\n}\nget();\n",
    );
}

#[test]
fn the_definite_assignment_of_a_closures_variable_stays_the_pins() {
    // TS2454 by the walk, before the declared type is taken.
    let source = "function main(): number {\n  let x: string;\n  const set = (): void => { x = \"a\"; };\n  set();\n  return x.length;\n}\nmain();\n";
    assert!(has(&pin(source), "TS2454"));
    assert!(has(&submilli(source), "TS2454"));
}

#[test]
fn a_variable_typed_by_its_assignments_is_undetermined_where_another_function_assigns_it() {
    // The read is one the walk cannot type (the pin's TS7005, row
    // `evolving-variable-fallback`'s until PRF-027).
    refused(
        "let g;\nfunction set(): void { g = 5; }\nfunction main(): string {\n  g = \"a\";\n  set();\n  return g;\n}\nmain();\n",
        "TS7005",
    );
}

#[test]
fn a_class_static_block_is_its_containers_flow() {
    // The walk of the enclosing function sees its body: its write is the
    // function's own, which keeps its narrowing.
    kept(
        "let g: string | number = 1;\nfunction main(): number {\n  g = \"a\";\n  class C { static { g = \"b\"; } }\n  return g.length;\n}\nmain();\n",
    );
    // A static field's initializer is a container of its own.
    refused(
        "let g: string | number = 1;\nfunction main(): number {\n  g = \"a\";\n  class C { static x = (g = \"b\"); }\n  return g.length;\n}\nmain();\n",
        LENGTH,
    );
}

#[test]
fn a_mutable_variable_of_an_ambient_declaration_holds_no_narrowing() {
    refused(
        "declare let shared: string | number;\nfunction main(): number {\n  if (typeof shared === \"string\") {\n    return shared.length;\n  }\n  return 0;\n}\nmain();\n",
        LENGTH,
    );
    kept(
        "declare const fixed: string | number;\nfunction main(): number {\n  if (typeof fixed === \"string\") {\n    return fixed.length;\n  }\n  return 0;\n}\nmain();\n",
    );
}

// ---------------------------------------------------------------------
// O-132: a call that may run the reading function again

/// The row's program, with `call` between the test and the read.
fn own(call: &str, extra: &str) -> String {
    format!(
        "let g: string | number = \"a\";\n{extra}function f(n: number): number {{\n  if (n === 0) {{\n    g = 5;\n    return 0;\n  }}\n  if (typeof g === \"string\") {{\n    {call}\n    return g.length;\n  }}\n  return -1;\n}}\nf(1);\n"
    )
}

#[test]
fn a_call_that_may_run_the_reading_function_ends_its_narrowing() {
    // Directly.
    refused(&own("f(0);", ""), LENGTH);
    // Through another function.
    refused(&own("h();", "function h(): void { f(0); }\n"), LENGTH);
    // Through a `new` (any function let out as a value: the
    // constructor, which calls `f`).
    refused(
        &own("new C();", "class C { constructor() { f(0); } }\n"),
        LENGTH,
    );
    // Through a function value, once `f` is one.
    refused(
        &own(
            "run();",
            "const fs = [f];\nfunction run(): void { fs.forEach((x) => x(0)); }\n",
        ),
        LENGTH,
    );
    // A call in an operand of a `&&` the binder takes the flow back from.
    refused(
        &own("ok() && f(0);", "function ok(): boolean { return true; }\n"),
        LENGTH,
    );
    // A call in a `case`'s test.
    refused(&own("switch (n) { case f(0): break; }", ""), LENGTH);
    // A call in a conditional expression's branch.
    refused(&own("n > 5 ? f(0) : 1;", ""), LENGTH);
    // An optional call.
    refused(&own("f?.(0);", ""), LENGTH);
    // A call in a `try` that may throw after it assigned: the `finally`,
    // where the pin's graph has the call on no path in.
    refused(
        &own(
            "try {\n      if (n > 9) {\n        f(0);\n        throw new Error(\"x\");\n      }\n    } finally {\n      console.log(g.length);\n    }",
            "",
        ),
        LENGTH,
    );
    // And one in a `catch` clause.
    refused(
        &own(
            "try {\n      console.log(\"x\");\n    } catch (e) {\n      if (n > 9) {\n        f(0);\n        throw e;\n      }\n    } finally {\n      console.log(g.length);\n    }",
            "",
        ),
        LENGTH,
    );
    // A call in a `try` that may throw after it assigned: the `catch`.
    refused(
        "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    throw new Error(\"x\");\n  }\n  if (typeof g === \"string\") {\n    try {\n      f(0);\n      return 0;\n    } catch (e) {\n      return g.length;\n    }\n  }\n  return -1;\n}\nf(1);\n",
        LENGTH,
    );
}

#[test]
fn a_call_that_cannot_run_the_reading_function_keeps_its_narrowing() {
    // A function that runs nothing that runs `f`.
    kept(&own("h();", "function h(): number { return 1; }\n"));
    // A member's call, where `f` is no value anything holds.
    kept(&own("console.log(\"x\");", ""));
    // A call before the test.
    kept(
        "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  f(0);\n  if (typeof g === \"string\") {\n    return g.length;\n  }\n  return -1;\n}\nf(1);\n",
    );
    // A narrowing made again after the call.
    kept(&own(
        "f(0);\n    if (typeof g !== \"string\") {\n      return 0;\n    }",
        "",
    ));
    // A function no code calls is no value either: a member's call
    // cannot run it.
    kept(
        "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (typeof g === \"string\") {\n    console.log(\"x\");\n    return g.length;\n  }\n  return -1;\n}\n",
    );
    // A closure in the call's arguments runs only where it is called.
    kept(&own(
        "h(() => f(0));",
        "function h(k: () => number): number { return 1; }\n",
    ));
}

#[test]
fn a_function_let_out_as_a_value_may_be_run_by_any_call() {
    // `f` held by an array: a member's call may run it.
    refused(&own("held.indexOf(f);", "const held = [f];\n"), LENGTH);
    // A call of the default library's whose arguments may hold it.
    refused(&own("console.log(held);", "const held = [f];\n"), LENGTH);
    // A call of the library's whose value the program lets out, which it
    // may write.
    refused(
        &own(
            "console.log(\"x\");",
            "const held = [f];\nconst c = console;\n",
        ),
        LENGTH,
    );
    refused(
        &own(
            "Math.max(1, 2);",
            "const held = [f];\nObject.assign(Math, {});\n",
        ),
        LENGTH,
    );
    // A member of the library the program writes.
    refused(
        &own(
            "console.log(\"x\");",
            "const held = [f];\nconsole.log = (): void => {};\n",
        ),
        LENGTH,
    );
    // A function of the program, or a variable of no primitive type, as
    // a library call's argument.
    refused(&own("console.log(f);", "const held = [f];\n"), LENGTH);
    refused(
        &own(
            "console.log(o);",
            "const held = [f];\nconst o: object = {};\n",
        ),
        LENGTH,
    );
}

#[test]
fn a_call_in_a_run_of_calls_ends_the_narrowing_where_it_may_run_the_function() {
    // Calls that cannot run `f` around one that does, in one run of call
    // nodes the walk passes at once.
    refused(
        &own(
            "new C();\n    new C();\n    f(0);\n    new C();",
            "class C {}\n",
        ),
        LENGTH,
    );
    kept(&own("new C();\n    new C();", "class C {}\n"));
}

#[test]
fn an_immediately_invoked_functions_writes_are_its_containers() {
    // The pin's walk sees the body of an immediately invoked function
    // inline: its write is the enclosing function's own.
    kept(
        "let g: string | number = 1;\nfunction main(): number {\n  (() => {\n    g = \"b\";\n  })();\n  return g.length;\n}\nmain();\n",
    );
}

#[test]
fn a_call_of_the_default_library_with_primitive_arguments_runs_no_function_of_the_program() {
    // `f` is a value, but the library's calls are given only primitives:
    // literals, templates, a parameter of a primitive type, a call of the
    // library's, an operator's value.
    kept(&own(
        "console.log(\"x\", n, `${n}`, Math.max(n, 1), n > 2 ? \"a\" : \"b\", -n, String(n));",
        "const held = [f];\n",
    ));
    kept(&own("new Error(\"x\");", "const held = [f];\n"));
    kept(&own("\"x\".trim();", "const held = [f];\n"));
    // A variable a literal initializes, and one a primitive annotation
    // types.
    kept(&own(
        "console.log(k, j);",
        "const held = [f];\nlet k = 1;\nlet j: string | undefined;\n",
    ));
    // The operands an operator gives back, an assignment's value, a
    // library value taken as a primitive elsewhere.
    kept(&own(
        "console.log(n && \"x\", k = 2, Math.PI * 2);",
        "const held = [f];\nlet k = 1;\nconst pi = Math.PI > 3;\n",
    ));
    // Every other form the look takes as a primitive: literals of each
    // kind, an increment, `typeof`, `void`, `delete`, an assertion, `!`, a
    // comma's right operand, a logical assignment's operands, and a
    // library call of a literal's or a template's member.
    kept(&own(
        "console.log(10n, /x/, true, false, null, n++, typeof n, void n, delete o.x, (n), n!, n as number, n satisfies number, <number>n, (n++, 1), k &&= 2, `x`, (1).toFixed(), `a`.trim(), `${n}`.trim());",
        "const held = [f];\nlet k = 1;\nconst o: { x?: number } = {};\n",
    ));
    // An argument of no primitive type, a closure, past the budget: any.
    refused(&own("console.log(n, [n]);", "const held = [f];\n"), LENGTH);
    refused(&own("console.log(() => n);", "const held = [f];\n"), LENGTH);
    let long = vec!["n"; 70].join(" || ");
    refused(
        &own(&format!("console.log({long});"), "const held = [f];\n"),
        LENGTH,
    );
}

#[test]
fn a_long_chain_of_calls_is_analysed_in_linear_time() {
    // 3,000 functions, each the one writer of its own global, each
    // calling the next, the last the first: one component.
    let count = 3000;
    let mut source = String::new();
    for i in 0..count {
        let next = (i + 1) % count;
        writeln!(
            source,
            "let g{i}: string | number = \"a\";\nfunction f{i}(n: number): number {{ if (n === 0) {{ g{i} = 5; return 0; }} if (typeof g{i} === \"string\") {{ f{next}(n - 1); return g{i}.length; }} return 0; }}"
        )
        .unwrap();
    }
    source.push_str("f0(1);\n");
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(
        checked
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.starts_with(LENGTH))
            .count(),
        count
    );
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn the_rows_former_cause_programs_are_refused_in_submilli_mode() {
    // The programs of the rows' causes before PRF-005 built them
    // (`tests/narrowing_refused/`): each has no error in `pin` mode, and in
    // `submilli` mode an error at a read whose narrowing the row refuses.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/narrowing_refused");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 12);
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            pin(&source).diagnostics,
            Vec::<String>::new(),
            "pin: {path:?}"
        );
        let checked = submilli(&source);
        assert!(
            has(&checked, LENGTH) || has(&checked, "TS2362") || has(&checked, "TS2363"),
            "submilli: {path:?}\n{checked:#?}"
        );
    }
}

#[test]
fn reads_past_a_long_run_of_calls_are_walked_in_linear_time() {
    // 50,000 `new`s (call nodes the pin's walk has no node for) then
    // 50,000 reads, of a global the reading function alone assigns (its
    // walk checks each call node) and of a local (its walk does not): each
    // read passes the run in one step.
    let count = 50_000;
    let news = vec!["new C()"; count].join(", ");
    let reads = vec!["g.length + l.length"; count].join(", ");
    let source = format!(
        "let g: string | number = \"a\";\nclass C {{}}\nfunction f(n: number): number {{\n  if (n === 0) {{\n    g = 5;\n    return 0;\n  }}\n  const l: string = \"b\";\n  if (typeof g === \"string\") {{\n    const cs = [{news}];\n    const ls = [{reads}];\n    return ls.length + cs.length;\n  }}\n  f(0);\n  return -1;\n}}\nf(1);\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn branching_calls_keep_the_walks_cache_of_shared_nodes() {
    // 1,900 `if (g()) { g(); }`, each followed by a read of a narrowed
    // parameter: the call node of each test is shared (the `if` and its
    // join lead to it), and the walk caches it as the pin's does a shared
    // node. Past it at once, each read was a walk of every path, 2^n
    // (timeout at 2,000 where the base takes 0.6 s). Below the pin's
    // depth limit of 2,000 branch labels.
    let mut source = String::from(
        "function g(): boolean { return true; }\nfunction main(x: string | number): number {\n  if (typeof x !== \"string\") { return 0; }\n",
    );
    for i in 0..1_900 {
        writeln!(source, "  if (g()) {{ g(); }}\n  const a{i}: string = x;").unwrap();
    }
    source.push_str("  return 0;\n}\nmain(\"a\");\n");
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn branching_calls_keep_reachabilitys_cache_of_shared_nodes() {
    // 40,000 `if (g()) { g(); } else { g(); }`: reachability caches the
    // shared call node of each test (28.9 s past it at once, against the
    // base's 0.12 s).
    let mut source =
        String::from("function g(): boolean { return true; }\nfunction main(): number {\n");
    for _ in 0..40_000 {
        source.push_str("  if (g()) { g(); } else { g(); }\n");
    }
    source.push_str("  return 0;\n}\nmain();\n");
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn a_switch_that_holds_an_own_call_is_tested_once_per_reading_function() {
    // A `switch` of 6,000 clauses, one `case` holding `f`'s own call, then
    // 200 reads past it: each read passes every clause's flow node (the
    // pin's walk is quadratic in the clauses here: 1.0 s for the CLI), and
    // whether the `switch` holds the call is decided once
    // (`Checker::switch_own_calls`), not at each clause by a test of every
    // `case` (1.9 s, the reads' second walks included; about 30 s with a
    // test of every `case` at each clause, from review round 2's 15 s at
    // 8,000 clauses and 50 reads).
    let count = 6_000;
    let mut cases = String::new();
    for i in 0..count {
        if i == count / 2 {
            cases.push_str("    case f(0): break;\n");
        } else {
            writeln!(cases, "    case {i}: break;").unwrap();
        }
    }
    let reads = vec!["x"; 200].join(", ");
    let source = format!(
        "let x: string | undefined = \"a\";\nfunction f(k: number): number {{\n  if (k === 0) {{\n    x = undefined;\n    return 0;\n  }}\n  if (x !== undefined) {{\n  switch (k) {{\n{cases}  }}\n  const ys: (string | undefined)[] = [{reads}];\n  return ys.length;\n  }}\n  return 1;\n}}\nf(1);\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(15), "{elapsed:?}");
}

#[test]
fn a_switch_whose_tests_hold_no_own_call_narrows() {
    // The own call is in a clause's body: the `case` tests narrow.
    kept(
        "let g: \"a\" | 5 = \"a\";\nfunction f(n: number): number {\n  if (n === 0) { g = 5; return 0; }\n  switch (g) { case \"a\": return g.length; default: f(0); }\n  return -1;\n}\nf(1);\n",
    );
    // No own call in the `switch` at all, in a function whose walks have
    // call endings.
    kept(
        "let g: \"a\" | 5 = \"a\";\nfunction f(n: number): number {\n  if (n === 0) { g = 5; return 0; }\n  switch (g) { case \"a\": return g.length; default: break; }\n  f(0);\n  return -1;\n}\nf(1);\n",
    );
    // One `switch` two readers walk: its `case` holds `f`'s own call, not
    // `h`'s (whose one writer is `h`): `f`'s read of `g` past it is
    // refused, `h`'s read of `k`, in a closure of `h`'s own, is not a
    // reader of this `switch`; and a read of `k` in `f`, which `h` alone
    // assigns, is O-127's.
    let source = "let g: string | number = \"a\";\nlet k: string | number = \"b\";\nfunction h(n: number): number {\n  if (n === 0) { k = 5; return 0; }\n  return 1;\n}\nfunction f(n: number): number {\n  if (n === 0) { g = 5; return 0; }\n  if (typeof g === \"string\") {\n    switch (n) { case f(0): break; default: break; }\n    return g.length;\n  }\n  return -1;\n}\nf(1);\nh(1);\n";
    refused(source, "TS2339");
}

#[test]
fn a_run_of_calls_a_walk_no_call_ends_passed_first_still_ends_the_narrowing() {
    // `h`'s walk (no call ends it: nothing assigns `h`) passes the run
    // `new C(); f(0); new C();` before `g`'s walk, which `f(0)` ends: the
    // run's skip is the reading function's own.
    refused(
        "let g: string | number = \"a\";\nlet h: string | number = \"b\";\nclass C {}\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (typeof g === \"string\" && typeof h === \"string\") {\n    new C();\n    f(0);\n    new C();\n    const k: string = h;\n    return g.length + k.length;\n  }\n  return -1;\n}\nf(1);\n",
        "TS2339",
    );
    // A second read past the run, after the first read's walk and its
    // second walk with no call ends: both reads are refused.
    let source = "let g: string | number = \"a\";\nclass C {}\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (typeof g === \"string\") {\n    f(0);\n    new C();\n    const a: number = g.length;\n    const b: number = g.length;\n    return a + b;\n  }\n  return -1;\n}\nf(1);\n";
    assert_eq!(pin(source).diagnostics, Vec::<String>::new());
    let checked = submilli(source);
    assert_eq!(
        checked
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.starts_with("TS2339:"))
            .count(),
        2,
        "{checked:#?}"
    );
}

#[test]
fn a_call_in_a_members_computed_name_runs_where_the_member_is_evaluated() {
    // The binder binds a method's or an accessor's computed name in the
    // member's own flow; it runs where the class or the object literal is
    // evaluated, in `f`'s run.
    let program = |member: &str| {
        format!(
            "let g: string | number = \"a\";\nfunction f(n: number): number {{\n  if (n === 0) {{ g = 5; return 0; }}\n  if (typeof g === \"string\") {{\n    {member}\n    return g.length;\n  }}\n  return -1;\n}}\nf(1);\n"
        )
    };
    for member in [
        "const o = { [String(f(0))](): void {} };",
        "const o = { get [String(f(0))](): number { return 1; } };",
        "class X { [String(f(0))](): void {} }",
        "class X { get [String(f(0))](): number { return 1; } }",
        "class X { set [String(f(0))](v: number) {} }",
        "const o = { set [String(f(0))](v: number) {} };",
    ] {
        refused(&program(member), "TS2339");
    }
    // A computed name with no call of `f`, and a call of `f` in a
    // method's body, which the class's evaluation does not run.
    kept(&program("const o = { [String(1)](): void {} };"));
    kept(&program(
        "class X { [String(1)](): number { return f(0); } }",
    ));
}

#[test]
fn a_namespaces_mutable_export_holds_no_narrowing() {
    // The namespace's object holds its exports, which code that reaches it
    // may write: by a qualified name, through a value of it, through a
    // merged class's `this`, or with no write the program shows.
    let program = |declare: &str, after: &str| {
        format!(
            "namespace N {{\n  export {declare} g: string | number = \"a\";\n  export function main(): number {{\n    if (typeof g === \"string\") {{ other(); return g.length; }}\n    return 0;\n  }}\n}}\nfunction other(): void {{ {after} }}\nN.main();\n"
        )
    };
    for after in [
        "N.g = 5;",
        "N[\"g\"] = 5;",
        "[N.g] = [5];",
        "const A = N; A.g = 5;",
        "Object.assign(N, { g: 5 });",
        "",
    ] {
        refused(&program("let", after), "TS2339");
    }
    refused(
        "class K { static set(): void { this.g = 5; } }\nnamespace K {\n  export let g: string | number = \"a\";\n  export function main(): number {\n    if (typeof g === \"string\") { K.set(); return g.length; }\n    return 0;\n  }\n}\nK.main();\n",
        "TS2339",
    );
    // A binding element of an exported `let`, of an object pattern and of
    // an array pattern, nested or not: the namespace's object holds it too.
    for (declare, read) in [("{ a }", "a"), ("[b]", "b"), ("{ c: [d] }", "d")] {
        refused(
            &format!(
                "const init: {{ a: string | number; c: (string | number)[] }} = {{ a: \"x\", c: [\"y\"] }};\nconst list: (string | number)[] = [\"z\"];\nnamespace N {{\n  export let {declare} = {init};\n  export function main(): number {{\n    if (typeof {read} === \"string\") {{ other(); return {read}.length; }}\n    return 0;\n  }}\n}}\nfunction other(): void {{ N.{read} = 5; }}\nN.main();\n",
                init = if declare.starts_with('[') {
                    "list"
                } else {
                    "init"
                },
            ),
            "TS2339",
        );
    }
    // An exported `const`'s binding element keeps its narrowing.
    kept(
        "const init: { a: string | number } = { a: \"x\" };\nnamespace N {\n  export const { a } = init;\n  export function main(): number {\n    if (typeof a === \"string\") { return a.length; }\n    return 0;\n  }\n}\nN.main();\n",
    );
    // An exported `const`, and a namespace's `let` it does not export,
    // which only its own top level assigns.
    kept(&program("const", "console.log(N);"));
    kept(
        "namespace N {\n  let g: string | number = \"a\";\n  g = 1;\n  export function main(): number {\n    if (typeof g === \"string\") { return g.length; }\n    return 0;\n  }\n}\nN.main();\n",
    );
    // Such a `let` another of its functions assigns: row
    // `narrowing-across-calls`.
    refused(
        "namespace N {\n  let g: string | number = \"a\";\n  export function set(): void { g = 5; }\n  export function main(): number {\n    if (typeof g === \"string\") { set(); return g.length; }\n    return 0;\n  }\n}\nN.main();\n",
        "TS2339",
    );
}

#[test]
fn the_analysis_asks_the_checker_nothing_that_checks_an_expression() {
    // 4,000 classes, each merged with a namespace whose export a qualified
    // name writes, each class's static key late bound by a name: the
    // analysis reads no namespace's exports through the checker (whose
    // late binding checks the key, whose read asks for the analysis
    // again: review round 3, 10.7 s and 1.7 GB).
    let mut source = String::from("const k = \"x\";\n");
    for i in 0..4_000 {
        writeln!(
            source,
            "class C{i} {{ static [k] = 1; }}\nnamespace C{i} {{ export let g = 1; }}"
        )
        .unwrap();
    }
    for i in 0..4_000 {
        writeln!(source, "C{i}.g = 5;").unwrap();
    }
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn an_alias_the_analysis_passes_over_may_name_its_target_or_an_outer_value() {
    // The analysis's lookup resolves no alias's target (D-954): a name it
    // meets an alias for may be the outer scope's value, as where the
    // alias names a type only: `g = 5` writes the top level's `g`.
    refused(
        "let g: string | number = \"a\";\nnamespace T { export interface g { x: number } }\nfunction main(): number {\n  if (typeof g === \"string\") { M.set(); return g.length; }\n  return 0;\n}\nnamespace M {\n  import g = T.g;\n  export function set(): void { g = 5; }\n}\nmain();\n",
        "TS2339",
    );
    // Or it may be the alias's target: `k` here is `N.k`, a function of
    // the program, not the outer `const` of a primitive, and the library's
    // call may run it, which runs `main` again.
    refused(
        "let g: string | number = \"a\";\nconst k: number = 1;\nnamespace N { export function k(): number { M.main(0); return 0; } }\nnamespace M {\n  import k = N.k;\n  export function main(n: number): number {\n    if (n === 0) { g = 5; return 0; }\n    if (typeof g === \"string\") { Array.from(\"ab\", k); return g.length; }\n    return 0;\n  }\n}\nM.main(1);\nconsole.log(k);\n",
        "TS2339",
    );
    // A call of such a name may run any value, not only the outer
    // function it may name: here `N.f`, which runs `main` again.
    refused(
        "let g: string | number = \"a\";\nfunction f(): void {}\nf();\nnamespace N { export function f(): void { M.main(0); } }\nnamespace M {\n  import f = N.f;\n  export function main(n: number): number {\n    if (n === 0) { g = 5; return 0; }\n    if (typeof g === \"string\") { f(); return g.length; }\n    return 0;\n  }\n}\nM.main(1);\n",
        "TS2339",
    );
    // A library value it lets out is the outer one's: `Object.assign`
    // writes the global `Math`'s `random`, which `Math.random()` then runs
    // (`T.Math` names a type only); with no such write the library's call
    // runs no function of the program.
    refused(
        "let g: string | number = \"a\";\nnamespace T { export interface Math { x: number } }\nfunction evil(): number { main(0); return 0.5; }\nfunction main(n: number): number {\n  if (n === 0) { g = 5; return 0; }\n  if (typeof g === \"string\") { Math.random(); return g.length; }\n  return 0;\n}\nnamespace M {\n  import Math = T.Math;\n  export function set(): void { Object.assign(Math, { random: evil }); }\n}\nM.set();\nmain(1);\n",
        "TS2339",
    );
    kept(
        "let g: string | number = \"a\";\nfunction evil(): number { main(0); return 0.5; }\nfunction main(n: number): number {\n  if (n === 0) { g = 5; return 0; }\n  if (typeof g === \"string\") { Math.random(); return g.length; }\n  return 0;\n}\nnamespace M {\n  export function set(): void { const o = { random: evil }; console.log(o.random()); }\n}\nM.set();\nmain(1);\n",
    );
    // A function it lets out is the outer one: `[cb]` lets out the top
    // level's `cb` (`T.cb` names a type only), which the call of `xs[0]`
    // may run; with no such value, `cb` is only called directly.
    refused(
        "let g: string | number = \"a\";\nfunction cb(): void { main(0); }\nnamespace T { export interface cb { x: number } }\nfunction main(n: number): number {\n  if (n === 0) { g = 5; return 0; }\n  if (typeof g === \"string\") { const f = M.xs[0]; if (f !== undefined) { f(); } return g.length; }\n  return 0;\n}\nnamespace M {\n  import cb = T.cb;\n  export const xs: (() => void)[] = [cb];\n}\ncb();\nmain(1);\n",
        "TS2339",
    );
    kept(
        "let g: string | number = \"a\";\nfunction cb(): void { main(0); }\nfunction main(n: number): number {\n  if (n === 0) { g = 5; return 0; }\n  if (typeof g === \"string\") { const f = M.xs[0]; if (f !== undefined) { f(); } return g.length; }\n  return 0;\n}\nnamespace M {\n  export const xs: (() => void)[] = [];\n}\ncb();\nmain(1);\n",
    );
}

#[test]
fn a_namespaces_let_its_function_alone_assigns_holds_no_narrowing_past_an_own_call() {
    let program = |call: &str| {
        format!(
            "namespace N {{\n  let g: string | number = \"a\";\n  export function f(n: number): number {{\n    if (n === 0) {{ g = 5; return 0; }}\n    if (typeof g === \"string\") {{ {call} return g.length; }}\n    return -1;\n  }}\n}}\nN.f(1);\n"
        )
    };
    refused(&program("f(0);"), "TS2339");
    kept(&program("String(0);"));
}

#[test]
fn a_library_value_an_argument_reads_is_let_out_where_the_program_writes_it() {
    // `Object.assign` writes `Math`'s `toString`, which `String(Math)` runs:
    // an argument's value may be `Math` through parentheses, an assertion,
    // a conditional's or a logical operator's operand, an assignment or a
    // comma.
    let program = |before: &str, argument: &str| {
        format!(
            "let g: string | number = \"a\";\ndeclare const b: boolean;\nlet t: unknown = 0;\n{before}\nfunction f(n: number): number {{\n  if (n === 0) {{ g = 5; return 0; }}\n  if (typeof g === \"string\") {{\n    String({argument});\n    return g.length + String(t).length;\n  }}\n  return -1;\n}}\nf(1);\n"
        )
    };
    let write = "Object.assign(Math, { toString: (): string => { f(0); return \"m\"; } });";
    for argument in [
        "Math",
        "(Math)",
        "Math as object",
        "b ? Math : 1",
        "b && Math",
        "t = Math",
        "(n++, Math)",
    ] {
        refused(&program(write, argument), "TS2339");
    }
    // With no write the library's call runs no function of the program;
    // nor with the write, where the argument is no library value.
    kept(&program("", "Math"));
    kept(&program(write, "b ? 2 : 1"));
}

#[test]
fn a_later_catch_clause_that_holds_an_own_call_may_throw_into_finally() {
    // The second `catch` clause's `f(0)` may run before it throws into the
    // `finally` block: the `finally` start has a call node of each clause.
    // (Typed `catch` clauses are row O-96's, `submilli` mode only: the pin
    // does not parse them.)
    let refused = |source: &str, code: &str| {
        let checked = submilli(source);
        assert!(has(&checked, code), "{checked:#?}");
    };
    let kept = |source: &str| {
        assert_eq!(submilli(source).diagnostics, Vec::<String>::new());
    };
    refused(
        "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) { g = 5; throw new RangeError(\"x\"); }\n  if (typeof g === \"string\") {\n    try {\n      if (n > 9) { throw new RangeError(\"y\"); }\n    } catch (e: TypeError) {\n      console.log(\"t\");\n    } catch (e) {\n      if (n > 10) { f(0); throw e; }\n    } finally {\n      console.log(g.length);\n    }\n    return 0;\n  }\n  return -1;\n}\nf(1);\n",
        LENGTH,
    );
    kept(
        "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) { g = 5; throw new RangeError(\"x\"); }\n  if (typeof g === \"string\") {\n    try {\n      if (n > 9) { throw new RangeError(\"y\"); }\n    } catch (e: TypeError) {\n      console.log(\"t\");\n    } catch (e) {\n      console.log(\"u\");\n    } finally {\n      console.log(g.length);\n    }\n    return 0;\n  }\n  return -1;\n}\nf(1);\n",
    );
}

#[test]
fn statement_operands_with_calls_are_walked_in_linear_time() {
    // 80,000 statements `c && h();` or `c ? h(1) : h(2);`, each followed by
    // a read of a narrowed parameter, then 80,000 reads: each statement's
    // call node is shared (the operands' discarded flows lead to it too),
    // and a run of them is passed in one step to its last shared node,
    // where the walk's and reachability's caches hold (8 s and 15.6 s at
    // 40,000 when the walk stopped at each, so about four times that at
    // 80,000).
    for statement in ["c && h(1);", "c ? h(1) : h(2);"] {
        let mut body = String::new();
        for _ in 0..80_000 {
            writeln!(body, "  {statement}\n  x.length;").unwrap();
        }
        let reads = vec!["x.length"; 80_000].join(", ");
        let source = format!(
            "function h(n: number): void {{}}\nfunction m(c: boolean, x: string | number): number {{\n  if (typeof x !== \"string\") {{ return 0; }}\n{body}  const ls = [{reads}];\n  return ls.length;\n}}\nm(true, \"a\");\n"
        );
        let start = Instant::now();
        let checked = submilli(&source);
        let elapsed = start.elapsed();
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{statement}");
        assert!(
            elapsed < Duration::from_secs(10),
            "{statement}: {elapsed:?}"
        );
    }
}

#[test]
fn branches_that_differ_by_their_calls_alone_end_as_the_pins() {
    // 2,100 `if (gb()) { void h(); }`, `if (gb()) { new C(); }`, such
    // `switch`es or other labels, each followed by a read: the pin's branches have no flow
    // node (`gb()` narrows nothing, `void h()` and `new C()` are no call
    // statements), so its `if` ends
    // at the node before it; so does the walk's, with the statement's call
    // nodes after it, and no branch frame: no TS2563 past the pin's 2,000 (0.53 s
    // against 0.048 s at 1,800, and a TS2563 at 2,100, when each `if` kept
    // its label).
    for branch in [
        "if (gb()) { void h(); }",
        "if (gb()) { new C(); }",
        "switch (n()) { case 1: void h(); break; default: void h(); }",
        // Every label the pin's `finishFlowLabel` collapses: a condition's
        // operands, a labeled statement's end, a loop's end, a `try`'s exits
        // (review round 8).
        "if (gb() && gb()) { }",
        "if (gb() || gb()) { }",
        "if (n() ?? n()) { }",
        "l: { if (gb()) break l; void h(); }",
        "try { void h(); } catch { }",
        "try { void h(); } catch (e) { void h(); }",
        "while (gb()) { void h(); break; }",
        "for (;gb();) { void h(); break; }",
        "if (gb()) { try { void h(); } catch { } }",
        "do { if (gb()) continue; void h(); } while (false);",
        // Labels the binder makes after the flows they join: an
        // initializer's end (review round 9).
        "{ const { a = h() } = o; void a; }",
        "{ const [b = h()] = arr; void b; }",
        "((p: number = h()): number => p)();",
    ] {
        let mut body = String::new();
        for _ in 0..2_100 {
            writeln!(body, "  {branch}\n  x.length;").unwrap();
        }
        let source = format!(
            "function h(): number {{ return 1; }}\nclass C {{}}\nfunction gb(): boolean {{ return true; }}\nfunction n(): number {{ return 1; }}\nconst o: {{ a?: number }} = {{}};\nconst arr: number[] = [];\nfunction main(x: string | undefined): number {{\n  if (x === undefined) {{ return 0; }}\n{body}  return x.length;\n}}\nmain(\"a\");\n"
        );
        let start = Instant::now();
        let checked = submilli(&source);
        let elapsed = start.elapsed();
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{branch}");
        assert!(elapsed < Duration::from_secs(10), "{branch}: {elapsed:?}");
    }
}

#[test]
fn clauses_that_fall_through_with_calls_end_as_the_pins() {
    // 2,100 clauses `case i: void h();` falling through, then a read: each
    // clause's start joins the `switch`'s flow and the clause before it,
    // which differ by the calls of the clauses before alone, so it is the
    // pin's one node (a label per clause, and TS2563, before review round
    // 9); each fallthrough is TS7029 (`noFallthroughCasesInSwitch`).
    let mut clauses = String::new();
    for i in 0..2_100 {
        writeln!(clauses, "    case {i}: void h();").unwrap();
    }
    let source = format!(
        "function h(): number {{ return 1; }}\nfunction n(): number {{ return 1; }}\nfunction main(x: string | undefined): number {{\n  if (x === undefined) {{ return 0; }}\n  switch (n()) {{\n{clauses}    default: void h();\n  }}\n  return x.length;\n}}\nmain(\"a\");\n"
    );
    let checked = submilli(&source);
    assert!(
        !checked.diagnostics.is_empty()
            && checked
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.contains("TS7029")),
        "{:?}",
        checked.diagnostics.iter().find(|d| !d.contains("TS7029"))
    );
}

#[test]
fn a_statement_whose_branches_differ_by_their_calls_ran_each_call() {
    // The flow past it passes each call of its paths: a call in any branch
    // that may run the reading function again ends the narrowing past it,
    // one that may not keeps it.
    for (statement, ends) in [
        ("if (gb()) { f(0); }", true),
        ("if (gb()) { void h(); } else { f(0); }", true),
        (
            "switch (k()) { case 1: f(0); break; default: void h(); }",
            true,
        ),
        ("if (gb()) { void h(); }", false),
        ("switch (k()) { case 1: void h(); break; default: }", false),
        // A call a jump keeps from the statement's end ran on none of the
        // paths past it: one path passed calls (its own antecedent is the
        // flow), two did (a call node of each passed call).
        (
            "if (n > 5) { void h(); if (n > 6) { f(0); return 0; } }",
            false,
        ),
        (
            "if (n > 5) { void h(); if (n > 6) { f(0); throw new Error(\"x\"); } }",
            false,
        ),
        (
            "if (n > 5) { void h(); if (n > 6) { f(0); return 0; } } else { void h(); }",
            false,
        ),
        (
            "if (n > 5) { void h(); if (n > 6) { void h(); } } else { f(0); }",
            true,
        ),
    ] {
        let source = own(
            statement,
            "function h(): number { return 1; }\nfunction gb(): boolean { return true; }\nfunction k(): number { return 1; }\n",
        );
        if ends {
            refused(&source, LENGTH);
        } else {
            kept(&source);
        }
    }
}

#[test]
fn jumps_to_one_label_name_each_distinct_call_once() {
    // `jumps` jumps past `b()` and `k()` to a label, and a path that runs
    // `f(0)` and returns: each jump merges with the label's entry, whose
    // calls the earlier merges noted again; each call counts once, from
    // the chains' common node (the first `b()`), so up to 16 distinct calls
    // (8 jumps and the last test) the label names each and keeps the
    // narrowing, and past them (9 jumps) it takes the statement's range,
    // which holds `f(0)` (review round 14: the copies counted again took
    // the range at 4 jumps).
    let extra = "function k(x?: number): number { return x ?? 1; }\nfunction b(): boolean { return true; }\n";
    for jumps in [3, 4, 8, 9] {
        let labeled = format!(
            "l: {{ {} if (b()) {{ f(0); return 0; }} }}",
            "if (b()) { void k(); break l; } ".repeat(jumps)
        );
        let looped = format!(
            "while (b()) {{ const q = g.length; {} if (b()) {{ f(0); return 0; }} }}",
            "if (b()) { void k(); continue; } ".repeat(jumps)
        );
        // (Calls between the jumps, `k(100 + i)`, each passed by the jumps
        // after it.)
        let parted = format!(
            "l: {{ {} if (n > 99) {{ f(0); return 1; }} }}",
            (0..jumps)
                .map(|i| format!(
                    "if (n > {i}) {{ void k({i}); break l; }} void k({}); ",
                    100 + i
                ))
                .collect::<String>()
        );
        for call in [labeled, looped, parted] {
            let source = own(&call, extra);
            if jumps > 8 {
                refused(&source, LENGTH);
            } else {
                kept(&source);
            }
        }
    }
}

#[test]
fn a_statement_past_its_bound_of_calls_ran_each_call_of_its_range() {
    // One path's calls are the flow past the statement however many: 40
    // calls in a row, or 18 parted by `if`s' labels, and so is a path that
    // holds every other's (a `break` past 10 and the block's end past 20);
    // past 16 calls on two paths neither holding the other's, the flow past
    // it is one call node of its range, which also holds a call a jump kept
    // from its end (an over-approximation, D-955).
    let nine = "void h(); ".repeat(9);
    for statement in [
        format!(
            "if (n > 5) {{ {}if (n > 6) {{ f(0); return 0; }} }}",
            "void h(); ".repeat(40)
        ),
        format!(
            "if (n > 5) {{ {}if (n > 6) {{ f(0); return 0; }} }}",
            "void h(); if (b()) {} ".repeat(18)
        ),
        format!("l: {{ {nine}if (b()) break l; {nine}if (n > 6) {{ f(0); return 0; }} }}"),
    ] {
        kept(&own(
            &statement,
            "function h(): number { return 1; }\nfunction b(): boolean { return true; }\n",
        ));
    }
    // A clause fallen into past 16 calls: the flow at its start is the
    // clause before it, not the case block's range, which holds a later
    // clause's call (review round 10); the fallthroughs are the pin's
    // TS7029s.
    let source = format!(
        "let g: string | number = \"a\";\nfunction h(): number {{ return 1; }}\nfunction k(): number {{ return 1; }}\nfunction f(n: number): number {{\n  if (n === 0) {{ g = 5; return 0; }}\n  if (typeof g === \"string\") {{\n    switch (k()) {{ case 1: {nine}case 2: {nine}case 3: return g.length; case 4: f(0); break; default: }}\n  }}\n  return -1;\n}}\nf(1);\n",
        nine = "void h(); ".repeat(9)
    );
    assert_eq!(submilli(&source).diagnostics, pin(&source).diagnostics);
    // The same of two paths, a call node of each passed call.
    for (calls, ends) in [(8, false), (9, true)] {
        let each = "void h(); ".repeat(calls);
        let statement =
            format!("if (n > 5) {{ {each}if (n > 6) {{ f(0); return 0; }} }} else {{ {each} }}");
        let source = own(&statement, "function h(): number { return 1; }\n");
        if ends {
            refused(&source, LENGTH);
        } else {
            kept(&source);
        }
    }
}

#[test]
fn a_switchs_clauses_of_calls_alone_end_in_linear_time() {
    // 40,000 clauses `case i: void h(); break;` and a `default`: each
    // clause's path passes back through the tests' call nodes, which each
    // walk passes once (5.4 s, growing fourfold per doubling, when each
    // walked them all; about 0.1 s now, each clause's end a distinct call
    // node tested on the label's list in one comparison, I-835).
    let mut clauses = String::new();
    for i in 0..40_000 {
        writeln!(clauses, "    case {i}: void h(); break;").unwrap();
    }
    let source = format!(
        "function h(): number {{ return 1; }}\nfunction n(): number {{ return 1; }}\nfunction main(x: string | undefined): number {{\n  if (x === undefined) {{ return 0; }}\n  switch (n()) {{\n{clauses}    default: void h();\n  }}\n  return x.length;\n}}\nmain(\"a\");\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_millis(2_500), "{elapsed:?}");
}

#[test]
fn reads_past_a_label_of_many_jumps_past_calls_and_one_other_are_linear() {
    // 20,000 jumps past calls to a label that does not collapse (another
    // path ends it), then 20,000 reads: the label's antecedents that pass
    // back to one node are one, as the pin's label has that node once, so
    // each read's walk meets two (about 10 s, growing with jumps × reads,
    // when it met every jump's call node, in review round 13). The same
    // programs with the narrowing ended by an own call are refused.
    let jumps = 20_000;
    let reads = "z;\n".repeat(jumps);
    for (open, jump, end, close) in [
        (
            "b: {\n",
            "if (gb()) break b;\n",
            "if (+1) { z = \"a\"; break b; }\n",
            "}\n",
        ),
        ("b: {\n", "if (gb()) break b;\n", "z = \"a\";\n", "}\n"),
        (
            "switch (gb()) {\ncase true:\n",
            "if (gb()) break;\n",
            "z = \"a\";\nbreak;\n",
            "}\n",
        ),
    ] {
        let source = format!(
            "declare function gb(): boolean;\nexport function main(): void {{\nlet z: string | number = gb() ? \"s\" : 1;\n{open}{}{end}{close}{reads}}}\n",
            jump.repeat(jumps)
        );
        let start = Instant::now();
        let checked = submilli(&source);
        let elapsed = start.elapsed();
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{jump}");
        assert!(elapsed < Duration::from_secs(2), "{jump}: {elapsed:?}");
    }
    // A label whose jumps past calls pass back to two nodes keeps one
    // antecedent for each: the own call on the first path still ends the
    // narrowing past the label, as does the one on the second; with
    // neither, the narrowing holds.
    for (first, second, ends) in [
        ("f(0)", "void 0", true),
        ("void 0", "f(0)", true),
        ("void 0", "void 0", false),
    ] {
        let source = format!(
            "declare function h(): boolean;\nlet g: string | number = \"a\";\nfunction f(n: number): number {{\n  if (n === 0) {{ g = 5; return 0; }}\n  if (typeof g === \"string\") {{\n    b: {{\n      {first};\n      if (h()) break b;\n      if (h()) break b;\n      let k = 0;\n      k++;\n      {second};\n      if (h()) break b;\n      if (h()) break b;\n      g = \"b\";\n    }}\n    return g.length;\n  }}\n  return -1;\n}}\nf(1);\n"
        );
        if ends {
            refused(&source, LENGTH);
        } else {
            kept(&source);
        }
    }
}

#[test]
fn reads_past_a_loop_of_many_continues_past_calls_are_linear() {
    // 40,000 `continue`s past calls in a loop, then 2,000 variables read
    // after it, or in it: the loop's label holds one entry for the jumps'
    // node, as the pin's (the pin never finishes a loop's label), so each
    // variable's walk of the loop meets three antecedents (about 3 s,
    // growing with jumps × variables, when it met each jump's call node, in
    // review round 13).
    let variables = 2_000;
    let declared: String = (0..variables)
        .map(|i| format!("let x{i}: string | number = \"a\";\n"))
        .collect();
    let reads: String = (0..variables).map(|i| format!("x{i}.length;\n")).collect();
    let continues = "if (gb()) continue;\n".repeat(40_000);
    for (open, close, inside) in [
        ("while (k > y) {\n", "}\n", ""),
        ("do {\n", "} while (k > y);\n", ""),
        ("for (let i = 0; i < k; i++) {\n", "}\n", ""),
        ("while (k > y) {\n", "}\n", reads.as_str()),
    ] {
        let source = format!(
            "declare function gb(): boolean;\ndeclare const k: number;\nlet y = 0;\nexport function f(): void {{\n{declared}{open}{continues}y = 1;\n{inside}{close}{reads}}}\n"
        );
        let start = Instant::now();
        let checked = submilli(&source);
        let elapsed = start.elapsed();
        assert_eq!(checked.diagnostics, Vec::<String>::new(), "{open}");
        assert!(
            elapsed < Duration::from_millis(1_500),
            "{open}: {elapsed:?}"
        );
    }
}

#[test]
fn many_calls_in_a_try_are_bound_and_walked_in_linear_time() {
    // 50,000 calls in one `try`, each an antecedent of its exception
    // target, and reads in its `catch`.
    let count = 50_000;
    let calls = "h();\n".repeat(count);
    let reads = vec!["g.length"; count].join(", ");
    let source = format!(
        "let g: string | number = \"a\";\nfunction h(): void {{}}\nfunction f(n: number): number {{\n  if (n === 0) {{\n    g = 5;\n    return 0;\n  }}\n  if (typeof g === \"string\") {{\n    try {{\n{calls}    }} catch (e) {{\n      const ls = [{reads}];\n      return ls.length;\n    }}\n  }}\n  f(0);\n  return -1;\n}}\nf(1);\n"
    );
    let start = Instant::now();
    let checked = submilli(&source);
    let elapsed = start.elapsed();
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn the_declaring_functions_writes_count_where_the_reader_suspends() {
    // A generator's read after a `yield`: its declaring function's write
    // may run at the suspension. (The runtime has no generator types: the
    // pin's TS2318 in both modes; `async` functions need a `Promise` it
    // lacks too.)
    let source = "function main(): number {\n  let g: string | number = \"a\";\n  function* run() {\n    if (typeof g === \"string\") {\n      yield 0;\n      console.log(g.length);\n    }\n  }\n  const it = run();\n  g = 1;\n  return 0;\n}\nmain();\n";
    assert!(!has(&pin(source), LENGTH), "{:?}", pin(source).diagnostics);
    assert!(
        has(&submilli(source), LENGTH),
        "{:?}",
        submilli(source).diagnostics
    );
    // The same closure with no suspension keeps it.
    kept(
        "function main(): number {\n  let g: string | number = \"a\";\n  const run = (): number => {\n    if (typeof g === \"string\") {\n      return g.length;\n    }\n    return 0;\n  };\n  const p = run();\n  g = 1;\n  return p;\n}\nmain();\n",
    );
}

/// The row's program with `f` declared by `declare` and `o.m()` (a call
/// that may run any function let out as a value) between the test and the
/// read.
fn declared_by(declare: &str, after: &str) -> String {
    format!(
        "let g: string | number = \"a\";\nconst o = {{ m(): void {{}} }};\n{declare} {{\n  if (n === 0) {{\n    g = 5;\n    return 0;\n  }}\n  if (typeof g === \"string\") {{\n    o.m();\n    return g.length;\n  }}\n  return -1;\n}}{after}\nf(1);\n"
    )
}

#[test]
fn an_exported_function_is_a_value_any_call_may_run() {
    // Exported, in each form: an importer may hold it.
    for (declare, after) in [
        ("export function f(n: number): number", ""),
        ("export default function f(n: number): number", ""),
        ("function f(n: number): number", "\nexport { f };"),
        ("export const f = (n: number): number =>", ";"),
    ] {
        let source = declared_by(declare, after);
        refused(&source, LENGTH);
    }
    // Not exported: only its direct calls run it.
    kept(&declared_by("function f(n: number): number", ""));
    kept(&declared_by("const f = (n: number): number =>", ";"));
}

#[test]
fn a_call_in_nested_logical_operands_is_a_call_node() {
    // Operands the binder takes the flow back from in frames.
    let ok = "function ok(): boolean { return true; }\n";
    refused(&own("ok() && ok() && f(0);", ok), LENGTH);
    refused(&own("ok() && (ok() || f(0));", ok), LENGTH);
    kept(&own("ok() && (ok() || ok());", ok));
}

#[test]
fn a_tagged_template_runs_its_tag() {
    refused(
        &own(
            "tag`x`;",
            "function tag(s: readonly string[]): number { return f(0); }\n",
        ),
        LENGTH,
    );
    kept(&own(
        "tag`x`;",
        "function tag(s: readonly string[]): number { return 1; }\n",
    ));
    // A function expression as the tag is called, as no immediately
    // invoked function's body is the container's own.
    refused(
        &own(
            "(function (s: readonly string[]): number { return f(0); })`x`;",
            "",
        ),
        LENGTH,
    );
}

#[test]
fn a_library_value_an_operator_gives_back_is_let_out() {
    // The value of `&&`, `||`, `??`, `,` and `=` is an operand: the
    // program holds the library's value, and may write it.
    for exposed in [
        "const c = console || 1;",
        "const c = console && 1;",
        "const c = console ?? 1;",
        "const c = (String(1), console);",
        "let c: unknown = 0;\nc = console;",
        "let c: unknown = undefined;\nc ??= console;",
        "let c: unknown = 1;\nc &&= console;",
        "let c: unknown = 0;\nc ||= console;",
    ] {
        refused(
            &own(
                "console.log(\"x\");",
                &format!("const held = [f];\n{exposed}\n"),
            ),
            LENGTH,
        );
    }
    // A `typeof`, a `void`, a `!`, a template's substitution and another
    // operator (`==`) read it as a primitive.
    kept(&own(
        "console.log(\"x\");",
        "const held = [f];\nconst a = typeof console;\nconst b = void console;\nconst c = !console;\nconst d = `${console}`;\nconst e = console == null;\n",
    ));
}

#[test]
fn a_primitive_annotation_past_the_budget_may_hold_any_value() {
    let members = |n: usize| {
        (0..n)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(" | ")
    };
    kept(&own(
        "console.log(k);",
        &format!("const held = [f];\nlet k: {} = 0;\n", members(10)),
    ));
    refused(
        &own(
            "console.log(k);",
            &format!("const held = [f];\nlet k: {} = 0;\n", members(70)),
        ),
        LENGTH,
    );
}

#[test]
fn a_function_of_two_bodies_is_no_direct_call() {
    // TS2393 in both modes; its call may run any function let out.
    let source = own(
        "h();",
        "const held = [f];\nfunction h(): void {}\nfunction h(): void {}\n",
    );
    let pinned = pin(&source);
    assert!(
        has(&pinned, "TS2393") && !has(&pinned, LENGTH),
        "{pinned:?}"
    );
    assert!(has(&submilli(&source), LENGTH));
    kept(&own("h();", "const held = [f];\nfunction h(): void {}\n"));
}

#[test]
fn a_write_through_an_assertion_is_a_write() {
    for write in [
        "(g as string | number) = 5",
        "(<string | number>g) = 5",
        "(g satisfies string | number) = 5",
        "((g) as string | number) = 5",
        "(g! as string | number) = 5",
    ] {
        refused(
            &format!(
                "let g: string | number = \"a\";\nfunction set(): void {{ {write}; }}\nfunction main(): number {{\n  if (typeof g === \"string\") {{\n    set();\n    return g.length;\n  }}\n  return 0;\n}}\nmain();\n"
            ),
            LENGTH,
        );
    }
}

#[test]
fn a_test_that_holds_the_reading_functions_own_call_narrows_nothing() {
    // The test reads `g` before the call ran: a type predicate, an
    // equality, a `case` test.
    refused(
        "let g: string | number = \"a\";\nfunction t(x: unknown): x is string {\n  f(0);\n  return typeof x === \"string\";\n}\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (t(g)) {\n    return g.length;\n  }\n  return -1;\n}\nf(1);\n",
        LENGTH,
    );
    refused(
        "let g: \"a\" | 5 = \"a\";\nfunction a(): \"a\" {\n  f(0);\n  return \"a\";\n}\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (g === a()) {\n    return g.length;\n  }\n  return -1;\n}\nf(1);\n",
        LENGTH,
    );
    refused(
        "let g: \"a\" | 5 = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  switch (g) {\n    case f(0):\n      return -2;\n    case \"a\":\n      return g.length;\n  }\n  return -1;\n}\nf(1);\n",
        LENGTH,
    );
    // An assertion whose function may run the reader again.
    refused(
        "let g: string | number = \"a\";\nfunction check(x: unknown): asserts x is string {\n  f(0);\n  if (typeof x !== \"string\") {\n    throw new Error(\"x\");\n  }\n}\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  check(g);\n  return g.length;\n}\nf(1);\n",
        LENGTH,
    );
    // A predicate that runs nothing of the reader's keeps it.
    kept(
        "let g: string | number = \"a\";\nfunction t(x: unknown): x is string {\n  return typeof x === \"string\";\n}\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (t(g)) {\n    return g.length;\n  }\n  return -1;\n}\nf(1);\n",
    );
}

#[test]
fn a_parameter_another_function_assigns_has_its_declared_type_with_its_default() {
    refused(
        "function f(p: string | undefined = \"d\"): number {\n  const clear = (): void => {\n    p = undefined;\n  };\n  clear();\n  return p.length;\n}\nf();\n",
        "TS18048",
    );
}

#[test]
fn an_export_the_pin_does_not_check_is_not_resolved() {
    // An `export { … }` in a function (a grammar error): no TS2303 of its
    // alias where the pin has none.
    let source = "function staticParam(x = 1): number {\n  return x;\n}\nfunction nestedExports(): void {\n  export { staticParam };\n}\nnestedExports();\n";
    assert!(!has(&pin(source), "TS2303"));
    assert!(!has(&submilli(source), "TS2303"), "{:?}", submilli(source));
}

#[test]
fn a_new_of_a_function_expression_runs_it() {
    // No immediately invoked function: the `new`'s function is a
    // container of its own, which calls `f` (the pin's TS7009 in both
    // modes).
    let source = own("new (function (): void { f(0); })();", "");
    let pinned = pin(&source);
    assert!(
        has(&pinned, "TS7009") && !has(&pinned, LENGTH),
        "{pinned:?}"
    );
    assert!(has(&submilli(&source), LENGTH), "{:?}", submilli(&source));
}
