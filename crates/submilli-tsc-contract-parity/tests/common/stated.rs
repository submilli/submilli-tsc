//! What a run test states of its run in its leading comment lines:
//! `// result: <value>`, the result of `main` (`undefined` for none);
//! `// console: <line>`, one per line the script prints, in order;
//! `// throws: <text>`, for a script whose run fails, a text of the
//! failure. What it states is what the program means in TypeScript:
//! JavaScript's result.

use super::back_end::Run;
use super::ledger::NO_RESULT;

/// What a script states of its run.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Stated {
    /// `// result: <value>`.
    pub result: Option<String>,
    /// The `// console: <line>` lines, each with its line break.
    pub console: String,
    /// `// throws: <text>`.
    pub throws: Option<String>,
}

impl Stated {
    /// What `source` states in its leading comment lines.
    pub fn of(source: &str) -> Self {
        let mut stated = Self::default();
        for line in source.lines().take_while(|line| line.starts_with("//")) {
            if let Some(result) = line.strip_prefix("// result: ") {
                stated.result = Some(result.to_string());
            } else if let Some(text) = line.strip_prefix("// throws: ") {
                stated.throws = Some(text.to_string());
            } else if let Some(printed) = line.strip_prefix("// console:") {
                stated
                    .console
                    .push_str(printed.strip_prefix(' ').unwrap_or(printed));
                stated.console.push('\n');
            }
        }
        stated
    }

    /// Whether the script states its result or the failure of its run,
    /// one of the two. A failure must name a text: every failure
    /// contains an empty one, which would hold the run to nothing (the
    /// ledger refuses such a failure too).
    pub fn is_complete(&self) -> bool {
        let names_its_failure = self
            .throws
            .as_ref()
            .is_none_or(|text| !text.trim().is_empty());
        self.result.is_some() != self.throws.is_some() && names_its_failure
    }

    /// Whether `run` is what the script states.
    pub fn is(&self, run: &Run) -> bool {
        let Run::Ran(output) = run else {
            return false;
        };
        let outcome = match (&output.outcome, &self.throws, &self.result) {
            (Err(failure), Some(text), None) => failure.contains(text.as_str()),
            (Ok(value), None, Some(result)) => value.as_deref().unwrap_or(NO_RESULT) == result,
            _ => false,
        };
        outcome && output.console == self.console
    }
}
