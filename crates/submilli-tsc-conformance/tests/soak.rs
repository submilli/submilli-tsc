//! The soak test (ARC-005): corpus configurations compile one after another on
//! one thread of one process, each with its baselines, as `scripts/check.sh`
//! runs them in child processes. Run:
//! `cargo test --release -p submilli-tsc-conformance --test soak`.
//!
//! Two measures, because neither says all, and neither proves there is no leak:
//! - Resident memory, read from `ps`, must stay within `RESIDENT_BOUND_KIB` of
//!   its highest reading during the warm-up (I-146: the reading at the warm-up's
//!   end may sit below that high-water mark, after the allocator gave pages
//!   back, and a later configuration that climbs back to it is no growth).
//!   This is the plan's acceptance, and what a
//!   host sees. It reads the high-water mark of the heap, and an allocator keeps
//!   freed pages, so it is coarse: a leak of one 64 KiB block per program rose
//!   6 MB to 44 MB in three runs, and only the run of 6 MB passed.
//! - The live heap, from dhat, on configurations that the first measure did
//!   not run, each compiled twice. The first run may fill an immutable table of
//!   the process, and all of them together stay under `TABLE_BOUND_BYTES`, so a
//!   cache keyed by what a program holds shows, on the paths these
//!   configurations take. The second run must leave the heap where the first
//!   did, to the byte, and give the same results, messages included. It sees
//!   what allocates: a push into a buffer that the first measure already grew
//!   leaves no live byte here.
//!
//! `SOAK_CONFIGURATIONS=<n>` runs `n` configurations (`all`: the whole corpus)
//! and `SOAK_LIVE=<n>` measures the live heap on `n` others.
//! `SOAK_RESULTS=<file>` writes the first measure as the corpus runner writes its
//! results, without the `baseline` lines, so a run of the whole corpus in one
//! process compares with the floor.
//!
//! `test = false` and `harness = false`: it needs the Go checkout, it must have
//! its process to itself, and its allocator has a cost that `baselines` should
//! not pay. So it includes the harness files of `baselines` by path.

// As `baselines`. With no test harness, its `#[test]`s and what they alone
// import are gone too.
#![allow(
    clippy::pedantic,
    clippy::collapsible_if,
    clippy::type_complexity,
    dead_code,
    unused_imports
)]

#[path = "baselines/compiler_runner"]
mod compiler_runner {
    pub mod child;
    pub mod harness;
    pub mod patterns;
    pub mod runner;
    pub mod test_case_parser;
    pub mod tsbaseline;
}
#[path = "baselines/support/mod.rs"]
mod support;

use std::panic::{AssertUnwindSafe, catch_unwind};

use compiler_runner::child::{escape, truncate};
use compiler_runner::runner::{
    CompilerTestType, ConfigCase, Outcome, enumerate_config_cases, new_compiler_baseline_runner,
    payload_text, run_single_config_test,
};

// A counting allocator needs `unsafe`, which this workspace forbids.
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// The configurations of a run that compile: of programs, twice as many,
/// because a configuration compiles a pre and a post program.
const CONFIGURATIONS: usize = 1_000;
/// The configurations that a process needs to fill its allocator and tables.
/// It includes the largest of the run, from number 509 to about 550: resident
/// memory stays at the high-water mark of the heap.
const WARM_UP: usize = 600;
/// The configurations between two readings of resident memory.
const SAMPLE_EVERY: usize = 25;
/// How far resident memory may rise over its value after the warm-up.
const RESIDENT_BOUND_KIB: u64 = 16 * 1024;
/// The configurations of the live heap measure: dhat takes the time.
const LIVE_CONFIGURATIONS: usize = 30;
/// What those configurations may leave in the immutable tables of the process.
const TABLE_BOUND_BYTES: u64 = 512;

