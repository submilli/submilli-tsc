//! The ledger of upstream's suites, `conformance/upstream/ledger.tsv`: every
//! case that does not give upstream's outcome through this compiler, what it
//! gives instead, and why (INT-156, D-1004, D-1005).
//!
//! One line a case, in name order, its fields separated by a tab:
//!
//! - the case, `<suite>/<path or test>`;
//! - its outcome, as [`Difference::text`] writes it;
//! - its reasons, separated by `; `:
//!   - `row <id>`: a row of `docs/divergences.md` the operator decided;
//!   - `dropped <id>`: a row the operator dropped, so that a program
//!     upstream rejects stays TypeScript's;
//!   - `proposed <id>`: a row still `Proposed`;
//!   - `typescript TS<n>`: TypeScript at the pin reports this code at each
//!     place where ours does and upstream does not, which the run checks;
//!   - `typescript none`: TypeScript at the pin reports no error more than
//!     ours at each place where upstream reports more, which the run checks:
//!     an error or a warning of upstream's alone;
//!   - `class <name>`: a class `docs/integration-proof.md` gives the type
//!     lines of the TypeScript conformance; it answers for those alone;
//!   - `defect <SUB-n>`: a defect of upstream's back end, by the issue the
//!     ledger of run tests (`tests/lowering/upstream-defects.tsv`) holds a
//!     script to; it answers for the run of a case alone;
//!   - `owner <ID>`: the row of `docs/plan.md`, not `Done`, that owns it;
//! - a note, where the reasons do not say enough.
//!
//! A case that differs has a line that states its outcome, and its reasons
//! answer for every diagnostic that makes the difference; a line of a case
//! that passes, gives another outcome or does not exist fails. The counts
//! (`counts.tsv`) are committed beside it.
//!
//! What ours lacks (a diagnostic of upstream's, in `accepted` and
//! `differs`; in a TypeScript case a type, `type@`, and an error of `tsc`'s,
//! `missed@`) needs `typescript none`, a row, a class or an owner. The run
//! cannot tell which row or class explains it, so any stands, and the reader
//! of the line judges it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

use crate::documents::Documents;
use crate::outcome::{Compared, Difference, Kind, Lacks, Verdict};
use crate::suites::Suite;

/// What a line of no reason yet has in their place, as the update writes
/// it; it is no reason, so the gate fails until one is written.
const UNEXPLAINED: &str = "?";

/// What stands for a code in the reason that TypeScript reports nothing
/// where upstream does.
const NO_CODE: &str = "none";

const HEADER: &str = "\
# The cases of upstream's suites that do not give upstream's outcome through
# this compiler (INT-156, D-1005): the case, its outcome, its reasons and a
# note, separated by tabs. The format and the checks are
# crates/submilli-tsc-contract-parity/tests/upstream/ledger.rs's. After a change,
# `UPSTREAM_UPDATE=1 cargo test --release --test upstream` in that crate rewrites
# the outcomes and leaves `?` where a reason is to be written.
";

const COUNTS_HEADER: &str = "\
# The counts of upstream's suites through this compiler (INT-156): the cases
# of each suite by outcome, and the lines of ledger.tsv by reason (a line of
# two reasons counts at both). Written by the update, as ledger.tsv.
";

const COMPARED_HEADER: &str = "\
# The cases of upstream's TypeScript suite that compare fewer of `tsc`'s
# expressions through this compiler than through upstream's front end, a case
# that passes too: the case, how many through ours and through upstream's
# (INT-156, D-1005 (3)). The last line is every case's, listed or not. Written
# by the update, as ledger.tsv.
";

/// Why a case differs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    Row(String),
    Dropped(String),
    Proposed(String),
    TypeScript(String),
    Class(String),
    Defect(String),
    Owner(String),
}

impl Reason {
    fn parse(text: &str) -> Option<Self> {
        let (kind, name) = text.split_once(' ')?;
        if name.is_empty() || name.contains(' ') {
            return None;
        }
        let name = name.to_string();
        match kind {
            "row" => Some(Self::Row(name)),
            "dropped" => Some(Self::Dropped(name)),
            "proposed" => Some(Self::Proposed(name)),
            "typescript" => Some(Self::TypeScript(name)),
            "class" => Some(Self::Class(name)),
            "defect" => Some(Self::Defect(name)),
            "owner" => Some(Self::Owner(name)),
            _ => None,
        }
    }

