//! The detectors of the run-time causes (INT-027, D-238;
//! `submilli_tsc::causes`), held to the programs `docs/divergences.md` §7
//! records:
//!
//! - each row's programs are the scripts of `tests/causes/<row>/`, each
//!   stating JavaScript's result (node's, which a test checks), and the
//!   parity scripts the row names as programs of its cause that run as
//!   JavaScript ([`NAMED`]);
//! - the row's detector fires on every one of them, and no other detector
//!   fires on a script of `tests/causes/<row>/`, at exactly the lines its
//!   `// sites:` comment lists (the reads or values the row is about);
//! - no detector fires on a script of `tests/quiet/`, each near a cause and
//!   on the other side of one of a detector's tests (its comment says
//!   which), and each runs as node does;
//! - on a parity script that runs as JavaScript (one the ledger of
//!   upstream defects does not list), exactly the detectors of the rows
//!   that name it fire: none on the others;
//! - every script of `tests/causes/` runs otherwise through the back end
//!   at the pin, and the fuzz's verdict on it (`common::fuzz`) is its
//!   row's cause, and an unexplained cause once its row's detector is
//!   removed.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use common::back_end::stdlib;
use common::fuzz::{Verdict, observe};
use common::ledger::Ledger;
use common::node::run_under_node;
use common::on_big_stack;
use common::stated::Stated;
use submilli_tsc::causes::{self, Cause};
use submilli_tsc_contract_parity::up;

const RECORDED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/causes");
const QUIET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/quiet");
const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/lowering");

/// The parity scripts a row of §7 names as programs of its cause, which
/// run as JavaScript (or, listed in the ledger, run otherwise for an
/// upstream defect), by row.
const NAMED: &[(&str, &[&str])] = &[
    (
        "narrowing-across-calls",
        &[
            "185_narrowing_across_calls.ts",
            "187_narrowing_undone_by_a_call.ts",
        ],
    ),
    (
        "loop-incomplete-narrowing",
        &[
            "194_operands_checked_again.ts",
            "196_records_of_questions.ts",
            "197_checks_first_reached_by_a_question.ts",
            "198_one_check.ts",
        ],
    ),
    (
        "object-type-truthiness",
        &["191_falsy_primitive_at_an_object_type.ts"],
    ),
    ("array-invariance", &["121_generic_operators.ts"]),
];

fn name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string()
}

fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    paths
}

/// Each script of `tests/causes/`, with the cause its directory names.
fn recorded() -> Vec<(Cause, PathBuf)> {
    let mut rows: Vec<PathBuf> = std::fs::read_dir(RECORDED)
        .expect("the recorded programs")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.is_dir())
        .collect();
    rows.sort();
    rows.into_iter()
        .flat_map(|dir| {
            let row = name_of(&dir);
            let cause = Cause::of_row(&row)
                .unwrap_or_else(|| panic!("tests/causes/{row} names no cause of §7"));
            scripts_in(&dir).into_iter().map(move |path| (cause, path))
        })
        .collect()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The causes the detectors find in each of `sources`, on a big stack.
fn detected(sources: Vec<String>) -> Vec<BTreeSet<Cause>> {
    sites(sources)
        .into_iter()
        .map(|found| found.into_iter().map(|(cause, _)| cause).collect())
        .collect()
}

/// The causes the detectors find in each of `sources`, each with the line
/// (from 1) its site starts at, on a big stack.
fn sites(sources: Vec<String>) -> Vec<BTreeSet<(Cause, usize)>> {
    on_big_stack(move || {
        let stdlib = stdlib();
        let declarations: Vec<&up::PackageDeclaration> = stdlib.iter().collect();
        let request = up::script_request(&declarations);
        sources
            .iter()
            .map(|source| {
                let found = causes::detect(source, &request).expect("the detectors");
                assert!(!found.type_errors, "a recorded program type checks");
                found
                    .detections
                    .iter()
                    .map(|detection| {
                        let start = usize::try_from(detection.span.start).expect("an offset");
                        let line = source
                            .get(..start)
                            .map_or(0, |before| before.lines().count());
                        (detection.cause, line.max(1))
                    })
                    .collect()
            })
            .collect()
    })
}

#[test]
fn every_cause_has_recorded_programs() {
    let recorded = recorded();
    for cause in Cause::ALL {
        assert!(
            recorded.iter().any(|(of, _)| *of == cause),
            "tests/causes/{} has no program",
            cause.row()
        );
    }
    for (row, _) in NAMED {
        assert!(Cause::of_row(row).is_some(), "{row} names no cause");
    }
}

