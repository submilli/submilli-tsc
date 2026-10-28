//! Crate root of `goport_core`: the port above `goport_util` (binder,
//! checker, parser, emitter, `execute`, `effect`, ...). `ts_goport`
//! re-exports it and holds the binaries and the tests.
//! Its files stay in `crates/ts_goport/src` and keep their module paths.
//! `ts_goport` re-exports each module at its old path, so `crate::` paths in
//! these files and `ts_goport::` paths outside do not change.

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
pub use goport_util::astdata;
pub mod baseline;
pub mod binder;
pub mod checker;
pub mod core;
pub mod declarations;
// Native Effect diagnostics (Effect-TS/tsgo port).
pub mod effect;
pub use goport_util::diag;
pub use goport_util::diagnostics;
pub mod diagnostics_loc;
pub mod emitter;
pub mod evaluator;
pub mod execute;
/// The opt-in fast mode (`--fast`, `GOPORT_FAST=1`). Not in Go.
pub mod fast_mode;
pub mod flags;
/// The leaked bump arena of a thread (AST and checker arenas).
pub mod leak_arena;
/// `go_enum!` and `go_flags!` (`#[macro_export]` in goport_util).
mod flags_macros {
    pub(crate) use goport_util::{go_enum, go_flags};
}
pub mod frontend;
// The jemalloc arena layout at start: Linux only (THP).
#[cfg(all(feature = "jemalloc", target_os = "linux"))]
pub mod jemalloc_layout;
pub use goport_util::jsnum;
pub use goport_util::locale;
pub mod modulespecifiers;
pub mod options;
// The JSON form of `core.CompilerOptions` (moved out of `api` in bump B wave 3).
pub mod options_json;
pub mod pprof;
pub mod prelude;
pub mod printer;
pub mod program;
pub mod pseudochecker;
pub mod scanner_util;
pub mod sourcemap;
/// Test builds only: one test thread at a time builds node stores.
#[cfg(test)]
mod test_lock;
pub mod thp_guard;
pub mod tracing;
pub mod transformers;
pub mod transpile;

// Macros that goport_util exports. `crate::go_assert` and `crate::unported`
// keep working.
pub use goport_util::{go_assert, unported};

pub use goport_util::{fswatch, gostd};
