//! Every item below violates the production gate once. Each `// gate:` marker
//! names a message the gate must report; `scripts/check.sh` fails if one is
//! missing or if the crate is accepted. Suppressing a deny lint is a hard
//! error that stops all other lints, so it has its own fixture.

use std::cell::RefCell;
use std::hash::RandomState;
use std::sync::Mutex; // gate: use of a disallowed type `std::sync::Mutex`

// gate: use of a disallowed type `std::hash::RandomState`
pub fn random_hash_state() -> RandomState {
    RandomState::new()
}

pub fn workspace_deny_lint(text: &str, offset: usize) -> (&str, u32) {
    // gate: indexing into a string may panic
    // gate: casting `usize` to `u32` may truncate
    (&text[offset..], offset as u32)
}

pub fn print() {
    println!("x"); // gate: use of a disallowed macro `std::println`
}

pub fn assertion(value: u8) {
    assert!(value > 1); // gate: use of a disallowed macro `std::assert`
}

thread_local! { // gate: use of a disallowed macro `std::thread_local`
    static STATE: u8 = const { 0 };
}

pub fn arguments() -> usize {
    std::env::args().count() // gate: use of a disallowed method `std::env::args`
}

pub fn remove(items: &mut Vec<u8>) -> u8 {
    items.remove(3) // gate: use of a disallowed method `std::vec::Vec::remove`
}

pub fn power(base: u32) -> u32 {
    base.pow(40) // gate: use of a disallowed method `u32::pow`
}

pub fn borrow(cell: &RefCell<u8>) -> u8 {
    *cell.borrow_mut() // gate: use of a disallowed method `std::cell::RefCell::borrow_mut`
}

pub fn leak(value: Box<u8>) -> &'static u8 {
    Box::leak(value) // gate: use of a disallowed method `std::boxed::Box::leak`
}

pub fn pairs(items: &[u8]) -> usize {
    items.chunks_exact(2).count() // gate: use of a disallowed method `slice::chunks_exact`
}

pub fn euclid(value: u32, divisor: u32) -> u32 {
    value.div_euclid(divisor) // gate: use of a disallowed method `u32::div_euclid`
}

pub fn bounded(value: u8, low: u8, high: u8) -> u8 {
    value.clamp(low, high) // gate: use of a disallowed method `core::cmp::Ord::clamp`
}

pub fn quotient(value: u32, divisor: u32) -> u32 {
    std::ops::Div::div(value, divisor) // gate: use of a disallowed method `core::ops::Div::div`
}

pub fn radix(text: &str, radix: u32) -> bool {
    u32::from_str_radix(text, radix).is_ok() // gate: use of a disallowed method `u32::from_str_radix`
}

pub fn widen(value: i64) -> f64 {
    value as f64 // gate: casting `i64` to `f64` may cause a loss of precision
}

pub fn recover() -> bool {
    std::panic::catch_unwind(|| ()).is_ok() // gate: use of a disallowed method `std::panic::catch_unwind`
}

pub fn shared(lock: &Mutex<u8>) -> bool {
    lock.is_poisoned()
}

pub fn background() -> bool {
    std::thread::spawn(|| ()).join().is_ok() // gate: use of a disallowed method `std::thread::spawn`
}

pub fn scoped() {
    std::thread::scope(|scope| {
        scope.spawn(|| ()); // gate: use of a disallowed method `std::thread::Scope::spawn`
    });
}
