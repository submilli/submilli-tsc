//! Crate root of `submilli_tsc_util`: the bottom part of the compiler (Go std
//! pieces, `tspath`, `vfs`, `json`, `diag`,
//! and the syntax model `astdata`, the message catalog `diagnostics` and
//! `jsnum`, which were the crates `ts_ast`, `ts_core`, `ts_diagnostics` and
//! `ts_jsnum`).
//! Its files stay in `crates/submilli-tsc/src` and keep their module paths.
//! `submilli_tsc` re-exports each module at its old path, so `crate::` paths in
//! these files and `submilli_tsc::` paths outside do not change.
//!
//! Two shim modules keep the old paths of the items that moved here:
//! `core` (`panic_value.rs`: `PanicValue`, `go_panic`, `unported!`) and
//! `scanner_util` (`gostring.rs`: the Go string helpers). The upper
//! `core.rs` and `scanner_util.rs` re-export them.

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
#[path = "panic_value.rs"]
pub mod core;
pub mod diag;
pub mod diagnostics;
mod flags_macros;
pub mod gostd;
pub mod jsnum;
#[path = "util_prelude.rs"]
pub mod prelude;
#[path = "gostring.rs"]
pub mod scanner_util;

/// The util part of `crate::frontend`. `submilli_tsc`'s `frontend/mod.rs`
/// re-exports each module.
pub mod frontend {
    pub mod bundled;
    pub mod core_bfs;
    pub mod core_binarysearch;
    pub mod core_nodemodules;
    pub mod json;
    pub mod json_ext;
    pub mod json_indexmap;
    pub mod nativepath;
    pub mod osutil;
    #[path = "util_prelude.rs"]
    pub mod prelude;
    pub mod semver;
    pub mod stringutil_compare;
    pub mod syscall;
    pub mod tspath;
    pub mod vfs;
}
