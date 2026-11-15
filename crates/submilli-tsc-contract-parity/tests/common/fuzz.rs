//! The differential fuzz's verdict on a script (INT-027, D-233, D-238):
//! its run under node beside its run through our front end and the back
//! end at the pin, and the detectors of the run-time causes
//! (`submilli_tsc::causes`). A run that differs from node's where a
//! detector fires is explained by that detector's row of
//! `docs/divergences.md` §7; one where none fires is a cause no row names,
//! to be recorded as a `Proposed` row (rule 4). A run that stops at the
//! run-time check of `x!` where node goes on is the operator's approved
//! difference (row `non-null`, O-42), no cause. Our front end checks every
//! script with the audit of the typed facts on (`test-support`, D-230), so
//! a script whose records are mixed fails as an internal failure.

use std::collections::{BTreeMap, BTreeSet};

use submilli_tsc::causes::{self, Cause};
use submilli_tsc_contract_parity::up;

use super::back_end::{Run, Runtime, run_ours};
use super::ledger::NO_RESULT;
use super::node::{NodeRun, run_under_node};

/// What the fuzz makes of one script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The back end runs it as node does; `reached` when a detector fires
    /// all the same (the program reaches a cause, and its run does not
    /// show it).
    Same { reached: bool },
    /// It runs otherwise, and these detectors fire.
    Explained(BTreeSet<Cause>),
    /// It stops at the run-time check of `x!` where node goes on, and no
    /// detector fires: the operator's approved difference (row `non-null`,
    /// O-42) where the value is `null` in JavaScript too. The generator
    /// asserts no value that is, so in its runs this is wrong; a script of
    /// another generator may have it.
    NonNullCheck,
    /// It runs otherwise, and no detector fires: what differs.
    Unexplained(String),
    /// TypeScript reports an error in it: it is no program the fuzz
    /// compares (the generator's miss, which it may make).
    NotTypeCorrect,
    /// The engine rejected our tree or did not load its module: no run, so
    /// no run-time cause; a lowering defect or the back end's, which the
    /// generator must not reach (the ledger records the known ones).
    Rejected(String),
    /// Our front end refuses it though TypeScript reports no error: the
    /// lowering's STC0025 where the generator left the subset the lowering
    /// takes, which it must not. (The refusal of a member or a call of a
    /// read of type `never` is an outcome of a cause where a detector
    /// fires, as `loop-incomplete-narrowing` records: such a script is
    /// explained.)
    Refused(String),
    /// Our front end or the detectors failed on it: an internal failure
    /// or a limit (the audit of the typed facts too); or node could not
    /// strip its types, a failure of the harness, not of the program.
    Failed(String),
}

/// Whether the back end's run `run` is node's run `node`: the same result
/// and console, or both failed (the texts of a failure are each
/// runtime's own). `None` when they agree, else what differs.
pub fn difference(node: &NodeRun, run: &Run) -> Option<String> {
    let Run::Ran(output) = run else {
        return Some(format!("node: {node:?}; the back end: {run:?}"));
    };
    let same = match (&node.outcome, &output.outcome) {
        (Ok(value), Ok(result)) => result.as_deref().unwrap_or(NO_RESULT) == value,
        (Err(_), Err(_)) => true,
        _ => false,
    };
    (!same || node.console != output.console)
        .then(|| format!("node: {node:?}; the back end: {output:?}"))
}

/// The failure of the run-time check of `x!` (row `non-null`, O-42).
const NON_NULL_CHECK: &str = "non-null assertion failed";

/// The STC0025 phrases of a member or a call of a read of type `never`.
const NEVER_REFUSALS: [&str; 2] = [
    "cannot lower a member of a value of type `never`",
    "cannot lower a call of a value of type `never`",
];

/// The verdict on a script whose run under node is `node`, through the
/// back end `run`, at which the detectors found `detected`, with the
/// detectors of `without` removed; `type_errors` when TypeScript reports
/// an error in it.
pub fn verdict(
    node: &NodeRun,
    run: &Run,
    detected: &BTreeSet<Cause>,
    type_errors: bool,
    without: &[Cause],
) -> Verdict {
    if type_errors {
        return Verdict::NotTypeCorrect;
    }
    let firing: BTreeSet<Cause> = detected
        .iter()
        .copied()
        .filter(|cause| !without.contains(cause))
        .collect();
    if let Run::Refused(diagnostics) = run {
        let of_never = NEVER_REFUSALS
            .iter()
            .any(|phrase| diagnostics.contains(phrase));
        return if of_never && !firing.is_empty() {
            Verdict::Explained(firing)
        } else {
            Verdict::Refused(diagnostics.clone())
        };
    }
    if matches!(run, Run::Rejected(_) | Run::Unloaded(_) | Run::Loaded) {
        return Verdict::Rejected(format!("{run:?}"));
    }
    let Some(difference) = difference(node, run) else {
        return Verdict::Same {
            reached: !firing.is_empty(),
        };
    };
    if !firing.is_empty() {
        return Verdict::Explained(firing);
    }
    let stops_at_the_check = matches!(
        (&node.outcome, run),
        (Ok(_), Run::Ran(output))
            if output
                .outcome
                .as_ref()
                .is_err_and(|failure| failure.contains(NON_NULL_CHECK))
    );
    if stops_at_the_check {
        Verdict::NonNullCheck
    } else {
        Verdict::Unexplained(difference)
    }
}

