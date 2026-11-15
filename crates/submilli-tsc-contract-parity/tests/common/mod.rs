//! Shared helpers of the parity tests: a big stack for upstream's entry
//! points, and the first difference of two texts.

#![allow(dead_code)]

pub mod back_end;
pub mod fuzz;
pub mod generator;
pub mod ledger;
pub mod node;
pub mod stated;

/// Runs `work` on a thread with the stack upstream's entry points need
/// (`compiler_limits::COMPILER_STACK_BYTES`, with room to spare).
pub fn on_big_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(512 * 1024 * 1024)
            .spawn_scoped(scope, work)
            .expect("a thread")
            .join()
            .expect("no panic")
    })
}

/// The first line where `a` and `b` differ, with its neighbors.
pub fn first_difference(a: &str, b: &str) -> String {
    let (a, b): (Vec<_>, Vec<_>) = (a.lines().collect(), b.lines().collect());
    let at = a
        .iter()
        .zip(&b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    let from = at.saturating_sub(3);
    format!(
        "at line {at}:\nours:     {:?}\nupstream: {:?}",
        a.get(from..(at + 3).min(a.len())),
        b.get(from..(at + 3).min(b.len()))
    )
}
