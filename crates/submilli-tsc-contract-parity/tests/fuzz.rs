//! The differential fuzz (INT-027, D-233, D-238): random scripts of the
//! lowered subset (`common::generator`) run under node and through our
//! front end and the back end at the pin. A script that runs otherwise
//! than node is explained where a detector of the run-time causes fires
//! (`submilli_tsc::causes`, one a row of `docs/divergences.md` §7);
//! where none fires it is an unexplained cause, which fails the run and
//! is recorded as a `Proposed` row (rule 4). Every script passes the audit
//! of the typed facts (D-230), and none may leave the lowered subset.
//!
//! The gate runs `SCRIPTS` scripts from `SEED`. A longer run takes its
//! count and seed from the environment, may keep to one of the
//! generator's profiles (`generator::PROFILES`), may remove detectors (by
//! row) to see what each explains, and may keep each script that runs
//! otherwise than node in a directory, its verdict in a leading comment:
//!
//! ```text
//! CAUSES_FUZZ=20000 CAUSES_FUZZ_SEED=7 CAUSES_FUZZ_PROFILE=locals \
//! CAUSES_FUZZ_WITHOUT=narrowing-across-own-calls CAUSES_FUZZ_KEEP=/tmp/fuzz \
//!   cargo test --release --test fuzz -- --nocapture
//! ```
//!
//! `CAUSES_FUZZ_DIR=<dir>` judges the scripts of a directory instead (a
//! kept run again, or another generator's scripts): there a stop at the
//! run-time check of `x!` that no detector explains counts as the
//! approved O-42 difference, unverified (node's value at the `x!` is not
//! asked), where in the generator's runs it fails.
//!
//! What it cannot see: a run that differs in a script where any detector
//! fires is explained, whichever site causes the difference, so a new
//! cause in such a script hides; the gate run asserts that most scripts
//! stay quiet, and each run prints how many do (`same_quiet`). Each run prints its
//! counts, and for each detector the runs it alone explains: those that
//! removing it would report.
//!
//! (in `crates/submilli-tsc-contract-parity`; node on the `PATH`).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::back_end::Run;
use common::fuzz::{Observation, Tally, Verdict, observe};
use common::generator;
use submilli_tsc::causes::Cause;

const SCRIPTS: u64 = 400;
const SEED: u64 = 0x2027;

/// How many scripts node runs in one process.
const BATCH: u64 = 2_000;

fn from_env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .map(|text| {
            let text = text.trim();
            match text.strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16),
                None => text.parse(),
            }
            .unwrap_or_else(|error| panic!("{name}={text}: {error}"))
        })
        .unwrap_or(default)
}

fn without_from_env() -> Vec<Cause> {
    std::env::var("CAUSES_FUZZ_WITHOUT")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|row| !row.is_empty())
        .map(|row| Cause::of_row(row).unwrap_or_else(|| panic!("no cause of row {row}")))
        .collect()
}

/// The scripts of `dir`, in name order (`CAUSES_FUZZ_DIR`).
fn scripts_of(dir: &Path) -> Vec<String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).expect("a script"))
        .collect()
}

/// A chain that parentheses end before another `?.` throws in JavaScript
/// where the first finds nothing: node strips the script with its
/// parentheses (I-1616).
#[test]
fn node_runs_a_chain_that_parentheses_end_as_it_is_written() {
    let chain = "function main(): string {
  const vs: { t: { o?: { z: number } } }[] = [];
  const i: number = 0;
  return String((vs[i]?.t).o?.z);
}
";
    let observed = observe(&[chain.to_string()], "chain");
    let [
        Observation::Ran {
            node,
            run: Run::Ran(ours),
            ..
        },
    ] = observed.as_slice()
    else {
        panic!("no run: {observed:#?}");
    };
    assert!(
        node.outcome.is_err() && ours.outcome.is_err(),
        "{observed:#?}"
    );
}

