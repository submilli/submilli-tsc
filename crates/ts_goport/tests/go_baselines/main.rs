//! Rust port of the pinned typescript-go baseline tests: the compiler runner and the unit tests, and the port-only checks of
//! projects that ran through `tsc` (`project_checks`). Each generated
//! baseline is compared byte for byte with `testdata/baselines/reference`
//! of the Go checkout. The execute/tsctests baselines (tsc, tsbuild,
//! tscWatch, tsbuildWatch) went with the command line (DEL-004).
//!
//! Run: `cargo test --release -p ts_goport --test go_baselines`.
//! `test = false` keeps it out of `cargo test --workspace`: it needs the Go
//! checkout (`TS_GO_REPO`, see `support::baseline`).
//! `TS_BASELINE_LOCAL=1` also writes each generated baseline under
//! `support::baseline::DEFAULT_LOCAL_ROOT`.

// The support modules port whole Go packages; the tests use only part of
// them. The Go-shaped code does not follow the workspace's pedantic lints,
// and keeps Go's nested `if`s and inline function types.
#![allow(
    clippy::pedantic,
    clippy::collapsible_if,
    clippy::type_complexity,
    dead_code
)]
mod compiler_runner;
mod project_checks;
mod support;
mod units_emit;
mod units_platform;

/// Child process entry of `support::project_check`. Returns at once unless
/// a project check started it.
#[test]
fn __project_check_child() {
    let ast = ts_goport::ast::Ast::registry();
    support::project_check::project_check_child_entry(ast);
}
