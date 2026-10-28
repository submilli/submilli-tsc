//! Faithful Rust port of the pinned typescript-go binder and checker.
//! `crates/ts_goport/PORTING.md` is the upstream port's history (see its
//! banner); this fork's rules are `AGENTS.md` and `docs/refactor-rules.md`.
//!
//! Two parts of `src` build as their own crates (`parts/`): `goport_util`
//! (`src/goport_util_root.rs`) and `goport_core`
//! (`src/goport_core_root.rs`). Their root files declare their modules; this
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
pub use goport_core::{
    ast, astdata, baseline, binder, checker, core, declarations, diag, diagnostics,
    diagnostics_loc, effect, emitter, evaluator, execute, fast_mode, flags, frontend, fswatch,
    gostd, jsnum, leak_arena, locale, modulespecifiers, options, options_json, pprof, prelude,
    printer, program, pseudochecker, scanner_util, sourcemap, thp_guard, tracing, transformers,
    transpile,
};
// The jemalloc arena layout at start: Linux only (THP).
#[cfg(all(feature = "jemalloc", target_os = "linux"))]
pub use goport_core::jemalloc_layout;
/// `go_enum!` and `go_flags!` (`#[macro_export]` in goport_util).
mod flags_macros {
    pub(crate) use goport_util::{go_enum, go_flags};
}
// Macros that goport_util exports. `crate::go_assert` and `crate::unported`
// keep working.
pub use goport_util::{go_assert, unported};
// Macros that goport_core exports (`#[macro_export]`), at their
// `ts_goport::` paths from before crate split step 2.
pub use goport_core::{args, effect_cached, effect_export_member};
