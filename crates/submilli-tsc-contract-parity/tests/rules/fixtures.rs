//! Upstream's fixtures of the engine's rules at the contract pin (INT-008,
//! D-763), copied under `rules/fixtures/` from
//! `crates/interpreter/tests/fixtures/`: the packages of `check_discipline/`
//! and `package_rules/` (but `enum_dependency_exhaustive`, a graph of
//! packages, which `packages.rs` runs), `multi/exported_docs_*` and the
//! private-type packages of `multi/errors/`, the scripts of `doc_comments/`
//! and `doc_callable_members.ts`.
//!
//! Each compiles through both front ends as upstream's runner compiles it
//! (a directory a package of its files' modules, rooted at `lib`; a file a
//! script), and the engine's results on our tree are compared with its
//! results on its own front end's (`harness`). Then upstream's own
//! expectations, its leading `// expect-error:`, `// expect-warning:` and
//! `// expect-error-count:` lines, hold of ours as its runner holds them,
//! unless the case is listed in `fixture-outcomes.tsv`, one line a case,
//! `<case>\t<cause>\t<errors>\t<why>`: our check stops with exactly the
//! errors listed (` ;; ` between, none for `-`), which are TypeScript's,
//! and where `<cause>` is not `-` the engine's results on our tree differ
//! for that recorded cause (`harness::expect_difference`). A listed case
//! that no longer gives its outcome fails.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use submilli_front_end::{Diagnostic, Severity};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rules/fixtures");

/// The cases whose outcome on ours is not upstream's expectations.
const OUTCOMES: &str = include_str!("fixture-outcomes.tsv");

/// How many cases there are at least: one that goes missing is noticed.
const CASES_AT_LEAST: usize = 84;

/// Upstream's expectations of a case (`parse_expectations` of its runner):
/// from each file's leading comment lines.
#[derive(Default)]
struct Expectations {
    count: Option<usize>,
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl Expectations {
    fn read(&mut self, source: &str) {
        for line in source.lines().take_while(|line| {
            let line = line.trim_start();
            line.is_empty() || line.starts_with("//")
        }) {
            if let Some((_, count)) = line.split_once("// expect-error-count:") {
                self.count = Some(count.trim().parse().expect("a count"));
            }
            if let Some((_, needle)) = line.split_once("// expect-error:")
                && !needle.trim().is_empty()
            {
                self.errors.push(needle.trim().to_string());
            }
            if let Some((_, needle)) = line.split_once("// expect-warning:")
                && !needle.trim().is_empty()
            {
                self.warnings.push(needle.trim().to_string());
            }
        }
    }

    /// Whether `diagnostics` meet them, as upstream's runner decides: the
    /// count of every diagnostic, an error where one is expected, each
    /// needle in some diagnostic's message, help or notes.
    fn unmet(&self, diagnostics: &[Diagnostic]) -> Option<String> {
        if let Some(count) = self.count
            && diagnostics.len() != count
        {
            return Some(format!("{} diagnostics, not {count}", diagnostics.len()));
        }
        let errors = diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error);
        if errors && self.errors.is_empty() && self.count.is_none() {
            return Some("errors where none is expected".to_string());
        }
        if !errors && !self.errors.is_empty() {
            return Some("no error where one is expected".to_string());
        }
        self.errors
            .iter()
            .chain(&self.warnings)
            .find(|needle| {
                !diagnostics.iter().any(|diagnostic| {
                    diagnostic.message.contains(needle.as_str())
                        || diagnostic
                            .help
                            .iter()
                            .any(|help| help.contains(needle.as_str()))
                        || diagnostic
                            .notes
                            .iter()
                            .any(|(_, note)| note.contains(needle.as_str()))
                })
            })
            .map(|needle| format!("no diagnostic holds {needle:?}"))
    }
}

/// Every case under `dir`: a directory with a root module (`lib.ts`,
/// `lib.subm`) is one package, any other is walked; a file is a script.
fn cases(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("the fixtures")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if path.join("lib.ts").is_file() || path.join("lib.subm").is_file() {
                out.push(path);
            } else {
                cases(&path, out);
            }
        } else if path
            .extension()
            .is_some_and(|extension| extension == "ts" || extension == "subm")
        {
            out.push(path);
        }
    }
}

