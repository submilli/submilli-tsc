//! `submilli_tsc_program`: one compilation's `Program`, the loader that
//! parses its files and resolves its modules (`frontend::compiler`,
//! `frontend::module`, `frontend::packagejson`), module specifier generation
//! (`modulespecifiers`), and the Go `Program` methods with the bind of its
//! files (`program`). It knows the checker only through the
//! `modulespecifiers::CheckerShape` trait that the checker implements.
//!
//! The modules of the crates below that it uses are imported at this root, so
//! a file here names them at `crate::ast`, `crate::core` and so on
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

pub(crate) mod cells;
pub mod frontend;
pub mod modulespecifiers;
pub mod prelude;
pub mod program;

use submilli_tsc_core::{diagnostics, gostd};
#[cfg(test)]
use submilli_tsc_syntax::scanner_util;
use submilli_tsc_syntax::{ast, core};
