//! Upstream's four suites (INT-156): their cases, and a case through its
//! runner. The runners are upstream's own sources at the pin, which
//! `build.rs` exports with their compile calls named through
//! `crate::engine`; what is written here is only how one case is given to
//! each.

use std::path::{Path, PathBuf};

use crate::engine::{self, Calls, Expected, Through};

/// A case: a fixture, a snapshot test, a test262 case or a TypeScript case.
#[derive(Clone, Debug)]
pub struct Case {
    /// Its suite and its path in it, or a snapshot test's file and name.
    pub name: String,
    pub suite: Suite,
    source: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Suite {
    Fixtures,
    Snapshots,
    Test262,
    TypeScript,
}

impl Suite {
    pub const ALL: [Self; 4] = [
        Self::Fixtures,
        Self::Snapshots,
        Self::Test262,
        Self::TypeScript,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fixtures => "fixtures",
            Self::Snapshots => "snapshots",
            Self::Test262 => "test262",
            Self::TypeScript => "typescript",
        }
    }
}

#[derive(Clone, Debug)]
enum Source {
    /// A fixture's file, or the directory of its modules or packages.
    Fixture(PathBuf),
    Snapshot {
        test: fn(),
        /// The snapshot's file; a test that asserts none has no such file.
        file: PathBuf,
    },
    Test262(PathBuf),
    TypeScript(PathBuf),
}

/// What a case states of its diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct States {
    /// Whether it expects any.
    pub diagnostics: bool,
    /// Whether it states its warnings too: `expect-warning`, a count of
    /// every diagnostic, or a snapshot.
    pub warnings: bool,
}

/// A divergence of a TypeScript case from `tsc`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Divergence {
    pub line: usize,
    /// `type`, `missed` (an error of `tsc`'s) or `extra` (one of ours).
    pub kind: &'static str,
    /// The expression and our type of it, or the code `tsc` reports; empty
    /// for an extra error, whose words are each front end's own.
    pub what: String,
}

/// What a TypeScript case compares with `tsc`'s baselines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    /// How many expressions of `tsc`'s it compares: those the tree holds as
    /// often on their line.
    pub compared: usize,
    pub divergences: Vec<Divergence>,
}

/// A case run through one front end.
#[derive(Debug)]
pub struct Run {
    /// Whether upstream's runner passes it, and otherwise what it says.
    pub result: Result<(), String>,
    pub calls: Calls,
    /// Of a TypeScript case that its runner could compare.
    pub comparison: Option<Comparison>,
}

/// What the runs of a thread share: the runtimes of the runners.
pub struct Runners {
    fixtures: fixtures::Runtime,
    test262: test262::Runtime,
    tokio: tokio::runtime::Runtime,
}

impl Runners {
    pub fn new() -> Self {
        Self {
            fixtures: fixtures::Runtime::new(),
            test262: test262::Runtime::new(),
            tokio: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a tokio runtime"),
        }
    }
}

/// Every case of the four suites, each suite's in name order.
pub fn cases() -> Vec<Case> {
    let interpreter = Path::new(env!("UPSTREAM_INTERPRETER_DIR"));
    let conformance = Path::new(env!("UPSTREAM_CONFORMANCE_DIR"));
    let mut cases = Vec::new();
    for path in fixtures::cases() {
        cases.push(Case {
            name: named(Suite::Fixtures, &interpreter.join("tests/fixtures"), &path),
            suite: Suite::Fixtures,
            source: Source::Fixture(path),
        });
    }
    for (file, tests) in [
        ("diagnostic_snapshots", diagnostic_snapshots::TESTS),
        (
            "package_diagnostic_snapshots",
            package_diagnostic_snapshots::TESTS,
        ),
    ] {
        for (test, function) in tests {
            cases.push(Case {
                name: format!("{}/{file}/{test}", Suite::Snapshots.name()),
                suite: Suite::Snapshots,
                source: Source::Snapshot {
                    test: *function,
                    file: interpreter.join(format!("tests/snapshots/{file}__{test}.snap")),
                },
            });
        }
    }
    for path in test262::cases() {
        cases.push(Case {
            name: named(Suite::Test262, &conformance.join("cases"), &path),
            suite: Suite::Test262,
            source: Source::Test262(path),
        });
    }
    for path in typescript::cases() {
        cases.push(Case {
            name: named(Suite::TypeScript, &conformance.join("typescript"), &path),
            suite: Suite::TypeScript,
            source: Source::TypeScript(path),
        });
    }
    cases
}

/// `<suite>/<path in the suite's directory>`.
fn named(suite: Suite, directory: &Path, path: &Path) -> String {
    let path = path.strip_prefix(directory).expect("a path of the suite");
    format!("{}/{}", suite.name(), path.display())
}

impl Case {
    /// Whether the case is several files, so that a place in it names one.
    pub fn is_directory(&self) -> bool {
        matches!(&self.source, Source::Fixture(path) if path.is_dir())
    }

    pub fn states(&self) -> Result<States, String> {
        match &self.source {
            Source::Fixture(path) => fixtures::states(path),
            // A test of no snapshot asserts by itself.
            Source::Snapshot { file, .. } => Ok(States {
                diagnostics: file.exists(),
                warnings: file.exists(),
            }),
            Source::Test262(path) => test262::states(&read(path)),
            // It states `tsc`'s, which its runner compares.
            Source::TypeScript(_) => Ok(States::default()),
        }
    }

