//! What a case gives through this compiler: upstream's expected outcome, or
//! the difference the ledger records.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::engine::{Compile, Expected, Place, Reported, Through, agree};
use crate::suites::{Case, Divergence, Run, Runners, States, Suite};

/// The most characters of a failure's text an outcome keeps.
const TEXT_LIMIT: usize = 160;

/// The most characters of an expression and its type an outcome keeps.
const TYPE_LIMIT: usize = 100;

/// The cases whose runner ends before it compiles anything, through either
/// front end: two modules of one name, which it reports itself.
const COMPILES_NOTHING: &[&str] = &["fixtures/multi/errors/ambiguous_ts_subm"];

/// How a case that does not give upstream's outcome differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// We refuse a construct as not lowered yet (STC0025).
    Refused,
    /// We report errors in a program upstream runs.
    Rejected,
    /// We report no error in a program upstream rejects.
    Accepted,
    /// Both report, at different places or a different number of times.
    Differs,
    /// The program compiles and its run fails, or the engine fails on our
    /// tree.
    Fails,
    /// A TypeScript case diverges from `tsc` where upstream's does not.
    Diverges,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Refused,
        Self::Rejected,
        Self::Accepted,
        Self::Differs,
        Self::Fails,
        Self::Diverges,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Rejected => "rejected",
            Self::Accepted => "accepted",
            Self::Differs => "differs",
            Self::Fails => "fails",
            Self::Diverges => "diverges",
        }
    }
}

/// The outcome of a case that differs from upstream's.
#[derive(Clone, Debug)]
pub struct Difference {
    pub kind: Kind,
    /// The outcome as the ledger writes it: the kind, and what of ours
    /// makes it.
    pub text: String,
    /// The diagnostics of ours that make the difference, which the reasons
    /// of a ledger line answer for: those at a place where upstream reports
    /// another number.
    pub answers: Vec<Reported>,
    /// The codes of `answers` that TypeScript at the pin reports too, each
    /// with the place ([`Compile::pin_reports`]).
    pub typescript: BTreeSet<(String, Place)>,
    /// All that TypeScript at the pin reports of the case.
    pub pin: Vec<(String, Place)>,
    /// What ours lacks.
    pub lacks: Lacks,
}

/// What of upstream's outcome, or of `tsc`'s in a TypeScript case, ours
/// does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lacks {
    Nothing,
    /// Diagnostics of upstream's, at places where TypeScript at the pin
    /// reports no more errors than ours.
    WhatTypeScriptLacksToo,
    /// A diagnostic of upstream's where TypeScript reports an error ours
    /// has not; a type or an error of `tsc`'s in a TypeScript case.
    More,
}

/// What came of a case.
#[derive(Clone, Debug)]
pub enum Verdict {
    Passes,
    Differs(Difference),
    /// Upstream's own front end does not give the case's expected outcome
    /// through the same calls: the harness is at fault, never the case.
    Broken(String),
}

/// How many of `tsc`'s expressions a TypeScript case compares, through each
/// front end. An expression is compared where the tree holds its text as
/// often on the line, so a tree of another shape compares fewer, and one
/// that stops at an error none after it. A case that compares fewer through
/// ours is committed, so that none is lost unseen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    pub ours: usize,
    pub upstream: usize,
}