/// The lines a recorded program's `// sites:` comment lists.
fn stated_sites(source: &str) -> BTreeSet<usize> {
    source
        .lines()
        .take_while(|line| line.starts_with("//"))
        .find_map(|line| line.strip_prefix("// sites:"))
        .map(|lines| {
            lines
                .split(',')
                .map(|line| line.trim().parse().expect("a line number"))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn each_detector_fires_on_every_program_its_row_records_and_on_no_other_cause() {
    let recorded = recorded();
    let sources: Vec<String> = recorded.iter().map(|(_, path)| read(path)).collect();
    let mut failures = Vec::new();
    for (((cause, path), source), found) in
        recorded.iter().zip(&sources).zip(sites(sources.clone()))
    {
        let causes: BTreeSet<Cause> = found.iter().map(|(cause, _)| *cause).collect();
        let lines: BTreeSet<usize> = found.iter().map(|(_, line)| *line).collect();
        if causes != BTreeSet::from([*cause]) || lines != stated_sites(source) {
            failures.push(format!(
                "{}: {found:?}, its sites {:?}",
                path.display(),
                stated_sites(source)
            ));
        }
    }
    let named: Vec<(Cause, PathBuf)> = NAMED
        .iter()
        .flat_map(|(row, scripts)| {
            let cause = Cause::of_row(row).expect("a cause");
            scripts
                .iter()
                .map(move |script| (cause, Path::new(SCRIPTS).join(script)))
        })
        .collect();
    let sources = named.iter().map(|(_, path)| read(path)).collect();
    for ((cause, path), found) in named.iter().zip(detected(sources)) {
        if !found.contains(cause) {
            failures.push(format!(
                "{}: {found:?}, not {}",
                path.display(),
                cause.row()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn no_detector_fires_on_a_parity_script_that_runs_as_javascript_but_its_rows() {
    let ledger = Ledger::read();
    let paths: Vec<PathBuf> = scripts_in(Path::new(SCRIPTS))
        .into_iter()
        .filter(|path| {
            let name = name_of(path);
            !ledger.tests().any(|test| test == name)
        })
        .collect();
    assert!(paths.len() > 150, "the parity scripts");
    let sources = paths.iter().map(|path| read(path)).collect();
    let mut failures = Vec::new();
    for (path, found) in paths.iter().zip(detected(sources)) {
        let name = name_of(path);
        let named: BTreeSet<Cause> = NAMED
            .iter()
            .filter(|(_, scripts)| scripts.contains(&name.as_str()))
            .filter_map(|(row, _)| Cause::of_row(row))
            .collect();
        if found != named {
            failures.push(format!("{name}: {found:?}, its rows name {named:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn no_detector_fires_on_a_quiet_program_and_each_runs_as_node_does() {
    let paths = scripts_in(Path::new(QUIET));
    assert!(paths.len() >= 11, "the quiet programs");
    let sources: Vec<String> = paths.iter().map(|path| read(path)).collect();
    let observed = observe(&sources, "causes-quiet");
    let mut failures = Vec::new();
    for ((path, found), observation) in paths.iter().zip(detected(sources.clone())).zip(&observed) {
        let verdict = observation.verdict(&[]);
        if !found.is_empty() || verdict != (Verdict::Same { reached: false }) {
            failures.push(format!("{}: {found:?}, {verdict:?}", path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_recorded_program_states_what_node_gives() {
    let recorded = recorded();
    let sources: Vec<String> = recorded.iter().map(|(_, path)| read(path)).collect();
    let runs = run_under_node(&sources, "causes-node");
    let mut failures = Vec::new();
    for (((_, path), source), run) in recorded.iter().zip(&sources).zip(runs) {
        assert_eq!(run.unloaded, None, "node strips {}", path.display());
        let stated = Stated::of(source);
        assert!(stated.is_complete(), "{} states its run", path.display());
        let agrees = match (&run.outcome, &stated.result, &stated.throws) {
            (Ok(value), Some(result), None) => value == result,
            (Err(failure), None, Some(text)) => failure.contains(text.as_str()),
            _ => false,
        };
        if !agrees || run.console != stated.console {
            failures.push(format!("{}: node gives {run:?}", path.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn removing_a_detector_makes_the_fuzz_report_its_rows_programs() {
    let recorded = recorded();
    let sources: Vec<String> = recorded.iter().map(|(_, path)| read(path)).collect();
    let observed = observe(&sources, "causes-fuzz");
    let mut failures = Vec::new();
    for ((cause, path), observation) in recorded.iter().zip(&observed) {
        let with_all = observation.verdict(&[]);
        if with_all != Verdict::Explained(BTreeSet::from([*cause])) {
            failures.push(format!(
                "{}: {with_all:?} (a program that now runs as JavaScript leaves its row's record)",
                path.display()
            ));
        }
        let without = observation.verdict(&[*cause]);
        if !matches!(without, Verdict::Unexplained(_)) {
            failures.push(format!(
                "{}: without `{}`, {without:?}",
                path.display(),
                cause.row()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
