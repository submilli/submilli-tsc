//! The checker's narrowing hooks of PRF-005 in both modes (D-954): the
//! same script gives the pin's types in `pin` mode, and in `submilli` mode
//! those of rows `narrowing-across-calls` (O-127, with
//! `captured-reassignment`, O-36), a read of a variable that a container
//! other than the reading one assigns holds no narrowing, and
//! `narrowing-across-own-calls` (O-132), the narrowing of a variable of
//! the top level that only the reading function assigns ends at a call
//! that may run that function again. Row `closure-parameter-default`
//! (O-194, PRF-030): a closure's read of a parameter that has a default
//! holds the declared type where an assignment may store `undefined`.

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
    // The read is one the walk cannot type: `unknown` (row
    // `evolving-variable-fallback`, O-186).
    refused(
        "let g;\nfunction set(): void { g = 5; }\nfunction main(): string {\n  g = \"a\";\n  set();\n  return g;\n}\nmain();\n",
        "TS2322",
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
    // An array or an object literal of such (I-831).
    kept(&own(
        "console.log(n, [n, , ...[1]], { a: n, n, ...{ b: 1 } });",
        "const held = [f];\n",
    ));
    // A closure, one in a literal, past the budget: any.
    refused(&own("console.log([n, f]);", "const held = [f];\n"), LENGTH);
    refused(
        &own("console.log({ a: () => n });", "const held = [f];\n"),
        LENGTH,
    );
    refused(
        &own("console.log({ m() { return 1; } });", "const held = [f];\n"),
        LENGTH,
    );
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
fn a_call_of_a_containers_method_with_inert_arguments_runs_no_function_of_the_program() {
    // I-831: the receiver's written type is a primitive or a container of
    // the default library.
    let held = "const held = [f];\n";
    for (declared, call) in [
        ("const m = new Map<string, number>();", "m.set(\"a\", n);"),
        ("const m: Map<string, number> = new Map();", "m.get(\"a\");"),
        (
            "const m: ReadonlyMap<string, number> | null = new Map();",
            "m!.has(\"a\");",
        ),
        ("const s = new Set<number>();", "s.add(n);"),
        ("const xs: number[] = [];", "xs.push(n, 1);"),
        ("const xs: readonly number[] = [];", "xs.includes(n);"),
        ("const xs = [1, 2];", "xs.indexOf(n);"),
        ("const xs = [];", "xs.push(n);"),
        ("type L = Array<number>;\nconst xs: L = [];", "xs.slice(1);"),
        ("let t = \"a\";", "t.trim().split(\",\");"),
        ("const o: { xs: number[] } = { xs: [] };", "o.xs.push(n);"),
        (
            "interface O { a: { t: string } }\nconst o: O = { a: { t: \"\" } };",
            "o.a.t.toUpperCase();",
        ),
        ("const xs: string[] = [\"a\"];", "xs[0].trim();"),
        (
            "function name(): string { return \"\"; }",
            "(name() + \"b\").trim();",
        ),
        ("const r = /x/;", "r.test(\"x\");"),
        ("", "(n + 1).toFixed(2);"),
        // Arguments of a written type that holds no function.
        (
            "const o: { a: number; b?: string[] } = { a: 1 };",
            "console.log(o);",
        ),
        (
            "interface T { next: T | null; v: number }\nconst o: T = { next: null, v: 1 };",
            "console.log(o, o.next);",
        ),
        (
            "enum E { A, B }\nconst e: E = E.A;\nconst r: Record<string, E> = {};",
            "console.log(e, r);",
        ),
        ("const o = { a: 1, b: [\"x\"] };", "JSON.stringify(o);"),
        ("const p: [number, x?: string] = [1];", "console.log(p);"),
        (
            "const m = new Map<string, number>();",
            "console.log(m.get(\"a\"));",
        ),
    ] {
        kept(&own(call, &format!("{held}{declared}\n")));
    }
    // A class's own field.
    kept(
        "let g: string | number = \"a\";\nclass C {\n  private items: string[] = [];\n  #log = new Map<string, number>();\n  run(n: number): number {\n    if (n === 0) { g = 5; return 0; }\n    if (typeof g === \"string\") {\n      this.items.push(\"a\");\n      this.#log.set(\"a\", 1);\n      return g.length;\n    }\n    return -1;\n  }\n}\nnew C().run(1);\n",
    );
}

#[test]
fn a_method_that_may_run_a_function_of_the_program_ends_the_narrowing() {
    let held = "const held = [f];\n";
    for (declared, call) in [
        // An argument that is one, or may hold one.
        ("const xs: number[] = [];", "xs.map(f);"),
        ("const xs: number[] = [];", "xs.forEach((x) => { f(x); });"),
        (
            "const m = new Map<string, (n: number) => number>();",
            "m.set(\"a\", f);",
        ),
        // The value it gives, called.
        (
            "const m = new Map<string, (n: number) => number>();",
            "m.get(\"a\")!(0);",
        ),
        (
            "const fs: ((n: number) => number)[] = [];",
            "console.log(fs);",
        ),
        (
            "const o: { run(): void } = { run() {} };",
            "console.log(o);",
        ),
        ("const o: unknown = 1;", "console.log(o);"),
        ("const o: {} = f;", "console.log(o);"),
        ("interface E {}\nconst o: E = f;", "console.log(o);"),
        // A receiver of the program's.
        (
            "class B { get(n: number): number { return f(n); } }\nconst b = new B();",
            "b.get(0);",
        ),
        (
            "interface B { get(n: number): number }\nconst b: B = { get: f };",
            "b.get(0);",
        ),
        // A method that calls its argument's.
        (
            "const s = new Set<number>();\nconst t: Set<number> = s;",
            "s.union(t);",
        ),
        // A receiver whose type is no written one.
        (
            "function each(run: (xs: number[]) => void): void { run([]); }\nlet it = (() => [1])();",
            "it.slice(0);",
        ),
    ] {
        refused(&own(call, &format!("{held}{declared}\n")), LENGTH);
    }
}

#[test]
fn a_member_the_program_writes_names_no_library_method() {
    // The container may hold a function of the program under a name that
    // the program gives any member (I-831).
    let map = "const held = [f];\nconst m: Map<string, number> = new Map();\n";
    let program = |extra: &str| own("m.get(\"a\");", &format!("{map}{extra}\n"));
    kept(&program("class B { got(): number { return 1; } }"));
    for extra in [
        // A subclass's, an object literal's, a write by name, by a literal
        // key, by any key, and by a function that writes members.
        "class B extends Map<string, number> { get(k: string): number | undefined { f(0); return 1; } }",
        "const o = { get: (k: string) => f(0) };",
        "const o = { get(k: string) { return f(0); } };",
        "const o = { get k() { return f(0); }, [\"get\"]: f };",
        "const o: { get?: (n: number) => number } = {};\no.get = f;",
        "const o: { [k: string]: (n: number) => number } = {};\no[\"get\"] = f;",
        "const o: { [k: string]: (n: number) => number } = {};\nconst k: string = \"a\";\no[k] = f;",
        "function key(): string { return \"get\"; }\nconst p = { [key()]: f };",
        "const K = \"get\";\nclass B extends Map<string, number> { [K](k: string): number | undefined { f(0); return 1; } }",
        "Object.assign(m, { got: 1 });",
    ] {
        refused(&program(extra), LENGTH);
    }
    // A write by a number's key, and by any key of a value that is no
    // function; such a computed name, and a symbol's.
    kept(&program(
        "const k: string = \"a\";\nconst o = { [k]: 1, [`${k}b`]: [k], [1 + 1]: f };\nclass B { [Symbol.iterator](): Iterator<number> { return [1][Symbol.iterator](); } }",
    ));
    kept(&program(
        "const o: ((n: number) => number)[] = [];\nlet i = 0;\no[i] = f;",
    ));
    kept(&program(
        "const o: { [k: string]: number } = {};\nconst k: string = \"a\";\no[k] = 1;\no[k] += 2;\no[k]++;\ndelete o[k];",
    ));
}

#[test]
fn a_method_the_library_calls_runs_the_programs_at_an_object() {
    // `JSON.stringify` calls a `toJSON`, `join` a `toString`, `replace` the
    // `exec` of a class that extends `RegExp`, and a spread a getter: a
    // value of an object's type may have the program's (I-831).
    let declared = "type P = { x: number };\nconst p: P = { x: 1 };\nconst ps: P[] = [p];\nconst r: RegExp = /a/;\n";
    let calls = [
        "JSON.stringify(p);",
        "JSON.stringify([p]);",
        "ps.join();",
        "\"a\".replace(r, \"b\");",
        "JSON.stringify(ps.slice(0));",
        "String(ps[0]);",
    ];
    let members = [
        "class C { x: number = 1; toJSON(): string { f(0); return \"\"; } }",
        "class C { x: number = 1; toString(): string { f(0); return \"\"; } }",
        "class C { x: number = 1; valueOf(): number { f(0); return 1; } }",
        "class C extends RegExp { exec(s: string): RegExpExecArray | null { f(0); return super.exec(s); } }",
        "const c = { get x(): number { f(0); return 1; } };",
        "class C { get x(): number { f(0); return 1; } }",
        "namespace N { export const x: number = 1; export function toJSON(): string { f(0); return \"\"; } }",
        "function text(): string { f(0); return \"\"; }\nexport { text as toJSON };",
        "const c = Object.fromEntries([[\"toJSON\", (): number => f(0)]]);",
        "const held = [f];\nObject.assign(p, { y: 1 });",
    ];
    for call in calls {
        kept(&own(
            call,
            &format!(
                "{declared}class C {{ x: number = 1; get y(): number {{ return 1; }} toText(): string {{ return \"\"; }} }}\n"
            ),
        ));
        for member in members {
            refused(&own(call, &format!("{declared}{member}\n")), LENGTH);
        }
    }
    // A getter that the library reads of what `Array.from` is given.
    refused(
        &own(
            "Array.from(d);",
            "class C { get length(): number { f(0); return 1; } }\nconst d: { readonly length: number } = new C();\n",
        ),
        LENGTH,
    );
    // A method that only keeps or finds an object reads no member of it.
    for call in [
        "ps.push(p);",
        "ps.includes(p);",
        "ps.slice(0);",
        "ps.at(0);",
        "ps.push(ps[0]);",
    ] {
        for member in members.iter().take(5) {
            // (`slice` makes its result by its receiver's constructor, which
            // may be the program's where a class extends such a one.)
            if call == "ps.slice(0);" && member.contains("extends RegExp") {
                refused(&own(call, &format!("{declared}{member}\n")), LENGTH);
                continue;
            }
            kept(&own(call, &format!("{declared}{member}\n")));
        }
    }
    // A primitive has none.
    let named = "const s: string = \"a\";\nconst n: number = 1;\n";
    for call in [
        "JSON.stringify(s);",
        "s.trim();",
        "n.toFixed(n);",
        "s.concat(s.trim() === \"\" ? \"a\" : \"b\");",
    ] {
        kept(&own(call, &format!("{named}{}\n", members[0])));
    }
}

#[test]
fn a_callback_a_container_holds_may_be_the_programs() {
    // The type of what a call takes out of a container tells whether it is
    // a function of the program, not what the container held when it was
    // made (I-831).
    let types = "type F = (n: number) => void;\nconst xs: number[] = [1];\nconst none: F = (n: number): void => { };\n";
    for (held, taken) in [
        (
            "const m = new Map<string, F>();\nm.set(\"a\", f);",
            "m.get(\"a\")!",
        ),
        (
            "const m = new Map([[\"a\", null as F | null]]);\nm.set(\"a\", f);",
            "m.get(\"a\")!",
        ),
        (
            "const m = new Map([[1, new Map<string, F>()]]);\nm.get(1)!.set(\"a\", f);",
            "m.get(1)!.get(\"a\")!",
        ),
        ("const s = new Set<F>();\ns.add(f);", "[...s].pop()!"),
        ("let fs = [null as F | null];\nfs.push(f);", "fs.pop()!"),
        ("const fs: F[] = [];\nfs.push(f);", "fs.at(0)!"),
        ("const fs = [none];\nfs.push(f);", "fs.reverse().pop()!"),
        (
            "class C { static m = new Map<string, F>(); }\nC.m.set(\"a\", f);",
            "C.m.get(\"a\")!",
        ),
        ("const fs = [f];", "(null as F | null)!"),
    ] {
        for call in [
            format!("xs.forEach({taken});"),
            format!("Array.from(xs, {taken});"),
        ] {
            refused(&own(&call, &format!("{types}{held}\n")), LENGTH);
        }
    }
    // One of the library's functions that a `let` first holds, and what
    // is of `any`, which holds any function (with other errors of the
    // `any`, or of the tests' library in `pin` mode).
    for (held, call) in [
        (
            "let p = parseInt;\np = f as unknown as typeof parseInt;",
            "[\"1\"].map(p);",
        ),
        (
            "let m = new Map();\nm.set(\"a\", f);",
            "xs.forEach(m.get(\"a\"));",
        ),
        (
            "let m = new Set(null);\nm.add(f);",
            "xs.forEach([...m].pop() as F);",
        ),
        (
            "const m = new Array(3);\nm.push(f);",
            "xs.forEach(m.pop());",
        ),
        ("let o = {};\no = f;", "xs.forEach(o as F);"),
        (
            "const fs = new Array<F>();\nfs.push(f);",
            "xs.forEach(fs.pop()!);",
        ),
        (
            "const fs = Array.from<F>([]);\nfs.push(f);",
            "xs.forEach(fs.pop()!);",
        ),
        (
            "const fs = Array.from([null as F | null]);\nfs.push(f);",
            "xs.forEach(fs.pop()!);",
        ),
        (
            "const s = new Set<F>();\ns.add(f);",
            "xs.forEach(Array.from(s).pop()!);",
        ),
        (
            "const s = new Set<F>();\ns.add(f);",
            "xs.forEach(Array.from(s.values()).pop()!);",
        ),
    ] {
        let source = own(call, &format!("{types}{held}\n"));
        let checked = submilli(&source);
        assert!(has(&checked, LENGTH), "{source}\n{checked:#?}");
    }
    // What holds none keeps the narrowing.
    for (held, call) in [
        (
            "const m = new Map<string, number>();",
            "xs.push(m.get(\"a\")!);",
        ),
        (
            "const m = new Map([[\"a\", 1]]);",
            "xs.push(m.get(\"a\")!);",
        ),
        (
            "const m = new Map([[\"a\", { n: 1 }]]);",
            "JSON.stringify(m.get(\"a\")!);",
        ),
        ("const s = new Set(xs);", "xs.push(...Array.from(s));"),
        (
            "const m = new Map([[\"a\", 1]]);\nconst ks = Array.from(m.keys());",
            "ks.push(ks.pop()!);",
        ),
        (
            "const ks = Array.from(new Set([1]));",
            "ks.push(ks.at(0)!);",
        ),
        ("const least = Math.min(1, 2);", "xs.push(least);"),
        ("const d = [1, 2] as const;", "JSON.stringify(d);"),
        (
            "const e = new Error(\"a\");\nconst es = [e];",
            "es.push(e);",
        ),
        (
            "class C { static m = new Map<string, number>(); }",
            "xs.push(C.m.get(\"a\")!);",
        ),
        ("const u: unknown = 1;", "xs.push(1 as number);"),
    ] {
        let source = own(call, &format!("{types}{held}\n"));
        let checked = submilli(&source);
        assert!(!has(&checked, LENGTH), "{source}\n{checked:#?}");
    }
}

#[test]
fn a_constructor_the_library_makes_a_value_by_is_the_programs() {
    // `split` makes a `RegExp`, and `slice` a `Uint8Array`, by the
    // constructor of its receiver (`Symbol.species`).
    let own_class = |base: &str, body: &str, call: &str| {
        own(
            call,
            &format!("let armed: boolean = false;\n{base}\n{body}\n"),
        )
    };
    let split = "\"abc\".split(re);";
    let made = "const re: RegExp = new R(\"b\");";
    for class in [
        "class R extends RegExp { constructor(p: string) { super(p); if (armed) { f(0); } } }",
        "class R extends RegExp { n: number = armed ? f(0) : 1; }",
        "class Q extends RegExp { }\nclass R extends Q { n: number = armed ? f(0) : 1; }",
        "const Base = RegExp;\nclass R extends Base { n: number = armed ? f(0) : 1; }",
        "const R = class extends RegExp { n: number = armed ? f(0) : 1; };",
    ] {
        refused(&own_class(class, made, split), LENGTH);
    }
    // (`splice` by an array's; the method that keeps an object makes none.)
    let array = |call: &str| {
        submilli(&own_class(
            "class A extends Array<{ n: number }> { n: number = armed ? f(0) : 1; }",
            "const as: { n: number }[] = [];\nconst one = { n: 1 };",
            call,
        ))
    };
    assert!(has(&array("as.splice(0, 1);"), LENGTH));
    assert!(!has(&array("as.push(one);"), LENGTH));
    refused(
        &own_class(
            "class B extends Uint8Array { n: number = armed ? f(0) : 1; }",
            "const u: Uint8Array = new B(2);",
            "u.slice(0, 1);",
        ),
        LENGTH,
    );
    // A class of the program's own, and an error's, which no method makes.
    for class in [
        "class Q { n: number = 1; }\nclass R extends Q { m: number = f(0); }",
        "class R extends Error { n: number = f(0); }",
        "interface R extends RegExp { n: number }",
    ] {
        kept(&own_class(class, "const re: RegExp = /b/;", split));
    }
}

#[test]
fn a_namespaces_mutable_export_the_program_may_write_holds_no_narrowing() {
    // The namespace's object holds its exports, which code that reaches it
    // may write: by a qualified name, through a value of it, through a
    // merged class's `this` (I-836: with no such write in the program, it
    // is a variable like another).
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
        "(N).g = 5;",
        "(N as { g: number }).g = 5;",
        "for (N.g of [5]) { }",
        "const o: { [k: string]: string | number } = {}; const k: string = \"g\"; o[k] = 5;",
        "const o = { v: N }; o.v.g = 5;",
        "function set(x: { h: number }): void { x.h = 5; } const all: unknown[] = [N];",
        "globalThis;",
    ] {
        refused(&program("let", after), "TS2339");
    }
    // Nothing in the program may write it: a read, a write of another
    // name, one by a number's key or in a container of the library's.
    for after in [
        "",
        "const s = N.g; void s;",
        "const s = N[\"g\"]; void s;",
        "const o = { h: 1 }; o.h = 2;",
        "const xs: number[] = [1]; let i = 0; xs[i] = 5;",
        "const r: Record<string, number> = {}; const k: string = \"g\"; r[k] = 5;",
        "const n: typeof N.g = 1; void n;",
    ] {
        kept(&program("let", after));
    }
    // A bare write in another function of the namespace is one of any
    // variable's.
    refused(
        "namespace N {\n  export let g: string | number = \"a\";\n  export function set(): void { g = 5; }\n  export function main(): number {\n    if (typeof g === \"string\") { set(); return g.length; }\n    return 0;\n  }\n}\nN.main();\n",
        "TS2339",
    );
    // In a module that exports, whose importers the file does not show.
    refused(
        &format!("{}export {{ N }};\n", program("let", "")),
        "TS2339",
    );
    refused(
        &program("let", "").replace("namespace N", "export namespace N"),
        "TS2339",
    );
    // A nested namespace's, whose parent the program reads as a value, or
    // whose own name it does.
    let nested = |after: &str| {
        format!(
            "namespace A {{\n  export namespace B {{\n    export let g: string | number = \"a\";\n    export function main(): number {{\n      if (typeof g === \"string\") {{ other(); return g.length; }}\n      return 0;\n    }}\n  }}\n}}\nfunction other(): void {{ {after} }}\nA.B.main();\n"
        )
    };
    kept(&nested(""));
    refused(&nested("A.B.g = 5;"), "TS2339");
    refused(&nested("const a = A; void a;"), "TS2339");
    refused(&nested("const b = A.B; void b;"), "TS2339");
    refused(
        "class K { static set(): void { this.g = 5; } }\nnamespace K {\n  export let g: string | number = \"a\";\n  export function main(): number {\n    if (typeof g === \"string\") { K.set(); return g.length; }\n    return 0;\n  }\n}\nK.main();\n",
        "TS2339",
    );
    // `N.w()` gives `w` the namespace as its `this`, which a declared
    // `this` parameter or a context types as a container.
    for w in [
        "export function w(this: Partial<G>, k: \"g\"): void { const r: Partial<G> = this; r[k] = null; }",
        "export const w: (this: Partial<G>, k: \"g\") => void = function (k: \"g\"): void { const r: Partial<G> = this; r[k] = null; };",
    ] {
        refused(
            &format!(
                "type G = {{ g: string | null }};\nnamespace N {{\n  export let g: string | null = \"a\";\n  {w}\n  export function main(): string {{\n    if (g !== null) {{ N.w(\"g\"); return g; }}\n    return \"\";\n  }}\n}}\nN.main();\n"
            ),
            "TS2322",
        );
    }
    // A `this` out of any function, whose container has no parent.
    let source = program("let", "").replace("N.main();", "N.main();\nvoid this;");
    assert!(has(&submilli(&source), "TS2339"), "{source}");
    // A class's own `this` is no namespace.
    kept(&program(
        "let",
        "class K { h: number = 1; set(): void { this.h = 2; } } new K().set();",
    ));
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
        &format!("const held = [f];\nlet k: {} = 0;\n", members(200)),
    ));
    refused(
        &own(
            "console.log(k);",
            &format!("const held = [f];\nlet k: {} = 0;\n", members(300)),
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

// ---------------------------------------------------------------------
// O-194: a parameter with a default, read in a closure

/// A function whose closure `g` reads `p`, which has a default, around
/// the assignments `body`.
fn defaulted(body: &str) -> String {
    format!(
        "type Maybe = number | undefined;\ntype Sure = number | (1 & Col);\nclass W {{ x?: number; y = 1; z(): number {{ return 1; }} }}\ninterface O {{ a: number; b?: number; m(): number; q(): Maybe }}\nenum Col {{ Red, Blue }}\nfunction f(o: O, n: O | null, xs: number[], s: string, b: boolean, p: Maybe = 0): number {{\n  const g = (): number => p + 1;\n  {body}\n  return g();\n}}\nf;\n"
    )
}

#[test]
fn a_closures_read_of_a_defaulted_parameter_may_find_an_undefined_stored_later() {
    const POSSIBLY_UNDEFINED: &str = "TS18048";
    for body in [
        "p = undefined;",
        "p = o.b;",
        "p = n?.a;",
        "p = o.q();",
        "p = b ? 1 : undefined;",
        "p = b ? undefined : 1;",
        "p = o.b ?? undefined;",
        "p = (s.length, undefined);",
        "p = xs.at(0);",
        "p = s.codePointAt(0);",
        "p = void 0;",
        "p = new W().x;",
        "const m: Maybe = undefined; p = m;",
        "p = o.a && o.b;",
        // (A result with no written type.)
        "const r = () => o.b; p = r();",
        // (A pattern's value is not told.)
        "[p] = [undefined];",
        "[p = 1] = xs;",
        "for (p of [undefined]) { }",
        // One of the writes suffices.
        "p = 1; p = undefined; p = 2;",
        // (A type parameter's value may be `undefined`.)
        "const id = <T>(x: T): T => x; p = id(undefined);",
        // (Constants that name each other tell nothing.)
        "const k = (): Maybe => p; p = k();",
    ] {
        refused(&defaulted(body), POSSIBLY_UNDEFINED);
    }
    for body in [
        "",
        "p = 3; p += 2; p++; --p;",
        "p = o.a;",
        "p = o.m();",
        "p = o.b ?? 3;",
        "p = o.b || 3;",
        "p = o.b!;",
        "p = b ? 1 : (2);",
        "p = s.length;",
        "p = xs.length;",
        "p = Math.max(p, 2);",
        "p = Col.Red;",
        "const y: Sure = 1; p = y;",
        "const w: W = new W(); p = w.y; p = w.z();",
        "p = (o.m(), 1);",
        "const k = 5; p = k;",
        "const r = () => 1; p = r();",
        "p = xs.map((x) => x + 1).length;",
        "p = xs[0];",
        "p = o.a + 1;",
        "p ??= 1;",
    ] {
        kept(&defaulted(body));
    }
    // A function's, a class's and an enum's name is a value.
    for (stated, value) in [
        ("() => number", "k"),
        ("typeof W", "W"),
        ("typeof Col", "Col"),
    ] {
        let source = format!(
            "class W {{ y = 1; }}\nenum Col {{ Red }}\nfunction k(): number {{ return 1; }}\nfunction f(d: {stated}, p: ({stated}) | undefined = d): {stated} {{ const g = () => p; p = {value}; return g(); }}\nf;\n"
        );
        kept(&source);
    }
    // The closure's own test, a fallback, and a read of the function's own.
    let source = defaulted("p = undefined;");
    for read in ["(p ?? 7) + 1", "p === undefined ? 0 : p + 1"] {
        kept(&source.replace("=> p + 1;", &format!("=> {read};")));
    }
    kept(
        "function f(p: number | undefined = 0): number { const n = p + 1; p = undefined; return n; }\nf();\n",
    );
    // A parameter with no default has its declared type in both modes, and
    // one no code assigns keeps the default's.
    let source = "function f(p: number | undefined = 0): number { const g = (): number => p + 1; return g(); }\nf();\n";
    kept(source);
    let error = pin(&source.replace("number | undefined = 0", "number | undefined"));
    assert!(has(&error, POSSIBLY_UNDEFINED));
    // A nested closure, a method and an accessor read it as well.
    for reader in [
        "const g = (): number => { const h = (): number => p + 1; return h(); };",
        "function g(): number { return p + 1; }",
        "class K { static m(): number { return p + 1; } } const g = K.m;",
        "const w = { get v(): number { return p + 1; } }; const g = (): number => w.v;",
    ] {
        let source = defaulted("p = undefined;").replace("const g = (): number => p + 1;", reader);
        refused(&source, POSSIBLY_UNDEFINED);
    }
}

/// A closure that reads the parameter `p`, of the type `string |
/// undefined` with a default, which `body` assigns.
fn default_text(body: &str) -> String {
    format!(
        r#"interface O {{ a: string; b?: string; m(): string; q(): string | undefined; n: {{ b?: string }}; f?: () => string }}
type Fn = (x: number) => string;
type Mb = (x: number) => string | undefined;
type Maybe<T> = T | undefined;
interface Called {{ (x: number): string }}
interface CalledMb {{ (x: number): string | undefined }}
class W {{ static s: string = "a"; static mk(): string {{ return "a"; }} static nk(): string | undefined {{ return "a"; }} get gg(): string {{ return "a"; }} get hh(): string | undefined {{ return "a"; }} x?: string; y = "a"; }}
class B<T> {{ constructor(public v: T) {{}} get(): T {{ return this.v; }} }}
class BB extends B<string> {{}}
namespace N {{ export function mk(): string {{ return "a"; }} export function nk(): string | undefined {{ return "a"; }} export type S = string; export type M = string | undefined; export let t: string = "a"; }}
import mk = N.mk; import nk = N.nk; import S = N.S; import M = N.M;
function first<T>(d: T, xs: T[]): T {{ return d; }}
function id<T>(x: T): T {{ return x; }}
function made<T>(mk: () => T, d: T): T {{ return d; }}
function two<T>(x: T, h: (v: T, w: T) => T): T {{ return h(x, x); }}
function none<T>(): T {{ throw new Error(""); }}
function guard(x: unknown): x is string {{ return true; }}
function ens(x: unknown): asserts x is string {{}}
function f(o: O, q: string[], u: (string | undefined)[], b: boolean, fn: Fn, mb: Mb, w: W, bs: B<string>, bu: B<string | undefined>, m: Map<string, string>, c: string | undefined, r: Record<string, string>, ca: Called, cm: CalledMb, bb: BB, n: O | null, p: string | undefined = ""): string {{
  const g = (): string => p;
  {body}
  return g();
}}
f;
"#
    )
}

/// What a value's declarations tell of an assigned value (D-999): each
/// form's two sides.
#[test]
fn a_defaults_writes_are_read_by_the_types_the_program_writes() {
    const NOT_ASSIGNABLE: &str = "TS2322";
    for body in [
        // Results: the library's, a variable's, a signature's, a static's.
        "p = q.join(\",\");",
        "p = q.map((x) => x).join(\"\");",
        "p = [1, 2].map((x) => String(x)).join(\"\");",
        "p = o.a.trim().split(\",\").join(\"\");",
        "p = String(q);",
        "p = o.a.length.toString().trim().padStart(3);",
        "p = JSON.stringify(q);",
        "p = q.reduce((x, y) => x + y, \"\");",
        "const h = (): string => \"a\"; p = h();",
        "const h = function (): string { return \"a\"; }; p = h();",
        "p = fn(1);",
        "p = ca(1);",
        "p = W.mk();",
        "p = N.mk();",
        "p = mk();",
        "p = W.s;",
        "p = N.t;",
        "p = guard(o) ? \"a\" : \"b\";",
        // Members and elements, a pattern's and a loop's.
        "p = w.gg;",
        "p = w.y;",
        "const { a } = o; p = a;",
        "const { a: k } = o; p = k;",
        "const { b: k = \"a\" } = o; p = k;",
        "for (const x of q) { p = x; }",
        "for (p of q) { }",
        "for (p in o) { }",
        "p = r.a;",
        // Type parameters: a receiver's, an argument's, a written one.
        "p = bs.v;",
        "p = bs.get();",
        "p = id(\"a\");",
        "p = id<string>(\"a\");",
        // Names of imports and of namespaces.
        "const k: S = \"a\"; p = k;",
        "const k: N.S = \"a\"; p = k;",
        "const k: NonNullable<string | undefined> = \"a\"; p = k;",
        "const k: Readonly<string> = \"a\"; p = k;",
        // The parameter itself.
        "p = o.b ?? p;",
        "p = b ? p : \"x\";",
        // Tests around the value.
        "if (o.b !== undefined) p = o.b;",
        "if (o.b !== undefined) { p = o.b; }",
        "if (o.b) { p = o.b; }",
        "if (b && (o.n.b !== undefined)) { p = o.n.b; }",
        "if (typeof o.b === \"string\") { p = o.b; }",
        "if (typeof c !== \"undefined\") { q.push(\"a\"); p = c; }",
        "if (c && b) { q.push(\"a\"); p = c; }",
        "const d = o.b; if (d !== undefined) { for (const x of q) { p = d; } }",
        "p = o.b !== undefined ? o.b : \"a\";",
        "o.b && (p = o.b);",
        // A callback that takes the type parameter and writes no type of its own.
        "p = q.reduce((x, y) => { return x + y; }, \"\");",
        // An inferred result: an expression's, each `return`'s, a getter's.
        "const h = () => \"a\"; p = h();",
        "function k() { if (b) { return \"a\"; } for (const x of q) { return x; } if (q.length > 1) { try { return \"b\"; } catch { return \"c\"; } } switch (q.length) { case 1: { return \"d\"; } } throw new Error(\"\"); } p = k();",
        "function k() { const inner = (): string | undefined => { return c; }; function other() { return c; } inner(); other(); return \"a\"; } p = k();",
        "const w2 = { get v() { return \"a\"; } }; p = w2.v;",
        // A member of an object literal, by a name, a string and a pattern.
        "const l = { v: \"a\", \"w\": 1 }; p = l.v;",
        "const l = { v: \"a\" }; const { v } = l; p = v;",
        "const v = \"a\"; const l = { v }; p = l.v;",
        "const l = { m() { return \"a\"; } }; const t = l; p = typeof t.m;",
        // Elements: an array literal's, a tuple's, a set's, one by an index.
        "const xs = [\"a\", \"b\"]; for (const x of xs) { p = x; }",
        "const t: [string, string] = [\"a\", \"b\"]; p = t[1];",
        "const t: readonly [x: string, y: string] = [\"a\", \"b\"]; const [, y] = t; p = y;",
        "const s = new Set<string>(); const t: Set<string> = s; for (const x of t) { p = x; }",
        "const t: (readonly string[]) = q; p = t[0];",
        "const [e] = q; p = e;",
        // The rest of an object or an array is a value.
        "const { a, ...rest } = o; p = typeof rest;",
        // A chain of calls whose length is read.
        "p = String(q.map((x) => x).length);",
        "const n2: number | undefined = q.map((x) => x).length; p = String(n2);",
        // An assertion, an operator, a class's, a function's and an enum's name.
        "p = c as string;",
        "p = \"a\" as const;",
        "p = o.a + 1;",
        "p = typeof W;",
        // Tests: an early exit, the other branch, a negation, `||`.
        "if (c === undefined) { return \"\"; } p = c;",
        "if (c === undefined) return \"\"; q.push(\"a\"); p = c;",
        "if (!c) { throw new Error(\"\"); } p = c;",
        "for (const x of q) { if (c === undefined) { continue; } p = c; }",
        "for (const x of q) { if (c === undefined) break; p = c; }",
        "if (o.b === undefined) { return \"\"; } p = o.b;",
        "if (o.b === undefined) { } else { p = o.b; }",
        "p = o.b === undefined ? \"a\" : o.b;",
        "if (b || o.b === undefined) { } else { p = o.b; }",
        "if (c === undefined || b) { return \"\"; } p = c;",
        "o.b === undefined || (p = o.b);",
        "if (!(typeof c === \"undefined\")) { p = c; }",
    ] {
        kept(&default_text(body));
    }
    for body in [
        "p = q.find((x) => x === \"a\");",
        "p = q.pop();",
        "p = m.get(\"a\");",
        "p = q.reduce<string | undefined>((x, y) => x, \"\");",
        "const h = (): string | undefined => \"a\"; p = h();",
        "p = mb(1);",
        "p = cm(1);",
        "p = W.nk();",
        "p = N.nk();",
        "p = nk();",
        "p = o.q();",
        "p = o.f?.();",
        "p = w.hh;",
        "p = w.x;",
        "const { b: k } = o; p = k;",
        "const { b: k = c } = o; p = k;",
        "for (const x of u) { p = x; }",
        "for (p of u) { }",
        "p = bu.v;",
        "p = bu.get();",
        "p = id(c);",
        "p = id<string | undefined>(\"a\");",
        // (What a callback's result or an array's elements give a type
        // parameter too, and one nothing gives.)
        "p = first<string | undefined>(\"a\", u);",
        "p = made(() => c, \"a\");",
        "p = none();",
        "const k: M = c; p = k;",
        "const k: N.M = c; p = k;",
        "const k: Maybe<string> = c; p = k;",
        "const k: Readonly<string | undefined> = c; p = k;",
        "p = o.b ?? c;",
        "p = b ? c : \"x\";",
        "p = p; p = undefined;",
        // Tests that do not tell, or may no longer.
        "if (o.b !== undefined) { o.m(); p = o.b; }",
        "if (o.b !== undefined && o.m()) { p = o.b; }",
        "if (o.n.b !== undefined) { p = o.b; }",
        "if (o.b !== null) { p = o.b; }",
        "if (o.b === undefined) { p = o.b; }",
        "if (typeof c === \"undefined\") { p = c; }",
        "if (typeof o.b !== \"string\") { p = o.b; }",
        "if (w.hh !== undefined) { p = w.hh; }",
        "if (o.b !== undefined) { } else { p = o.b; }",
        "p = o.b !== undefined ? \"a\" : o.b;",
        "let d = c; if (d !== undefined) { d = c; p = d; }",
        "for (const x of q) { if (o.b !== undefined) { for (const y of q) { p = o.b; } o.b = c; } }",
        // A callback whose own types give the type parameter more.
        "p = q.reduce((x, y): string | undefined => c, \"\");",
        "p = q.reduce(function (x, y): string | undefined { return c; }, \"\");",
        "p = two(\"a\", (x, y: string | undefined) => y ?? x);",
        "p = two(\"a\", (x, y: string | undefined): string | undefined => y);",
        // An inferred result one way of which gives none.
        "const h = () => c; p = h();",
        "function k() { if (b) { return c; } return \"a\"; } p = k();",
        "function k() { try { return c; } catch { } return \"a\"; } p = k();",
        "function k() { switch (q.length) { case 1: return c; default: return \"b\"; } } p = k();",
        "function k() { if (b) { return; } return \"a\"; } p = k();",
        "const w2 = { get v() { return c; } }; p = w2.v;",
        "const l = { v: c }; p = l.v;",
        "const l = { v: c }; const { v } = l; p = v;",
        "const v = c; const l = { v }; p = l.v;",
        "const l = { v: 1, ...o }; p = l.b;",
        "const xs = [\"a\", c]; for (const x of xs) { p = x; }",
        "const xs = [...u]; for (const x of xs) { p = x; }",
        "const t: [string, string | undefined] = [\"a\", \"b\"]; p = t[1];",
        "const t: [string, (string | undefined)?] = [\"a\"]; p = t[1];",
        "const t: Set<string | undefined> = new Set<string | undefined>(); for (const x of t) { p = x; }",
        "p = u[0];",
        "const [e] = u; p = e;",
        "p = q.at(0);",
        "p = q.map((x) => x).at(0);",
        "p = c as string | undefined;",
        "p = n?.a.trim();",
        // Tests that tell another value, or that a write may undo.
        "if (c === undefined) { q.push(\"a\"); } p = c;",
        "if (c === undefined) { return \"\"; } else { q.push(\"a\"); } p = u[0];",
        "if (c !== undefined) { return \"\"; } p = c;",
        "if (c) { return \"\"; } p = c;",
        "if (c === undefined && b) { return \"\"; } p = c;",
        "if (o.b === undefined) { return \"\"; } o.b = c; p = o.b;",
        "if (o.b === undefined || o.m()) { } else { p = o.b; }",
        "if (!(c === undefined)) { } else { p = c; }",
        "if (typeof c > \"a\") { p = c; }",
        "p = c || o.b;",
    ] {
        refused(&default_text(body), NOT_ASSIGNABLE);
    }
}

/// What the annotations state of a value whose declarations alone do not
/// tell (I-881): each form's two sides.
#[test]
fn a_defaults_writes_are_read_by_the_types_the_annotations_state() {
    let program = |body: &str| {
        format!(
            r#"type M = number | undefined;
type Maybe<T> = {{ v: T; w: T | undefined }};
interface Base {{ v: number; w?: number; m(): number; q(): M; }}
interface Sub extends Base {{ s: string; }}
class Box<T> {{ constructor(public v: T) {{}} get(): T {{ return this.v; }} may(): T | undefined {{ return this.v; }} }}
class Kid extends Box<number> {{ again(): number {{ return this.v; }} }}
class Kid2 extends Box<M> {{}}
class Plain {{ v = 1; w: M = 1; x = Math.max(1, 2); get g(): number {{ return 1; }} get h(): M {{ return 1; }} static of<T>(x: T) {{ return new Box2(x); }} static plain() {{ return new Plain(); }} }}
class Box2<T> {{ constructor(public v: T) {{}} static of<T>(x: T) {{ return new Box2(x); }} get(): T {{ return this.v; }} }}
class Kids extends Plain {{ f(p: M = 0): number {{ const g = (): number => p; p = this.v; return g(); }} }}
class Kids2 extends Plain {{ static sv: number = 1; a = (): number => this.v; }}
type S = {{ kind: "a"; v: number }} | {{ kind: "b"; v: number; w: M }} | {{ kind: "c"; u: string }};
type R = {{ a: number }} | {{ a: M }};
function apply<A, B>(x: A, h: (x: A) => B): B {{ return h(x); }}
function lib<T>(x: T, y: T[]): T {{ return x; }}
function f(b: Sub, k: Kid, k2: Kid2, s: S, r: R, m: Map<string, number>, mu: Map<string, M>, xs: number[], us: M[], u: M, n: Base | null, x2: Maybe<number>, p: M = 0): number {{
  const g = (): number => p;
  {body}
  return g();
}}
f; Kids; Kids2;
"#
        )
    };
    let mut wrong = Vec::new();
    for body in [
        // An inherited member, and one of an instance.
        "p = b.v;",
        "p = b.m();",
        "p = k.v;",
        "p = k.get();",
        "const c = new Box(1); p = c.v;",
        "const c = new Box<number>(1); p = c.get();",
        "const c = new Kid(1); p = c.again();",
        "p = new Plain().v;",
        "p = new Plain().g;",
        "p = Plain.plain().v;",
        "p = new Map<string, number>([[\"a\", 1]]).size;",
        // A union's.
        "if (s.kind !== \"c\") { p = s.v; }",
        "if (s.kind === \"a\") { p = s.v; }",
        "if (n !== null) { p = n.v; }",
        "p = n!.v;",
        "p = (xs.length > 1 ? b : k).v;",
        // A nested literal's.
        "const l = { n: { v: 1 } }; p = l.n.v;",
        "const l = { n: { b } }; const c = { l: { b: new Box(1) } }; p = c.l.b.v; l;",
        "const l = { n: { v: 1 } } as const; p = l.n.v;",
        "const l = { \"n\": { \"v\": 1 } }; p = l[\"n\"][\"v\"];",
        // Entries, a tuple's place.
        "for (const [, x] of m) { p = x; }",
        "const [x] = [...xs, 1] as [number, M]; p = x;",
        // A callback's result and parameter.
        "p = xs.map((x) => x + 1)[0];",
        "p = xs.map((x) => x)[0];",
        "p = xs.map((x) => x > 1 ? 1 : b.v)[0];",
        "p = apply(1, (x) => x);",
        "p = apply(\"a\", (x) => { return b.v; });",
        "xs.forEach((x) => { p = x; });",
        "xs.forEach((x, i) => { p = i; });",
        "xs.forEach(function (x) { p = x; });",
        "const h: (x: number) => void = (x) => { p = x; }; h(1);",
        "p = lib(1, xs);",
        // A computed type, and a generic alias's.
        "const v: Maybe<number>[\"v\"] = 1; p = v;",
        "p = x2.v;",
        "const v: Pick<Sub, \"v\"> = b; p = v.v;",
        "const v = b; p = v.v;",
        "let v = b.v; v = 2; p = v;",
        "const v = b.v ?? u; p = v;",
        "const v = u ?? b.v; p = v;",
        "const v = u || b.v; p = v;",
        "p = Math.max(b.v, 1);",
    ] {
        let source = program(body);
        let (ours, pinned) = (submilli(&source).diagnostics, pin(&source).diagnostics);
        if !ours.is_empty() || !pinned.is_empty() {
            wrong.push((body, ours, pinned));
        }
    }
    for body in [
        "p = b.w;",
        "p = b.q();",
        "p = k.may();",
        "p = k2.v;",
        "p = k2.get();",
        "const c = new Box(u); p = c.v;",
        "const c = new Box<M>(1); p = c.get();",
        "p = new Plain().w;",
        "p = new Plain().h;",
        "if (s.kind === \"b\") { p = s.w; }",
        "p = r.a;",
        "const l = { n: { v: u } }; p = l.n.v;",
        "const l = { n: { ...b } }; p = l.n.w;",
        "const l: { n: { v: M } } = { n: { v: 1 } }; p = l.n.v;",
        "for (const [, x] of mu) { p = x; }",
        "p = xs.map((x) => u)[0];",
        "p = xs.map((x): M => x)[0];",
        "p = us.map((x) => x)[0];",
        "p = xs.map((x) => { if (x > 1) { return u; } return 1; })[0];",
        "p = apply(u, (x) => x);",
        "p = apply(1, (x) => u);",
        "us.forEach((x) => { p = x; });",
        "const h: (x: M) => void = (x) => { p = x; }; h(1);",
        "p = Box2.of(u).get();",
        // (Its inference would ask for the body: an over-refusal.)
        "p = Box2.of(1).get();",
        "p = lib(1, us);",
        "p = lib<M>(1, xs);",
        "p = m.get(\"a\");",
        "const v: Maybe<number>[\"w\"] = u; p = v;",
        "p = x2.w;",
        "const v: Partial<Sub> = b; p = v.v;",
        "let v; v = u; p = v;",
        "const v: typeof u = u; p = v;",
        "p = b.w ?? u;",
        "p = b.v || u;",
        "p = b?.w;",
    ] {
        let source = program(body);
        let (ours, pinned) = (submilli(&source), pin(&source).diagnostics);
        if !has(&ours, "TS2322") || !pinned.is_empty() {
            wrong.push((body, ours.diagnostics, pinned));
        }
    }
    // An iterator of the library's, which TypeScript iterates by its own.
    for (body, defined) in [
        ("for (const [, x] of m.entries()) { p = x; }", true),
        ("for (const x of m.values()) { p = x; }", true),
        ("for (p of m.values()) { }", true),
        ("for (const [i, x] of xs.entries()) { p = x + i; }", true),
        ("for (const [i] of us.entries()) { p = i; }", true),
        ("for (const x of mu.values()) { p = x; }", false),
        ("for (p of mu.values()) { }", false),
        ("for (const [, x] of us.entries()) { p = x; }", false),
    ] {
        let ours = submilli(&program(body));
        if has(&ours, "TS2322") == defined || defined && !ours.diagnostics.is_empty() {
            wrong.push((body, ours.diagnostics, Vec::new()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The type arguments a call is stated with are those its arguments tell:
/// one that no argument tells of, or that another callback's result tells
/// too, TypeScript infers from more.
#[test]
fn a_stated_calls_type_arguments_are_told_by_its_arguments() {
    let program = |body: &str| {
        format!(
            r#"type M = number | undefined;
function last<T>(x: T, y: () => T, h: (v: T) => void): void {{ h(y()); }}
function first<T extends M = number>(h: (v: T) => void, y: () => T): void {{ h(y()); }}
function both<T>(x: T, h: (v: T, w: T) => void): void {{ h(x, x); }}
function dflt<T = number>(x?: T): T {{ return x as T; }}
function part<A, B = number>(a: A, b?: B): B {{ return b as B; }}
function known<A, B = number>(a: A, b?: B): A {{ return a; }}
function to<A, B>(x: A, h: (x: A) => B): B {{ return h(x); }}
class Cb<T> {{ constructor(x: T, y: () => T, h: (v: T) => void) {{ h(y()); }} }}
class Bx<T = number> {{ v: T | undefined = undefined; get(): T {{ return this.v as T; }} of<U = number>(x?: U): U {{ return x as U; }} }}
function made<T = number>(): Bx<T> {{ return new Bx<T>(); }}
function un<T>(b: Bx<T>): T {{ return b.get(); }}
function f(u: M, n: number, p: M = 0): number {{
  const g = (): number => p;
  {body}
  return g();
}}
f;
"#
        )
    };
    let mut wrong = Vec::new();
    for (body, defined) in [
        ("last(1, () => u, (v) => {{ p = v; }});", false),
        ("last(1, () => n, (v) => {{ p = v; }});", false),
        ("first((v) => {{ p = v; }}, () => u);", false),
        ("new Cb(1, () => u, (v) => {{ p = v; }});", false),
        ("both(1, (v, w: M) => {{ p = v; }});", false),
        ("both(1, (v, w) => {{ p = v; }});", true),
        ("p = dflt();", false),
        ("p = dflt(n);", true),
        ("p = dflt<number>();", true),
        ("p = part(1);", false),
        ("p = part(1, n);", true),
        ("p = known(1);", true),
        ("p = un(made());", false),
        ("p = un(made<number>());", true),
        ("p = new Bx<number>().of();", false),
        ("p = new Bx<number>().of(n);", true),
        ("p = to(1, (v) => v);", true),
    ] {
        let source = program(&body.replace("{{", "{").replace("}}", "}"));
        let (ours, pinned) = (submilli(&source), pin(&source).diagnostics);
        if !pinned.is_empty()
            || has(&ours, "TS2322") == defined
            || defined && !ours.diagnostics.is_empty()
        {
            wrong.push((body, ours.diagnostics, pinned));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A type computed from members that no annotation types states nothing:
/// the member's own type may ask for the read, which TypeScript does not
/// call circular.
#[test]
fn a_type_that_asks_for_an_unwritten_member_states_nothing() {
    for (types, write) in [
        (
            "function pick<T>(o: { x: T }): T { return o.x; }\nclass C { x = f(null!); }",
            "p = pick(c);",
        ),
        ("class C { x = f(null!); }", "const v: C[\"x\"] = 1; p = v;"),
        (
            "class C { x = f(null!); y: number = 1; }",
            "const v: Pick<C, \"x\" | \"y\"> = c; p = v.y;",
        ),
        (
            "type Num<T> = { [K in keyof T]: T[K] extends number ? number : 0 };\nclass C { x = f(null!); y: number = 1; }",
            "const v: Num<C> = { x: 1, y: 1 }; p = v.y;",
        ),
        (
            "class Hold<T> { constructor(public t: T) { } first(): T[keyof T] { throw new Error(\"\"); } }\nclass C { x = f(null!); }",
            "p = new Hold<C>(c).first();",
        ),
        (
            "class Hold<T> { constructor(public t: T, public k: T[keyof T]) { } }\nclass C { x = f(null!); }",
            "p = new Hold<C>(c, 1).k;",
        ),
        (
            "function id<T>(x: T): T { return x; }\nclass C { x = f(null!); y: number = 1; }",
            "p = id(c).y;",
        ),
        (
            "class C { m() { return f(null!); } y: number = 1; }\nfunction id<T extends { y: number }>(x: T): T { return x; }",
            "p = id(c).y;",
        ),
        (
            "class C { x = f(null!); y: number = 1; }\nconst none: { y: number } = { y: 2 };",
            "p = (c || none).y;",
        ),
        (
            "class C { y: number = 1; }\nfunction make() { return f(null!); }\nfunction call<T>(h: () => T): T { return h(); }",
            "p = call(make);",
        ),
    ] {
        let source = format!(
            "{types}\nfunction f(c: C, p: number | undefined = 0) {{\n  const g = () => p;\n  {write}\n  return g();\n}}\nf(new C({}));\nexport {{}};\n",
            ""
        );
        let (ours, pinned) = (submilli(&source).diagnostics, pin(&source).diagnostics);
        assert!(pinned.is_empty(), "{source}: {pinned:#?}");
        // (An over-refusal at most: the read may be `undefined`.)
        assert!(
            ours.iter().all(|error| error.contains("TS2322")),
            "{source}: {ours:#?}"
        );
    }
    // The same forms of written members tell.
    for (types, write) in [
        (
            "function pick<T>(o: { x: T }): T { return o.x; }",
            "p = pick(c);",
        ),
        ("", "const v: C[\"x\"] = 1; p = v;"),
        ("", "const v: Pick<C, \"x\"> = c; p = v.x;"),
        ("function id<T>(x: T): T { return x; }", "p = id(c).x;"),
        ("", "p = (c || c).x;"),
        (
            "function call<T>(h: () => T): T { return h(); }\nfunction one(): number { return 1; }",
            "p = call(one);",
        ),
        (
            "class Hold<T> { constructor(public t: T) { } get(): T { return this.t; } }",
            "p = new Hold<C>(c).get().x;",
        ),
    ] {
        let source = format!(
            "{types}\nclass Base {{ static s = 1; b: string[] = []; }}\nclass C extends Base {{ x: number = 1; [\"q\"] = 1; constructor(readonly r: number = 1) {{ super(); }} get z(): number {{ return 1; }} set z(v: number) {{ }} m(a: number, b = 1): Map<string, C> {{ throw new Error(\"\"); }} }}\nfunction f(c: C, p: number | undefined = 0): number {{\n  const g = (): number => p;\n  {write}\n  return g();\n}}\nf(new C());\nexport {{}};\n"
        );
        let (ours, pinned) = (submilli(&source).diagnostics, pin(&source).diagnostics);
        assert!(pinned.is_empty(), "{source}: {pinned:#?}");
        assert!(ours.is_empty(), "{source}: {ours:#?}");
    }
}

/// The checker resolves every member of a class or an interface with one of
/// them, and an inference asks for a body: where one of these asks for the
/// very read, nothing is stated, and no valid program is called circular,
/// whichever is asked first.
#[test]
fn a_type_whose_shape_asks_for_an_expression_states_nothing() {
    let program = |types: &str, value: &str, first: bool| {
        let (before, after) = if first {
            ("const early = size();\n", "")
        } else {
            ("", "const late = size();\n")
        };
        format!(
            "{before}{types}\nfunction measure(limit: number | undefined = 1) {{\n  const get = () => limit;\n  limit = {value};\n  return get;\n}}\nfunction size() {{ return measure()(); }}\n{after}export {{}};\n"
        )
    };
    for (types, value) in [
        // An index signature, its own, inherited, and of a class.
        (
            "interface Row { [k: string]: ReturnType<typeof size>; w: number }\nfunction row(): Row { return { w: 1 }; }",
            "row().w",
        ),
        (
            "interface Base { [k: string]: ReturnType<typeof size> }\ninterface Row extends Base { w: number }\nfunction row(): Row { return { w: 1 }; }",
            "row().w",
        ),
        (
            "class Row { [k: string]: ReturnType<typeof size>; w: number = 1; }",
            "new Row().w",
        ),
        // A member named by a constant.
        (
            "interface Row { [key]: number; w: number }\nconst key = size() === 1 ? \"a\" : \"a\";\nfunction row(): Row { return { a: 1, w: 1 }; }",
            "row().w",
        ),
        (
            "interface Base { [key]: number; w: number }\ninterface Row extends Base { }\nconst key = size() === 1 ? \"a\" : \"a\";\nfunction row(): Row { return { a: 1, w: 1 }; }",
            "row().w",
        ),
        (
            "const key = size() === 1 ? \"a\" : \"a\";\nclass Row { [key]: number = 1; w: number = 2; }",
            "new Row().w",
        ),
        // One of the program's own `Symbol`, which is not the library's.
        (
            "const Symbol = { k: \"z\", q: size() } as const;\nclass Row { [Symbol.k]: number = 1; w: number = 2; }",
            "new Row().w",
        ),
        (
            "const Symbol = { k: \"z\", q: size() } as const;\ninterface Row { [Symbol.k]: number; w: number }\nfunction row(): Row { return { z: 1, w: 1 }; }",
            "row().w",
        ),
        // A function with a member that a computed key assigns.
        (
            "const K = { k: \"z\", q: size() } as const;\nfunction give<T, U>(x: T, y: (x: T) => U): U { return y(x); }\nfunction h(x: number): number { return x; }\nh[K.k] = 2;",
            "give(1, h)",
        ),
        (
            "const K = { k: \"z\", q: size() } as const;\nfunction give<T, U>(x: T, y: (x: T) => U): U { return y(x); }\nconst h = (x: number): number => x;\nh[K.k] = 2;",
            "give(1, h)",
        ),
        // An interface merged with the class, and one with another.
        (
            "class Row { w: number = 1; }\ninterface Row extends Base<typeof value> { }\ninterface Base<T> { t?: T }\nconst value = size();",
            "new Row().w",
        ),
        (
            "interface Row { w: number }\ninterface Row { [key]: number }\nconst key = size() === 1 ? \"a\" : \"a\";\nfunction row(): Row { return { a: 1, w: 1 }; }",
            "row().w",
        ),
        // An enum's computed value.
        ("enum E { A = size() ?? 1, B = 2 }", "E.B"),
        (
            "enum E { A = size() ?? 1, B = 2 }\nfunction one(): E { return E.B; }",
            "one()",
        ),
        // The class of a namespace.
        (
            "function base() { size(); return class { q = 1; }; }\nnamespace N { export class Row extends base() { w: number = 1; } }",
            "new N.Row().w",
        ),
        // A generic function, arrow and method of no written result.
        (
            "function wrap<T>(v: T) { return { v, at: size() }; }",
            "wrap(2).v",
        ),
        (
            "const wrap = <T,>(v: T) => ({ v, at: size() });",
            "wrap(1).v",
        ),
        (
            "class M { wrap<T>(v: T) { return { v, at: size() }; } }",
            "new M().wrap(1).v",
        ),
        (
            "function each<T>(v: T, h: (v: T) => void) { h(v); return size(); }",
            "[1].map((q) => { each(q, (w) => { limit = w; }); return q; }).length",
        ),
    ] {
        for first in [true, false] {
            let source = program(types, value, first);
            let ours = submilli(&source).diagnostics;
            let pinned = pin(&source).diagnostics;
            // (An over-refusal at most, or a construct the profile defers.)
            let wrong: Vec<&String> = ours
                .iter()
                .filter(|error| {
                    !pinned.contains(error) && !error.contains("TS2322") && error.contains("TS")
                })
                .collect();
            assert!(wrong.is_empty(), "{source}: {wrong:#?}");
        }
    }
    // The same shapes, written, tell.
    for (types, value) in [
        (
            "interface Base { [k: string]: number }\ninterface Row extends Base { w: number }\ninterface Row { [\"q\"]: number }\nfunction row(): Row { return { w: 1, q: 2 }; }",
            "row().w",
        ),
        ("enum E { A = 1, B = -A, C = (1 << 2) | A }", "E.B"),
        // (A key of the library's `Symbol`.)
        (
            "class Row { [Symbol.iterator](): Iterator<number> { return [1][Symbol.iterator](); } w: number = 1; }",
            "new Row().w",
        ),
        (
            "namespace N { export class Base { } export class Row extends Base { w: number = 1; } }",
            "new N.Row().w",
        ),
        (
            "function wrap<T>(v: T): { v: T } { return { v }; }",
            "wrap(2).v",
        ),
    ] {
        let source = program(types, value, false).replace(
            "function size() { return measure()(); }",
            "function size(): number { return 1; }",
        );
        let source = source.replace(
            "const get = () => limit;",
            "const get = (): number => limit;",
        );
        let (ours, pinned) = (submilli(&source).diagnostics, pin(&source).diagnostics);
        assert!(pinned.is_empty(), "{source}: {pinned:#?}");
        assert!(ours.is_empty(), "{source}: {ours:#?}");
    }
}

/// A method that writes the type of its `this` reads a member of that type,
/// and a key of an index signature may be missing: neither is stated.
#[test]
fn a_written_this_and_a_key_of_an_index_signature_state_nothing() {
    let written =
        "class Z { y = 1; m(this: { y: number | undefined }) { p = this.y; } n() { p = this.y; } }";
    let source = |call: &str| {
        format!(
            "function f(p: number | undefined = 0): () => number {{\n  {}\n  const g = (): number => p;\n  p = 2;\n  {call}\n  return g;\n}}\nf;\nexport {{}};\n",
            written
        )
    };
    let ours = submilli(&source("new Z();"));
    assert!(has(&ours, "TS2322"), "{:#?}", ours.diagnostics);
    let own = source("new Z();").replace("m(this: { y: number | undefined }) { p = this.y; } ", "");
    assert_eq!(submilli(&own).diagnostics, Vec::<String>::new(), "{own}");
    for value in ["a.x", "a[\"x\"]", "a[k]", "o.a.x"] {
        let source = format!(
            "function f(k: string, p: number | undefined = 1): number {{ interface A {{ [k: string]: number }} const a: A = {{}}; const o: {{ a: A }} = {{ a }}; const h = () => p; p = {value}; return (h() ?? 1) + o.a.y!; }}\nf;\nexport {{}};\n"
        );
        let ours = submilli(&source).diagnostics;
        assert!(
            ours.iter().all(|error| !error.contains("STC0041")),
            "{source}: {ours:#?}"
        );
    }
}

/// The other forms of a value the annotations state, and what they state
/// nothing of (I-881).
#[test]
fn a_defaults_writes_are_read_by_every_form_that_states_a_type() {
    const TYPES: &str = r#"type M = number | undefined;
class Num { v: number = 1; w: M = undefined; ["c"]: number = 1; static s: number = 1; static t: M = undefined; }
class Both { get v(): number { return 1; } set v(x: number) { } set only(x: number) { } }
class Pair<A, B> { constructor(public a: A, public b: B) { } }
class C { v: M = undefined; }
class CbNew { constructor(h: (x: number) => void) { h(1); } }
enum En { A, B }
interface X { [i: number]: number; w: M }
interface Opt { o?: number; v: number }
type Aa = { k: "a"; a: number };
type Vv = { k: "v"; v: number };
interface A1 { m(): number }
interface B1 { m(): M }
type Flip<T> = [T] extends [number] ? undefined : number;
type Nested = { a: { b: number }; t: [number, M] };
type Deep = { v: number } | { v: number; w1: 1 };
function apply<A, B>(x: A, h: (x: A) => B): B { return h(x); }
function id<T>(x: T): T { return x; }
function two<T>(x: T, h: (v: T) => T): T { return h(x); }
function flip<T>(x: T): Flip<T> { throw new Error(""); }
function flipped<T>(x: T) { const r: Flip<T> = flip(x); return r; }
function pad(n: number, by = 2): number { return n + by; }
function opt(a: number, b?: number): Num { return new Num(); }
function rest(...a: number[]): Num { return new Num(); }
function take(a: number, b: number, h: (x: M) => void): void { h(undefined); }
function mk(x: number): Num { return new Num(); }
function cb(h: (x: number, y?: number) => void): void { h(1); }
function fa(): number { return 1; }
function fb(): M { return undefined; }
"#;
    let program = |more: &str, body: &str| {
        format!(
            r#"{TYPES}{more}
function f(b: Num, c: Both, u: M, n: number, s: string, xs: number[], us: M[], t: [number, number], y: Aa | Vv, z: A1 | B1, x: X, o: Opt, ne: Nested, de: Deep, on: boolean, p: M = 0): number {{
  const g = (): number => p;
  {body}
  return g();
}}
f;
export {{}};
"#
        )
    };
    let mut wrong = Vec::new();
    for body in [
        "p = (b satisfies Num).v;",
        "p = (<Num>b).v;",
        "p = (b as Num).v;",
        "p = apply(\"a\", (q) => -n);",
        "p = apply(1, (q) => q * 2);",
        "p = apply(b, (q) => q.v);",
        "p = apply(1, (q) => q && b.v);",
        "p = apply(1, function (q) { return q; });",
        "const w = apply(1, (q) => q > 1); if (w) { p = 1; } p = `${w}`.length;",
        "p = two(1, (q) => q + 1);",
        "p = id(b)[\"v\"];",
        "p = id(t)[1];",
        "p = id(b).c;",
        "p = id(c).v;",
        "p = apply(En.A, (q) => q);",
        "p = apply(1, (q) => Num.s);",
        "p = id(o).v;",
        "const { v: q } = id(b); p = q;",
        "const { \"v\": q } = id(b); p = q;",
        "const { a: { b: q }, t: [r] } = ne; p = q; p = r;",
        "const l = { r: { m() { return 1; } } }; p = l.r.m();",
        "const l = { r: { n } }; p = l.r.n;",
        "const l = { r: { v: -1 } }; p = l.r.v;",
        "p = pad(1);",
        "p = opt(1).v;",
        "p = opt(1, 2).v;",
        "p = rest(1, 2, 3).v;",
        "p = rest().v;",
        "new CbNew((q) => { p = q; });",
        "xs.forEach(((q) => { p = q; }));",
        "p = new Pair(1, u).a;",
        "for (const q of id(\"ab\")) { p = q.length; }",
        "for (const k in b) { p = id(k).length; }",
        // Each member of a union that is called, or read.
        "const h = on ? (() => 1) : (() => 2); p = h();",
        "const h = on ? fa : (() => 2); p = h();",
        "p = de.v;",
        "if (y.k === \"v\") { p = y.v; }",
        "try { p = 1; } catch (e) { if (e instanceof Error) { p = 2; } } if (y.k === \"v\") { p = y.v; }",
    ] {
        let source = program("", body);
        let (ours, pinned) = (submilli(&source).diagnostics, pin(&source).diagnostics);
        if !ours.is_empty() || !pinned.is_empty() {
            wrong.push((body, ours, pinned));
        }
    }
    for (more, body) in [
        ("", "p = id(b).w;"),
        ("", "p = id(c).only;"),
        ("", "p = apply(1, (q) => Num.t);"),
        ("", "p = id(o).o;"),
        ("", "const { w: q } = id(b); p = q;"),
        ("", "const { t: [, q] } = ne; p = q;"),
        ("", "const { v: q = u } = { v: u }; p = q;"),
        ("", "const l = { r: { u } }; p = l.r.u;"),
        ("", "const l = { r: { m() { return u; } } }; p = l.r.m();"),
        ("", "p = apply(b, (q) => q.w);"),
        ("", "p = apply(1, (q) => q > 0 ? u : q);"),
        ("", "p = new Pair(1, u).b;"),
        ("", "cb((q, r) => { p = r; });"),
        ("", "let q = null; p = q ?? u;"),
        // A callback that gives an outer one's parameter, and a call of the
        // generic function itself.
        ("", "p = apply(u, (q) => apply(1, (r) => q));"),
        (
            "class Two<A extends M, B extends M> { constructor(public a: A, public b: B) { } m(p: M = 0): number { const g = (): number => p; p = new Two(1, this.a).b; return g(); } }",
            "",
        ),
        (
            "function pick<T extends M, U>(a: T, b: U, n: number, p: M = 0): U { const g = (): number => p; if (n > 0) { p = pick(1, a, 0); } g(); return b; }",
            "",
        ),
        // One member of a union gives an `undefined`.
        (
            "",
            "const h = xs.length > 1 ? (() => 1) : (() => u); p = h();",
        ),
        ("", "const h = on ? fa : fb; p = h();"),
        ("", "p = z.m();"),
        // A key that names a member beside the index signature.
        ("", "const key = \"w\"; p = x[key];"),
        ("", "p = x[\"w\" as \"w\"];"),
        // A spread moves the callback's place.
        ("", "take(...t, (q) => { p = q; });"),
        // A test may tell a class the union does not name.
        ("", "if (y instanceof C) { p = y.v; }"),
        (
            "function isC(q: unknown): q is C { return q instanceof C; }",
            "if (isC(y)) { p = y.v; }",
        ),
        // A conditional type of what a test left of the argument.
        ("", "if (u !== undefined) { p = flip(u); }"),
        ("", "if (u !== undefined) { p = flipped(u); }"),
        // A write that names no member.
        (
            "",
            "const l = { v: p }; Object.assign(l, { v: undefined }); p = l.v;",
        ),
    ] {
        let source = program(more, body);
        let (ours, pinned) = (submilli(&source), pin(&source).diagnostics);
        if !has(&ours, "TS2322") || !pinned.is_empty() {
            wrong.push((body, ours.diagnostics, pinned));
        }
    }
    // What asks for the read's own type states nothing: no circularity.
    for (more, body) in [
        ("", "type Q = typeof p; const q: Q = 1; p = q;"),
        (
            "type T = ReturnType<typeof gt>; function gt(): number { return 1; } function k1(): T { return 1; }",
            "p = k1();",
        ),
        ("", "const get = () => p; p = ((h) => 1)(get());"),
        (
            "",
            "const get = () => p; const h = p === 3 ? fa : get; p = h();",
        ),
        ("", "p = ((h) => { return 1; })(() => p);"),
    ] {
        let source = program(more, body);
        let (ours, pinned) = (submilli(&source), pin(&source).diagnostics);
        if ours.diagnostics.iter().any(|code| !code.contains("TS2322")) || !pinned.is_empty() {
            wrong.push((body, ours.diagnostics, pinned));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A callee as long as a question reads, and one past it: the first is
/// followed, the second keeps the row's answer.
#[test]
fn a_defaults_writes_are_read_as_deep_as_a_question_goes() {
    let nested = |deep: usize| {
        let value = (0..deep).fold("\"a\"".to_string(), |value, _| format!("id({value})"));
        format!(
            "type M = number | undefined;\nfunction id<T>(x: T): T {{ return x; }}\nfunction f(p: M = 0): number {{\n  const g = (): number => p;\n  p = {value}.length;\n  return g();\n}}\nf;\n"
        )
    };
    let members = |many: usize| {
        let union: Vec<String> = (0..many)
            .map(|at| format!("{{ k: {at}; v: number }}"))
            .collect();
        format!(
            "type M = number | undefined;\ntype U = {};\nfunction f(y: U, p: M = 0): number {{\n  const g = (): number => p;\n  p = y.v;\n  return g();\n}}\nf;\n",
            union.join(" | ")
        )
    };
    for (followed, past) in [(nested(20), nested(30)), (members(32), members(33))] {
        let kept = submilli(&followed).diagnostics;
        assert!(kept.is_empty(), "{followed}\n{kept:?}");
        assert!(has(&submilli(&past), "TS2322"), "{past}");
    }
}

/// What another variable, typed by the parameter's value or by a test's,
/// may hold later is no value of the parameter's.
#[test]
fn a_defaults_writes_through_what_its_value_types_may_give_an_undefined() {
    const NOT_ASSIGNABLE: &str = "TS2322";
    // (After the call `p` has its declared type at the reads of `body`.)
    let held = |body: &str| {
        format!(
            "type M = number | undefined;\nfunction id<T>(x: T): T {{ return x; }}\nfunction f(u: M, p: M = 0): number {{\n  const g = (): number => {{ const r: number = p; p = 1; return r; }};\n  g();\n  {body}\n  return g();\n}}\nf(undefined);\n"
        )
    };
    for body in [
        "let x = p; x = undefined; p = x;",
        "const o = { v: p }; o.v = undefined; p = o.v;",
        "const o = { p }; o.p = undefined; p = o.p;",
        "const o = { v: p }; o.v = undefined; const { v } = o; p = v;",
        "const o = { v: 1, get w() { return p; } }; p = o.w;",
        "const o = { m() { return p; } }; p = o.m();",
        "class A { m() { return p; } } class B extends A { override m() { return undefined; } } const a: A = new B(); p = a.m();",
        "const xs = [p]; xs.push(undefined); for (const x of xs) { p = x; }",
        "const xs = [p]; xs[0] = undefined; p = xs[0];",
        "const o = { v: p }; const w: { v: M } = o; w.v = undefined; p = o.v;",
        "const o = { v: p }; const k: string = \"v\"; const w: Record<string, M> = o; w[k] = undefined; p = o.v;",
        "let o = { v: p }; o = { v: undefined }; p = o.v;",
        "let x = p; x = undefined; p = id(x);",
        "p = id<M>(u);",
        "p = id(u);",
        "const k = () => p; let x = k(); x = undefined; p = x;",
        "let k = () => p; k = () => undefined; p = k();",
        "const o: { v?: number } = {}; let { v = p } = o; v = undefined; p = v;",
    ] {
        // (TypeScript gives `p` its type without `undefined` past the call.)
        let checked = submilli(&held(body));
        assert!(has(&checked, NOT_ASSIGNABLE), "{body}\n{checked:#?}");
    }
    for body in [
        "const saved = p; p = 5; p = saved;",
        "const saved = b2 ? p : 1; p = saved;",
        "const o: { v?: number } = {}; const { v = p } = o; p = v;",
        "const k = () => p; p = k();",
        "function k() { return p; } p = k();",
        "p = p;",
        // I-881: what takes the value now, and what nothing writes since.
        "p = id(p);",
        "const k = id(p); p = k;",
        "const o = { v: p }; p = o.v;",
        "const o = { p }; const { p: v } = o; p = v;",
    ] {
        kept(&held(body).replace("  g();\n", "  g(); const b2 = g() > 1;\n"));
    }
    // A test around a hoisted function, or one a class declares, which
    // reads the parameter where it alone writes it.
    let tested = |body: &str| {
        let own = "{ if (n === 1) { p = u; return again(0); } const r: number = p; return r; }";
        let body = body.replace("{ own }", own);
        format!(
            "type M = number | undefined;\nfunction f(u: M, q: number[], p: M = 0): number {{\n  let again = (n: number): number => n;\n  {body}\n  return 1;\n}}\nf(undefined, []);\n"
        )
    };
    for body in [
        "h(1); if (u === undefined) { return 1; } function h(n: number): number { own }",
        "h(1); if (u !== undefined) { function h(n: number): number { own } h(0); } function h(n: number): number { return n; }",
        "if (u === undefined) { return 1; } class C { static m(n: number): number { own } } C.m(1);",
        "if (u !== undefined) { class C { m(n: number): number { own } } new C().m(1); }",
    ] {
        refused(&tested(body), NOT_ASSIGNABLE);
    }
    for body in [
        "if (u === undefined) { return 1; } const h = (n: number): number => { own }; h(1);",
        "if (u === undefined) { return 1; } const h = function (n: number): number { own }; h(1);",
        "if (u !== undefined) { const o = { m(n: number): number { own } }; o.m(1); }",
        "if (u !== undefined) { q.forEach((n) => { own }); }",
        "function h(n: number): number { if (u === undefined) { return 1; } { own } } h(1);",
        "class C { static m(n: number): number { if (u !== undefined) { own } return n; } } C.m(1);",
    ] {
        kept(&tested(body));
    }
    // The target of an assignment around the write runs after the test.
    let around = |body: &str| {
        format!(
            "type M = number | undefined;\nfunction f(p: M = 0): number {{\n  const g = (): number => p;\n  let q: M = 1;\n  let z: M = 1;\n  const set = (): number => {{ q = undefined; return 0; }};\n  const ys: M[] = [1];\n  set(); z;\n  {body}\n  return g();\n}}\nf();\n"
        )
    };
    for body in [
        "if (q === undefined) { return 1; } ys[set()] = p = q;",
        "if (q !== undefined) { ys[set()] = p = q; }",
        "if (q !== undefined) { ys[set()] = (p = q); }",
    ] {
        refused(&around(body), NOT_ASSIGNABLE);
    }
    for body in [
        "if (q === undefined) { return 1; } z = p = q;",
        "if (q !== undefined) { z = (p = q); }",
    ] {
        kept(&around(body));
    }
}

#[test]
fn a_defaults_writes_by_values_that_name_each_other_end() {
    // The initializers form a cycle (the pin's own errors in both modes).
    let source = defaulted("const a = (b2); const b2 = (a); p = a;");
    assert!(!pin(&source).diagnostics.is_empty());
    assert!(!submilli(&source).diagnostics.is_empty());
}

#[test]
fn many_writes_of_defaulted_parameters_are_read_in_linear_time() {
    // 3,000 writes of one parameter that 3,000 closures read, and a chain
    // of 3,000 constants the last of which is written.
    let count = 3_000;
    let writes = "  p = o.b ?? o.m();\n".repeat(count);
    let reads: String = (0..count)
        .map(|i| format!("  const g{i} = (): number => p + {i}; g{i}();\n"))
        .collect();
    let chain: String = (1..count)
        .map(|i| format!("  const k{i} = k{};\n", i - 1))
        .collect();
    let chained = format!("const k0 = 1;\n{chain}  p = k{};", count - 1);
    for source in [defaulted(&format!("{writes}{reads}")), defaulted(&chained)] {
        let start = Instant::now();
        let checked = submilli(&source);
        let elapsed = start.elapsed();
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
        // (The chain is longer than the question follows.)
        let expected = usize::from(source.contains("k2999"));
        assert_eq!(
            checked.diagnostics.len(),
            expected,
            "{:?}",
            checked.diagnostics
        );
    }
}

#[test]
fn many_written_types_are_read_in_linear_time() {
    // 3,000 calls of containers' methods whose receivers and arguments are
    // read through nested written types, and as many writes by a key of a
    // record beside a namespace's mutable export (each about 1.5 s at most
    // in a release build).
    let count = 3_000;
    let calls: String = (0..count)
        .map(|i| format!("  m.set(\"k{i}\", d.a.b.c[0]); d.a.b.c.push({i});\n"))
        .collect();
    let methods = format!(
        "let g: string | null = \"a\";\ntype D = {{ a: {{ b: {{ c: number[] }} }} }};\nconst m: Map<string, number | undefined> = new Map();\nconst d: D = {{ a: {{ b: {{ c: [1] }} }} }};\nconst held = [f];\nfunction f(n: number): number {{\n  if (n === 0) {{ g = null; return 0; }}\n  if (g === null) {{ return 1; }}\n{calls}  return g.length;\n}}\nf(1);\n"
    );
    let writes: String = (0..count).map(|_| "r[k] = 1;\n").collect();
    let keyed = format!(
        "namespace N {{\n  export let g: string | null = \"a\";\n  export function f(): number {{ if (g !== null) {{ return g.length; }} return 0; }}\n}}\nconst r: Record<string, number> = {{}};\nlet k: string = \"a\";\n{writes}N.f();\n"
    );
    for source in [methods, keyed] {
        let start = Instant::now();
        let checked = submilli(&source);
        let elapsed = start.elapsed();
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    }
}