/// One subtest of a configuration: kind, status and message.
type Subtest = (String, &'static str, String);

fn main() {
    // Quiet panics: a harness option that the fork deleted is one, and it is
    // a result.
    std::panic::set_hook(Box::new(|_| {}));
    let run = std::thread::Builder::new()
        .name("soak".to_string())
        .stack_size(submilli_tsc::program::COMPILE_STACK_BYTES)
        .spawn(soak)
        .expect("spawn the compile thread");
    if let Err(payload) = run.join() {
        eprintln!("soak: {}", payload_text(payload.as_ref()));
        std::process::exit(1);
    }
}

fn soak() {
    let wanted = match std::env::var("SOAK_CONFIGURATIONS").as_deref() {
        Ok("all") => usize::MAX,
        Ok(count) => count.parse().expect("SOAK_CONFIGURATIONS is a number"),
        Err(_) => CONFIGURATIONS,
    };
    let live = match std::env::var("SOAK_LIVE") {
        Ok(count) => count.parse().expect("SOAK_LIVE is a number"),
        Err(_) => LIVE_CONFIGURATIONS,
    };
    let corpus = corpus();
    // An even spread of the corpus, in its order: about 3 of 4 configurations
    // compile, and the stride gives some to spare.
    let stride = (corpus.len() * 5 / wanted.saturating_mul(7).max(1)).max(1);

    let mut compiled = 0;
    let mut resident = Vec::new();
    let results_path = std::env::var("SOAK_RESULTS").ok();
    let mut results = String::new();
    for case in corpus.iter().step_by(stride) {
        let subtests = run_case(case);
        if results_path.is_some() {
            for (kind, status, message) in &subtests {
                let key = case.key();
                let message = escape(truncate(message));
                results.push_str(&format!("{status}\t{kind}\t{key}\t{message}\n"));
            }
        }
        if !did_compile(&subtests) {
            continue;
        }
        compiled += 1;
        if compiled % SAMPLE_EVERY == 0 {
            resident.push((compiled, resident_kib()));
        }
        if compiled == wanted {
            break;
        }
    }
    assert!(
        wanted == usize::MAX || compiled == wanted,
        "the corpus gave {compiled} of {wanted} configurations",
    );
    if let Some(path) = results_path {
        std::fs::write(&path, &results).unwrap_or_else(|err| panic!("{path}: {err}"));
    }
    println!("soak: {compiled} configurations compiled");
    // Another run has other large programs, so `WARM_UP` says nothing of it.
    if wanted == CONFIGURATIONS {
        check_resident(&resident);
    }
    if stride > 1 && live > 0 {
        // One past a multiple of `stride`: the first measure ran none of these.
        let spread = (corpus.len() * 5 / (live * 7)).max(1);
        let others = corpus
            .iter()
            .skip(1)
            .step_by(spread.div_ceil(stride) * stride);
        check_live(others, live);
    }
}

fn did_compile(subtests: &[Subtest]) -> bool {
    subtests
        .iter()
        .any(|subtest| subtest.0 == "compile" && subtest.1 == "pass")
}

/// Every configuration of the corpus, in the order of the corpus runner.
fn corpus() -> Vec<ConfigCase> {
    let mut cases = Vec::new();
    for test_type in [CompilerTestType::Regression, CompilerTestType::Conformance] {
        let runner = new_compiler_baseline_runner(test_type, false);
        // A file whose configurations do not enumerate compiles nothing.
        cases.extend(enumerate_config_cases(&runner, 0).0);
    }
    cases
}

/// Runs `case` as a child process of the runner does, on this thread.
fn run_case(case: &ConfigCase) -> Vec<Subtest> {
    let mut subtests = Vec::new();
    let mut report = |kind: &str, outcome: Outcome| {
        let (status, message) = match outcome {
            Outcome::Pass => ("pass", String::new()),
            Outcome::Fail(message) => ("fail", message),
            Outcome::Skip(message) => ("skip", message),
        };
        subtests.push((kind.to_string(), status, message));
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        run_single_config_test(case, &mut report);
    }));
    if let Err(payload) = result {
        let message = format!(
            "Panic on compiler test {}:\n{}",
            case.filename,
            payload_text(payload.as_ref())
        );
        report("test", Outcome::Fail(message));
    }
    subtests
}

/// The resident memory of this process, from `ps`: reading it in the process
/// needs `unsafe` on macOS.
fn resident_kib() -> u64 {
    let pid = std::process::id().to_string();
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .expect("run ps");
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim().parse().expect("ps gives a number")
}

fn check_resident(samples: &[(usize, u64)]) {
    for (count, kib) in samples {
        println!("resident: {count} configurations, {kib} KiB");
    }
    if !samples.iter().any(|(count, _)| *count > WARM_UP) {
        return;
    }
    // The high-water mark of the warm-up, not its last reading (I-146, D-318).
    let Some(warm_up) = samples
        .iter()
        .filter(|(count, _)| *count <= WARM_UP)
        .map(|(_, kib)| *kib)
        .max()
    else {
        return;
    };
    let highest = samples
        .iter()
        .filter(|(count, _)| *count > WARM_UP)
        .map(|(_, kib)| *kib)
        .max()
        .unwrap_or(warm_up);
    println!("resident: {warm_up} KiB at most in the warm-up, {highest} KiB at most after it");
    assert!(
        highest <= warm_up + RESIDENT_BOUND_KIB,
        "resident memory rose {} KiB past the warm-up's highest reading, past the bound of {RESIDENT_BOUND_KIB} KiB",
        highest.saturating_sub(warm_up),
    );
}

/// Compiles `count` of `cases` twice each, on the live heap (see the module
/// comment).
fn check_live<'a>(cases: impl Iterator<Item = &'a ConfigCase>, count: usize) {
    let _heap = dhat::Profiler::builder()
        .testing()
        .trim_backtraces(Some(4))
        .build();
    let live = || dhat::HeapStats::get().curr_bytes as u64;
    let start = live();
    let mut measured = 0;
    let mut grown = Vec::new();
    for case in cases {
        let first = run_case(case);
        if !did_compile(&first) {
            continue;
        }
        let settled = live();
        let again = run_case(case);
        assert_eq!(again, first, "{} changed in a second run", case.key());
        drop(again);
        let now = live();
        if now != settled {
            grown.push(format!("{}: {settled} then {now} bytes", case.key()));
        }
        measured += 1;
        if measured == count {
            break;
        }
    }
    assert_eq!(measured, count, "the corpus gave too few configurations");
    let left = live() - start;
    println!("live heap: {measured} configurations left {left} bytes in the process");
    assert!(
        grown.is_empty(),
        "{} of {measured} configurations left live bytes in a second run, the first:\n{}",
        grown.len(),
        grown[..grown.len().min(10)].join("\n"),
    );
    assert!(
        left <= TABLE_BOUND_BYTES,
        "{measured} configurations left {left} bytes, past the bound of {TABLE_BOUND_BYTES}",
    );
}
