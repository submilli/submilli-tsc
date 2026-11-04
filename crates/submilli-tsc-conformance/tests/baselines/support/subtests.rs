//! The Go `t.Run` subtest runner and the internal/repo/paths.go helpers that
//! the unit test ports share.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Go `t.Run` subtests of one Go test function. A subtest fails when its
/// closure returns `Err` or panics (Go `t.Fatal`, `t.Errorf`, `assert.*`).
/// `finish` panics once with every failure.
pub(crate) struct Subtests {
    test: &'static str,
    ran: usize,
    failures: Vec<String>,
}

impl Subtests {
    pub(crate) fn new(test: &'static str) -> Subtests {
        Subtests {
            test,
            ran: 0,
            failures: Vec::new(),
        }
    }

    /// Go `t.Run(name, f)`. A nested Go name is joined with "/".
    pub(crate) fn run(&mut self, name: &str, f: impl FnOnce() -> Result<(), String>) {
        self.ran += 1;
        let result = match catch_unwind(AssertUnwindSafe(f)) {
            Ok(result) => result,
            Err(payload) => Err(format!("panic: {}", panic_message(payload.as_ref()))),
        };
        if let Err(message) = result {
            self.failures
                .push(format!("--- FAIL: {}/{name}\n{message}", self.test));
        }
    }

    pub(crate) fn finish(self) {
        if !self.failures.is_empty() {
            panic!(
                "{} of {} subtests of {} failed:\n\n{}",
                self.failures.len(),
                self.ran,
                self.test,
                self.failures.join("\n\n")
            );
        }
    }
}

/// The message of a caught panic.
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        return (*s).to_string();
    }
    if let Some(s) = payload.downcast_ref::<String>() {
        return s.clone();
    }
    "<non-string panic payload>".to_string()
}

/// The parts of internal/repo/paths.go that these tests use.
pub(crate) mod repo {
    use std::path::PathBuf;

    // Go: repo/paths.go:42 RootPath
    // PORT: Go finds go.mod above the test source file (`tsc/` at the
    // microsoft/TypeScript layout). The port uses the pinned Go checkout
    // (env TS_PIN_DIR).
    pub(crate) fn root_path() -> PathBuf {
        crate::support::baseline::pin_dir()
    }

    // Go: repo/paths.go:50 TestDataPath
    pub(crate) fn test_data_path() -> PathBuf {
        crate::support::baseline::test_data_path()
    }
}
