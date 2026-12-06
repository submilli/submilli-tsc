//! The ledger of upstream defects (D-190): the run tests whose program
//! the engine at the pin rejects (its Submilli rules or its back end) or
//! runs unlike JavaScript,
//! `tests/lowering/upstream-defects.tsv`.
//!
//! A run test states what the program means in TypeScript, which is
//! JavaScript's result. Where the pinned back end fails our tree, the
//! test is listed here with the upstream issue and the failure the back
//! end gives, and the gate holds it to that failure: a listed test that
//! passes fails the gate, so the re-pin that brings the fix removes the
//! entry, and one that fails otherwise fails it too. Nothing is skipped:
//! every listed test runs. Our own refusal of a program is never a
//! recorded failure.
//!
//! One entry a line, its fields separated by a tab:
//!
//! - the test: a script of `tests/lowering/` by its file name, or a case
//!   of `tests/limits.rs` as `limits/<name>`, of `tests/callers.rs` as
//!   `callers/<name>` or of `tests/packages.rs` as `packages/<case>` (its
//!   directory under `tests/packages/`);
//! - the upstream issue (`SUB-<n>`);
//! - how far the run gets: `codegen` (the engine rejects our tree: its
//!   Submilli rules, `capture`, `desugar` or `codegen`), `load` (its engine does not load the
//!   module), `throws` (the run fails) or `result` (the run ends);
//! - the failure: a text the stage's failure contains (`codegen`, `load`,
//!   `throws`), or `main`'s result (`result`; `undefined` for none);
//! - for a run (`throws`, `result`), what it prints: the whole console
//!   text with each line break written `\n`, or `(nothing)`.
//!
//! An entry of a run records the whole run, its outcome and its console,
//! so a listed test is held in both, also in the one that agrees with
//! what the test states. A line that starts with `#` is a comment.

use std::collections::BTreeMap;

use super::back_end::Run;

const LEDGER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/lowering/upstream-defects.tsv"
);

/// What a script states as `main`'s result when `main` gives none.
pub const NO_RESULT: &str = "undefined";

/// How an entry writes a run that prints nothing.
const NO_CONSOLE: &str = "(nothing)";

/// The failure the pinned back end gives a listed test: where its
/// compile stops, or the whole run it makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Codegen(String),
    Load(String),
    Throws { text: String, console: String },
    Result { value: String, console: String },
}

impl Failure {
    /// Whether `run` is this failure.
    pub fn is(&self, run: &Run) -> bool {
        match (self, run) {
            (Self::Codegen(text), Run::Rejected(rejected)) => rejected.contains(text.as_str()),
            (Self::Load(text), Run::Unloaded(unloaded)) => unloaded.contains(text.as_str()),
            (Self::Throws { text, console }, Run::Ran(output)) => {
                output.console == *console
                    && output
                        .outcome
                        .as_ref()
                        .is_err_and(|thrown| thrown.contains(text.as_str()))
            }
            (Self::Result { value, console }, Run::Ran(output)) => {
                output.console == *console
                    && output
                        .outcome
                        .as_ref()
                        .is_ok_and(|result| result.as_deref().unwrap_or(NO_RESULT) == value)
            }
            _ => false,
        }
    }
}

/// An entry: the upstream issue and the recorded failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defect {
    pub issue: String,
    pub failure: Failure,
}

/// The entries of the ledger, by test.
#[derive(Debug, Default)]
pub struct Ledger {
    entries: BTreeMap<String, Defect>,
}

impl Ledger {
    /// The ledger of the parity crate.
    pub fn read() -> Self {
        let text = std::fs::read_to_string(LEDGER).expect("the ledger of upstream defects");
        Self::parse(&text).unwrap_or_else(|error| panic!("{LEDGER}: {error}"))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut entries = BTreeMap::new();
        for (index, line) in text.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |problem: &str| format!("line {}: {problem}", index + 1);
            let fields: Vec<&str> = line.split('\t').collect();
            let (test, issue, stage, failure, console) = match fields[..] {
                [test, issue, stage, failure] => (test, issue, stage, failure, None),
                [test, issue, stage, failure, console] => {
                    (test, issue, stage, failure, Some(console))
                }
                _ => return Err(at("an entry has four or five fields separated by tabs")),
            };
            let digits = issue.strip_prefix("SUB-").unwrap_or("");
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(at("an entry names its upstream issue, `SUB-<n>`"));
            }
            // A failure that any text contains would hold a test to
            // nothing.
            if failure.is_empty() {
                return Err(at("an entry records its failure"));
            }
            let printed = |console: Option<&str>| match console {
                None | Some("") => Err(at("an entry of a run records what the run prints")),
                Some(NO_CONSOLE) => Ok(String::new()),
                Some(console) => Ok(console.replace("\\n", "\n")),
            };
            let failure = match (stage, console) {
                ("codegen", None) => Failure::Codegen(failure.to_string()),
                ("load", None) => Failure::Load(failure.to_string()),
                ("codegen" | "load", Some(_)) => {
                    return Err(at("a compile that stops prints nothing"));
                }
                ("throws", console) => Failure::Throws {
                    text: failure.to_string(),
                    console: printed(console)?,
                },
                ("result", console) => Failure::Result {
                    value: failure.to_string(),
                    console: printed(console)?,
                },
                _ => return Err(at("an unknown stage")),
            };
            let defect = Defect {
                issue: issue.to_string(),
                failure,
            };
            if entries.insert(test.to_string(), defect).is_some() {
                return Err(at("a test is listed twice"));
            }
        }
        Ok(Self { entries })
    }

    /// The entry of `test`, when it is listed.
    pub fn defect(&self, test: &str) -> Option<&Defect> {
        self.entries.get(test)
    }

    /// The listed tests, in name order.
    pub fn tests(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// Holds `run`, the run of `test`, to the gate's rule: `passes` says
    /// whether the run is what the test states. An unlisted test passes; a
    /// listed one gives its recorded failure. Our own refusal of the
    /// program is neither.
    pub fn hold(&self, test: &str, run: &Run, passes: bool) -> Result<(), String> {
        if let Run::Refused(diagnostics) = run {
            return Err(format!("our front end reports {diagnostics}"));
        }
        match (self.defect(test), passes) {
            (None, true) => Ok(()),
            (None, false) => Err(format!("the run gives {}", shortened(run))),
            (Some(defect), true) => Err(format!(
                "the test passes, and the ledger lists it under {}: the back end has the fix, so remove its entry (and the `runtime` row, if this was its last test)",
                defect.issue
            )),
            (Some(defect), false) if defect.failure.is(run) => Ok(()),
            (Some(defect), false) => Err(format!(
                "the ledger records {:?} under {}, and the run gives {}",
                defect.failure,
                defect.issue,
                shortened(run)
            )),
        }
    }
}

/// `run` printed, up to a length a failure message can carry.
fn shortened(run: &Run) -> String {
    format!("{run:?}").chars().take(1500).collect()
}
