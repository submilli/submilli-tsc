//! The meter of a program's work and memory (`checker::work`, D-2112), and the
//! answers that the checker finds in another way where there are many of a thing
//! (D-2113): each is the same as of a few.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::fmt::Write as _;

use submilli_tsc_core::budget::Counter;

use crate::ast::{Ast, is_logical_or_coalescing_binary_expression};
use crate::front_end::submilli_options;
use crate::prelude::{Checker, Node, SyntaxKind};
use crate::profile_hook_tests::{Checked, pin, submilli, with_probes};

/// Charges what the checker counted, and gives the memory charged so far.
fn charged_memory(checker: &mut Checker<'_>, ast: &Ast) -> u64 {
    checker.spend(1 << 13);
    assert!(!checker.out_of_work());
    ast.budget().spent(Counter::ProgramMemory)
}

/// What is kept no more makes room for as much of what comes after it, and for
/// no more than that.
#[test]
fn what_is_kept_no_more_is_taken_from_what_comes_after() {
    with_probes("1;", submilli_options(), |checker, ast, _, _| {
        let before = charged_memory(checker, ast);
        assert_eq!(charged_memory(checker, ast), before);
        checker.spend_memory(1_000);
        assert_eq!(charged_memory(checker, ast), before + 1_000);
        checker.free_memory(600);
        checker.spend_memory(500);
        assert_eq!(charged_memory(checker, ast), before + 1_000);
        checker.spend_memory(500);
        assert_eq!(charged_memory(checker, ast), before + 1_400);
    });
}

/// The steps that the meter counts are charged, no fewer, and the last of the
/// allowance is the program's (what one more gives is `budgets.rs`').
#[test]
fn the_steps_that_are_spent_are_charged() {
    with_probes("1;", submilli_options(), |checker, ast, _, _| {
        checker.spend(1 << 13);
        assert!(!checker.out_of_work());
        let before = ast.budget().spent(Counter::ProgramWork);
        checker.spend(100_000);
        assert!(!checker.out_of_work());
        assert_eq!(ast.budget().spent(Counter::ProgramWork), before + 100_000);
        let left = usize::try_from(ast.budget().remaining(Counter::ProgramWork)).unwrap();
        checker.spend(left);
        assert!(!checker.out_of_work());
    });
}

