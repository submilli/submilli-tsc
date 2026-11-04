//! `submilli_tsc_binder`: the binder, which makes the symbols and the flow
//! graph of each file and writes the binder fields of its nodes, and the
//! binder's flag types.
//!
//! The modules of the crates below that it uses are imported at this root, so
//! a file here names them at `crate::ast`, `crate::diagnostics` and so on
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

pub mod binder;
pub mod flags;
pub mod prelude;

use submilli_tsc_core::{astdata, diagnostics};
use submilli_tsc_syntax::ast;
