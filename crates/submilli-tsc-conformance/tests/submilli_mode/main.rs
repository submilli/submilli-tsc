//! The harness's `submilli` mode (PRF-000, D-852): each case of the pin's
//! corpus checked as the product checks its program, its diagnostics against
//! TypeScript's of the same program.
//!
//! The cases are the `typed_ast` test's (`corpus`): one `.ts` file is a
//! script, or, a module a script may not be, a package of that file; several
//! are a package of them (INT-129). Each is checked through the product's
//! check (`submilli_tsc::oracle::check_submilli` and
//! `check_submilli_package`: `submilli` mode's options, the runtime's
//! declarations as the global scope, the hooks, the rules after the check and
//! the lowering) and through the oracle (`check_pin_structured` and
//! `check_pin_package_structured`), the same program, options and global
//! scope in `pin` mode. The product reads no option of a case, so
//! the two are always of one program, and the case's own options only
//! classify it (`options`).
//!
//! **The inclusion invariant:** `submilli` mode reports every diagnostic
//! `pin` mode reports (by code, file, span and severity), unless a `model`
//! or `relax` row of `docs/divergences.md` explains the difference; and
//! each diagnostic it adds names a row the hook table places (a Submilli
//! rule's `Diagnostic::rule`), or is explained by such a `model` or
//! `relax` row; so is a diagnostic both report whose message differs. The
//! explanations are `conformance/submilli/explained.tsv`, one line per
//! difference (case, side, code and line; two alike are two lines). A difference no line explains,
//! a line that explains no difference and a row that may not explain fail.
//!
//! **The classification:** a checked case is `pass` (no difference),
//! `option-mismatch` (its directives set an option the product fixes
//! otherwise), or, by the first difference of the strongest label, one of
//! `excluded:<row>` (a rejection, a feature off, a planned refusal),
//! `strict:<row>` (a rule that only adds diagnostics), `model:<row>` or
//! `relax:<row>`. The other outcomes are those of the `typed_ast` test: a
//! syntax error (of which TypeScript checks nothing), a limit, not a
//! script (a case with a file that is no `.ts` source), not text; an
//! internal failure always fails. `counts.tsv` holds the counts, and of each row the cases
//! whose differences name it; any change fails.
//!
//! Run: `cargo test --release -p submilli-tsc-conformance --test
//! submilli_mode` (`scripts/conformance.sh submilli`, in the `conformance`
//! stage). `SUBMILLI_MODE_FILTER=<substring>` picks cases (the counts and
//! stale explanations are then not checked); `UPDATE_SUBMILLI_MODE=1`
//! rewrites `counts.tsv`.

#[path = "../corpus/mod.rs"]
mod corpus;

mod compare;
mod documents;
mod options;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use submilli_front_end::ScriptRequest;
use submilli_front_end::compiler_error::{CompileError, CompilerFailure};
use submilli_tsc::diagnostic::Diagnostic;

use compare::{Difference, Reported, Side};
use corpus::{Case, CaseFile, CasePackage, CaseProgram, CaseScript, CaseText};
use documents::{Explanation, HookTable, Label};

/// The committed files of the runner, under the repository root.
const DATA: &str = "conformance/submilli";

#[test]
fn submilli_mode() {
    let repository = Path::new(corpus::ROOT).join("../..");
    let data = repository.join(DATA);
    let update = update_requested(std::env::var("UPDATE_SUBMILLI_MODE").ok());
    let filter = corpus::case_filter(std::env::var("SUBMILLI_MODE_FILTER").ok());

    let divergences =
        fs::read_to_string(repository.join("docs/divergences.md")).expect("docs/divergences.md");
    let explained_text = fs::read_to_string(data.join("explained.tsv")).unwrap_or_default();
    let (table, explanations, mut failures) = read_documents(&divergences, &explained_text);

    let cases = corpus::find_cases(&corpus::corpus_root(), filter.as_deref());
    let declarations = corpus::runtime_declarations();
    let results = corpus::with_request(&declarations, |request| {
        corpus::run_all(&cases, |case| run_case(case, request))
    });

    let mut counts = Counts::default();
    let mut used = BTreeSet::new();
    for (case, outcome) in &results {
        let judged = judge(&case.name, outcome, &table, &explanations);
        used.extend(judged.used);
        failures.extend(judged.failures);
        counts.add(&judged.counted);
    }
    failures.extend(corpus_checks(
        filter.is_some(),
        &explanations,
        &used,
        &data.join("counts.tsv"),
        &counts,
        update,
    ));
    eprintln!(
        "submilli_mode: {} case(s): {}",
        results.len(),
        counts.summary()
    );
    assert!(
        failures.is_empty(),
        "\n{} submilli-mode failure(s):\n\n{}",
        failures.len(),
        failures.join("\n\n"),
    );
}

/// The hook table of `divergences` and the explanations of `explained`,
/// with the problems of both, each a failure.
fn read_documents(
    divergences: &str,
    explained: &str,
) -> (HookTable, Vec<Explanation>, Vec<String>) {
    let (table, mut problems) = HookTable::read(divergences);
    let (explanations, more) = documents::read_explained(explained, &table);
    problems.extend(more);
    (table, explanations, problems)
}