/// Runs `case` through this compiler, and through upstream's front end
/// where the case states diagnostics, which ours are held to, where it
/// compares with `tsc`, and where it does not pass.
pub fn judge(case: &Case, runners: &Runners) -> (Verdict, Compared) {
    let mut compared = Compared::default();
    let states = match case.states() {
        Ok(states) => states,
        Err(message) => return (Verdict::Broken(message), compared),
    };
    let compares = case.suite == Suite::TypeScript;
    let upstream =
        (states.diagnostics || compares).then(|| case.run(Through::Upstream, None, runners));
    let expected = upstream
        .as_ref()
        .filter(|_| states.diagnostics)
        .map(|upstream| Expected {
            calls: upstream.calls.given.clone(),
            warnings: states.warnings,
        });
    let ours = case.run(Through::Ours, expected, runners);
    if let Some(problem) = unswapped(&case.name, &ours) {
        return (Verdict::Broken(problem), compared);
    }
    let upstream = match upstream {
        Some(upstream) => upstream,
        None if ours.result.is_ok() => return (Verdict::Passes, compared),
        None => case.run(Through::Upstream, None, runners),
    };
    if let Err(message) = &upstream.result {
        let problem = format!("through upstream's front end: {message}");
        return (Verdict::Broken(problem), compared);
    }
    let of = |run: &Run| run.comparison.as_ref().map_or(0, |one| one.compared);
    compared.ours = of(&ours);
    compared.upstream = of(&upstream);
    let found = if compares {
        diverges(&ours, &upstream)
    } else {
        differs(&ours, &upstream, states, case.is_directory())
    };
    let verdict = found.map_or(Verdict::Passes, |(kind, details, answers)| {
        let reports: Vec<(String, Place)> = ours
            .calls
            .compiles
            .iter()
            .flat_map(Compile::pin_reports)
            .collect();
        let lacks = if compares {
            // An error of ours is `extra`, which `answers` holds.
            let more = details.contains("type@") || details.contains("missed@");
            if more { Lacks::More } else { Lacks::Nothing }
        } else {
            lacks(
                &reported(&ours.calls.compiles),
                &reported(&upstream.calls.compiles),
                states,
                &reports,
            )
        };
        Verdict::Differs(Difference {
            kind,
            text: format!("{} {details}", kind.name()),
            typescript: typescripts(&answers, &reports),
            answers,
            pin: reports,
            lacks,
        })
    });
    (verdict, compared)
}

/// What is wrong where `ours`, the run of the case `name`, made none of the
/// swapped calls: its runner reaches the engine by a call
/// `engine` does not swap, so it ran upstream's front end.
fn unswapped(name: &str, ours: &Run) -> Option<String> {
    let nothing = COMPILES_NOTHING.contains(&name);
    match (!ours.calls.called, nothing) {
        (true, false) => Some("it makes no swapped compile call".to_string()),
        (false, true) => Some("it compiles, and COMPILES_NOTHING names it".to_string()),
        _ => None,
    }
}

/// The codes of `answers`, no Submilli rule's, that TypeScript at the pin
/// reports at their places, of all its `reports`.
fn typescripts(answers: &[Reported], reports: &[(String, Place)]) -> BTreeSet<(String, Place)> {
    let ours: BTreeSet<(&str, &Place)> = answers
        .iter()
        .filter(|one| one.rule.is_none())
        .filter_map(|one| Some((one.code.as_deref()?, &one.place)))
        .collect();
    reports
        .iter()
        .filter(|(code, place)| ours.contains(&(code.as_str(), place)))
        .cloned()
        .collect()
}

/// What `mine` lacks of `theirs`, upstream's diagnostics of the same case
/// (its errors, and its warnings where the case states them), where
/// TypeScript at the pin reports `reports`.
fn lacks(
    mine: &[Reported],
    theirs: &[Reported],
    states: States,
    reports: &[(String, Place)],
) -> Lacks {
    let (ours, upstream) = (places(mine), places(theirs));
    let errors = |place: &Place| ours.get(&(true, place)).copied().unwrap_or(0);
    let mut lacks = Lacks::Nothing;
    for ((error, place), number) in upstream {
        let stated = states.diagnostics && (error || states.warnings);
        if !stated
            || ours
                .get(&(error, place))
                .is_some_and(|have| *have >= number)
        {
            continue;
        }
        let typescript = reports.iter().filter(|(_, at)| at == place).count();
        if typescript > errors(place) {
            return Lacks::More;
        }
        lacks = Lacks::WhatTypeScriptLacksToo;
    }
    lacks
}

/// What every one of `compiles` reported.
fn reported(compiles: &[Compile]) -> Vec<Reported> {
    compiles
        .iter()
        .flat_map(|compile| compile.reported.clone())
        .collect()
}

/// A difference: its kind, its details, and the diagnostics of ours that
/// make it.
type Found = (Kind, String, Vec<Reported>);