/// The binary expressions under `node`.
fn operators(ast: &Ast, node: Node, found: &mut Vec<Node>) {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::BinaryExpression {
            found.push(node);
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
}

/// The end of each long chain of operators is the one that a climb of it finds.
#[test]
fn a_long_chain_of_operators_ends_where_its_climb_does() {
    let mut source = String::from("const a = 1; const b = true;\nconst probe = ");
    for part in 0..12 {
        write!(source, "{}a + a * a", if part == 0 { "" } else { " + " }).unwrap();
        source.push_str(&" + a".repeat(20 * (part % 3)));
        write!(source, " - (a{})", " - a".repeat(45)).unwrap();
    }
    write!(source, ";\nconst other = b{};\n", " && b || b".repeat(60)).unwrap();
    with_probes(&source, submilli_options(), |checker, ast, _, probes| {
        assert_eq!(probes.len(), 1);
        let mut found = Vec::new();
        for file in checker.files.clone() {
            operators(ast, file, &mut found);
        }
        assert!(found.len() > 600, "{}", found.len());
        let climb = |node: Node, goes_on: &dyn Fn(Node, Node) -> bool| {
            let mut end = node;
            while goes_on(end, end.parent(ast)) {
                end = end.parent(ast);
            }
            end
        };
        for node in found {
            assert_eq!(
                ast.outermost_operator(node),
                climb(node, &|_, parent| parent.kind(ast)
                    == SyntaxKind::BinaryExpression)
            );
            assert_eq!(
                ast.outermost_logical_operator(node),
                climb(node, &|_, parent| {
                    is_logical_or_coalescing_binary_expression(ast, parent)
                })
            );
            let operator = |node: Node| node.operator_token(ast).kind(ast);
            assert_eq!(
                ast.outermost_of_same_operator(node),
                climb(node, &|child, parent| {
                    parent.kind(ast) == SyntaxKind::BinaryExpression
                        && parent.left(ast) == child
                        && operator(parent) == operator(node)
                })
            );
        }
    });
}

/// `program` of few and of many, in both modes, has the same diagnostics.
fn same_of_few_and_many(
    name: &str,
    program: impl Fn(usize) -> String,
    few: usize,
    many: usize,
) -> Checked {
    let found = pin(&program(few));
    for (mode, size, other) in [
        ("pin", many, pin(&program(many))),
        ("submilli", few, submilli(&program(few))),
        ("submilli", many, submilli(&program(many))),
    ] {
        assert_eq!(other, found, "{name}: {mode}, {size}");
    }
    found
}

/// Each argument of a call has its own parameter's type, before and after a
/// spread too, of few and of many.
#[test]
fn each_of_many_arguments_has_its_parameters_type() {
    let parameters =
        |count: usize| -> String { (0..count).map(|at| format!("p{at}: number, ")).collect() };
    let numbers = |count: usize| "1, ".repeat(count);
    let plain = |count: usize| {
        format!(
            "declare function f({}g: (x: string) => number, {}h: (x: boolean) => number): void;\nf({}(x) => {{ const probe = x; return 1; }}, {}(x) => {{ const probe = x; return 1; }});\n",
            parameters(count),
            (0..count)
                .map(|at| format!("q{at}: number, "))
                .collect::<String>(),
            numbers(count),
            numbers(count)
        )
    };
    let found = same_of_few_and_many("plain", plain, 2, 40);
    assert_eq!(found.probes, ["string", "boolean"]);
    let spread = |count: usize| {
        format!(
            "declare function f({}g: (x: string) => number, a: number, b: number, h: (x: boolean) => number): void;\ndeclare const two: [number, number];\nf({}(x) => {{ const probe = x; return 1; }}, ...two, (x) => {{ const probe = x; return 1; }});\n",
            parameters(count),
            numbers(count)
        )
    };
    let found = same_of_few_and_many("spread", spread, 2, 40);
    assert_eq!(found.probes, ["string", "boolean"]);
    let constructed = |count: usize| {
        format!(
            "declare class C {{ constructor({}g: (x: string) => number); }}\nnew C({}(x) => {{ const probe = x; return 1; }});\n",
            parameters(count),
            numbers(count)
        )
    };
    let found = same_of_few_and_many("new", constructed, 2, 40);
    assert_eq!(found.probes, ["string"]);
}

/// A base is found behind more bases than are gone through before they are kept,
/// and one that is not there is not.
#[test]
fn a_base_is_found_behind_many() {
    let program = |levels: usize| {
        let mut source = String::from(
            "interface Root { r: number }\ninterface I0 extends Root { k: \"a\" }\ninterface Other { o: 1 }\n",
        );
        for level in 1..=levels {
            let below = level - 1;
            writeln!(
                source,
                "interface A{level} extends I{below} {{}}\ninterface B{level} extends I{below} {{}}\ninterface I{level} extends A{level}, B{level} {{}}"
            )
            .unwrap();
        }
        // (A guard narrows to a subtype by its bases.)
        writeln!(
            source,
            "declare function isRoot(x: unknown): x is Root;\ndeclare function isOther(x: unknown): x is Other;\nfunction f(v: I{levels} | string): void {{\n  if (isRoot(v)) {{ const probe = v.k; }} else {{ const probe = v; }}\n  if (isOther(v)) {{ const probe = v; }}\n}}"
        )
        .unwrap();
        source
    };
    for (levels, name) in [(3, "I3"), (40, "I40")] {
        for found in [pin(&program(levels)), submilli(&program(levels))] {
            assert_eq!(found.diagnostics, Vec::<String>::new());
            assert_eq!(found.probes[..2], ["\"a\"", "string"]);
            assert_eq!(found.probes[2], format!("(string | {name}) & Other"));
        }
    }
}

/// What a test by a string leaves of a union that has none such: all of it, and
/// of one with another kind of member as the comparison says.
#[test]
fn a_test_by_a_string_of_no_member_leaves_the_union() {
    let found = |ty: &str, head: &str| {
        let source = format!(
            "{head}function f(v: {ty}): void {{\n  if (v !== \"z\") {{ const probe = v; }}\n  if (v !== \"a\") {{ const probe = v; }}\n}}\n"
        );
        let [ours, pins] = [submilli(&source), pin(&source)].map(|checked| checked.probes);
        assert_eq!(ours, pins, "{ty}");
        ours
    };
    assert_eq!(
        found("\"a\" | \"b\" | \"c\"", ""),
        ["\"a\" | \"b\" | \"c\"", "\"b\" | \"c\""]
    );
    assert_eq!(found("\"a\" | 1", ""), ["\"a\" | 1", "1"]);
    assert_eq!(
        found("\"a\" | E", "enum E { Z = \"z\", Y = \"y\" }\n"),
        ["\"a\" | E.Y", "E"]
    );
    assert_eq!(
        found("\"a\" | undefined", ""),
        ["\"a\" | undefined", "undefined"]
    );
}

/// What is reached past many statements, and what a read has past them, is as past
/// few: assignments, calls and conditions stand between, and a call that
/// never returns ends the flow wherever it stands.
#[test]
fn a_long_straight_flow_is_reached_as_a_short_one() {
    let program = |count: usize| {
        let lines = "  n += 1; g(); xs[n] = 1; xs.push(n);\n".repeat(count);
        format!(
            "declare function fail(): never;\ndeclare function g(): void;\ndeclare function isText(x: unknown): asserts x is string;\nconst xs: number[] = [];\nfunction f(x: string | number | boolean, y: unknown): number {{\n  let n = 0;\n{lines}  if (typeof x === \"string\") {{ return n; }}\n{lines}  const probe = x;\n  isText(y);\n{lines}  {{ const probe = y; }}\n  if (n > 2) {{\n{lines}    fail();\n  }}\n{lines}  while (true) {{\n{lines}    if (n > 9) {{ break; }}\n  }}\n{lines}  {{ const probe = n; }}\n  fail();\n}}\nfunction h(): number {{\n  let n = 0;\n{lines}}}\nclass A {{ a = 1; }}\nclass B extends A {{ constructor() {{ let n = 0;\n{lines}    super(); }} }}\n"
        )
    };
    let found = same_of_few_and_many("straight", program, 1, 60);
    assert_eq!(found.probes, ["number | boolean", "string", "number"]);
    // (`h` ends without a result.)
    assert_eq!(found.diagnostics.len(), 1, "{:?}", found.diagnostics);
}

/// What a read has past a `switch` of many cases is what it has past one of few:
/// the walk finds the type that it kept at each of their ends.
#[test]
fn a_read_past_many_cases_has_the_type_past_few() {
    let program = |count: usize| {
        let cases = |body: &str| -> String {
            (0..count)
                .map(|case| format!("    case {case}: {body}break;\n"))
                .collect()
        };
        format!(
            "function f(k: number, x: string | number | undefined): void {{\n  let y: string | number | undefined = x;\n  if (x === undefined) {{ return; }}\n  switch (k) {{\n{}    case 1000: y = 1; break;\n  }}\n  {{ const probe = x; }}\n  {{ const probe = y; }}\n  switch (k) {{\n{}    default: y = \"a\";\n  }}\n  {{ const probe = y; }}\n  {{ const probe = [x, y, x, y]; }}\n}}\n",
            cases(""),
            cases("y = \"b\"; ")
        )
    };
    let found = same_of_few_and_many("switch", program, 2, 200);
    assert_eq!(
        found.probes,
        [
            "string | number",
            "string | number | undefined",
            "string",
            "(string | number)[]"
        ]
    );
    assert_eq!(found.diagnostics, Vec::<String>::new());
}

/// Each branch of a returned choice is held to the function's result, its own
/// error once, in a chain of few and of many.
#[test]
fn each_branch_of_a_long_returned_choice_is_checked_once() {
    let program = |count: usize| {
        let choices: String = (0..count)
            .map(|at| format!("c === {at} ? \"v\" : "))
            .collect();
        format!(
            "function f(c: number): string {{ return {choices}c === 1000 ? 1 : {choices}c === 2000 ? true : (x => x)(\"z\"); }}\nconst g = (c: number): string => {choices}c === 1000 ? 1 : \"z\";\nfunction h(c: number) {{ const probe = {choices}c === 1000 ? 1 : \"z\"; return probe; }}\n"
        )
    };
    let found = same_of_few_and_many("choice", program, 1, 50);
    assert_eq!(found.probes, ["\"v\" | \"z\" | 1"]);
    assert_eq!(found.diagnostics.len(), 3, "{:?}", found.diagnostics);
}
