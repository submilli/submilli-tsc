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

use submilli_tsc::{frontend, prelude};
