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

pub mod frontend;
pub mod modulespecifiers;
pub mod prelude;
pub mod program;

use submilli_tsc_core::{diagnostics, gostd};
#[cfg(test)]
use submilli_tsc_syntax::scanner_util;
use submilli_tsc_syntax::{ast, core};