/// How the case, run through both front ends, diverges from `tsc` where
/// upstream's does not: a type of ours that differs from `tsc`'s, where
/// upstream's does not or is another; an error of `tsc`'s we lack; an error
/// of ours it lacks, in any words. A construct we refuse and an internal
/// failure are a difference wherever `tsc` and upstream report. `None` where there is none: the
/// suite's outcome, or a closer one.
fn diverges(ours: &Run, upstream: &Run) -> Option<Found> {
    let Some(comparison) = &ours.comparison else {
        let message = ours.result.as_ref().err().map_or("", String::as_str);
        return Some((Kind::Fails, shortened(message), Vec::new()));
    };
    let mut theirs: Vec<&Divergence> = upstream
        .comparison
        .iter()
        .flat_map(|comparison| &comparison.divergences)
        .collect();
    let reported = reported(&ours.calls.compiles);
    let mut answers: Vec<Reported> = Vec::new();
    let mut details: Vec<(usize, String)> = Vec::new();
    // The runner puts an error of no file on the first line.
    let line_of = |one: &Reported| one.place.line.max(1) as usize;
    for divergence in &comparison.divergences {
        if let Some(at) = theirs.iter().position(|one| *one == divergence) {
            theirs.swap_remove(at);
            continue;
        }
        let Divergence { line, kind, what } = divergence;
        if *kind == "extra" {
            let errors = reported.iter().filter(|one| one.error);
            let before = answers.len();
            answers.extend(errors.filter(|one| line_of(one) == *line).cloned());
            if answers.len() == before {
                details.push((*line, format!("{kind}@{line}")));
            }
        } else {
            details.push((*line, format!("{kind}@{line}({})", clipped(what))));
        }
    }
    answers.extend(reported.into_iter().filter(Reported::answers_nothing));
    let mut seen = BTreeSet::new();
    answers.retain(|one| seen.insert((one.place.clone(), one.code.clone(), one.message.clone())));
    details.extend(answers.iter().map(|one| {
        let line = line_of(one);
        (line, format!("{}@{line}", coded(one)))
    }));
    details.sort();
    details.dedup();
    let details: Vec<String> = details.into_iter().map(|(_, detail)| detail).collect();
    (!details.is_empty()).then(|| (Kind::Diverges, details.join(" "), answers))
}

/// `text` on one line, cut after [`TYPE_LIMIT`] characters.
fn clipped(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(TYPE_LIMIT).collect()
}

/// How a case of diagnostics or of a run, run through both front ends,
/// differs from upstream's outcome; `files` where a place names its file. A
/// case that states its diagnostics has upstream's outcome where every call
/// of ours agrees with upstream's, and not where its runner found the words
/// it looks for in ours at another place.
fn differs(ours: &Run, upstream: &Run, states: States, files: bool) -> Option<Found> {
    let shown = |reported: &[Reported]| listed(reported, files);
    let fails = |message: &str| Some((Kind::Fails, shortened(message), Vec::new()));
    let mut mine = reported(&ours.calls.compiles);
    if states.diagnostics {
        let (ours_of, theirs_of) = (&ours.calls.compiles, &upstream.calls.compiles);
        let agreed = ours_of.len() == theirs_of.len()
            && ours_of
                .iter()
                .zip(theirs_of)
                .all(|(ours, theirs)| agree(&ours.reported, &theirs.reported, states.warnings));
        if agreed {
            return ours
                .result
                .as_ref()
                .err()
                .and_then(|message| fails(message));
        }
        let mut theirs = reported(theirs_of);
        if !states.warnings {
            mine.retain(|one| one.error);
            theirs.retain(|one| one.error);
        }
        let answers = disagreeing(&mine, &theirs);
        return Some(if mine.iter().any(Reported::is_refusal) {
            (Kind::Refused, shown(&mine), answers)
        } else if !mine.iter().any(|one| one.error) && theirs.iter().any(|one| one.error) {
            (
                Kind::Accepted,
                format!("upstream {}", shown(&theirs)),
                answers,
            )
        } else {
            let text = format!("ours {} upstream {}", shown(&mine), shown(&theirs));
            (Kind::Differs, text, answers)
        });
    }
    let message = ours.result.as_ref().err()?;
    mine.retain(|one| one.error);
    // A failure of the engine on our tree is an error of no file.
    if let Some(failure) = mine
        .iter()
        .find(|one| one.code.is_none() && one.place.line == 0)
    {
        return fails(&failure.message);
    }
    if mine.is_empty() {
        return fails(message);
    }
    let kind = if mine.iter().any(Reported::is_refusal) {
        Kind::Refused
    } else {
        Kind::Rejected
    };
    Some((kind, shown(&mine), mine))
}

/// How many errors and how many warnings are reported at each place.
fn places(reported: &[Reported]) -> BTreeMap<(bool, &Place), usize> {
    let mut places = BTreeMap::new();
    for one in reported {
        *places.entry((one.error, &one.place)).or_default() += 1;
    }
    places
}