    /// Runs the case as upstream's runner runs it, its compile calls
    /// through `through` and held to `expected`.
    pub fn run(&self, through: Through, expected: Option<Expected>, runners: &Runners) -> Run {
        let mut comparison = None;
        let (result, calls) = engine::with_front_end(through, expected, || match &self.source {
            Source::Fixture(path) => runners.fixtures.run(path, &runners.tokio),
            Source::Snapshot { test, file } => {
                engine::insta::against(std::fs::read_to_string(file).ok(), *test)
            }
            Source::Test262(path) => runners.test262.run(path, &runners.tokio),
            Source::TypeScript(path) => {
                let compared = typescript::run(path)?;
                let result = compared.1;
                comparison = Some(compared.0);
                result
            }
        });
        Run {
            result: result.unwrap_or_else(|panic| Err(format!("panicked: {panic}"))),
            calls,
            comparison,
        }
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

// Upstream's text, held to upstream's lints.
#[allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]
mod fixtures {
    include!(concat!(
        env!("UPSTREAM_INTERPRETER_DIR"),
        "/tests/fixtures.rs"
    ));

    pub struct Runtime(PreparedRuntime);

    impl Runtime {
        pub fn new() -> Self {
            Self(PreparedRuntime::new().expect("the fixtures' runtime"))
        }

        pub fn run(&self, case: &Path, tokio: &tokio::runtime::Runtime) -> Result<(), String> {
            run_one(case, &self.0, tokio).map_err(|failure| match failure {
                Failure::Failed(message) => message,
                Failure::Rewritten(_) => {
                    "SUBMILLI_UPDATE_FIXTURES rewrote the exported case: unset it, and build again"
                        .to_string()
                }
            })
        }
    }

    /// The full suite (`SUBMILLI_FULL_TEST`).
    pub fn cases() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        collect(Path::new(FIXTURE_DIR), &mut paths);
        paths.sort();
        paths
    }

    /// The directives of the case's sources, which `run_one` merges.
    pub fn states(path: &Path) -> Result<super::States, String> {
        let mut files = vec![path.to_path_buf()];
        if path.is_dir() {
            files.clear();
            collect_source_files(path, &mut files);
        }
        let mut expectations = Expectations::default();
        for file in files {
            expectations.add_source(&file, &super::read(&file))?;
        }
        Ok(super::States {
            diagnostics: expectations.state_diagnostics(),
            warnings: expectations.state_warnings(),
        })
    }
}

#[allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]
mod diagnostic_snapshots {
    include!(concat!(
        env!("UPSTREAM_INTERPRETER_DIR"),
        "/tests/diagnostic_snapshots.rs"
    ));
}

#[allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]
mod package_diagnostic_snapshots {
    include!(concat!(
        env!("UPSTREAM_INTERPRETER_DIR"),
        "/tests/package_diagnostic_snapshots.rs"
    ));
}

#[allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]
mod test262 {
    include!(concat!(
        env!("UPSTREAM_CONFORMANCE_DIR"),
        "/tests/conformance.rs"
    ));

    pub fn cases() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        collect(&Path::new(ROOT).join("cases"), &mut paths);
        paths.sort();
        paths
    }

    pub fn states(source: &str) -> Result<super::States, String> {
        Ok(super::States {
            diagnostics: !parse_directives(source)?.expect_errors.is_empty(),
            warnings: false,
        })
    }

    pub struct Runtime {
        prepared: PreparedRuntime,
        /// `harness.ts`, which every case is compiled after.
        harness: String,
    }

    impl Runtime {
        pub fn new() -> Self {
            Self {
                prepared: PreparedRuntime::new().expect("test262's runtime"),
                harness: super::read(&Path::new(ROOT).join("harness.ts")),
            }
        }

        /// `run_case`, a known gap of upstream's (`expect-fail`) passing
        /// whether the case fails or not: the runner's own error for a gap
        /// that closed is about upstream's directive.
        pub fn run(&self, case: &Path, tokio: &tokio::runtime::Runtime) -> Result<(), String> {
            match run_case(case, &self.harness, &self.prepared, tokio) {
                Ok(CaseOutcome::Passed | CaseOutcome::KnownGap) => Ok(()),
                Err(message) if message.starts_with("marked `expect-fail: ") => Ok(()),
                Err(message) => Err(message),
            }
        }
    }
}

#[allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]
mod typescript {
    include!(concat!(
        env!("UPSTREAM_CONFORMANCE_DIR"),
        "/tests/typescript.rs"
    ));

    /// `find_cases`, whatever the environment variables it narrows by hold.
    pub fn cases() -> Vec<PathBuf> {
        let mut cases = Vec::new();
        let is_case = &mut |path: &Path| path.extension().is_some_and(|name| name == "ts");
        collect_files(&Path::new(ROOT).join("typescript"), is_case, &mut cases);
        cases.sort();
        cases
    }

    /// What the case compares, and the runner's comparison of it with the
    /// divergences upstream committed for the case.
    #[allow(clippy::type_complexity)]
    pub fn run(case: &Path) -> Result<(super::Comparison, Result<(), String>), String> {
        let report = compare_case(case)?;
        let divergence = |line, kind, what| super::Divergence { line, kind, what };
        let types = report
            .type_divergences
            .iter()
            .map(|one| divergence(one.line, "type", format!("{}: {}", one.text, one.ours)));
        let missed = report
            .missed_errors
            .iter()
            .map(|one| divergence(one.error.line, "missed", one.error.code.to_string()));
        let extra = report
            .extra_errors
            .iter()
            .map(|one| divergence(one.line, "extra", String::new()));
        let mut divergences: Vec<_> = types.chain(missed).chain(extra).collect();
        divergences.sort();
        let comparison = super::Comparison {
            compared: report.compared.len(),
            divergences,
        };
        let result = check_divergences(case, &report, false).map_or(Ok(()), Err);
        Ok((comparison, result))
    }
}
