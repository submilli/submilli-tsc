//! `submilli_tsc`: the facade of the compiler. It holds the command line
//! (`src/bin/submilli-tsc.rs`) and its diagnostic writer
//! (`frontend::diagnosticwriter`), and re-exports the modules of the crates
//! below at the paths they had before the crate split, so the command line
//! and the conformance harness name the whole compiler at `submilli_tsc::`.
//! `prelude` and `frontend::prelude` are the preludes of the whole compiler.
//! `boundary` is the per-program boundary that the command line checks
//! through; INT-001 adds the runtime's API here.
//!
//! The crates, from the bottom: `submilli_tsc_core`, `submilli_tsc_syntax`,
//! `submilli_tsc_binder`, `submilli_tsc_program`, `submilli_tsc_checker`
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
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

pub mod boundary;
pub mod frontend;
pub mod prelude;

pub use submilli_tsc_binder::binder;
pub use submilli_tsc_checker::{checker, evaluator, flags, program, pseudochecker};
pub use submilli_tsc_core::go_assert;
pub use submilli_tsc_core::{astdata, debug, diag, diagnostics, gostd, hashing, jsnum, options};
pub use submilli_tsc_program::modulespecifiers;
pub use submilli_tsc_syntax::{args, ast, core, printer, scanner_util};
