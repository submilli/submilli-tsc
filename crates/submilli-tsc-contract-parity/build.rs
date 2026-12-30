//! Exports upstream's test suites at the contract pin for the `upstream`
//! test (INT-156, D-1005): the runners' sources, the cases and the
//! snapshots, read from the pinned commit of the reference checkout
//! (`CONTRACT_PIN` of `scripts/fetch-references.sh`), never from its
//! working tree, into `$OUT_DIR/upstream`.
//!
//! The runners are upstream's own text. Three things are rewritten, none of
//! them in what a runner does:
//!
//! - the crate they compile through: `submilli_engine::…` (and its alias
//!   `interpreter::…`) becomes `crate::engine::…`, the engine with its
//!   compile calls swapped (`tests/upstream/engine.rs`), and `insta::…` its
//!   stand-in there;
//! - the directory they read the cases from, `CARGO_MANIFEST_DIR`, becomes
//!   the exported crate's;
//! - a line `#[test]` goes, as the `upstream` test drives the cases one by one, and
//!   a leading `//!` becomes `//`, which `include!` needs.
//!
//! A re-pin moves the suites with the engine; a line that still names the
//! engine by another path after the rewrite fails the build, and a case that
//! compiles nothing through the swapped calls fails the test
//! (`tests/upstream/outcome.rs`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REFERENCES: &str = "../../scripts/fetch-references.sh";

/// The files of upstream's repository the suites are made of.
const EXPORTED: &[&str] = &[
    "crates/interpreter/tests/fixtures",
    "crates/interpreter/tests/fixtures.rs",
    "crates/interpreter/tests/support/expectations.rs",
    "crates/interpreter/tests/snapshots",
    "crates/interpreter/tests/diagnostic_snapshots.rs",
    "crates/interpreter/tests/package_diagnostic_snapshots.rs",
    "crates/conformance/harness.ts",
    "crates/conformance/cases",
    "crates/conformance/typescript",
    "crates/conformance/tests",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={REFERENCES}");
    println!("cargo::rerun-if-env-changed=SUBMILLI_PUBLIC_DIR");
    // With it set, upstream's runner writes its result into the export: a
    // build without it exports the case again.
    println!("cargo::rerun-if-env-changed=SUBMILLI_UPDATE_FIXTURES");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let root = out.join("upstream");
    export(&checkout(), &pin(), &root);

    let interpreter = root.join("crates/interpreter");
    let conformance = root.join("crates/conformance");
    println!(
        "cargo::rustc-env=UPSTREAM_INTERPRETER_DIR={}",
        interpreter.display()
    );
    println!(
        "cargo::rustc-env=UPSTREAM_CONFORMANCE_DIR={}",
        conformance.display()
    );
    let engine = ("submilli_engine", "UPSTREAM_INTERPRETER_DIR");
    let alias = ("interpreter", "UPSTREAM_CONFORMANCE_DIR");
    for (file, (crate_name, directory), added) in [
        (
            interpreter.join("tests/fixtures.rs"),
            engine,
            Added::Nothing,
        ),
        (
            interpreter.join("tests/support/expectations.rs"),
            engine,
            Added::States,
        ),
        (
            interpreter.join("tests/diagnostic_snapshots.rs"),
            engine,
            Added::SnapshotTests,
        ),
        (
            interpreter.join("tests/package_diagnostic_snapshots.rs"),
            engine,
            Added::SnapshotTests,
        ),
        (
            conformance.join("tests/conformance.rs"),
            alias,
            Added::Nothing,
        ),
        (
            conformance.join("tests/typescript.rs"),
            alias,
            Added::Nothing,
        ),
        (
            conformance.join("tests/support/case_errors.rs"),
            alias,
            Added::Nothing,
        ),
        (
            conformance.join("tests/support/typed_reachability.rs"),
            alias,
            Added::Nothing,
        ),
    ] {
        let source = read(&file);
        let mut adapted = adapt(&source, crate_name, directory);
        if let Some(line) = unswapped(&adapted) {
            panic!(
                "{} names the engine or its own directory: {line}",
                file.display()
            );
        }
        match added {
            Added::Nothing => {}
            Added::SnapshotTests => adapted.push_str(&snapshot_tests(&source)),
            Added::States => adapted.push_str(STATES),
        }
        std::fs::write(&file, adapted)
            .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    }
}

/// What is written after a runner's text, for `suites.rs` to call.
enum Added {
    Nothing,
    SnapshotTests,
    States,
}