#[test]
fn a_seeded_run_has_no_unexplained_divergence() {
    let count = from_env("CAUSES_FUZZ", SCRIPTS);
    let seed = from_env("CAUSES_FUZZ_SEED", SEED);
    let without = without_from_env();
    let keep = std::env::var_os("CAUSES_FUZZ_KEEP").map(std::path::PathBuf::from);
    let only = std::env::var("CAUSES_FUZZ_PROFILE").ok();
    let mut verdicts = Vec::new();
    let mut sources = Vec::new();
    // For each cause, the runs that removing its detector as well leaves
    // unexplained: those it alone explains.
    let mut alone: BTreeMap<&'static str, usize> = BTreeMap::new();
    let from_dir = std::env::var_os("CAUSES_FUZZ_DIR").map(|dir| scripts_of(Path::new(&dir)));
    let count = from_dir.as_ref().map_or(count, |scripts| {
        u64::try_from(scripts.len()).expect("a count")
    });
    let mut start = 0;
    while start < count {
        let end = count.min(start + BATCH);
        let batch: Vec<String> = (start..end)
            .map(|index| match &from_dir {
                Some(scripts) => scripts[usize::try_from(index).expect("an index")].clone(),
                None => generator::script(seed, index, only.as_deref()),
            })
            .collect();
        let observed = observe(&batch, "fuzz");
        verdicts.extend(
            observed
                .iter()
                .map(|observation| observation.verdict(&without)),
        );
        for cause in Cause::ALL
            .into_iter()
            .filter(|cause| !without.contains(cause))
        {
            let removed: Vec<Cause> = without.iter().copied().chain([cause]).collect();
            let reported = observed
                .iter()
                .filter(|observation| {
                    matches!(observation.verdict(&removed), Verdict::Unexplained(_))
                        && !matches!(observation.verdict(&without), Verdict::Unexplained(_))
                })
                .count();
            *alone.entry(cause.row()).or_default() += reported;
        }
        sources.extend(batch);
        start = end;
    }
    let tally = Tally::of(&verdicts);
    println!(
        "fuzz: {count} scripts from seed {seed:#x}, profile {only:?}, without {without:?}: {tally:?}"
    );
    println!("fuzz: runs each detector alone explains (removing it reports them): {alone:?}");
    if let Some(dir) = &keep {
        std::fs::create_dir_all(dir).expect("the directory to keep scripts in");
        for (index, (source, verdict)) in sources.iter().zip(&verdicts).enumerate() {
            if !matches!(verdict, Verdict::Same { .. }) {
                let header: String = format!("{verdict:?}")
                    .lines()
                    .map(|line| format!("// {line}\n"))
                    .collect();
                std::fs::write(
                    dir.join(format!("s{index:05}.ts")),
                    format!("{header}{source}"),
                )
                .expect("a kept script");
            }
        }
    }
    // The generator asserts (`x!`) no value that is `null` in JavaScript:
    // in its runs, a stop at the check of `x!` is a value the back end
    // holds that node does not.
    let generated = from_dir.is_none();
    let wrong: Vec<String> = sources
        .iter()
        .zip(&verdicts)
        .filter(|(_, verdict)| match verdict {
            Verdict::Unexplained(_)
            | Verdict::Refused(_)
            | Verdict::Rejected(_)
            | Verdict::Failed(_) => true,
            Verdict::NonNullCheck => generated,
            _ => false,
        })
        .take(5)
        .map(|(source, verdict)| format!("--- {verdict:?}\n{source}"))
        .collect();
    assert!(
        wrong.is_empty(),
        "{} unexplained, {} refused, {} rejected, {} failed, {} at the check of `x!`; the first:\n{}",
        tally.unexplained,
        tally.refused,
        tally.rejected,
        tally.failed,
        tally.non_null_check,
        wrong.join("\n")
    );
    // The generator's misses (a comparison TypeScript finds has no overlap)
    // stay a minority, so that the run compares what it claims to.
    let compared = verdicts.len() - tally.not_type_correct;
    assert!(
        compared * 2 >= verdicts.len(),
        "only {compared} of {} scripts type check",
        verdicts.len()
    );
    // A run that differs is explained by any detector that fires in its
    // script, so a cause no row names hides in a script where one fires.
    // Most scripts that type check stay quiet (no detector fires): the
    // generator's profiles keep each script to one family of causes, and a
    // detector that grows to fire on most programs fails here. (Generated
    // scripts only: another generator's are what they are.)
    if from_dir.is_none() {
        assert!(
            tally.same_quiet * 2 >= compared,
            "a detector fires in more than half of the {compared} scripts that type check ({} quiet)",
            tally.same_quiet
        );
    }
}
