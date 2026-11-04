//! `submilli_tsc_syntax`: the syntax tree and everything that reads or makes
//! it with no program: the node store and its owner `Ast` (`ast`), the
//! handles, symbols and flow data that the binder fills (`core`), the
//! scanner and the parser (`frontend`), the printer (`printer`) and the
//! scanner's text helpers (`scanner_util`).
//!
//! The modules of `submilli_tsc_core` that it uses are imported at this root,
//! so a file here names them at `crate::astdata`, `crate::diagnostics` and so
//! on, as the crate above names this crate's (`docs/architecture.md`, "Crates").

#![allow(
    dead_code,
    unused_imports,
    unused_variables,
    unused_mut,
    clippy::pedantic,
    clippy::all,
    non_snake_case
)]

pub mod ast;
pub mod core;
pub mod flags;
pub mod frontend;
pub mod prelude;
pub mod printer;
pub mod scanner_util;

use submilli_tsc_core::{astdata, debug, diagnostics, gostd, jsnum, options};
