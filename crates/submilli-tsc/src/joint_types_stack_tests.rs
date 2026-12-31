//! The stack that the types of `const`s that hold each other take (PRF-365,
//! D-1873): the search of one that needs another's ends, and is made again once
//! that is told, so no search begins within another.

#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;

use crate::profile_hook_tests::submilli;

/// How deep in brackets each `const` holds another's part.
const BRACKETS: usize = 20;

/// `count` `const`s that hold a part of the one before as `through` (`#` is that
/// part), and of the one after where `is_ring`, each given to two calls that see
/// a member more, the last first.
fn holders(count: usize, through: &str, is_ring: bool) -> String {
    let mut source = String::from(
        "type N = { m: unknown; n: unknown; k: number };
function f(p: { m: unknown; n: unknown; k: number; t?: string }): void {}
function id<T>(x: T): T { return x; }
function g(): void {
",
    );
    let (open, close) = ("[".repeat(BRACKETS), "]".repeat(BRACKETS));
    let part = |at: Option<usize>| {
        at.filter(|&at| at < count).map_or_else(
            || "1".to_string(),
            |at| {
                format!(
                    "{open}{}{close}",
                    through.replace('#', &format!("[o{at}.k]"))
                )
            },
        )
    };
    for at in 0..count {
        let before = part(at.checked_sub(1));
        let after = part(at.checked_add(1).filter(|_| is_ring));
        writeln!(
            source,
            "const o{at}: N = {{ m: {before}, n: {after}, k: 1 }};"
        )
        .unwrap();
    }
    for at in (0..count).rev() {
        writeln!(source, "f(o{at}); f(o{at});").unwrap();
    }
    source.push('}');
    source
}

/// The diagnostics of `source`, checked on a small stack.
fn on_a_small_stack(source: String) -> Vec<String> {
    std::thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(move || submilli(&source).diagnostics)
        .unwrap()
        .join()
        .unwrap()
}

/// (What a call is given and what an `as const` names are parts that
/// `made_elsewhere` does not list.)
#[test]
fn a_chain_of_consts_is_told_on_a_small_stack() {
    for through in ["#", "id(#)", "# as const"] {
        let found = on_a_small_stack(holders(1_000, through, false));
        assert_eq!(found.first(), None, "{through}");
    }
}

/// (Each is read before it is made, TypeScript's own error.)
#[test]
fn a_ring_of_consts_is_told_on_a_small_stack() {
    let found = on_a_small_stack(holders(1_000, "#", true));
    let early = found.iter().filter(|one| one.starts_with("TS2448")).count();
    assert_eq!(early, 999);
}
