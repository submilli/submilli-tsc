//! `submilli_tsc_conformance`: the dev conformance harness. The library holds
//! the baseline writers (`baseline`) that the tests of this package share;
//! the tests are the baseline suites (`tests/baselines`), the soak test and
//! the multi-program tests. Nothing of it ships.

#![allow(
    dead_code,
    unused_imports,
    unused_variables,
    unused_mut,
    clippy::pedantic,
    clippy::all,
    non_snake_case
)]

pub mod baseline;
pub mod go_panic;

/// Panics when `program`'s budget latched a failure (`Ast::budget`): such a
/// program has no result of its own (`submilli_tsc::boundary`), so a harness
/// run that reads it fails, as it did when the latching sites panicked.
pub fn assert_no_failure(program: &submilli_tsc::program::Program, what: &str) {
    if let Some(failure) = program.ast().budget().failure() {
        panic!("{what}: the program failed at its boundary: {failure}");
    }
}

/// The text whose share of a program's work and memory the harness's own questions
/// of it may take (`Counter::text_of_an_allowance`): twice what the largest
/// takes.
const TEXT_OF_THE_QUESTIONS: usize = 256 << 10;

/// What a harness asks of the program of `ast` from here on, once it is checked
/// within the product's limits, is no compile's work: the type and the symbol of
/// each node, for its baselines. It has an allowance of its own (D-2112).
pub fn allow_questions(ast: &submilli_tsc::ast::Ast) {
    ast.budget().grow_by(TEXT_OF_THE_QUESTIONS);
}

use submilli_tsc::{frontend, prelude};
