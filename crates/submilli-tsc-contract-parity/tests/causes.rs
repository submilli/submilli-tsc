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

use common::back_end::{is_checked_again, stdlib, trusts_its_guards};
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
/// upstream defect), by row: none since PRF-007 built `flat-static-type`.
const NAMED: &[(&str, &[&str])] = &[];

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
                assert!(
                    !found.type_errors || trusts_its_guards(source) || is_checked_again(source),
                    "a recorded program type checks: {}",
                    source.chars().take(300).collect::<String>()
                );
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

#[test]
fn the_detectors_walk_the_flow_of_a_try() {
    // A `finally`'s flow passes the binder's reduce label, which keeps the
    // label it reduces among its antecedent words (INT-056): the walk of
    // the flow before a narrowed read in and after a `try` reaches only
    // flow nodes, and the detectors run. (The catch variable is annotated
    // `unknown`: an unannotated one is an `Error`, row
    // `catch-binding-error`, PRF-012.)
    let sources = [
        "function f(x: number | string, xs: number[]): number {\n  let t = 0;\n  for (const v of xs) {\n    try {\n      if (v > 1) continue;\n      if (typeof x === \"number\") t += x;\n    } catch (e: unknown) {\n      if (typeof e === \"string\") t += e.length;\n    } finally {\n      if (typeof x === \"string\") t += x.length;\n    }\n  }\n  return typeof x === \"number\" ? t + x : t;\n}\nfunction main(): number { return f(1, [1, 3]); }\n",
        "function g(): number { throw new Error(\"g\"); }\nfunction f(): number {\n  let y: number | undefined;\n  try {\n    try { y = g(); } finally { y = y ?? 2; }\n  } catch {\n    y = y === undefined ? 3 : y;\n  }\n  return y ?? 0;\n}\nfunction main(): number { return f(); }\n",
    ];
    for found in detected(sources.map(str::to_string).to_vec()) {
        assert!(found.is_empty(), "{found:?}");
    }
}

#[test]
fn the_detectors_walk_the_flow_of_a_pattern() {
    // A pattern's names are assigned by the binder's flow at each element
    // (INT-057, INT-059): the walk of the flow before a narrowed read of
    // one, in a declaration, a parameter's pattern, an assignment's and a
    // loop's head, reaches only flow nodes, and the detectors run.
    let sources = [
        "function f(o: { a: number | string; b?: number }, xs: [string | number, number][]): number {\n  const { a, b = 1 } = o;\n  let t = typeof a === \"number\" ? a + b : a.length;\n  for (const [k, v] of xs) {\n    if (typeof k === \"string\") t += k.length + v;\n  }\n  return t;\n}\nfunction main(): number { return f({ a: 1 }, [[\"k\", 2]]); }\n",
        "function g({ x, y = x }: { x: number | null; y?: number | null }): number {\n  if (x === null || y === null) return 0;\n  return x + y;\n}\nfunction main(): number { return g({ x: 1 }); }\n",
        // (An assignment pattern's targets, INT-059: as a statement, as a
        // value and as a loop's head, a property as one too.)
        "function h(o: { a: number | string; b?: number }, xs: [string | number, number][]): number {\n  let a: number | string = 0;\n  let b = 0;\n  ({ a, b = 1 } = o);\n  let t = typeof a === \"number\" ? a + b : a.length;\n  let k: string | number = \"\";\n  let v = 0;\n  for ([k, v] of xs) {\n    if (typeof k === \"string\") t += k.length + v;\n  }\n  const r = ([k] = [\"s\"]);\n  const holder = { n: 0 };\n  for (holder.n of [1, 2]) t += holder.n;\n  return t + k.length + r.length;\n}\nfunction main(): number { return h({ a: 1 }, [[\"k\", 2]]); }\n",
    ];
    for found in detected(sources.map(str::to_string).to_vec()) {
        assert!(found.is_empty(), "{found:?}");
    }
}

#[test]
fn the_detectors_walk_the_flow_of_a_switch() {
    // A `switch` clause's flow node keeps its clause range where another
    // keeps its antecedents (INT-055's review, round 1): the walk of the
    // flow before a narrowed read passes it by its one antecedent, and
    // the detectors run. (No clause runs into the next: that is
    // TypeScript's TS7029 in submilli mode, INT-008.)
    let sources = [
        "let log = \"\";\nfunction k(n: number): number { return n; }\nfunction f(x: number): string {\n  switch (x) {\n    default:\n      for (let j = 0; j < 2; j++) {}\n      break;\n    case 4:\n      switch (x) {\n        case -(-2):\n        default:\n        case k(3):\n        case -(-1):\n          if (x > 2) {}\n          break;\n        case k(4):\n          switch (k(x)) {}\n      }\n  }\n  return log;\n}\nfunction main(): string { return f(4); }\n",
        "function f(x: number | string, xs: number[]): number {\n  let t = 0;\n  for (const v of xs) {\n    switch (v) {\n      case 1:\n      case 2:\n        t++;\n        break;\n      default:\n        if (typeof x === \"number\") t += x;\n    }\n  }\n  return t;\n}\nfunction main(): number { return f(1, [1, 3]); }\n",
    ];
    for found in detected(sources.map(str::to_string).to_vec()) {
        assert!(found.is_empty(), "{found:?}");
    }
}