/// The diagnostics of `mine` that make it differ from `theirs`: those at a
/// place where `theirs` has another number of them, and those that answer
/// nothing.
fn disagreeing(mine: &[Reported], theirs: &[Reported]) -> Vec<Reported> {
    let (ours, upstream) = (places(mine), places(theirs));
    mine.iter()
        .filter(|one| {
            let place = (one.error, &one.place);
            one.answers_nothing() || ours.get(&place) != upstream.get(&place)
        })
        .cloned()
        .collect()
}

/// Diagnostics as an outcome lists them, by place: `TS2322@4`, a Submilli
/// rule's with its row (`TS2322[array-invariance]@4`), one of upstream's or
/// the engine's `@4`, a warning's with `?`; the file before the line where
/// the case has several.
fn listed(reported: &[Reported], files: bool) -> String {
    if reported.is_empty() {
        return "none".to_string();
    }
    let mut by_place: Vec<(&Place, String)> = reported
        .iter()
        .map(|one| {
            let mut text = coded(one);
            if !one.error {
                text.push('?');
            }
            text.push('@');
            if files {
                let _ = write!(text, "{}:", one.place.file);
            }
            let _ = write!(text, "{}", one.place.line);
            (&one.place, text)
        })
        .collect();
    by_place.sort();
    let texts: Vec<String> = by_place.into_iter().map(|(_, text)| text).collect();
    texts.join(" ")
}

fn coded(one: &Reported) -> String {
    match (&one.code, one.rule) {
        (Some(code), Some(rule)) => format!("{code}[{rule}]"),
        (Some(code), None) => code.clone(),
        (None, _) => String::new(),
    }
}

