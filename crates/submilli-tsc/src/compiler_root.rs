//! Crate root of `submilli_tsc_compiler`: the port above `submilli_tsc_util` (binder,
//! checker, parser, printer, ...). `submilli_tsc`
//! re-exports it and holds the binaries and the tests.
//! Its files stay in `crates/submilli-tsc/src` and keep their module paths.
//! `submilli_tsc` re-exports each module at its old path, so `crate::` paths in
//! these files and `submilli_tsc::` paths outside do not change.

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
pub use submilli_tsc_util::astdata;
pub mod baseline;
pub mod binder;
pub mod checker;
pub mod core;
pub use submilli_tsc_util::diag;
pub use submilli_tsc_util::diagnostics;
pub mod evaluator;
pub mod flags;
/// `go_enum!` and `go_flags!` (`#[macro_export]` in submilli_tsc_util).
mod flags_macros {
    pub(crate) use submilli_tsc_util::{go_enum, go_flags};
}
pub mod frontend;
pub use submilli_tsc_util::jsnum;
pub mod modulespecifiers;
pub mod options;
pub mod prelude;
pub mod printer;
pub mod program;
pub mod pseudochecker;
pub mod scanner_util;
// Macros that submilli_tsc_util exports. `crate::go_assert` and `crate::unported`
// keep working.
pub use submilli_tsc_util::{go_assert, unported};

pub use submilli_tsc_util::gostd;