/// The modules of the package `dir`: each file by its name without its
/// extension.
fn modules(dir: &Path) -> Vec<(String, String)> {
    let mut modules: Vec<(String, String)> = std::fs::read_dir(dir)
        .expect("the package")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.is_file())
        .map(|path| {
            let module = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .expect("a module name")
                .to_string();
            (module, std::fs::read_to_string(&path).expect("a module"))
        })
        .collect();
    modules.sort();
    modules
}

/// A listed case's outcome.
struct Outcome {
    cause: Option<&'static str>,
    errors: Vec<&'static str>,
}

fn outcomes() -> BTreeMap<&'static str, Outcome> {
    OUTCOMES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 4, "a line of four fields: {line}");
            let cause = (fields[1] != "-").then_some(fields[1]);
            let errors = if fields[2] == "-" {
                Vec::new()
            } else {
                fields[2].split(" ;; ").collect()
            };
            (fields[0], Outcome { cause, errors })
        })
        .collect()
}

/// The cause a listed case names, as `harness` words it.
fn cause_text(cause: &str) -> crate::harness::Cause {
    match cause {
        "typescript-rejects" => crate::harness::TYPESCRIPT_REJECTS,
        "held-chain" => crate::harness::HELD_CHAIN,
        "built-in-constructed" => crate::harness::BUILT_IN_CONSTRUCTED,
        "alias-reference" => crate::harness::ALIAS_REFERENCE,
        "typescript-narrows" => crate::harness::TYPESCRIPT_NARROWS,
        "literal-type" => crate::harness::LITERAL_TYPE,
        "type-only-export" => crate::harness::TYPE_ONLY_EXPORT,
        "subclass-static-accessors" => crate::harness::SUBCLASS_STATIC_ACCESSORS,
        "path-narrowing-across-calls" => crate::harness::PATH_NARROWING_ENDS,
        other => panic!("no cause `{other}`"),
    }
}

#[test]
fn upstreams_rule_fixtures_give_the_engines_results_on_our_tree() {
    let mut paths = Vec::new();
    cases(Path::new(FIXTURES), &mut paths);
    assert!(paths.len() >= CASES_AT_LEAST, "{} cases", paths.len());
    let outcomes = outcomes();
    let mut failures = Vec::new();
    let mut seen = Vec::new();
    for path in &paths {
        let case = path
            .strip_prefix(FIXTURES)
            .expect("a case under the fixtures")
            .to_str()
            .expect("a case name")
            .to_string();
        let outcome = outcomes.get(case.as_str());
        if let Some(cause) = outcome.and_then(|outcome| outcome.cause) {
            crate::harness::expect_difference(cause_text(cause));
        }
        // (A difference of the engine's results fails here, after this
        // line names the case.)
        println!("{case}");
        let mut expectations = Expectations::default();
        let diagnostics = if path.is_dir() {
            let modules = modules(path);
            for (_, source) in &modules {
                expectations.read(source);
            }
            crate::harness::fixture_package(&modules)
        } else {
            let source = std::fs::read_to_string(path).expect("a script");
            expectations.read(&source);
            crate::harness::run_raw(&source)
        };
        match outcome {
            Some(outcome) => {
                seen.push(case.clone());
                let errors: Vec<&str> = diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.severity == Severity::Error)
                    .map(|diagnostic| diagnostic.message.as_str())
                    .collect();
                if errors != outcome.errors {
                    failures.push(format!("{case}: our errors are {errors:?}"));
                }
            }
            None => {
                if let Some(unmet) = expectations.unmet(&diagnostics) {
                    let messages: Vec<&str> = diagnostics
                        .iter()
                        .map(|diagnostic| diagnostic.message.as_str())
                        .collect();
                    failures.push(format!("{case}: {unmet}: {messages:#?}"));
                }
            }
        }
    }
    let unseen: Vec<&&str> = outcomes
        .keys()
        .filter(|case| !seen.iter().any(|seen| seen == **case))
        .collect();
    assert!(
        unseen.is_empty(),
        "listed cases that are no fixture: {unseen:?}"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
