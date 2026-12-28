//! The uses of a value TypeScript rules out by a `!` (INT-161, D-1046) that the
//! back end takes by the type of its place alone (rows `stale-negation` and
//! `stale-library-values`): JavaScript has another result, or another error, and ours
//! throws, one that `catch` sees or a trap. The scripts of `tests/lowering/` state JavaScript's result alone (`1269` has the
//! places that take the value), so these are apart, each with both.

mod common;

use common::back_end::{Run, Runtime, run_ours, stdlib};
use common::on_big_stack;

/// The statements of `f`, whose `users["z"]` is missing, JavaScript's result, and
/// what the program catches, or the trap that ends it.
const THROWN: [(&str, &str, &str); 19] = [
    // A member that the back end finds by the type of a library's value.
    (
        "return Log.list(!users['z'] || ['a']);",
        "undefined",
        "TypeError",
    ),
    ("return String(spare().length);", "undefined", "TypeError"),
    ("return String(spare()[0]);", "undefined", "TypeError"),
    // The key of an element, which the back end takes for a number or a name.
    (
        "return String(['b'][!users['z'] || n]);",
        "undefined",
        "TypeError",
    ),
    // A value of a record, which the back end reads by its type.
    (
        "const r: Record<string, string> = { a: !users['z'] || 's' }; return typeof r.a;",
        "boolean",
        "TypeError",
    ),
    // One under an assertion, checked (O-40); and one thrown, an `Error` (O-19).
    (
        "const last = !users['z']; return (last || 'none') as string;",
        "true",
        "TypeError",
    ),
    ("throw !users['z'] || new Error('x');", "other", "TypeError"),
    // A callback and an iterable that reach the library's function past a place of
    // their type: JavaScript's `TypeError`, an `Error` of the back end's.
    (
        "Log.call = !users['z'] || (() => 's'); const call = Log.call; return String([1].map(call));",
        "TypeError",
        "other",
    ),
    (
        "Log.all = !users['z'] || [1]; const all = Log.all; return String(new Set(all).size);",
        "TypeError",
        "other",
    ),
    (
        "Log.last = !users['z'] || 'ab'; const [a] = Log.last; return a;",
        "TypeError",
        "other",
    ),
    // An argument of the library's of several kinds of primitive, or whose text is
    // asked of an object.
    (
        "return 'a,b'.split(!users['z'] || ',').join('-');",
        "a,b",
        "TypeError",
    ),
    (
        "return 'abc'.replace('b', !users['z'] || ',');",
        "atruec",
        "other",
    ),
    (
        "return String(Number((!users['z'] && {}) || 's'));",
        "NaN",
        "TypeError",
    ),
    (
        "return encodeURIComponent((!users['z'] && {}) || 's');",
        "%5Bobject%20Object%5D",
        "TypeError",
    ),
    (
        "return (5).toFixed((!users['z'] && {}) || 1);",
        "5",
        "other",
    ),
    (
        "return String(Array.from({ length: !users['z'] || 2 }).length);",
        "1",
        "other",
    ),
    // A library's call of what a place of its type holds (I-917, SUB-2828): a trap.
    ("return Log.cut(!users['z'] || 4);", "bc", "cast failure"),
    (
        "Log.last = !users['z'] || ';'; return ['a', 'b'].join(Log.last);",
        "atrueb",
        "cast failure",
    ),
    (
        "return Log.has(!users['z'] || 's');",
        "false",
        "invalid string payload",
    ),
];

fn program(statements: &str) -> String {
    format!(
        "type User = {{ id: string; go: () => string }};
const users: Record<string, User> = {{}};
class Log {{
  static call: () => string = () => \"\";
  static all: number[] = [];
  static last = \"\";
  static cut(n: number): string {{ return \"abc\".slice(n); }}
  static has(text: string): string {{ return String(/s/.test(text)); }}
  static list(names: string[]): string {{ return String(names.length); }}
}}
function spare(): string[] {{ return !users[\"z\"] || [\"a\"]; }}
function f(n: number, c: boolean): string {{ {statements} }}
function main(): string {{
  try {{
    return f(3, false);
  }} catch (error) {{
    return error instanceof TypeError ? \"TypeError\" : \"other\";
  }}
}}
"
    )
}

#[test]
fn a_value_typescript_rules_out_throws_where_the_back_end_needs_its_type() {
    let wrong = on_big_stack(|| {
        let (runtime, stdlib) = (Runtime::new(), stdlib());
        THROWN
            .iter()
            .filter_map(|&(statements, javascript, caught)| {
                let run = run_ours(&program(statements), "main.ts", &runtime, &stdlib);
                match run {
                    Ok(Run::Ran(output)) if output.value() == Some(caught) => None,
                    Ok(Run::Ran(output))
                        if output
                            .outcome
                            .as_ref()
                            .is_err_and(|trap| trap.contains(caught)) =>
                    {
                        None
                    }
                    run => Some(format!(
                        "{statements}\n  {run:?}, not `{caught}`; JavaScript's: {javascript}"
                    )),
                }
            })
            .collect::<Vec<String>>()
    });
    // (One that gives JavaScript's result leaves the table for a script.)
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