/// Whether `value` (of `UPDATE_SUBMILLI_MODE`) asks to rewrite the counts:
/// set, and not `0`.
fn update_requested(value: Option<String>) -> bool {
    value.is_some_and(|v| v != "0")
}

/// The checks of the whole corpus, which a run of picked cases (`filtered`)
/// cannot make: the stale explanations and the counts.
fn corpus_checks(
    filtered: bool,
    explanations: &[Explanation],
    used: &BTreeSet<usize>,
    counts_path: &Path,
    counts: &Counts,
    update: bool,
) -> Vec<String> {
    if filtered {
        return Vec::new();
    }
    let mut failures = stale(explanations, used);
    failures.extend(check_counts(counts_path, counts, update));
    failures
}

/// How a case ends.
enum Outcome {
    /// Both sides checked it: whether its options mismatch the product's,
    /// and the differences of the two sides' diagnostics.
    Checked {
        mismatch: bool,
        differences: Vec<Difference>,
    },
    /// A syntax error: TypeScript checks nothing of it.
    Syntax,
    /// A limit of the compiler, on either side.
    Limit,
    /// An internal failure of either side, which no program may cause.
    Failed(String),
    /// A case with a file that is no Submilli source, by its extension.
    NotScript(String),
    /// A case whose text the API cannot take.
    NotText,
}

fn run_case(case: &Case, request: &ScriptRequest<'_>) -> Outcome {
    match corpus::read_case(case) {
        CaseFile::Program { program, settings } => match program {
            CaseProgram::Script(script) => check_script(&script, &settings, request),
            CaseProgram::Package(package) => check_package(&package, &settings, request),
        },
        CaseFile::NotScript(kind) => Outcome::NotScript(kind),
        CaseFile::NotText => Outcome::NotText,
    }
}

/// A script's outcome: its two checks and their differences. One refused
/// because it is a module is checked as a package of its file.
fn check_script(
    script: &CaseScript,
    settings: &[(String, String)],
    request: &ScriptRequest<'_>,
) -> Outcome {
    let source = &script.text;
    let ours = submilli_tsc::oracle::check_submilli(source, request);
    if let Ok(Some(ours)) = &ours
        && script.is_stopped_as_module(ours.iter().map(|d| d.message.as_str()))
    {
        return check_package(&script.as_package(), settings, request);
    }
    outcome_of(
        ours,
        || submilli_tsc::oracle::check_pin_structured(source, request),
        &CaseText::of_script(source),
        settings,
    )
}

/// A package's outcome, as a script's.
fn check_package(
    package: &CasePackage,
    settings: &[(String, String)],
    request: &ScriptRequest<'_>,
) -> Outcome {
    package.with_request(request, |request| {
        outcome_of(
            submilli_tsc::oracle::check_submilli_package(request),
            || {
                // (`None` is a syntax error's, which the product found none of.)
                submilli_tsc::oracle::check_pin_package_structured(request)?.ok_or(CompileError {
                    diagnostics: Vec::new(),
                    fatal: None,
                })
            },
            &CaseText::of_package(package),
            settings,
        )
    })
}

/// The outcome of `ours`, the product's check, and of `pin`, the oracle's,
/// which runs only when the product checked the program `text`.
fn outcome_of(
    ours: Result<Option<Vec<Diagnostic>>, CompileError>,
    pin: impl FnOnce() -> Result<Vec<Diagnostic>, CompileError>,
    text: &CaseText<'_>,
    settings: &[(String, String)],
) -> Outcome {
    let ours = match ours {
        Ok(Some(diagnostics)) => diagnostics,
        Ok(None) => return Outcome::Syntax,
        Err(error) => return failed(error.fatal, "the product"),
    };
    let pin = match pin() {
        Ok(diagnostics) => diagnostics,
        Err(error) => return failed(error.fatal, "the oracle"),
    };
    let reported = |d: &Diagnostic| Reported {
        code: d.code,
        span: d.span,
        severity: d.severity,
        message: std::iter::once(d.message.clone())
            .chain(
                d.chain
                    .iter()
                    .map(|chained| format!("{}{}", "  ".repeat(chained.depth), chained.message)),
            )
            .collect::<Vec<_>>()
            .join("\n"),
        rule: d.rule,
    };
    let ours: Vec<Reported> = ours.iter().map(reported).collect();
    let pin: Vec<Reported> = pin.iter().map(reported).collect();
    Outcome::Checked {
        mismatch: options::mismatches(settings),
        differences: compare::differences(text, &ours, &pin),
    }
}

fn failed(fatal: Option<CompilerFailure>, side: &str) -> Outcome {
    match fatal {
        Some(CompilerFailure::Limit { .. }) => Outcome::Limit,
        Some(failure) => Outcome::Failed(format!("{side}: {failure}")),
        None => Outcome::Failed(format!("{side}: no program and no failure")),
    }
}

/// What a case is counted as: its outcome (`pass`, a label, or another
/// outcome) and its detail (a row, an owner or a kind), and the rows its
/// differences name.
#[derive(Debug, PartialEq, Eq)]
struct Counted {
    outcome: &'static str,
    detail: String,
    rows: BTreeSet<String>,
}

