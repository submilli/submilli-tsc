//! Upstream's own test suites through this compiler (INT-156, D-1004,
//! D-1005): the interpreter's fixtures, its diagnostic snapshots, and the
//! two suites of its conformance crate (test262 and TypeScript's cases),
//! each through upstream's own runner at the contract pin, with only the
//! compile calls swapped (`engine`, `suites`, `build.rs`).
//!
//! Every case gives upstream's expected outcome, or has a line in
//! `conformance/upstream/ledger.tsv` that states what it gives and why
//! (`ledger`), and the counts are `counts.tsv` and
//! `compared.tsv` beside it. A case
//! that expects diagnostics gives upstream's outcome when this compiler
//! reports at the same places as many times, in its own words
//! (`engine::agree`). A case that differs also runs through upstream's own
//! front end, which must pass it: a harness that broke a case fails here.
//!
//! The `upstream` stage of `scripts/check.sh` runs it, every case, writing
//! nothing; `cargo test --release --test upstream` in this crate takes from
//! the environment:
//!
//! - `UPSTREAM_UPDATE=1` rewrites its files, a changed case's reason `?`,
//!   which fails until a reason is written;
//! - `UPSTREAM_FILTER=<text>` runs the cases whose name contains the text,
//!   and checks their lines alone;
//! - `UPSTREAM_REPORT=<file>` writes every case that differs, with the
//!   messages of ours that make the difference;
//! - `UPSTREAM_PROGRAMS=<file>` writes the programs the cases compile, which
//!   `scripts/benchmark.sh` times, and checks nothing.

mod documents;
mod engine;
mod ledger;
mod outcome;
mod suites;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use documents::Documents;
use engine::Through;
use ledger::Ledger;
use suites::{Case, Runners};

/// The most threads that run cases: a fixture may hold hundreds of
/// megabytes.
const WORKERS: usize = 12;

/// The stack of a thread that runs cases: upstream's runners compile on
/// their caller's, and some fixtures nest as deep as the engine allows.
const STACK_BYTES: usize = 512 * 1024 * 1024;

/// A case that runs longer hangs: the slowest takes seconds.
const CASE_LIMIT: Duration = Duration::from_secs(300);

/// This repository.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn upstream() {
    let filter = std::env::var("UPSTREAM_FILTER").unwrap_or_default();
    let update = std::env::var_os("UPSTREAM_UPDATE").is_some();
    assert!(
        !update || filter.is_empty(),
        "UPSTREAM_UPDATE writes every case: it takes no UPSTREAM_FILTER"
    );
    let mut cases = suites::cases();
    cases.retain(|case| case.name.contains(&filter));
    assert!(!cases.is_empty(), "no case of upstream's is named {filter}");
    if let Some(path) = std::env::var_os("UPSTREAM_PROGRAMS") {
        let programs = run(&cases, |case, runners| {
            let calls = case.run(Through::Upstream, None, runners).calls;
            let programs = calls.compiles.into_iter().map(|one| one.program);
            (case.suite.name(), programs.collect::<Vec<_>>())
        });
        let text = serde_json::to_vec(&programs).expect("the programs as JSON");
        std::fs::write(path, text).expect("the programs are written");
        return;
    }
    let (verdicts, compared): (BTreeMap<_, _>, BTreeMap<_, _>) = run(&cases, outcome::judge)
        .into_iter()
        .map(|(name, (verdict, compared))| ((name.clone(), verdict), (name, compared)))
        .unzip();
    let compared = ledger::compared(&compared);
    if let Some(path) = std::env::var_os("UPSTREAM_REPORT") {
        std::fs::write(path, ledger::report(&verdicts)).expect("the report is written");
    }

    let directory = repository().join("conformance/upstream");
    let documents = Documents::read(&repository());
    let read = |name: &str| std::fs::read_to_string(directory.join(name)).unwrap_or_default();
    let (mut ledger, mut problems) = Ledger::parse(&read("ledger.tsv"), &documents);
    if update {
        let lost: Vec<String> = problems
            .iter()
            .filter(|problem| problem.loses)
            .map(ToString::to_string)
            .collect();
        assert!(
            lost.is_empty(),
            "the update cannot keep these lines of ledger.tsv; write them first:\n{}",
            lost.join("\n")
        );
        let text = ledger.updated(&verdicts).write();
        (ledger, problems) = Ledger::parse(&text, &documents);
        std::fs::write(directory.join("ledger.tsv"), text).expect("ledger.tsv is written");
        std::fs::write(directory.join("counts.tsv"), ledger.counts(&verdicts))
            .expect("counts.tsv is written");
        std::fs::write(directory.join("compared.tsv"), &compared).expect("compared.tsv is written");
    }
    let mut problems: Vec<String> = problems.iter().map(ToString::to_string).collect();
    problems.extend(ledger.check(&verdicts, !filter.is_empty()));
    for (name, text) in [
        ("counts.tsv", ledger.counts(&verdicts)),
        ("compared.tsv", compared),
    ] {
        if filter.is_empty() && text != read(name) {
            problems.push(format!(
                "conformance/upstream/{name} does not hold the counts of this run: \
                 UPSTREAM_UPDATE=1 writes them"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{} problem(s) in upstream's suites:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// Runs `cases` on several threads: what `judge` gives of each, by name.
fn run<T: Send>(
    cases: &[Case],
    judge: impl Fn(&Case, &Runners) -> T + Sync,
) -> BTreeMap<String, T> {
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let workers = workers.min(WORKERS);
    let next = AtomicUsize::new(0);
    let results = Mutex::new(BTreeMap::new());
    let running: Mutex<BTreeMap<usize, Instant>> = Mutex::new(BTreeMap::new());
    let (finished, watch) = channel::<()>();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let finished = finished.clone();
            let (next, results, running, judge) = (&next, &results, &running, &judge);
            std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, move || {
                    // Dropped when the thread ends, by a panic too.
                    let _finished = finished;
                    let runners = Runners::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(case) = cases.get(index) else {
                            break;
                        };
                        running
                            .lock()
                            .expect("no case panics here")
                            .insert(index, Instant::now());
                        let result = judge(case, &runners);
                        running.lock().expect("no case panics here").remove(&index);
                        results
                            .lock()
                            .expect("no case panics here")
                            .insert(case.name.clone(), result);
                    }
                })
                .expect("a thread for the cases");
        }
        drop(finished);
        // A case that hangs cannot be stopped, so the process ends, naming
        // it.
        while watch.recv_timeout(Duration::from_secs(5)) == Err(RecvTimeoutError::Timeout) {
            let running = running.lock().expect("no case panics here");
            for (index, since) in &*running {
                if since.elapsed() > CASE_LIMIT {
                    // Not `eprintln!`, whose text the test harness holds
                    // back until a test ends.
                    let _ = writeln!(
                        std::io::stderr(),
                        "{} runs for more than {} s: it hangs",
                        cases[*index].name,
                        CASE_LIMIT.as_secs()
                    );
                    std::process::exit(1);
                }
            }
        }
    });
    results.into_inner().expect("no case panics here")
}
