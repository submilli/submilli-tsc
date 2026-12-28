//! The uses of a function's own local that holds a stored read (rows
//! `missing-value` and `missing-read-storage`; INT-147, D-1239) where the
//! missing value would be read at `T` in silence if the use took it: into a
//! variable or an array TypeScript types by what is put into it, or into a
//! place whose store the rule does not know. The local's read throws there. The
//! scripts of `tests/lowering/` state JavaScript's result alone, so these are
//! apart, each with both.

mod common;

use common::back_end::{Run, Runtime, run_ours, stdlib};
use common::on_big_stack;

/// The statements of `f`, whose `v` holds the missing value, and JavaScript's
/// result.
const THROWN: [(&str, &str); 12] = [
    ("K = v; return String(K + 1);", "NaN"),
    ("K = [v]; return String(K[0] + 1);", "NaN"),
    ("K = xs.length ? v : 1; return String(K + 1);", "NaN"),
    ("let k = undefined; k = v; return String(k + 1);", "NaN"),
    ("let k = null; k = v; return String(k + 1);", "NaN"),
    (
        "let k; const g = () => k; k = v; g(); return String(k + 1);",
        "NaN",
    ),
    ("const a = []; a.push(v); return String(a[0] + 1);", "NaN"),
    (
        "const a = []; a.push([v]); return String(a[0][0] + 1);",
        "NaN",
    ),
    ("const a = []; a[0] = v; return String(a[0] + 1);", "NaN"),
    ("let r = W; r = G; H = r; return String(H + 1);", "NaN"),
    (
        "let w: number | undefined; w = v; return String(w + 1);",
        "NaN",
    ),
    (
        "S = JSON.stringify(W); const t = S; K = t; return typeof K;",
        "undefined",
    ),
];

fn program(statements: &str) -> String {
    format!(
        "let G: number | undefined = 1;
let H: number | undefined = 1;
let W: number | undefined = undefined;
let S: string | undefined = \"\";
let K;
function f(xs: number[]): string {{
  G = xs[5];
  const v = G;
  {statements}
}}
function main(): string {{
  try {{
    return f([1]);
  }} catch (e) {{
    return e instanceof Error ? e.name : \"?\";
  }}
}}
"
    )
}

#[test]
fn a_held_missing_value_throws_where_nothing_decides_the_reads_of_its_place() {
    let wrong = on_big_stack(|| {
        let (runtime, stdlib) = (Runtime::new(), stdlib());
        THROWN
            .iter()
            .filter_map(|&(statements, javascript)| {
                let run = run_ours(&program(statements), "main.ts", &runtime, &stdlib);
                match run {
                    Ok(Run::Ran(output)) if output.value() == Some("MissingValueError") => None,
                    run => Some(format!(
                        "{statements}\n  {run:?}, not a MissingValueError; JavaScript's: {javascript}"
                    )),
                }
            })
            .collect::<Vec<String>>()
    });
    // (One that gives JavaScript's result leaves the table for a script.)
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