/// A case judged: what it is counted as, its failures, and the
/// explanations it used (by index).
#[derive(Debug)]
struct Judged {
    counted: Counted,
    failures: Vec<String>,
    used: BTreeSet<usize>,
}

/// The judgment of `case`'s `outcome`: each difference's label, by the row
/// a Submilli rule's diagnostic names or the explanation of `explanations`
/// that names the case's difference; a failure for each difference with
/// neither, and for a rule's row the hook table does not place.
fn judge(case: &str, outcome: &Outcome, table: &HookTable, explanations: &[Explanation]) -> Judged {
    let other = |outcome: &'static str, detail: &str| Judged {
        counted: Counted {
            outcome,
            detail: detail.to_string(),
            rows: BTreeSet::new(),
        },
        failures: Vec::new(),
        used: BTreeSet::new(),
    };
    let (mismatch, differences) = match outcome {
        Outcome::Checked {
            mismatch,
            differences,
        } => (*mismatch, differences),
        Outcome::Syntax => return other("syntax", ""),
        Outcome::Limit => return other("limit", ""),
        Outcome::NotScript(kind) => return other("not-a-script", kind),
        Outcome::NotText => return other("not-text", ""),
        Outcome::Failed(message) => {
            let mut judged = other("failed", "");
            judged
                .failures
                .push(format!("--- {case} ---\nan internal failure: {message}"));
            return judged;
        }
    };
    let mut failures = Vec::new();
    let mut used = BTreeSet::new();
    let mut labelled: Vec<(Label, String)> = Vec::new();
    for difference in differences {
        // An added diagnostic of a Submilli rule is labelled by its own row,
        // which must have a Submilli site; no explanation is consulted.
        if let (Side::Extra, Some(rule)) = (difference.side, difference.rule) {
            match table.get(rule) {
                Some(placed) if placed.site => labelled.push((placed.label, rule.to_string())),
                Some(_) => failures.push(format!(
                    "--- {case} ---\n{} {} on line {} names row `{rule}`, which the hook table of \
                     docs/divergences.md places at no Submilli site (`pin`, `engine` or `none`)",
                    difference.side.name(),
                    difference.code,
                    difference.place,
                )),
                None => failures.push(format!(
                    "--- {case} ---\n{} {} on line {} names row `{rule}`, which the hook table of \
                     docs/divergences.md does not place",
                    difference.side.name(),
                    difference.code,
                    difference.place,
                )),
            }
            continue;
        }
        // Any other difference needs an explanation, which explains one
        // difference: two alike need two lines. `read_explained` admits only
        // a built `model` or `relax` row placed at a Submilli site.
        let explained = explanations
            .iter()
            .enumerate()
            .find(|(index, explanation)| {
                !used.contains(index) && explanation.explains(case, difference)
            })
            .and_then(|(index, explanation)| {
                table
                    .get(&explanation.row)
                    .map(|placed| (index, placed.label, explanation.row.clone()))
            });
        match explained {
            Some((index, label, row)) => {
                used.insert(index);
                labelled.push((label, row));
            }
            None => failures.push(format!(
                "--- {case} ---\n{} {} on line {} (`{}`): no `model` or `relax` row explains it \
                 (a line `{case}\t{}\t{}\t{}\t<row>` of conformance/submilli/explained.tsv)",
                difference.side.name(),
                difference.code,
                difference.place,
                difference.text,
                difference.side.name(),
                difference.code,
                difference.place,
            )),
        }
    }
    let counted = classify(mismatch, &labelled);
    Judged {
        counted,
        failures,
        used,
    }
}

/// What a checked case is counted as: `option-mismatch` when its options
/// mismatch, else `pass` with no labelled difference, else the strongest
/// label with its first row; with every row its differences name.
fn classify(mismatch: bool, labelled: &[(Label, String)]) -> Counted {
    let rows: BTreeSet<String> = labelled.iter().map(|(_, row)| row.clone()).collect();
    let strongest = labelled.iter().map(|(label, _)| *label).min();
    match (mismatch, strongest) {
        (true, _) => Counted {
            outcome: "option-mismatch",
            detail: String::new(),
            rows,
        },
        (false, None) => Counted {
            outcome: "pass",
            detail: String::new(),
            rows,
        },
        (false, Some(label)) => {
            let detail = labelled
                .iter()
                .find(|(each, _)| *each == label)
                .map(|(_, row)| row.clone())
                .unwrap_or_default();
            Counted {
                outcome: label.name(),
                detail,
                rows,
            }
        }
    }
}

/// A failure for each explanation no difference of the corpus used.
fn stale(explanations: &[Explanation], used: &BTreeSet<usize>) -> Vec<String> {
    explanations
        .iter()
        .enumerate()
        .filter(|(index, _)| !used.contains(index))
        .map(|(_, e)| {
            format!(
                "--- explained.tsv ---\n`{}` {} {} on line {} ({}) is no difference of the case: remove the line",
                e.case,
                e.side.name(),
                e.code,
                e.place,
                e.row
            )
        })
        .collect()
}

/// The counts of the outcomes, and of each row the cases its differences
/// name.
#[derive(Default)]
struct Counts {
    outcomes: BTreeMap<(&'static str, String), usize>,
    rows: BTreeMap<String, usize>,
}

impl Counts {
    fn add(&mut self, counted: &Counted) {
        *self
            .outcomes
            .entry((counted.outcome, counted.detail.clone()))
            .or_default() += 1;
        for row in &counted.rows {
            *self.rows.entry(row.clone()).or_default() += 1;
        }
    }