/// The line of a failure's text that says what failed, without the offset
/// in the module, which every change of the code before it moves, and the
/// source line it failed on, where the text has a backtrace.
fn shortened(message: &str) -> String {
    let line = message
        .lines()
        .find(|line| line.starts_with("error: "))
        .or_else(|| message.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or("no message");
    let line = line.split(" (at offset").next().unwrap_or(line);
    let mut text: String = line.replace('\t', " ").chars().take(TEXT_LIMIT).collect();
    if let Some(at) = trapped_at(message) {
        let _ = write!(text, " @{at}");
    }
    text
}

/// The line of the first frame of the backtrace in `message` that has one:
/// `at <function> (<file>:<line>:<column>)`.
fn trapped_at(message: &str) -> Option<u32> {
    message.lines().find_map(|line| {
        let frame = line.trim_start().strip_prefix("at ")?;
        let (_, place) = frame.split_once(" (")?;
        let (place, _role) = place.split_once(')')?;
        let (place, _column) = place.rsplit_once(':')?;
        place.rsplit_once(':')?.1.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Calls;
    use crate::suites::Comparison;

    fn one(error: bool, line: u32, code: Option<&str>, rule: Option<&'static str>) -> Reported {
        Reported {
            error,
            place: Place {
                file: "a.ts".to_string(),
                line,
            },
            message: format!("message of line {line}"),
            code: code.map(str::to_string),
            rule,
        }
    }

    fn error(line: u32, code: &str) -> Reported {
        one(true, line, Some(code), None)
    }

    /// One of upstream's front end.
    fn theirs(line: u32) -> Reported {
        one(true, line, None, None)
    }

    fn lines(answers: &[Reported]) -> Vec<u32> {
        answers.iter().map(|one| one.place.line).collect()
    }

    /// A run whose compile calls reported `calls`, one each.
    fn run(result: Result<(), &str>, calls: &[&[Reported]]) -> Run {
        Run {
            result: result.map_err(str::to_string),
            calls: Calls {
                compiles: calls
                    .iter()
                    .map(|reported| Compile::reporting(reported.to_vec()))
                    .collect(),
                given: Vec::new(),
                called: true,
            },
            comparison: None,
        }
    }

    const NOTHING: States = States {
        diagnostics: false,
        warnings: false,
    };
    const ERRORS: States = States {
        diagnostics: true,
        warnings: false,
    };
    const WARNINGS: States = States {
        diagnostics: true,
        warnings: true,
    };

    #[test]
    fn a_program_upstream_runs_is_rejected_refused_or_fails() {
        let upstream = run(Ok(()), &[&[]]);
        let of = |mine: &[Reported]| {
            let ours = run(Err("error: it traps\nat x"), &[mine]);
            differs(&ours, &upstream, NOTHING, false).expect("it differs")
        };
        let warning = one(false, 2, Some("STC0006"), Some("suppression-directives"));
        let (kind, text, answers) = of(&[
            error(9, "TS2339"),
            one(true, 4, Some("TS2322"), Some("array-invariance")),
            warning.clone(),
        ]);
        assert_eq!(kind, Kind::Rejected);
        assert_eq!(text, "TS2322[array-invariance]@4 TS2339@9");
        assert_eq!(lines(&answers), [9, 4]);

        let refusal = one(true, 3, Some("STC0025"), Some("not-lowered"));
        let (kind, _, answers) = of(&[error(9, "TS2339"), refusal]);
        assert_eq!((kind, lines(&answers)), (Kind::Refused, vec![9, 3]));

        // The run fails after a compile of no error, and the engine on our
        // tree, whose failure has no place.
        let (kind, text, answers) = of(std::slice::from_ref(&warning));
        assert_eq!((kind, text.as_str()), (Kind::Fails, "error: it traps"));
        assert!(answers.is_empty());
        let engine = Reported {
            message: "type mismatch (at offset 0x12)".to_string(),
            ..theirs(0)
        };
        let (kind, text, _) = of(&[engine]);
        assert_eq!((kind, text.as_str()), (Kind::Fails, "type mismatch"));

        // A warning is no difference where the case passes.
        let passes = run(Ok(()), &[&[warning]]);
        assert!(differs(&passes, &upstream, NOTHING, false).is_none());
    }

    #[test]
    fn a_program_upstream_rejects_is_accepted_or_differs_by_place() {
        let of = |mine: &[Reported], upstream: &[Reported]| {
            let ours = run(Err("no diagnostic of the needle"), &[mine]);
            differs(&ours, &run(Ok(()), &[upstream]), WARNINGS, false).expect("it differs")
        };
        let (kind, text, _) = of(&[], &[theirs(7), theirs(8)]);
        assert_eq!((kind, text.as_str()), (Kind::Accepted, "upstream @7 @8"));

        // Only what stands where the numbers differ makes the difference.
        let mine = [error(2, "TS2448"), error(2, "TS2454"), error(5, "TS2322")];
        let (kind, text, answers) = of(&mine, &[theirs(2), theirs(5), theirs(6)]);
        assert_eq!(kind, Kind::Differs);
        assert_eq!(text, "ours TS2448@2 TS2454@2 TS2322@5 upstream @2 @5 @6");
        assert_eq!(lines(&answers), [2, 2]);

        // A refusal is no answer, where upstream reports too.
        let refusal = one(true, 7, Some("STC0025"), Some("not-lowered"));
        let (kind, _, answers) = of(&[refusal], &[theirs(7)]);
        assert_eq!((kind, lines(&answers)), (Kind::Refused, vec![7]));

        // A warning upstream states and ours lacks is no accepted program.
        let (kind, text, _) = of(&[], &[one(false, 3, None, None)]);
        assert_eq!(
            (kind, text.as_str()),
            (Kind::Differs, "ours none upstream ?@3")
        );
    }

    #[test]
    fn a_case_agrees_by_place_whatever_its_runner_finds_in_our_words() {
        let upstream = run(Ok(()), &[&[theirs(2)], &[theirs(5)]]);
        let of = |result, calls: &[&[Reported]], states| {
            differs(&run(result, calls), &upstream, states, false)
        };
        let (two, five) = ([error(2, "TS2322")], [error(5, "TS2322")]);
        assert!(of(Ok(()), &[&two, &five], ERRORS).is_none());

        // The runner passes it: our words hold its needle at another place,
        // or only the first call agrees.
        let elsewhere = [error(3, "TS2322")];
        let (kind, text, answers) = of(Ok(()), &[&elsewhere, &five], ERRORS).expect("it differs");
        assert_eq!(kind, Kind::Differs);
        assert_eq!(text, "ours TS2322@3 TS2322@5 upstream @2 @5");
        assert_eq!(lines(&answers), [3]);
        assert!(of(Ok(()), &[&two], ERRORS).is_some());

        // Agreed, and the runner still fails it.
        let (kind, text, _) = of(Err("its run traps"), &[&two, &five], ERRORS).expect("it fails");
        assert_eq!((kind, text.as_str()), (Kind::Fails, "its run traps"));

        // A warning counts, and is listed, only where the case states it.
        let warned = [error(2, "TS2322"), one(false, 9, Some("STC0006"), None)];
        assert!(of(Ok(()), &[&warned, &five], ERRORS).is_none());
        assert!(of(Ok(()), &[&warned, &five], WARNINGS).is_some());
        let (_, text, _) = of(Ok(()), &[&warned], ERRORS).expect("it differs");
        assert_eq!(text, "ours TS2322@2 upstream @2 @5");
    }

    #[test]
    fn a_case_that_makes_no_swapped_call_is_the_harnesss_fault() {
        let calls = |called| {
            let mut run = run(Ok(()), &[]);
            run.calls.called = called;
            run
        };
        assert!(unswapped("fixtures/a.ts", &calls(false)).is_some());
        assert!(unswapped("fixtures/a.ts", &calls(true)).is_none());
        assert!(unswapped(COMPILES_NOTHING[0], &calls(false)).is_none());
        assert!(unswapped(COMPILES_NOTHING[0], &calls(true)).is_some());
    }

    #[test]
    fn the_places_of_several_files_name_them() {
        assert_eq!(listed(&[error(3, "TS2322")], true), "TS2322@a.ts:3");
        assert_eq!(listed(&[error(3, "TS2322")], false), "TS2322@3");
    }

    #[test]
    fn a_long_failure_is_cut_at_a_character() {
        let text = "é".repeat(TEXT_LIMIT + 1);
        assert_eq!(shortened(&text).chars().count(), TEXT_LIMIT);
        assert_eq!(shortened("\n  \nfirst\tline\nsecond"), "first line");
        assert_eq!(shortened(""), "no message");
    }

    #[test]
    fn a_failure_names_the_line_it_traps_at() {
        let trapped = "trapped:\nerror: Error: assertion failed\n  \
                       at assert (prelude)\n  \
                       at main (a:b.ts:41:3)  [thrown here]\n40 | x(\n  \
                       at entry (a.ts:9:1)  [entry]\n";
        assert_eq!(shortened(trapped), "error: Error: assertion failed @41");
        assert_eq!(shortened("error: x\nat no place"), "error: x");
        assert_eq!(shortened("error: x\nat f (a.ts:b:1)"), "error: x");
    }

    fn divergence(line: usize, kind: &'static str, what: &str) -> Divergence {
        let what = what.to_string();
        Divergence { line, kind, what }
    }

    fn comparing(divergences: &[Divergence], errors: &[Reported]) -> Run {
        Run {
            comparison: Some(Comparison {
                compared: 1,
                divergences: divergences.to_vec(),
            }),
            ..run(Err("divergences"), &[errors])
        }
    }

    #[test]
    fn a_typescript_case_differs_by_the_divergences_upstream_does_not_have() {
        let upstream = comparing(
            &[
                divergence(3, "type", "x: any"),
                divergence(4, "extra", ""),
                divergence(7, "missed", "TS2322"),
            ],
            &[],
        );
        // Upstream's own, or fewer.
        let closer = comparing(&[divergence(3, "type", "x: any")], &[]);
        assert!(diverges(&closer, &upstream).is_none());

        let ours = comparing(
            &[
                divergence(1, "extra", ""),
                divergence(3, "type", "x: any"),
                divergence(5, "type", "y: {\n  a: 1 }"),
                divergence(6, "extra", ""),
            ],
            &[
                error(0, "TS2318"),
                error(4, "TS2300"),
                error(6, "TS2322"),
                one(false, 6, Some("STC0006"), None),
            ],
        );
        let (kind, text, answers) = diverges(&ours, &upstream).expect("it differs");
        assert_eq!(kind, Kind::Diverges);
        assert_eq!(text, "TS2318@1 type@5(y: { a: 1 }) TS2322@6");
        assert_eq!(lines(&answers), [0, 6]);

        let fails = run(Err("panicked: a bug"), &[]);
        let (kind, text, _) = diverges(&fails, &upstream).expect("it fails");
        assert_eq!((kind, text.as_str()), (Kind::Fails, "panicked: a bug"));
    }

    #[test]
    fn a_divergence_at_a_line_of_upstreams_is_ours_where_it_is_another() {
        let upstream = comparing(
            &[
                divergence(3, "type", "x: any"),
                divergence(3, "missed", "TS2322"),
            ],
            &[],
        );
        let text = |divergences: &[Divergence]| {
            diverges(&comparing(divergences, &[]), &upstream).map(|(_, text, _)| text)
        };
        let any = divergence(3, "type", "x: any");
        assert_eq!(text(std::slice::from_ref(&any)), None);
        let once = Some("type@3(x: any)".to_string());
        assert_eq!(text(&[any.clone(), any]), once);
        let other = text(&[divergence(3, "type", "x: never")]);
        assert_eq!(other.as_deref(), Some("type@3(x: never)"));
        // An error of the runner's at a line where no call reported one.
        assert_eq!(
            text(&[divergence(6, "extra", "")]).as_deref(),
            Some("extra@6")
        );
        let other = text(&[divergence(3, "missed", "TS2345")]);
        assert_eq!(other.as_deref(), Some("missed@3(TS2345)"));
    }

    #[test]
    fn a_refusal_in_a_typescript_case_is_a_difference_wherever_it_stands() {
        // `tsc` reports at its line too, so it is no divergence there.
        let refusal = one(true, 3, Some("STC0025"), Some("not-lowered"));
        let upstream = comparing(&[], &[]);
        let ours = comparing(&[], &[refusal.clone(), error(3, "TS2322")]);
        let (kind, text, answers) = diverges(&ours, &upstream).expect("it differs");
        assert_eq!(kind, Kind::Diverges);
        assert_eq!(text, "STC0025[not-lowered]@3");
        assert_eq!(lines(&answers), [3]);
        // Beside a divergence at its line, once.
        let ours = comparing(&[divergence(3, "extra", "")], &[refusal]);
        let (_, text, answers) = diverges(&ours, &upstream).expect("it differs");
        assert_eq!(text, "STC0025[not-lowered]@3");
        assert_eq!(answers.len(), 1);
    }

    #[test]
    fn typescript_answers_for_its_own_codes_at_their_places() {
        let source = "const n: number = \"a\";\nconst m: number = \"b\";\n";
        let reports = Compile::of_script(source).pin_reports();
        let at = |line, code: &str, rule| Reported {
            place: Place {
                file: "case".to_string(),
                line,
            },
            ..one(true, line, Some(code), rule)
        };
        let codes = |answers: &[Reported]| typescripts(answers, &reports).len();
        assert_eq!(codes(&[at(1, "TS2322", None)]), 1);
        assert_eq!(codes(&[at(3, "TS2322", None)]), 0);
        assert_eq!(codes(&[at(1, "TS2345", None)]), 0);
        assert_eq!(codes(&[at(1, "TS2322", Some("array-invariance"))]), 0);
        // Each at its own place.
        let both = [at(1, "TS2322", None), at(2, "TS2322", None)];
        let found = typescripts(&both, &reports);
        let places: Vec<u32> = found.iter().map(|(_, place)| place.line).collect();
        assert_eq!(places, [1, 2]);
    }

    #[test]
    fn what_ours_lacks_is_typescripts_silence_or_more() {
        let of = |mine: &[Reported], theirs: &[Reported], states, reports: &[(&str, u32)]| {
            let reports: Vec<(String, Place)> = reports
                .iter()
                .map(|(code, line)| ((*code).to_string(), error(*line, code).place))
                .collect();
            lacks(mine, theirs, states, &reports)
        };
        let mine = [error(2, "TS2322")];
        let silent = Lacks::WhatTypeScriptLacksToo;
        assert_eq!(of(&mine, &[theirs(2)], ERRORS, &[]), Lacks::Nothing);
        // A second error at our line, and one at another.
        assert_eq!(
            of(&mine, &[theirs(2), theirs(2)], ERRORS, &[("TS2322", 2)]),
            silent
        );
        assert_eq!(
            of(
                &mine,
                &[theirs(2), theirs(2)],
                ERRORS,
                &[("TS2322", 2), ("TS7006", 2)]
            ),
            Lacks::More
        );
        assert_eq!(of(&[], &[theirs(5)], ERRORS, &[("TS2322", 2)]), silent);
        let both = [theirs(4), theirs(5), theirs(6)];
        assert_eq!(of(&[], &both, ERRORS, &[("TS2322", 5)]), Lacks::More);
        // A warning, where the case states it; an error is none.
        let warned = [one(false, 2, None, None)];
        assert_eq!(of(&mine, &warned, ERRORS, &[]), Lacks::Nothing);
        assert_eq!(of(&mine, &warned, WARNINGS, &[("TS2322", 2)]), silent);
        // A program upstream runs states nothing.
        assert_eq!(of(&mine, &both, NOTHING, &[]), Lacks::Nothing);
    }
}