/// What a fixture's directives state, which upstream's reader of them keeps
/// to itself.
const STATES: &str = "
impl Expectations {
    /// Whether they expect a diagnostic.
    pub(crate) fn state_diagnostics(&self) -> bool {
        self.count.is_some() || self.expected().next().is_some()
    }

    /// Whether they state the warnings too, by a line or by the count.
    pub(crate) fn state_warnings(&self) -> bool {
        self.count.is_some() || self.expected().any(|one| !one.is_error())
    }
}
";

/// The contract's pin, the `CONTRACT_PIN=` line of `REFERENCES`.
fn pin() -> String {
    read(Path::new(REFERENCES))
        .lines()
        .find_map(|line| line.strip_prefix("CONTRACT_PIN="))
        .unwrap_or_else(|| panic!("no CONTRACT_PIN in {REFERENCES}"))
        .to_string()
}

/// The reference checkout of upstream's repository, where
/// `scripts/fetch-references.sh` keeps it.
fn checkout() -> PathBuf {
    if let Some(directory) = std::env::var_os("SUBMILLI_PUBLIC_DIR") {
        return directory.into();
    }
    let home = std::env::var_os("HOME").expect("HOME, or SUBMILLI_PUBLIC_DIR");
    Path::new(&home).join("git/submilli-public")
}

/// Writes `EXPORTED` of the commit `pin` under `root`, which it empties.
fn export(checkout: &Path, pin: &str, root: &Path) {
    let missing = || {
        format!(
            "upstream's tests at {pin} from {}: run scripts/fetch-references.sh",
            checkout.display()
        )
    };
    if root.exists() {
        std::fs::remove_dir_all(root).expect("the export of an earlier build");
    }
    std::fs::create_dir_all(root).expect("the export's directory");
    let mut archive = Command::new("git")
        .arg("-C")
        .arg(checkout)
        .args(["archive", "--format=tar", pin, "--"])
        .args(EXPORTED)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", missing()));
    let tar = archive.stdout.take().expect("the archive is piped");
    let unpacked = Command::new("tar")
        .arg("-xf")
        .arg("-")
        .arg("-C")
        .arg(root)
        .stdin(tar)
        .status()
        .expect("tar runs");
    let archived = archive.wait().expect("git runs");
    assert!(archived.success() && unpacked.success(), "{}", missing());
}

/// `source` compiled through `crate::engine` in the place of `crate_name`,
/// its cases read from the directory `directory` names.
fn adapt(source: &str, crate_name: &str, directory: &str) -> String {
    let mut adapted = String::with_capacity(source.len());
    for line in source.lines() {
        if line == "#[test]" {
            continue;
        }
        if let Some(text) = line.strip_prefix("//!") {
            adapted.push_str("//");
            adapted.push_str(text);
        } else {
            adapted.push_str(line);
        }
        adapted.push('\n');
    }
    adapted
        .replace(&format!("{crate_name}::"), "crate::engine::")
        .replace("insta::", "crate::engine::insta::")
        .replace(
            "env!(\"CARGO_MANIFEST_DIR\")",
            &format!("env!(\"{directory}\")"),
        )
}

/// A line of the adapted `source` that still reaches the engine past
/// `crate::engine`, or the directory of the crate it is compiled in: a form
/// [`adapt`] does not know, by which a case would run upstream's front end
/// in the place of ours.
fn unswapped(source: &str) -> Option<&str> {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .find(|line| {
            ["submilli_engine", "CARGO_MANIFEST_DIR", "interpreter::"]
                .iter()
                .any(|name| line.contains(name))
                || line.trim_start().starts_with("use interpreter")
                || line.contains("extern crate")
        })
}

/// The table of the snapshot tests of `source`, by name.
fn snapshot_tests(source: &str) -> String {
    let mut tests = source
        .lines()
        .zip(source.lines().skip(1))
        .filter(|(attribute, _)| *attribute == "#[test]")
        .map(|(_, function)| {
            function
                .strip_prefix("fn ")
                .and_then(|rest| rest.strip_suffix("() {"))
                .unwrap_or_else(|| panic!("a test's function: {function}"))
        })
        .peekable();
    assert!(tests.peek().is_some(), "no snapshot test");
    let entries: String = tests
        .map(|name| format!("    (\"{name}\", {name}),\n"))
        .collect();
    format!(
        "\n/// The tests of this file.\npub(crate) const TESTS: &[(&str, fn())] = &[\n{entries}];\n"
    )
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}