    fn render(&self) -> String {
        let mut out = String::from(
            "# The outcomes of the harness's `submilli` mode (PRF-000): outcome, detail, cases.\n\
             # `row` lines: the cases whose differences name the row.\n\
             # Written by `UPDATE_SUBMILLI_MODE=1`; any change fails the `conformance` stage.\n",
        );
        for ((outcome, detail), cases) in &self.outcomes {
            let _ = writeln!(out, "{outcome}\t{detail}\t{cases}");
        }
        for (row, cases) in &self.rows {
            let _ = writeln!(out, "row\t{row}\t{cases}");
        }
        out
    }

    fn summary(&self) -> String {
        let mut by_outcome: BTreeMap<&str, usize> = BTreeMap::new();
        for ((outcome, _), cases) in &self.outcomes {
            *by_outcome.entry(outcome).or_default() += cases;
        }
        by_outcome
            .iter()
            .map(|(outcome, cases)| format!("{cases} {outcome}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// A failure when `counts` differ from the committed `counts.tsv`; in
/// update mode, the file is written instead.
fn check_counts(path: &Path, counts: &Counts, update: bool) -> Option<String> {
    let rendered = counts.render();
    let expected = fs::read_to_string(path).unwrap_or_default();
    if rendered == expected {
        return None;
    }
    if update {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).unwrap_or_else(|e| panic!("mkdir {}: {e}", dir.display()));
        }
        fs::write(path, &rendered).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        return None;
    }
    Some(format!(
        "--- conformance/submilli/counts.tsv ---\nthe counts changed \
         (rerun with UPDATE_SUBMILLI_MODE=1 if the change is intended)\n\
         expected:\n{expected}\nactual:\n{rendered}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use corpus::Place;

    fn difference(side: Side, code: &str, line: usize, rule: Option<&'static str>) -> Difference {
        Difference {
            place: Place::from(line),
            side,
            code: code.to_string(),
            rule,
            text: String::new(),
        }
    }

    fn table() -> HookTable {
        HookTable::of(&[
            ("not-lowered", Label::Excluded, false, true),
            ("throw-error-only", Label::Strict, true, true),
            ("catch-binding-error", Label::Model, true, true),
            ("typed-multi-catch", Label::Relax, true, true),
            ("no-site-row", Label::Relax, false, false),
        ])
    }

    fn explanation(side: Side, code: &str, line: usize, row: &str) -> Explanation {
        Explanation {
            case: "a.ts".to_string(),
            side,
            code: code.to_string(),
            place: Place::from(line),
            row: row.to_string(),
        }
    }

    /// The outcome of a case of one file of the text `source`.
    fn check_source(
        source: &str,
        settings: &[(String, String)],
        request: &ScriptRequest<'_>,
    ) -> Outcome {
        check_script(&CaseScript::new("a.ts", source), settings, request)
    }

    fn checked(mismatch: bool, differences: Vec<Difference>) -> Outcome {
        Outcome::Checked {
            mismatch,
            differences,
        }
    }

    #[test]
    fn no_difference_passes() {
        let judged = judge("a.ts", &checked(false, vec![]), &table(), &[]);
        assert_eq!(judged.counted.outcome, "pass");
        assert!(judged.failures.is_empty());
    }

    #[test]
    fn a_missing_pin_diagnostic_no_row_explains_fails() {
        let outcome = checked(false, vec![difference(Side::Missing, "TS2322", 2, None)]);
        let judged = judge("a.ts", &outcome, &table(), &[]);
        assert_eq!(judged.failures.len(), 1);
        assert!(judged.failures[0].contains("missing TS2322 on line 2"));
        // A Submilli rule's row does not explain a missing pin diagnostic.
        let outcome = checked(
            false,
            vec![difference(
                Side::Missing,
                "TS2322",
                2,
                Some("throw-error-only"),
            )],
        );
        assert_eq!(judge("a.ts", &outcome, &table(), &[]).failures.len(), 1);
    }

    #[test]
    fn an_explained_difference_is_labelled_by_its_row() {
        let outcome = checked(
            false,
            vec![
                difference(Side::Missing, "TS18046", 3, None),
                difference(Side::Extra, "TS2339", 3, None),
            ],
        );
        let explanations = [
            explanation(Side::Missing, "TS18046", 3, "catch-binding-error"),
            explanation(Side::Extra, "TS2339", 3, "catch-binding-error"),
        ];
        let judged = judge("a.ts", &outcome, &table(), &explanations);
        assert!(judged.failures.is_empty(), "{:?}", judged.failures);
        assert_eq!(judged.counted.outcome, "model");
        assert_eq!(judged.counted.detail, "catch-binding-error");
        assert_eq!(judged.used, BTreeSet::from([0, 1]));
        // Another case's explanation explains nothing here.
        let judged = judge("b.ts", &outcome, &table(), &explanations);
        assert_eq!(judged.failures.len(), 2);
        assert!(judged.used.is_empty());
    }

    #[test]
    fn an_extra_rule_diagnostic_is_labelled_by_its_row_and_the_strongest_label_wins() {
        let outcome = checked(
            false,
            vec![
                difference(Side::Missing, "TS1196", 1, None),
                difference(Side::Extra, "STC0043", 2, Some("throw-error-only")),
                difference(Side::Extra, "STC0025", 5, Some("not-lowered")),
            ],
        );
        let explanations = [explanation(Side::Missing, "TS1196", 1, "typed-multi-catch")];
        let judged = judge("a.ts", &outcome, &table(), &explanations);
        assert!(judged.failures.is_empty(), "{:?}", judged.failures);
        assert_eq!(judged.counted.outcome, "excluded");
        assert_eq!(judged.counted.detail, "not-lowered");
        assert_eq!(
            judged.counted.rows,
            BTreeSet::from(
                ["not-lowered", "throw-error-only", "typed-multi-catch"].map(String::from)
            )
        );
        let strict = checked(
            false,
            vec![difference(
                Side::Extra,
                "STC0043",
                2,
                Some("throw-error-only"),
            )],
        );
        assert_eq!(
            judge("a.ts", &strict, &table(), &[]).counted.outcome,
            "strict"
        );
        let relax = checked(false, vec![difference(Side::Missing, "TS1196", 1, None)]);
        assert_eq!(
            judge("a.ts", &relax, &table(), &explanations)
                .counted
                .outcome,
            "relax"
        );
    }

    #[test]
    fn a_rule_row_the_hook_table_does_not_place_fails() {
        let outcome = checked(
            false,
            vec![difference(Side::Extra, "STC0099", 2, Some("no-such-row"))],
        );
        let judged = judge("a.ts", &outcome, &table(), &[]);
        assert_eq!(judged.failures.len(), 1);
        assert!(judged.failures[0].contains("does not place"));
        assert_eq!(judged.counted.outcome, "pass");
    }

    #[test]
    fn a_rule_row_of_no_submilli_site_fails() {
        let outcome = checked(
            false,
            vec![difference(Side::Extra, "STC0099", 2, Some("no-site-row"))],
        );
        let judged = judge("a.ts", &outcome, &table(), &[]);
        assert_eq!(judged.failures.len(), 1);
        assert!(
            judged.failures[0].contains("no Submilli site"),
            "{:?}",
            judged.failures
        );
    }

    #[test]
    fn a_rule_diagnostic_is_its_own_row_whatever_an_explanation_says() {
        // An explanation does not take an added rule diagnostic from its
        // row: the unplaced row still fails, and the explanation is unused.
        let outcome = checked(
            false,
            vec![difference(Side::Extra, "STC0099", 2, Some("no-such-row"))],
        );
        let line = [explanation(
            Side::Extra,
            "STC0099",
            2,
            "catch-binding-error",
        )];
        let judged = judge("a.ts", &outcome, &table(), &line);
        assert_eq!(judged.failures.len(), 1, "{:?}", judged.failures);
        assert!(judged.failures[0].contains("does not place"));
        assert!(judged.used.is_empty());
        // And a placed rule row labels the case by itself.
        let outcome = checked(
            false,
            vec![difference(
                Side::Extra,
                "STC0043",
                2,
                Some("throw-error-only"),
            )],
        );
        let line = [explanation(
            Side::Extra,
            "STC0043",
            2,
            "catch-binding-error",
        )];
        let judged = judge("a.ts", &outcome, &table(), &line);
        assert!(judged.failures.is_empty(), "{:?}", judged.failures);
        assert_eq!(judged.counted.outcome, "strict");
        assert!(judged.used.is_empty());
    }

    #[test]
    fn a_rule_on_a_missing_or_message_difference_needs_an_explanation() {
        for side in [Side::Missing, Side::Message] {
            let outcome = checked(
                false,
                vec![difference(side, "TS2322", 2, Some("throw-error-only"))],
            );
            assert_eq!(judge("a.ts", &outcome, &table(), &[]).failures.len(), 1);
            let line = [explanation(side, "TS2322", 2, "catch-binding-error")];
            let judged = judge("a.ts", &outcome, &table(), &line);
            assert!(judged.failures.is_empty(), "{:?}", judged.failures);
            assert_eq!(judged.counted.outcome, "model");
        }
    }

    #[test]
    fn an_explanation_explains_one_difference() {
        // Two alike differences on one line need two lines.
        let twice = checked(
            false,
            vec![
                difference(Side::Extra, "TS2339", 3, None),
                difference(Side::Extra, "TS2339", 3, None),
            ],
        );
        let one = [explanation(Side::Extra, "TS2339", 3, "catch-binding-error")];
        let judged = judge("a.ts", &twice, &table(), &one);
        assert_eq!(judged.failures.len(), 1, "{:?}", judged.failures);
        let two = [one[0].clone(), one[0].clone()];
        let judged = judge("a.ts", &twice, &table(), &two);
        assert!(judged.failures.is_empty(), "{:?}", judged.failures);
        assert_eq!(judged.used, BTreeSet::from([0, 1]));
    }

    #[test]
    fn a_message_difference_needs_an_explanation_of_its_side() {
        let outcome = checked(false, vec![difference(Side::Message, "TS2322", 3, None)]);
        let judged = judge("a.ts", &outcome, &table(), &[]);
        assert_eq!(judged.failures.len(), 1);
        assert!(
            judged.failures[0].contains("message TS2322 on line 3"),
            "{:?}",
            judged.failures
        );
        let extra = [explanation(Side::Extra, "TS2322", 3, "catch-binding-error")];
        assert_eq!(judge("a.ts", &outcome, &table(), &extra).failures.len(), 1);
        let message = [explanation(
            Side::Message,
            "TS2322",
            3,
            "catch-binding-error",
        )];
        let judged = judge("a.ts", &outcome, &table(), &message);
        assert!(judged.failures.is_empty(), "{:?}", judged.failures);
        assert_eq!(judged.counted.outcome, "model");
    }

    #[test]
    fn an_extra_pin_coded_diagnostic_needs_an_explanation() {
        let outcome = checked(false, vec![difference(Side::Extra, "TS2339", 4, None)]);
        let judged = judge("a.ts", &outcome, &table(), &[]);
        assert_eq!(judged.failures.len(), 1);
        assert!(
            judged.failures[0].contains("extra TS2339 on line 4"),
            "{:?}",
            judged.failures
        );
    }

    #[test]
    fn a_mismatched_case_is_option_mismatch_and_still_held_to_the_invariant() {
        let outcome = checked(
            true,
            vec![difference(
                Side::Extra,
                "STC0043",
                2,
                Some("throw-error-only"),
            )],
        );
        let judged = judge("a.ts", &outcome, &table(), &[]);
        assert_eq!(judged.counted.outcome, "option-mismatch");
        assert_eq!(
            judged.counted.rows,
            BTreeSet::from(["throw-error-only".to_string()])
        );
        let outcome = checked(true, vec![difference(Side::Missing, "TS2322", 2, None)]);
        assert_eq!(judge("a.ts", &outcome, &table(), &[]).failures.len(), 1);
    }

    #[test]
    fn other_outcomes_are_counted_and_a_failure_fails() {
        let judged = judge("a.ts", &Outcome::Failed("boom".to_string()), &table(), &[]);
        assert_eq!(judged.failures.len(), 1);
        for (outcome, name, detail) in [
            (Outcome::Syntax, "syntax", ""),
            (Outcome::Limit, "limit", ""),
            (Outcome::NotText, "not-text", ""),
            (Outcome::NotScript(".js".into()), "not-a-script", ".js"),
        ] {
            let judged = judge("a.ts", &outcome, &table(), &[]);
            assert!(judged.failures.is_empty());
            assert_eq!(
                (judged.counted.outcome, judged.counted.detail.as_str()),
                (name, detail)
            );
        }
    }

    #[test]
    fn an_unused_explanation_is_stale() {
        let explanations = [
            explanation(Side::Missing, "TS18046", 3, "catch-binding-error"),
            explanation(Side::Extra, "TS2339", 3, "catch-binding-error"),
        ];
        let failures = stale(&explanations, &BTreeSet::from([0]));
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("TS2339"));
    }

    #[test]
    fn the_two_checks_see_one_program() {
        corpus::with_request(&corpus::runtime_declarations(), the_two_checks_of);
    }

    /// The product's check names a rule's row, the oracle's is the pin's,
    /// a hook's difference is one of `catch-binding-error`, a syntax error
    /// is checked by neither, and a test's script by neither.
    fn the_two_checks_of(request: &ScriptRequest<'_>) {
        let source = "try {\n} catch (e) {\n  e.foo;\n}\nthrow 1;\nconst s: string = 1;\n";
        let Outcome::Checked {
            mismatch,
            differences,
        } = check_source(source, &[], request)
        else {
            panic!("not checked");
        };
        assert!(!mismatch);
        let found: Vec<(usize, Side, &str, Option<&str>)> = differences
            .iter()
            .map(|d| (d.place.line, d.side, d.code.as_str(), d.rule))
            .collect();
        // `e` is `Error` (TS2339) where the pin's is `unknown` (TS18046);
        // `throw 1` is STC0043 of `throw-error-only`; TS2322 is both's.
        assert_eq!(
            found,
            [
                (3, Side::Missing, "TS18046", None),
                (3, Side::Extra, "TS2339", None),
                (5, Side::Extra, "STC0043", Some("throw-error-only")),
            ]
        );
        assert_eq!(differences[0].text, "e.foo;");
        let settings = [("strict".to_string(), "false".to_string())];
        assert!(matches!(
            check_source(source, &settings, request),
            Outcome::Checked { mismatch: true, .. }
        ));
        assert!(matches!(
            check_source("const = ;", &[], request),
            Outcome::Syntax
        ));

        // A script may export; one that imports itself is a package of its
        // file, and several files are one, whose lines name their file.
        let found = |outcome: Outcome| match outcome {
            Outcome::Checked { differences, .. } => differences
                .iter()
                .map(|d| format!("{} {} {}", d.place, d.side.name(), d.code))
                .collect::<Vec<_>>(),
            _ => panic!("not checked"),
        };
        let module = format!("export const n = 1;\n{source}");
        assert_eq!(
            found(check_source(&module, &[], request)),
            ["4 missing TS18046", "4 extra TS2339", "6 extra STC0043"]
        );
        let own = "export const n = 1;\nimport { n as m } from \"./a\";\nm;\n";
        assert_eq!(found(check_source(own, &[], request)), ["2 extra STC0029"]);
        let files = CasePackage::new(&[
            ("/a.ts", module.as_str()),
            ("/b.ts", "import { n } from \"./a\";\nexport default n;\n"),
        ]);
        assert_eq!(
            found(check_package(&files, &[], request)),
            [
                "/a.ts:4 missing TS18046",
                "/a.ts:4 extra TS2339",
                "/a.ts:6 extra STC0043",
                "/b.ts:2 extra STC0115"
            ]
        );
        let broken = CasePackage::new(&[("a.ts", "const = ;"), ("b.ts", "export {};")]);
        assert!(matches!(
            check_package(&broken, &[], request),
            Outcome::Syntax
        ));

        let owner = submilli_front_end::PackageDeclaration::default();
        let surface = submilli_front_end::PackageTestSurface {
            modules: BTreeMap::new(),
        };
        let importer = submilli_front_end::ModulePath::from("tests/a.test");
        let test = ScriptRequest {
            owner: submilli_front_end::ScriptOwner::Test(submilli_front_end::PackageTest {
                owner: &owner,
                surface: &surface,
                importer: &importer,
            }),
            ..*request
        };
        let Outcome::Failed(message) = check_source(source, &[], &test) else {
            panic!("a test's script checked");
        };
        assert!(
            message.contains("the product") && message.contains("no test owner"),
            "{message}"
        );
    }

    #[test]
    fn a_limit_is_counted_and_a_failure_of_no_message_fails() {
        use submilli_front_end::compiler_error::CompilerStage;
        let limit = CompilerFailure::Limit {
            stage: CompilerStage::Infer,
            span: None,
            message: "too deep".to_string(),
            help: Vec::new(),
        };
        assert!(matches!(failed(Some(limit), "the product"), Outcome::Limit));
        let internal = CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "broken".to_string(),
        };
        let Outcome::Failed(message) = failed(Some(internal), "the oracle") else {
            panic!("an internal failure is no failure");
        };
        assert!(
            message.starts_with("the oracle: ") && message.contains("broken"),
            "{message}"
        );
        let Outcome::Failed(message) = failed(None, "the product") else {
            panic!("no program is no failure");
        };
        assert!(message.contains("no program"), "{message}");
    }

    #[test]
    fn the_strongest_label_is_excluded_then_strict_then_model_then_relax_with_its_first_row() {
        let counted = |labelled: &[(Label, &str)]| {
            let labelled: Vec<(Label, String)> = labelled
                .iter()
                .map(|(label, row)| (*label, row.to_string()))
                .collect();
            let counted = classify(false, &labelled);
            (counted.outcome, counted.detail)
        };
        assert_eq!(
            counted(&[(Label::Model, "m"), (Label::Strict, "s")]),
            ("strict", "s".to_string())
        );
        assert_eq!(
            counted(&[(Label::Relax, "r"), (Label::Model, "m")]),
            ("model", "m".to_string())
        );
        assert_eq!(
            counted(&[
                (Label::Strict, "s"),
                (Label::Excluded, "e1"),
                (Label::Excluded, "e2")
            ]),
            ("excluded", "e1".to_string())
        );
        assert_eq!(counted(&[(Label::Relax, "r")]), ("relax", "r".to_string()));
    }

    #[test]
    fn a_differing_line_of_the_message_chain_is_a_message_difference() {
        use submilli_front_end::{FileId, Severity, Span};
        use submilli_tsc::diagnostic::{Chained, Code};
        let diagnostic = |chain: &[(usize, &str)]| Diagnostic {
            code: Code::Ts(2322),
            severity: Severity::Error,
            span: Span {
                file: FileId(0),
                start: 0,
                end: 1,
            },
            message: "Type 'A' is not assignable to type 'B'.".to_string(),
            chain: chain
                .iter()
                .map(|(depth, message)| Chained {
                    depth: *depth,
                    message: message.to_string(),
                })
                .collect(),
            related: Vec::new(),
            help: Vec::new(),
            rule: None,
        };
        let sides = |ours: Diagnostic, pin: Diagnostic| match outcome_of(
            Ok(Some(vec![ours])),
            || Ok(vec![pin]),
            &CaseText::of_script("x"),
            &[],
        ) {
            Outcome::Checked { differences, .. } => {
                differences.iter().map(|d| d.side).collect::<Vec<_>>()
            }
            _ => panic!("both sides checked the script"),
        };
        let chain = [
            (1, "Types of property 'x' are incompatible."),
            (2, "deeper"),
        ];
        assert_eq!(sides(diagnostic(&chain), diagnostic(&chain)), []);
        let other_line = [(1, "Types of property 'x' are incompatible."), (2, "other")];
        assert_eq!(
            sides(diagnostic(&chain), diagnostic(&other_line)),
            [Side::Message]
        );
        let other_depth = [
            (1, "Types of property 'x' are incompatible."),
            (1, "deeper"),
        ];
        assert_eq!(
            sides(diagnostic(&chain), diagnostic(&other_depth)),
            [Side::Message]
        );
        assert_eq!(sides(diagnostic(&chain), diagnostic(&[])), [Side::Message]);
    }

    #[test]
    fn the_problems_of_both_documents_fail() {
        let divergences = "## Hook table\n\n| Row | Class | Decision | Placement | Site | Status |\n\
            |---|---|---|---|---|---|\n\
            | catch-binding-error | model | O-19 | intervention | `hook` | Done |\n\
            | odd | keep | O-1 | pin | x | Done |\n";
        let explained = "a.ts\tmissing\tTS18046\t3\tcatch-binding-error\nmalformed\n";
        let (table, explanations, problems) = read_documents(divergences, explained);
        assert!(table.get("catch-binding-error").is_some());
        assert_eq!(explanations.len(), 1);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("`odd`"), "{problems:?}");
        assert!(problems[1].contains("explained.tsv:2"), "{problems:?}");
    }

    #[test]
    fn the_counts_are_rewritten_only_when_asked() {
        assert!(!update_requested(None));
        assert!(!update_requested(Some("0".to_string())));
        assert!(update_requested(Some("1".to_string())));
    }

    #[test]
    fn a_filtered_run_checks_neither_stale_lines_nor_counts() {
        let explanations = [explanation(Side::Extra, "TS2339", 3, "catch-binding-error")];
        let path = std::env::temp_dir().join(format!(
            "submilli_mode-filtered-{}/counts.tsv",
            std::process::id()
        ));
        let counts = Counts::default();
        let whole = corpus_checks(
            false,
            &explanations,
            &BTreeSet::new(),
            &path,
            &counts,
            false,
        );
        assert_eq!(whole.len(), 2, "{whole:?}");
        assert!(whole[0].contains("remove the line"));
        assert!(whole[1].contains("counts changed"));
        let filtered = corpus_checks(true, &explanations, &BTreeSet::new(), &path, &counts, false);
        assert!(filtered.is_empty(), "{filtered:?}");
    }

    #[test]
    fn a_failure_of_the_oracle_is_its_own_and_runs_only_after_the_product_checks() {
        use submilli_front_end::compiler_error::CompilerStage;
        let internal = || -> Result<Vec<Diagnostic>, CompileError> {
            Err(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "broken".to_string(),
            }
            .into())
        };
        let Outcome::Failed(message) = outcome_of(
            Ok(Some(Vec::new())),
            internal,
            &CaseText::of_script("x"),
            &[],
        ) else {
            panic!("an internal failure of the oracle is no failure");
        };
        assert!(message.starts_with("the oracle: "), "{message}");
        let limit = || -> Result<Vec<Diagnostic>, CompileError> {
            Err(CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: None,
                message: "too deep".to_string(),
                help: Vec::new(),
            }
            .into())
        };
        assert!(matches!(
            outcome_of(Ok(Some(Vec::new())), limit, &CaseText::of_script("x"), &[]),
            Outcome::Limit
        ));
        let unreached = || -> Result<Vec<Diagnostic>, CompileError> {
            panic!("the oracle runs only after the product checked the script")
        };
        assert!(matches!(
            outcome_of(Ok(None), unreached, &CaseText::of_script("x"), &[]),
            Outcome::Syntax
        ));
        let Outcome::Failed(message) = outcome_of(
            internal().map(|_| None),
            unreached,
            &CaseText::of_script("x"),
            &[],
        ) else {
            panic!("an internal failure of the product is no failure");
        };
        assert!(message.starts_with("the product: "), "{message}");
        assert!(matches!(
            outcome_of(Ok(Some(Vec::new())), || Ok(Vec::new()), &CaseText::of_script("x"), &[]),
            Outcome::Checked { mismatch: false, ref differences } if differences.is_empty()
        ));
    }

