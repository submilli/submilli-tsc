//! The stack that the walks of parameters take (PRF-367, D-1923): one whose
//! function gives it to another's is told with that one's, and no walk begins
//! within another.

#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;

use crate::profile_hook_tests::submilli;

const HEAD: &str = "type Wide = { v: string | number };
function main(s: { v: number }): void { f0(s); }
";

/// The diagnostics of `source`, checked on a small stack.
fn on_a_small_stack(source: String) -> Vec<String> {
    std::thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(move || submilli(&source).diagnostics)
        .unwrap()
        .join()
        .unwrap()
}

/// `count` functions that each give their parameter to the next, the last as
/// `last` says.
fn functions(count: usize, last: &str) -> String {
    let mut source = HEAD.to_owned();
    for (at, next) in (0..count).zip(1..) {
        writeln!(source, "function f{at}(p: Wide): void {{ f{next}(p); }}").unwrap();
    }
    writeln!(source, "function f{count}(p: Wide): void {{ {last} }}").unwrap();
    source
}

#[test]
fn a_chain_and_a_ring_of_functions_are_told_on_a_small_stack() {
    for last in ["p.v;", "f0(p);"] {
        assert_eq!(
            on_a_small_stack(functions(5_000, last)).first(),
            None,
            "{last}"
        );
    }
    let written = on_a_small_stack(functions(5_000, "p.v = 1;"));
    assert_eq!(written.len(), 1, "{:?}", written.first());
}

#[test]
fn functions_and_values_within_each_other_are_told_on_a_small_stack() {
    let deep = 60;
    let nested = format!(
        "{HEAD}function f0(p: Wide): void {{ {}p.v;{} }}\n",
        "(() => { ".repeat(deep),
        " })();".repeat(deep)
    );
    let held = format!(
        "{HEAD}function f0(p: Wide): void {{ const t = {}p{}; }}\n",
        "[".repeat(deep),
        "]".repeat(deep)
    );
    for source in [nested, held] {
        assert_eq!(on_a_small_stack(source).first(), None);
    }
}