    /// What the counts count it as: TypeScript's codes are one reason.
    fn counted(&self) -> String {
        match self {
            Self::TypeScript(_) => "typescript".to_string(),
            Self::Row(_)
            | Self::Dropped(_)
            | Self::Proposed(_)
            | Self::Class(_)
            | Self::Defect(_)
            | Self::Owner(_) => self.to_string(),
        }
    }

    /// What is wrong with what it names, if anything.
    fn problem(&self, documents: &Documents) -> Option<String> {
        match self {
            Self::Row(row) if !documents.is_decided(row) => Some(format!(
                "`{row}` is no row of docs/divergences.md the operator decided"
            )),
            Self::Dropped(row) if !documents.is_dropped(row) => Some(format!(
                "`{row}` is no row of docs/divergences.md the operator dropped"
            )),
            Self::Proposed(row) if !documents.is_proposed(row) => Some(format!(
                "`{row}` is no `Proposed` row of docs/divergences.md"
            )),
            Self::Class(class) if !documents.is_class(class) => Some(format!(
                "`{class}` is no class of docs/integration-proof.md's TypeScript conformance"
            )),
            Self::Defect(issue) if !documents.is_defect(issue) => Some(format!(
                "`{issue}` is no issue of tests/lowering/upstream-defects.tsv"
            )),
            Self::Owner(issue) if !documents.is_open(issue) => Some(format!(
                "`{issue}` is no row of docs/plan.md that is still to do"
            )),
            Self::TypeScript(code)
                if code != NO_CODE
                    && !code.strip_prefix("TS").is_some_and(|number| {
                        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
                    }) =>
            {
                Some(format!("`{code}` is no code of TypeScript's"))
            }
            _ => None,
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Row(name) => write!(f, "row {name}"),
            Self::Dropped(name) => write!(f, "dropped {name}"),
            Self::Proposed(name) => write!(f, "proposed {name}"),
            Self::TypeScript(name) => write!(f, "typescript {name}"),
            Self::Class(name) => write!(f, "class {name}"),
            Self::Defect(name) => write!(f, "defect {name}"),
            Self::Owner(name) => write!(f, "owner {name}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    outcome: String,
    /// Empty where the update left them to be written.
    reasons: Vec<Reason>,
    note: String,
}

/// What is wrong with a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The number of the line.
    line: usize,
    text: String,
    /// Whether the ledger does not hold all the line says, so that writing
    /// it again loses some.
    pub loses: bool,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ledger.tsv:{}: {}", self.line, self.text)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    lines: BTreeMap<String, Line>,
}

impl Ledger {
    /// The ledger `text`, and what is wrong with its lines.
    pub fn parse(text: &str, documents: &Documents) -> (Self, Vec<Problem>) {
        let mut ledger = Self::default();
        let mut problems = Vec::new();
        for (index, line) in text.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut problem = |loses, text| {
                problems.push(Problem {
                    line: index + 1,
                    text,
                    loses,
                });
            };
            let fields: Vec<&str> = line.split('\t').collect();
            let (case, outcome, reasons, note) = match fields[..] {
                [case, outcome, reasons] => (case, outcome, reasons, ""),
                [case, outcome, reasons, note] => (case, outcome, reasons, note),
                _ => {
                    problem(
                        true,
                        "not `case<TAB>outcome<TAB>reasons[<TAB>note]`".to_string(),
                    );
                    continue;
                }
            };
            let mut parsed = Vec::new();
            for reason in reasons.split("; ") {
                match Reason::parse(reason) {
                    Some(reason) => {
                        if let Some(text) = reason.problem(documents) {
                            problem(false, format!("{case}: {text}"));
                        }
                        parsed.push(reason);
                    }
                    None if reasons == UNEXPLAINED => {
                        problem(false, format!("{case}: no reason is written yet"));
                    }
                    None => problem(true, format!("{case}: `{reason}` is no reason")),
                }
            }
            let line = Line {
                outcome: outcome.to_string(),
                reasons: parsed,
                note: note.to_string(),
            };
            if ledger.lines.insert(case.to_string(), line).is_some() {
                problem(true, format!("{case} has two lines"));
            }
        }
        (ledger, problems)
    }

    /// What is wrong between the ledger and `verdicts`, the cases that ran:
    /// every case of the suites, or, where `partial`, some of them, whose
    /// absence then says nothing.
    pub fn check(&self, verdicts: &BTreeMap<String, Verdict>, partial: bool) -> Vec<String> {
        let mut problems = Vec::new();
        for (case, verdict) in verdicts {
            match (verdict, self.lines.get(case)) {
                (Verdict::Passes, None) => {}
                (Verdict::Passes, Some(_)) => {
                    problems.push(format!(
                        "{case} gives upstream's outcome: remove its line of ledger.tsv"
                    ));
                }
                (Verdict::Broken(message), _) => problems.push(format!(
                    "{case}: the harness does not reproduce upstream's runner: {message}"
                )),
                (Verdict::Differs(difference), None) => problems.push(format!(
                    "{case} has no line in ledger.tsv: {}{}",
                    difference.text,
                    messages(difference)
                )),
                (Verdict::Differs(difference), Some(line)) if difference.text != line.outcome => {
                    problems.push(format!(
                        "{case} gives another outcome than its line of ledger.tsv:\n  line: {}\n  \
                         now:  {}{}",
                        line.outcome,
                        difference.text,
                        messages(difference)
                    ));
                }
                (Verdict::Differs(difference), Some(line)) => problems.extend(
                    unanswered(difference, &line.reasons)
                        .into_iter()
                        .map(|problem| format!("{case}: {problem}")),
                ),
            }
        }
        if !partial {
            problems.extend(
                self.lines
                    .keys()
                    .filter(|case| !verdicts.contains_key(*case))
                    .map(|case| format!("{case} of ledger.tsv is no case of upstream's suites")),
            );
        }
        problems
    }

    /// The ledger of `verdicts`: the reasons and the note of a line whose
    /// outcome is unchanged, the line of a case the harness broke, and no
    /// reason for any other case.
    pub fn updated(&self, verdicts: &BTreeMap<String, Verdict>) -> Self {
        let lines = verdicts
            .iter()
            .filter_map(|(case, verdict)| {
                let line = self.lines.get(case);
                let difference = match verdict {
                    Verdict::Passes => return None,
                    Verdict::Broken(_) => return Some((case.clone(), line?.clone())),
                    Verdict::Differs(difference) => difference,
                };
                let kept = line.filter(|line| line.outcome == difference.text);
                let line = kept.cloned().unwrap_or_else(|| Line {
                    outcome: difference.text.clone(),
                    reasons: Vec::new(),
                    note: String::new(),
                });
                Some((case.clone(), line))
            })
            .collect();
        Self { lines }
    }

    /// The text of `ledger.tsv`.
    pub fn write(&self) -> String {
        let mut text = HEADER.to_string();
        for (case, line) in &self.lines {
            let reasons = if line.reasons.is_empty() {
                UNEXPLAINED.to_string()
            } else {
                let reasons: Vec<String> = line.reasons.iter().map(Reason::to_string).collect();
                reasons.join("; ")
            };
            let _ = write!(text, "{case}\t{}\t{reasons}", line.outcome);
            if !line.note.is_empty() {
                let _ = write!(text, "\t{}", line.note);
            }
            text.push('\n');
        }
        text
    }

    /// The text of `counts.tsv` for `verdicts`, every case of the suites.
    pub fn counts(&self, verdicts: &BTreeMap<String, Verdict>) -> String {
        let mut text = COUNTS_HEADER.to_string();
        for suite in Suite::ALL {
            let prefix = format!("{}/", suite.name());
            let of_suite: Vec<&Verdict> = verdicts
                .iter()
                .filter(|(case, _)| case.starts_with(&prefix))
                .map(|(_, verdict)| verdict)
                .collect();
            let count =
                |of: &dyn Fn(&Verdict) -> bool| of_suite.iter().filter(|one| of(one)).count();
            let _ = writeln!(text, "{}\tcases\t{}", suite.name(), of_suite.len());
            let passes = count(&|verdict| matches!(verdict, Verdict::Passes));
            let _ = writeln!(text, "{}\tpass\t{passes}", suite.name());
            for kind in Kind::ALL {
                let of_kind = count(
                    &|verdict| matches!(verdict, Verdict::Differs(difference) if difference.kind == kind),
                );
                if of_kind > 0 {
                    let _ = writeln!(text, "{}\t{}\t{of_kind}", suite.name(), kind.name());
                }
            }
        }
        let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
        for line in self.lines.values() {
            let named: BTreeSet<String> = line.reasons.iter().map(Reason::counted).collect();
            for reason in named {
                *reasons.entry(reason).or_default() += 1;
            }
        }
        for (reason, lines) in reasons {
            let _ = writeln!(text, "reason\t{reason}\t{lines}");
        }
        text
    }
}

/// The text of `compared.tsv` for `compared`, what each case compares.
pub fn compared(compared: &BTreeMap<String, Compared>) -> String {
    let mut text = COMPARED_HEADER.to_string();
    let mut all = Compared::default();
    for (case, one) in compared {
        all.ours += one.ours;
        all.upstream += one.upstream;
        if one.ours < one.upstream {
            let _ = writeln!(text, "{case}\t{}\t{}", one.ours, one.upstream);
        }
    }
    let _ = writeln!(text, "all\t{}\t{}", all.ours, all.upstream);
    text
}

/// Our messages of the diagnostics that make `difference`, one a line.
fn messages(difference: &Difference) -> String {
    let mut text = String::new();
    for one in &difference.answers {
        let code = one.code.as_deref().unwrap_or("engine");
        let _ = write!(
            text,
            "\n    {}:{} {code}: {}",
            one.place.file, one.place.line, one.message
        );
    }
    text
}

/// What of `difference` the `reasons` of its line do not answer for: a
/// refusal and a Cargo feature that is off have their owner, a Submilli
/// rule's diagnostic its row, and an error of TypeScript's checks
/// TypeScript's own report of it at its place, an owner or a row; what ours
/// lacks TypeScript's silence, an owner or a row, or, of a type, its class;
/// and TypeScript reports each code a reason says it does, a class is of a
/// type, and a defect of a run.
fn unanswered(difference: &Difference, reasons: &[Reason]) -> Vec<String> {
    if reasons.is_empty() {
        // The line's own problem says so.
        return Vec::new();
    }
    let owned = reasons.iter().any(|one| matches!(one, Reason::Owner(_)));
    let mut problems: Vec<String> = Vec::new();
    for one in &difference.answers {
        let Some(code) = &one.code else {
            // The engine's own rule: any reason says why it differs.
            continue;
        };
        let answered = match one.rule {
            // A refusal, and a Cargo feature that is off, wait for their
            // owner.
            _ if one.is_refusal() => owned,
            Some(rule) if rule.starts_with("feature:") => owned,
            Some(rule) => reasons.iter().any(
                |reason| matches!(reason, Reason::Row(row) | Reason::Proposed(row) if row == rule),
            ),
            None => {
                owned
                    || reasons.iter().any(|reason| match reason {
                        Reason::TypeScript(reported) => {
                            let at = (code.clone(), one.place.clone());
                            reported == code && difference.typescript.contains(&at)
                        }
                        Reason::Row(row) => !is_rule(difference, row),
                        _ => false,
                    })
            }
        };
        if !answered {
            let of = one.rule.map_or(String::new(), |rule| format!(" [{rule}]"));
            problems.push(format!(
                "no reason of its line answers for {code}{of} at {}:{}: {}",
                one.place.file, one.place.line, one.message
            ));
        }
    }
    let silent = reasons
        .iter()
        .any(|one| matches!(one, Reason::TypeScript(code) if code == NO_CODE));
    if silent && difference.lacks != Lacks::WhatTypeScriptLacksToo {
        problems.push(
            "`typescript none`: upstream reports nothing ours does not, or TypeScript at the pin \
             reports there too"
                .to_string(),
        );
    }
    // A type of a TypeScript case is no diagnostic of ours, so the row of
    // one beside it does not explain it.
    let types = difference.text.contains("type@");
    let explained = silent
        || reasons.iter().any(|one| match one {
            Reason::TypeScript(_) | Reason::Defect(_) => false,
            Reason::Class(_) => types,
            Reason::Row(row) => !types || !is_rule(difference, row),
            Reason::Dropped(_) | Reason::Proposed(_) | Reason::Owner(_) => true,
        });
    if difference.lacks != Lacks::Nothing && !explained {
        problems.push("no reason of its line answers for what ours lacks".to_string());
    }
    for reason in reasons {
        match reason {
            Reason::TypeScript(code)
                if code != NO_CODE && !difference.typescript.iter().any(|(one, _)| one == code) =>
            {
                problems.push(format!(
                    "TypeScript at the pin reports no {code} where ours does and upstream's does \
                     not"
                ));
            }
            Reason::Class(_) if !types => {
                problems.push(format!("`{reason}`: every type is `tsc`'s"));
            }
            Reason::Defect(_) if difference.kind != Kind::Fails => {
                problems.push(format!("`{reason}`: the case is not run"));
            }
            _ => {}
        }
    }
    problems
}

/// Whether `row` is the row of one of `difference`'s own diagnostics, which
/// answers for that one alone.
fn is_rule(difference: &Difference, row: &str) -> bool {
    difference.answers.iter().any(|one| one.rule == Some(row))
}

/// Every case of `verdicts` that differs, its outcome and our messages that
/// make it, for who writes the reasons.
pub fn report(verdicts: &BTreeMap<String, Verdict>) -> String {
    let mut text = String::new();
    for (case, verdict) in verdicts {
        match verdict {
            Verdict::Passes => {}
            Verdict::Broken(message) => {
                let _ = writeln!(text, "{case}\n  broken: {message}");
            }
            Verdict::Differs(difference) => {
                let _ = writeln!(
                    text,
                    "{case}\n  {}{}",
                    difference.text,
                    messages(difference)
                );
                if !difference.pin.is_empty() {
                    let reports: Vec<String> = difference
                        .pin
                        .iter()
                        .map(|(code, place)| format!("{code}@{}:{}", place.file, place.line))
                        .collect();
                    let _ = writeln!(text, "  TypeScript reports: {}", reports.join(" "));
                }
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::tests::sample;
    use crate::engine::{Place, Reported};

    fn reported(code: Option<&str>, rule: Option<&'static str>) -> Reported {
        Reported {
            error: true,
            place: Place {
                file: "a.ts".to_string(),
                line: 4,
            },
            message: "a message".to_string(),
            code: code.map(str::to_string),
            rule,
        }
    }

    /// A case TypeScript reports `typescript` in, at the place of
    /// [`reported`].
    fn difference(kind: Kind, text: &str, answers: Vec<Reported>, typescript: &[&str]) -> Verdict {
        Verdict::Differs(Difference {
            kind,
            text: text.to_string(),
            answers,
            typescript: typescript
                .iter()
                .map(|code| ((*code).to_string(), reported(None, None).place))
                .collect(),
            pin: Vec::new(),
            lacks: Lacks::Nothing,
        })
    }

    fn verdicts(cases: Vec<(&str, Verdict)>) -> BTreeMap<String, Verdict> {
        cases
            .into_iter()
            .map(|(case, verdict)| (case.to_string(), verdict))
            .collect()
    }

    fn parsed(text: &str) -> Ledger {
        let (ledger, problems) = Ledger::parse(text, &sample());
        assert_eq!(problems, []);
        ledger
    }

    /// What the check says of the case `fixtures/a.ts` of the outcome `out`,
    /// made by one diagnostic, under a line of `reasons`.
    fn problems_of(
        reasons: &str,
        code: Option<&str>,
        rule: Option<&'static str>,
        typescript: &[&str],
    ) -> Vec<String> {
        let ledger = parsed(&format!("fixtures/a.ts\tout\t{reasons}\n"));
        let verdict = difference(
            Kind::Rejected,
            "out",
            vec![reported(code, rule)],
            typescript,
        );
        ledger.check(&verdicts(vec![("fixtures/a.ts", verdict)]), false)
    }

    #[test]
    fn a_line_names_reasons_of_the_documents() {
        let text = "# a comment\n\n\
            fixtures/a.ts\tout\trow array-invariance; owner INT-157\ta note\n\
            fixtures/b.ts\tout\tproposed implicit-calls; typescript TS2322\n\
            fixtures/c.ts\tout\tdropped generic-defaults; class held-chain; defect SUB-7\n";
        let ledger = parsed(text);
        let line = &ledger.lines["fixtures/a.ts"];
        assert_eq!(line.note, "a note");
        assert_eq!(
            line.reasons,
            [
                Reason::Row("array-invariance".to_string()),
                Reason::Owner("INT-157".to_string())
            ]
        );
        assert_eq!(ledger.write(), format!("{HEADER}{}", &text[13..]));
    }

    #[test]
    fn a_line_of_no_reason_is_a_problem() {
        for (reasons, problem) in [
            ("row annotations-required", "the operator decided"),
            ("row implicit-calls", "the operator decided"),
            ("proposed array-invariance", "no `Proposed` row"),
            ("dropped array-invariance", "the operator dropped"),
            ("row generic-defaults", "the operator decided"),
            ("owner INT-150", "still to do"),
            ("owner INT-999", "still to do"),
            ("class wording", "no class of docs/integration-proof.md's"),
            (
                "defect SUB-8",
                "no issue of tests/lowering/upstream-defects.tsv",
            ),
            ("typescript STC0025", "no code of TypeScript's"),
            ("typescript TS", "no code of TypeScript's"),
            ("typescript 2322", "no code of TypeScript's"),
            ("?", "no reason is written yet"),
            ("", "`` is no reason"),
            ("row", "`row` is no reason"),
            ("row ", "`row ` is no reason"),
            ("because x", "`because x` is no reason"),
            ("row array-invariance and more", "is no reason"),
            ("row array-invariance; ?", "`?` is no reason"),
        ] {
            let (_, problems) =
                Ledger::parse(&format!("fixtures/a.ts\tout\t{reasons}\n"), &sample());
            assert_eq!(problems.len(), 1, "{reasons}: {problems:?}");
            assert!(
                problems[0].text.contains(problem),
                "{reasons}: {problems:?}"
            );
            // A line the update cannot write again.
            let loses = problem == "is no reason" || problem.ends_with("` is no reason");
            assert_eq!(problems[0].loses, loses, "{reasons}");
        }
    }

    #[test]
    fn a_malformed_or_repeated_line_is_a_problem() {
        let line = "fixtures/a.ts\tout\towner INT-157";
        for text in [
            "fixtures/a.ts\tout\n".to_string(),
            format!("{line}\tnote\tmore\n"),
            format!("{line}\n{line}\n"),
        ] {
            let problems = Ledger::parse(&text, &sample()).1;
            assert_eq!(problems.len(), 1, "{text}");
            assert!(problems[0].loses, "{text}");
        }
    }

    #[test]
    fn each_case_passes_or_gives_the_outcome_of_its_line() {
        let ledger =
            parsed("fixtures/a.ts\tout\towner INT-157\nfixtures/b.ts\tout\towner INT-157\n");
        let out = |text: &str| difference(Kind::Accepted, text, Vec::new(), &[]);
        let check = |cases| ledger.check(&verdicts(cases), false);
        assert_eq!(
            check(vec![
                ("fixtures/a.ts", out("out")),
                ("fixtures/b.ts", out("out")),
                ("fixtures/c.ts", Verdict::Passes),
            ]),
            Vec::<String>::new()
        );
        for (cases, problem) in [
            (
                vec![
                    ("fixtures/a.ts", Verdict::Passes),
                    ("fixtures/b.ts", out("out")),
                ],
                "fixtures/a.ts gives upstream's outcome",
            ),
            (
                vec![
                    ("fixtures/a.ts", out("other")),
                    ("fixtures/b.ts", out("out")),
                ],
                "fixtures/a.ts gives another outcome",
            ),
            (
                vec![("fixtures/b.ts", out("out"))],
                "fixtures/a.ts of ledger.tsv is no case",
            ),
            (
                vec![
                    ("fixtures/a.ts", out("out")),
                    ("fixtures/b.ts", out("out")),
                    ("fixtures/c.ts", out("out")),
                ],
                "fixtures/c.ts has no line",
            ),
            (
                vec![
                    ("fixtures/a.ts", out("out")),
                    ("fixtures/b.ts", Verdict::Broken("a panic".to_string())),
                ],
                "fixtures/b.ts: the harness does not reproduce",
            ),
        ] {
            let problems = check(cases);
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(problems[0].starts_with(problem), "{problems:?}");
        }
        // Of some of the cases, a line of another says nothing.
        let some = verdicts(vec![("fixtures/b.ts", out("out"))]);
        assert_eq!(ledger.check(&some, true), Vec::<String>::new());
    }

    #[test]
    fn a_refusal_is_answered_by_its_owner() {
        let refused =
            |reasons| problems_of(reasons, Some("STC0025"), Some("not-lowered"), &[]).len();
        assert_eq!(refused("owner INT-157"), 0);
        assert_eq!(refused("row array-invariance; owner EXT-001"), 0);
        assert_eq!(refused("row array-invariance"), 1);
    }

    #[test]
    fn a_feature_that_is_off_is_answered_by_its_owner() {
        let off =
            |reasons| problems_of(reasons, Some("STC0018"), Some("feature:overloads"), &[]).len();
        assert_eq!(off("owner EXT-001"), 0);
        assert_eq!(off("row array-invariance"), 1);
    }

    #[test]
    fn a_rules_diagnostic_is_answered_by_its_row() {
        let rule = |reasons, rule| problems_of(reasons, Some("TS2322"), Some(rule), &[]).len();
        assert_eq!(rule("row array-invariance", "array-invariance"), 0);
        assert_eq!(rule("proposed implicit-calls", "implicit-calls"), 0);
        assert_eq!(rule("row missing-value", "array-invariance"), 1);
        assert_eq!(rule("owner INT-157", "array-invariance"), 1);
        // TypeScript reports none of it either.
        assert_eq!(rule("typescript TS2322", "array-invariance"), 2);
    }

    #[test]
    fn typescripts_error_is_answered_by_typescript_an_owner_or_a_row() {
        let error = |reasons, typescript: &[&str]| {
            problems_of(reasons, Some("TS2322"), None, typescript).len()
        };
        assert_eq!(error("typescript TS2322", &["TS2322"]), 0);
        assert_eq!(error("owner INT-157", &[]), 0);
        assert_eq!(error("row missing-value", &[]), 0);
        // A code TypeScript does not report there, and another code.
        assert_eq!(error("typescript TS2322", &[]), 2);
        assert_eq!(error("typescript TS2345", &["TS2322"]), 2);
        assert_eq!(error("proposed implicit-calls", &[]), 1);
        assert_eq!(error("dropped generic-defaults", &[]), 1);
    }

    #[test]
    fn typescript_answers_at_the_places_it_reports_at_alone() {
        let ledger = |reasons| parsed(&format!("fixtures/a.ts\tout\t{reasons}\n"));
        let mut elsewhere = reported(Some("TS2322"), None);
        elsewhere.place.line = 9;
        let answers = vec![reported(Some("TS2322"), None), elsewhere];
        let verdict = difference(Kind::Rejected, "out", answers, &["TS2322"]);
        let run = verdicts(vec![("fixtures/a.ts", verdict)]);
        let problems = ledger("typescript TS2322").check(&run, false);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("TS2322 at a.ts:9"), "{problems:?}");
        let answered = ledger("typescript TS2322; owner INT-157");
        assert_eq!(answered.check(&run, false), Vec::<String>::new());
    }

    #[test]
    fn what_ours_lacks_is_answered_by_typescripts_silence_a_row_or_an_owner() {
        let problems = |reasons, lacks| {
            let ledger = parsed(&format!("fixtures/a.ts\tout\t{reasons}\n"));
            let answers = vec![reported(Some("TS2322"), None)];
            let Verdict::Differs(mut found) =
                difference(Kind::Differs, "out", answers, &["TS2322"])
            else {
                panic!("a difference");
            };
            found.lacks = lacks;
            let run = verdicts(vec![("fixtures/a.ts", Verdict::Differs(found))]);
            ledger.check(&run, false).len()
        };
        let silent = "typescript TS2322; typescript none";
        assert_eq!(problems(silent, Lacks::WhatTypeScriptLacksToo), 0);
        assert_eq!(problems(silent, Lacks::Nothing), 1);
        assert_eq!(problems(silent, Lacks::More), 1);
        let reported = "typescript TS2322";
        assert_eq!(problems(reported, Lacks::Nothing), 0);
        assert_eq!(problems(reported, Lacks::WhatTypeScriptLacksToo), 1);
        assert_eq!(problems(reported, Lacks::More), 1);
        for named in [
            "owner INT-157",
            "row array-invariance",
            "typescript TS2322; proposed implicit-calls",
            "typescript TS2322; dropped generic-defaults",
        ] {
            assert_eq!(problems(named, Lacks::More), 0, "{named}");
        }
    }

    #[test]
    fn a_type_is_answered_by_its_class_an_owner_or_a_row_of_no_diagnostic_beside_it() {
        let problems = |reasons: &str, text: &str| {
            let ledger = parsed(&format!("typescript/a.ts\t{text}\t{reasons}\n"));
            let answers = vec![reported(Some("STC0086"), Some("array-invariance"))];
            let Verdict::Differs(mut found) = difference(Kind::Diverges, text, answers, &[]) else {
                panic!("a difference");
            };
            found.lacks = Lacks::More;
            let run = verdicts(vec![("typescript/a.ts", Verdict::Differs(found))]);
            ledger.check(&run, false).len()
        };
        let beside = "row array-invariance";
        assert_eq!(problems(beside, "diverges type@3(a: b)"), 1);
        for answered in ["class held-chain", "owner INT-157", "row missing-value"] {
            let reasons = format!("{beside}; {answered}");
            assert_eq!(problems(&reasons, "diverges type@3(a: b)"), 0, "{answered}");
        }
        // A class says nothing of an error of `tsc`'s.
        assert_eq!(
            problems(
                "row array-invariance; class held-chain",
                "diverges missed@3(TS2345)"
            ),
            1
        );
    }

    #[test]
    fn a_defect_answers_for_a_run_alone() {
        let problems = |kind| {
            let ledger = parsed("fixtures/a.ts\tout\tdefect SUB-7\n");
            let verdict = difference(kind, "out", Vec::new(), &[]);
            let run = verdicts(vec![("fixtures/a.ts", verdict)]);
            ledger.check(&run, false).len()
        };
        assert_eq!(problems(Kind::Fails), 0);
        assert_eq!(problems(Kind::Accepted), 1);
    }

    #[test]
    fn the_row_of_one_rule_answers_for_no_error_beside_it() {
        let ledger = parsed("fixtures/a.ts\tout\trow array-invariance\n");
        let answers = vec![
            reported(Some("TS2322"), Some("array-invariance")),
            reported(Some("TS2339"), None),
        ];
        let verdict = difference(Kind::Rejected, "out", answers, &[]);
        let problems = ledger.check(&verdicts(vec![("fixtures/a.ts", verdict)]), false);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("TS2339 at a.ts:4"), "{problems:?}");
    }

    #[test]
    fn a_rule_of_the_engines_is_answered_by_any_reason() {
        assert_eq!(problems_of("row missing-value", None, None, &[]).len(), 0);
    }

    #[test]
    fn the_update_keeps_the_reasons_of_an_unchanged_outcome_alone() {
        let ledger = parsed(
            "fixtures/a.ts\tout\towner INT-157\ta note\n\
             fixtures/b.ts\tout\towner INT-157\n\
             fixtures/c.ts\tout\towner INT-157\n\
             fixtures/e.ts\tout\towner INT-157\n",
        );
        let out = |text: &str| difference(Kind::Accepted, text, Vec::new(), &[]);
        let updated = ledger.updated(&verdicts(vec![
            ("fixtures/a.ts", out("out")),
            ("fixtures/b.ts", out("other")),
            ("fixtures/c.ts", Verdict::Passes),
            ("fixtures/d.ts", out("out")),
            ("fixtures/e.ts", Verdict::Broken("a panic".to_string())),
            ("fixtures/f.ts", Verdict::Broken("a panic".to_string())),
        ]));
        assert_eq!(
            updated.write(),
            format!(
                "{HEADER}fixtures/a.ts\tout\towner INT-157\ta note\n\
                 fixtures/b.ts\tother\t?\nfixtures/d.ts\tout\t?\n\
                 fixtures/e.ts\tout\towner INT-157\n"
            )
        );
    }

    #[test]
    fn the_counts_are_by_suite_outcome_and_reason() {
        let ledger = parsed(
            "fixtures/a.ts\tout\ttypescript TS2322; typescript TS2345; owner INT-157\n\
             typescript/b.ts\tout\towner INT-157\n",
        );
        let counts = ledger.counts(&verdicts(vec![
            (
                "fixtures/a.ts",
                difference(Kind::Rejected, "out", Vec::new(), &[]),
            ),
            ("fixtures/c.ts", Verdict::Passes),
            (
                "typescript/b.ts",
                difference(Kind::Diverges, "out", Vec::new(), &[]),
            ),
        ]));
        assert_eq!(
            counts,
            format!(
                "{COUNTS_HEADER}\
                 fixtures\tcases\t2\nfixtures\tpass\t1\nfixtures\trejected\t1\n\
                 snapshots\tcases\t0\nsnapshots\tpass\t0\n\
                 test262\tcases\t0\ntest262\tpass\t0\n\
                 typescript\tcases\t1\ntypescript\tpass\t0\ntypescript\tdiverges\t1\n\
                 reason\towner INT-157\t2\nreason\ttypescript\t1\n"
            )
        );
    }

    #[test]
    fn a_case_that_compares_fewer_expressions_is_listed() {
        let of = |ours, upstream| Compared { ours, upstream };
        let cases = [("a", of(3, 5)), ("b", of(4, 4)), ("c", of(6, 5))];
        let cases = cases.map(|(case, one)| (case.to_string(), one));
        assert_eq!(
            compared(&BTreeMap::from(cases)),
            format!("{COMPARED_HEADER}a\t3\t5\nall\t13\t14\n")
        );
    }
}