    #[test]
    fn a_change_of_the_counts_fails_unless_updated() {
        let dir = std::env::temp_dir().join(format!("submilli_mode-counts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("counts.tsv");
        let mut counts = Counts::default();
        counts.add(&Counted {
            outcome: "pass",
            detail: String::new(),
            rows: BTreeSet::new(),
        });
        // No committed file: a failure, which update mode writes instead.
        assert!(check_counts(&path, &counts, false).is_some());
        assert!(check_counts(&path, &counts, true).is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), counts.render());
        assert!(check_counts(&path, &counts, false).is_none());
        counts.add(&Counted {
            outcome: "syntax",
            detail: String::new(),
            rows: BTreeSet::new(),
        });
        let failure = check_counts(&path, &counts, false).unwrap();
        assert!(failure.contains("UPDATE_SUBMILLI_MODE=1"), "{failure}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_render_outcomes_then_rows() {
        let mut counts = Counts::default();
        counts.add(&Counted {
            outcome: "excluded",
            detail: "not-lowered".to_string(),
            rows: BTreeSet::from(["not-lowered".to_string(), "absent-globals".to_string()]),
        });
        counts.add(&Counted {
            outcome: "pass",
            detail: String::new(),
            rows: BTreeSet::new(),
        });
        let rendered = counts.render();
        let body: Vec<&str> = rendered.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(
            body,
            [
                "excluded\tnot-lowered\t1",
                "pass\t\t1",
                "row\tabsent-globals\t1",
                "row\tnot-lowered\t1"
            ]
        );
        assert_eq!(counts.summary(), "1 excluded, 1 pass");
    }
}
