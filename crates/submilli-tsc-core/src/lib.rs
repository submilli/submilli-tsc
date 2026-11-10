//! `submilli_tsc_core`, the bottom of the compiler's crates: the syntax model
//! (`astdata`), the message catalog (`diagnostics`, `diag`), compiler options
//! and the flag types that options and the crates above share (`options`,
//! `flags`), numbers and the text of byte strings (`jsnum`, `byte_text`), the
//! failures, the budget and the keyed hashing of a program (`failure`,
//! `budget`, `hashing`), the panic emulation (`panic_value`, with the pin's
//! `debug` checks), the Go
//! standard library behavior that std lacks (`gostd`) and the
//! file system and path layer (`frontend`: `tspath`, `vfs`, `json`, `bundled`,
//! ...). It knows nothing of nodes, symbols or programs.
//!
//! A module that the crates above extend keeps its path there: the syntax
//! crate's `core` re-exports `panic_value`, its `scanner_util` re-exports
//! `byte_text`, and each crate's `flags`, `frontend` and `prelude` re-export
//! this crate's (`docs/architecture.md`, "Crates").

#![allow(
    dead_code,
    unused_imports,
    unused_variables,
    unused_mut,
    clippy::pedantic,
    clippy::all,
    non_snake_case
)]

pub mod astdata;
pub mod budget;
pub mod byte_text;
pub mod debug;
pub mod diag;
pub mod diagnostics;
pub mod failure;
pub mod flags;
mod flags_macros;
pub mod frontend;
pub mod gostd;
pub mod hashing;
pub mod jsnum;
pub mod literal_text;
pub mod options;
pub mod panic_value;
pub mod prelude;
