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
// The graduation deny comes after the crate's `allow`: the cast lints are
// pedantic, and the later attribute wins.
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

pub mod binder;
pub mod flags;
pub mod prelude;

use submilli_tsc_core::{astdata, diagnostics};
use submilli_tsc_syntax::ast;
