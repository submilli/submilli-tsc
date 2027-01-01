//! Programs of empty arrays, among a wide array and a narrow one.

use super::rows::{accepted, refused};

pub const ARRAY_INVARIANCE: &str = "array-invariance";

/// `body` in a function, past the lines of the classes that it starts with, among a wide array `o` and a narrow one `b`.
pub fn among(body: &str) -> String {
    // (A class is one of the top level.)
    let is_a_class = |line: &&str| line.starts_with("class ");
    let classes: Vec<&str> = body.lines().take_while(is_a_class).collect();
    let rest: Vec<&str> = body.lines().skip_while(is_a_class).collect();
    let (classes, body) = (classes.join("\n"), rest.join("\n"));
    format!(
        r#"{classes}
type K = "a" | "b"; type SN = string | number;
function upper(xs: readonly string[]): string {{ return xs.map((x) => x.toUpperCase()).join(); }}
function id<X>(x: X): X {{ return x; }}
function wrap<X>(x: X): {{ v: X }} {{ return {{ v: x }}; }}
function each<X>(xs: X[], f: (x: X) => void): void {{ for (const x of xs) f(x); }}
function main(w: boolean): string {{
let o: SN[] = []; let b: string[] = [];
{body}
}}
"#
    )
}

/// A program, and its errors, each a code and a text.
pub type Refused<'a> = (&'a str, &'a [(&'a str, &'a str)]);

/// Asserts that each program has these errors of the row.
pub fn all_refused(programs: &[Refused<'_>]) {
    for &(body, at) in programs {
        let errors: Vec<_> = at
            .iter()
            .map(|&(code, at)| (code, at, ARRAY_INVARIANCE))
            .collect();
        refused(&among(body), &errors);
    }
}

/// Asserts that each program has no diagnostic in either mode.
pub fn all_accepted(programs: &[&str]) {
    for body in programs {
        accepted(&among(body));
    }
}
