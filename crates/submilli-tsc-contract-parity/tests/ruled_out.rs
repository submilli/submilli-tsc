//! The uses of a value TypeScript rules out by a `!` (INT-161, D-1046) where the
//! back end reads the value by the type of its place: JavaScript has a value,
//! and ours throws a `TypeError`, which `catch` sees (I-984, whose owner makes
//! each JavaScript's). The scripts of `tests/lowering/` state JavaScript's result
//! alone, so these are apart, each with both.

mod common;

use common::back_end::{Run, Runtime, run_ours, stdlib};
use common::on_big_stack;

/// The statements of `f`, whose `users["z"]` is missing, and JavaScript's result.
const THROWN: [(&str, &str); 29] = [
    // An argument of a function the back end calls by its name, and its result.
    ("return Log.size((!users['z'] && ann) || 's');", "object"),
    ("return Log.list(!users['z'] || ['a']);", "undefined"),
    ("return String(Log.many(c ? 1 : !users['z']));", "true"),
    ("return passed((!users['z'] && ann) || 's');", "object"),
    ("return String(spare().length);", "undefined"),
    ("return isUser(!!users['z'] && ann);", "F"),
    // The result of a method the back end lays out by its type.
    ("return typeof new Log().text(users);", "boolean"),
    ("return typeof new Log().sum(users);", "object"),
    ("return typeof new Log().names(users);", "boolean"),
    // A `switch` for each value TypeScript knows of, at the end of a function.
    ("return String(last(users, 1));", "undefined"),
    // A static field.
    (
        "Log.last = (!users['z'] && ann) || 's'; return typeof Log.last;",
        "object",
    ),
    // What an operator computes with, and an object joined to a string.
    (
        "const w = (!users['z'] && ann) || n; return String(w * 2);",
        "NaN",
    ),
    (
        "const w = (!users['z'] && ann) || n; return String(w < 2);",
        "false",
    ),
    ("return 'x' + (!users['z'] && ann);", "x[object Object]"),
    (
        "const v = !users['z'] && ann; return 'x' + v;",
        "x[object Object]",
    ),
    (
        "return ((!users['z'] && ann) || 's') + 'q';",
        "[object Object]q",
    ),
    (
        "const v = (!users['z'] && ann) || 's'; return 'by ' + v;",
        "by [object Object]",
    ),
    (
        "const v = (!users['z'] && ann) || 's'; let o = 'by '; o += v; return o;",
        "by [object Object]",
    ),
    (
        "const v = (!users['z'] && ['a']) || 's'; return v + 'q';",
        "aq",
    ),
    (
        "return by((!users['z'] && ann) || 's');",
        "by [object Object]",
    ),
    // An argument of the library's.
    (
        "const only = !users['z']; return only ? 'abc'.slice(only || n) : '';",
        "bc",
    ),
    (
        "const only = !users['z']; return ['a', 'b'].join(only || 'c');",
        "atrueb",
    ),
    // A default beside a read of a place of `false` alone that holds an object.
    (
        "const o = new Map<string, false>([['a', !users['z'] && ann]]); return typeof (o.get('a') || 'guest');",
        "object",
    ),
    (
        "const g = (): false => !users['z'] && ann; return typeof (g() || 8);",
        "object",
    ),
    // Under an assertion, of an element that is missing and of a value TypeScript
    // types `never`; and one thrown.
    (
        "const found = (users['z'] as { go: () => string }) ?? c; return found ? 'on' : 'off';",
        "off",
    ),
    (
        "const row = all[0] as { id: string } | null; const last = !all[2] && (row && n > 0); if (!last) { return 'more'; } return (last || 'none') as string;",
        "true",
    ),
    (
        "const row = all[0] as { id: string } | null; const last = !all[2] && (row && n > 0); if (!last) { return 'more'; } return 'abc'.slice(last);",
        "bc",
    ),
    (
        "const row = all[0] as { id: string } | null; const last = !all[2] && (row && n > 0); if (!last) { return 'more'; } return ['a', 'b'].join(last);",
        "atrueb",
    ),
    (
        "const row = all[0] as { id: string } | null; const last = !all[2] && (row && n > 0); if (!last) { return 'more'; } throw last;",
        "other",
    ),
];

fn program(statements: &str) -> String {
    format!(
        "type User = {{ id: string; go: () => string }};
const users: Record<string, User> = {{}};
const ann: User = {{ id: \"ann\", go: () => \"went\" }};
const all: User[] = [ann, ann];
class Log {{
  static last = \"\";
  static size(text: string): string {{ return typeof text; }}
  static list(names: string[]): string {{ return String(names.length); }}
  static many(count: false | number): unknown {{ return count || 9; }}
  text(from: Record<string, User>): string {{ return !from[\"z\"] || \"known\"; }}
  sum(from: Record<string, User>): number {{ return (!from[\"z\"] && ann) || 5; }}
  names(from: Record<string, User>): string[] {{ return !from[\"z\"] || [\"known\"]; }}
}}
function by(text: string): string {{ return \"by \" + text; }}
function last(from: Record<string, User>, n: 1 | 2): number {{
  switch (!from[\"z\"] || n) {{ case 1: return 1; case 2: return 2; }}
}}
function passed(text: string): string {{ return typeof text; }}
const kept = [passed];
function spare(): string[] {{ return !users[\"z\"] || [\"a\"]; }}
const isUser = <T extends User>(user: T): string => user ? \"T\" : \"F\";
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
fn a_value_typescript_rules_out_is_a_type_error_where_the_back_end_needs_its_type() {
    let wrong = on_big_stack(|| {
        let (runtime, stdlib) = (Runtime::new(), stdlib());
        THROWN
            .iter()
            .filter_map(|&(statements, javascript)| {
                let run = run_ours(&program(statements), "main.ts", &runtime, &stdlib);
                match run {
                    Ok(Run::Ran(output)) if output.value() == Some("TypeError") => None,
                    run => Some(format!(
                        "{statements}\n  {run:?}, not a TypeError; JavaScript's: {javascript}"
                    )),
                }
            })
            .collect::<Vec<String>>()
    });
    // (One that gives JavaScript's result leaves the table for a script.)
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