/// What the fuzz saw of one script: its run under node, its run through
/// the back end, and the causes the detectors found; or the failure of
/// our front end or of the detectors on it.
#[derive(Debug)]
pub enum Observation {
    Ran {
        node: NodeRun,
        run: Run,
        detected: BTreeSet<Cause>,
        type_errors: bool,
    },
    Failed(String),
}

impl Observation {
    /// The verdict, with the detectors of `without` removed.
    pub fn verdict(&self, without: &[Cause]) -> Verdict {
        match self {
            Observation::Ran {
                node,
                run,
                detected,
                type_errors,
            } => verdict(node, run, detected, *type_errors, without),
            Observation::Failed(failure) => Verdict::Failed(failure.clone()),
        }
    }
}

/// What the fuzz sees of each script of `sources`, in order; `scratch`
/// names node's directory.
pub fn observe(sources: &[String], scratch: &str) -> Vec<Observation> {
    let node_runs = run_under_node(sources, scratch);
    super::on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = super::back_end::stdlib();
        let declarations: Vec<&up::PackageDeclaration> = stdlib.iter().collect();
        let request = up::script_request(&declarations);
        sources
            .iter()
            .zip(node_runs)
            .enumerate()
            .map(|(index, (source, node))| {
                if let Some(failure) = &node.unloaded {
                    return Observation::Failed(format!(
                        "node could not strip its types: {failure}"
                    ));
                }
                let name = format!("fuzz_{index}.ts");
                let run = match run_ours(source, &name, &runtime, &stdlib) {
                    Ok(run) => run,
                    Err(failure) => return Observation::Failed(failure),
                };
                if let Run::Refused(diagnostics) = &run
                    && diagnostics.contains("internal compiler failure")
                {
                    return Observation::Failed(diagnostics.clone());
                }
                match causes::detect(source, &request) {
                    Ok(found) => Observation::Ran {
                        node,
                        run,
                        detected: found
                            .detections
                            .iter()
                            .map(|detection| detection.cause)
                            .collect(),
                        type_errors: found.type_errors,
                    },
                    Err(error) => Observation::Failed(format!("the detectors: {error:?}")),
                }
            })
            .collect()
    })
}

/// The counts of a run of the fuzz: verdicts by kind, and explained runs
/// by cause.
#[derive(Debug, Default)]
pub struct Tally {
    /// Runs as node's where no detector fires: the scripts in which the
    /// fuzz would see any cause.
    pub same_quiet: usize,
    /// Runs as node's where a detector fires.
    pub same_reached: usize,
    /// Runs that differ, all explained or not.
    pub differ: usize,
    pub explained: BTreeMap<&'static str, usize>,
    pub unexplained: usize,
    /// Runs that stop at the approved check of `x!` (O-42).
    pub non_null_check: usize,
    pub not_type_correct: usize,
    pub refused: usize,
    pub rejected: usize,
    pub failed: usize,
}

impl Tally {
    pub fn of(verdicts: &[Verdict]) -> Self {
        let mut tally = Tally::default();
        for verdict in verdicts {
            match verdict {
                Verdict::Same { reached: false } => tally.same_quiet += 1,
                Verdict::Same { reached: true } => tally.same_reached += 1,
                Verdict::Explained(firing) => {
                    tally.differ += 1;
                    for cause in firing {
                        *tally.explained.entry(cause.row()).or_default() += 1;
                    }
                }
                Verdict::Unexplained(_) => {
                    tally.differ += 1;
                    tally.unexplained += 1;
                }
                Verdict::NonNullCheck => {
                    tally.differ += 1;
                    tally.non_null_check += 1;
                }
                Verdict::NotTypeCorrect => tally.not_type_correct += 1,
                Verdict::Refused(_) => tally.refused += 1,
                Verdict::Rejected(_) => tally.rejected += 1,
                Verdict::Failed(_) => tally.failed += 1,
            }
        }
        tally
    }
}
