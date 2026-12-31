//! The stack that the search for an empty array's names takes (PRF-388, D-1968):
//! names of names, literals within literals and copies of copies end at a depth. And
//! the work of the copies of a `Readonly<T>` in what shared functions make (D-1965).

#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::profile_hook_tests::submilli;

const HEAD: &str = "function n(p: number[]): void { p.push(1); }
function on(p: { readonly a: number[] }): void { p.a.push(1); }
";

/// How many diagnostics `body` has, checked on a small stack.
fn on_a_small_stack(body: &str) -> usize {
    let source = format!("{HEAD}function main(): void {{\n{body}}}\n");
    std::thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(move || submilli(&source).diagnostics.len())
        .unwrap()
        .join()
        .unwrap()
}

/// A line for each of `count` numbers and the one after it.
fn lines(first: &str, count: usize, line: impl Fn(usize, usize) -> String) -> String {
    let mut body = format!("{first}\n");
    for (at, next) in (0..count).zip(1..) {
        writeln!(body, "{}", line(at, next)).unwrap();
    }
    body
}

#[test]
fn names_of_an_empty_array_end_on_a_small_stack() {
    let first = "const v0 = { a: [] };";
    let aliases = lines(first, 2_000, |at, next| format!("const v{next} = v{at};"));
    let copies = lines(first, 2_000, |at, next| {
        format!("const v{next} = {{ ...v{at} }};")
    });
    let within = lines(first, 2_000, |at, next| {
        format!("const v{next} = {{ a: v{at}.a }};")
    });
    let patterns = lines("const v0 = { a: { a: [] } };", 2_000, |at, next| {
        format!("const {{ a: v{next} }} = {{ a: v{at} }};")
    });
    for body in [aliases, copies, within, patterns] {
        // (Whether it is accepted is not the test: that the check ends is.)
        on_a_small_stack(&format!("{body}on(v0 as never); on(v2000 as never);\n"));
    }
}

#[test]
fn an_empty_array_within_literals_ends_on_a_small_stack() {
    let deep = 400;
    let nested = format!(
        "const o = {}[]{};\n",
        "{ a: ".repeat(deep),
        " }".repeat(deep)
    );
    let read = format!("n(o{});\n", ".a".repeat(deep));
    on_a_small_stack(&format!("{nested}{read}{read}"));
    let spread = format!(
        "const o = {{ a: [] }};\non({}{{ ...o }}{});\non(o);\n",
        "{ ...".repeat(deep),
        " }".repeat(deep)
    );
    on_a_small_stack(&spread);
}

/// A function that several members call gives each the same type, which is told of
/// copies once, not once by each way to it.
#[test]
fn a_copy_within_what_shared_functions_make_is_told_in_bounded_work() {
    for calls in [2, 4] {
        let mut program =
            String::from("function m0<T extends object>(x: Readonly<T>) { return { ...x }; }\n");
        for at in 1..=20 {
            let members: Vec<String> = (0..calls)
                .map(|member| format!("m{member}: m{}(x)", at - 1))
                .collect();
            writeln!(
                program,
                "function m{at}<T extends object>(x: Readonly<T>) {{ return {{ {} }}; }}",
                members.join(", ")
            )
            .unwrap();
        }
        program.push_str("function f<T extends object>(x: Readonly<T>, o: { k: T }): { v: object } { return { ...o, v: m20(x) }; }\n");
        program.push_str("function g<T extends object>(x: Readonly<T>, o: { k: T }): { k: T; w: T; v: object } { return { ...o, w: { ...x }, v: m20(x) }; }\n");
        // (The lowering writes the type out, and has a limit of its own.)
        let start = Instant::now();
        assert_eq!(submilli(&program).diagnostics.len(), 0);
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
