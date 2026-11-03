//! Faithful Rust port of the pinned typescript-go binder and checker.
//! `docs/architecture.md` describes it; this fork's rules are `AGENTS.md`
//! and `docs/refactor-rules.md`.
//!
//! Two parts of `src` build as their own crates (`parts/`): `submilli_tsc_util`
//! (`src/util_root.rs`) and `submilli_tsc_compiler`
//! (`src/compiler_root.rs`). Their root files declare their modules; this
//! crate re-exports them at the same paths and holds no module of its own.
//! It is the package of the binaries, the integration tests and the
//! `go_baselines` harness (DEL-001 deleted the language service, the command
//! line entries of `--lsp` and `--api`, and the API server that lived here).

#![allow(
    dead_code,
    unused_imports,
    unused_variables,
    unused_mut,
    clippy::pedantic,
    clippy::all,
    non_snake_case
)]

// Each module of the port keeps its path.
pub use submilli_tsc_compiler::{
    ast, astdata, baseline, binder, checker, core, diag, diagnostics, evaluator, flags, frontend,
    gostd, jsnum, modulespecifiers, options, prelude, printer, program, pseudochecker,
    scanner_util,
};
/// `go_enum!` and `go_flags!` (`#[macro_export]` in submilli_tsc_util).
mod flags_macros {
    pub(crate) use submilli_tsc_util::{go_enum, go_flags};
}
// Macros that submilli_tsc_util exports. `crate::go_assert` and `crate::unported`
// keep working.
pub use submilli_tsc_util::{go_assert, unported};
// Macros that submilli_tsc_compiler exports (`#[macro_export]`), at their
// `submilli_tsc::` paths from before crate split step 2.
pub use submilli_tsc_compiler::args;
