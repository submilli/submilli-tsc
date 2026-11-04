//! `submilli_tsc_checker`: the checker (`checker`, with type display in
//! `checker::display`), the constant evaluator (`evaluator`), the pseudo
//! checker (`pseudochecker`), the checker's flag types, and the Go checker
//! pool of one checker with the diagnostics pipeline (`program`, which also
//! re-exports the program crate's `program`).
//!
//! The modules of the crates below that it uses are imported at this root, so
//! a file here names them at `crate::ast`, `crate::frontend` and so on
//! (`docs/architecture.md`, "Crates").

#![allow(
    dead_code,
    unused_imports,
    unused_variables,
    unused_mut,
    clippy::pedantic,
    clippy::all,
    non_snake_case
)]

pub mod checker;
pub mod evaluator;
pub mod flags;
pub mod prelude;
pub mod program;
pub mod pseudochecker;

use submilli_tsc_core::{astdata, debug, diagnostics, gostd, jsnum};
use submilli_tsc_program::{frontend, modulespecifiers};
use submilli_tsc_syntax::{ast, core, printer, scanner_util};
