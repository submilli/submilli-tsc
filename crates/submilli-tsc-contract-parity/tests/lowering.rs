//! The first lowering through upstream's back end (INT-004, D-154, D-167):
//! for every script under `tests/lowering/`,
//!
//! - our front end accepts it, and our typed AST, converted to upstream's
//!   types, passes upstream's `capture`, `desugar` and
//!   `codegen_with_type_info`;
//! - the module, run as upstream's fixture runner runs a script
//!   (`crates/interpreter/tests/fixtures.rs` at the pin), gives the result
//!   the script states on its first line (`// result: <value>`). A script
//!   that checks itself states `0` and returns the number of the first of
//!   its checks that fails.
//!
//! Our tree is not compared with what upstream's front end would build: it
//! is tested on its own (D-167).

mod common;

use std::path::{Path, PathBuf};

use common::back_end::{Runtime, dependencies, run_ours};
use common::on_big_stack;
use submilli_tsc_contract_parity::up;

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/lowering");

/// The scripts, in name order.
fn scripts() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(SCRIPTS)
        .expect("the scripts' directory")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    paths
}

/// The expected result a script states on its first line.
fn expected_result(source: &str) -> Option<String> {
    source
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("// result: "))
        .map(str::to_string)
}

fn check_script(
    path: &Path,
    runtime: &Runtime,
    dependencies: &[up::PackageDeclaration],
) -> Result<(), String> {
    let source = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("script.ts")
        .to_string();
    let output = run_ours(&source, &filename, runtime, dependencies)?;
    match expected_result(&source) {
        Some(expected) if output.value.as_deref() == Some(expected.as_str()) => Ok(()),
        expected => Err(format!(
            "the run gives {output:?}, the script states {expected:?}"
        )),
    }
}

#[test]
fn our_typed_asts_compile_through_upstreams_back_end_and_run_as_they_state() {
    let paths = scripts();
    assert!(!paths.is_empty(), "the first lowering's scripts");
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let dependencies = dependencies();
        paths
            .iter()
            .filter_map(|path| {
                check_script(path, &runtime, &dependencies)
                    .err()
                    .map(|failure| format!("--- {}:\n{failure}", path.display()))
            })
            .collect::<Vec<_>>()
    });
    assert!(
        failures.is_empty(),
        "{} of the scripts fail:\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}
