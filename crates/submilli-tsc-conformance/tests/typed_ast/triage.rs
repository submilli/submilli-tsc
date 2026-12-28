//! Why each divergence is expected. A divergence is explained by a rule of
//! `triage.tsv`, which explains a class of them across cases, or by its
//! case's `.triage`, which explains lines of the case's `.divergences`.
//!
//! A rule is one tab-separated line, `<kind> <case> <text> <tsc> <ours>
//! <explanation>`: it explains every divergence of its kind in a case its
//! `<case>` matches whose fields match, a type's by its entry's text and the
//! two types, an error's by its message in `<text>` (`TS<code>: <message>`
//! for `tsc`'s, the two type fields empty). A field is matched whole, `*`
//! standing for any text.
//!
//! A `.triage` has one entry per line:
//!
//! ```text
//! line 12 type: row narrowing-across-calls the read after the call keeps no narrowing
//! line 14, 17-19 missed: owner INT-007 I-123 the error of an export TypeScript reports
//! line b.ts:3-4, c.ts:1 extra: row var a `var`, in the files of a case of several
//! ```
//!
//! An explanation is a `docs/divergences.md` row, by its id, that makes the
//! difference (`row <id> <note>`), or the row of `docs/plan.md` that owns it
//! (`owner <ID> <note>`, a row that is not `Done`), with a note saying what
//! differs; or, as upstream's, the comparison's own (`artifact <note>`): two
//! spellings of one type the normalizer does not equate, or an entry `tsc`
//! writes of what the tree holds no expression for. The runner fails
//! on a divergence nothing explains, on a `.triage` entry of a line that no
//! longer diverges and, over the whole corpus, on a rule that explains none.
//!
//! The entries, their kinds and the check of a case are copied from
//! upstream's TypeScript conformance runner (`tests/support/triage.rs` of
//! submilli-runtime at `4df3e80e`). Upstream's explanations name its own
//! issues and spec sections; ours name the rows of this repository's
//! documents (`Documents`). There is no list of divergences left to
//! explain, so a new one fails until it is triaged; and a class of them is
//! explained once, by a rule, with line ranges in a `.triage`.
//!
//! An entry covers every divergence of its kind on its line, so a second one
//! there passes this check; the `.divergences` diff still shows it.
use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::Path;

use super::corpus::Place;

/// What diverges on a line, as `.divergences` groups it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Kind {
    /// A type we lower differently from the type `tsc` gives.
    Type,
    /// An error `tsc` reports that none of ours agrees with.
    Missed,
    /// An error of ours that none of `tsc`'s agrees with.
    Extra,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Type, Kind::Missed, Kind::Extra];

    fn name(self) -> &'static str {
        match self {
            Kind::Type => "type",
            Kind::Missed => "missed",
            Kind::Extra => "extra",
        }
    }

    fn parse(name: &str) -> Option<Kind> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A line of a case and what diverges on it.
pub(super) type Divergence = (Place, Kind);

/// The ids an explanation may name: the rows of `docs/divergences.md` and
/// of `docs/plan.md`.
pub(super) struct Documents {
    rows: BTreeSet<String>,
    /// The rows of `docs/plan.md` that are not `Done`.
    plan: BTreeSet<String>,
}

impl Documents {
    pub(super) fn read(repository: &Path) -> Self {
        let read = |name: &str| {
            fs::read_to_string(repository.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"))
        };
        Self::of(&read("docs/divergences.md"), &read("docs/plan.md"))
    }

    /// The ids of `divergences`' rows, the first cell of each table row
    /// before its `## Basis` section, and of `plan`'s rows that are not
    /// `Done`, by their second cell, the status: an owner is work to do.
    pub(super) fn of(divergences: &str, plan: &str) -> Self {
        // The first two cells of each table row that is not a header (the
        // line before a `|---` line) or a separator.
        let cells = |text: &str| -> Vec<(String, String)> {
            let lines: Vec<&str> = text.lines().collect();
            lines
                .iter()
                .zip(lines.iter().skip(1).map(Some).chain([None]))
                .filter(|(_, next)| !next.is_some_and(|next| next.starts_with("|---")))
                .filter_map(|(line, _)| line.strip_prefix("| "))
                .map(|rest| {
                    let mut cells = rest.split(" |").map(|cell| cell.trim().trim_matches('`'));
                    let first = cells.next().unwrap_or_default().to_string();
                    (first, cells.next().unwrap_or_default().to_string())
                })
                .filter(|(first, _)| !first.is_empty() && !first.starts_with('-'))
                .collect()
        };
        let rows_end = divergences.find("\n## Basis").unwrap_or(divergences.len());
        Documents {
            rows: cells(&divergences[..rows_end])
                .into_iter()
                .map(|(id, _)| id)
                .collect(),
            plan: cells(plan)
                .into_iter()
                .filter(|(id, status)| is_plan_id(id) && status != "Done")
                .map(|(id, _)| id)
                .collect(),
        }
    }

    /// Whether `id` is a row of `docs/plan.md` that is not `Done`.
    pub(super) fn is_plan_row(&self, id: &str) -> bool {
        self.plan.contains(id)
    }
}

/// `ABC-123`, the form of a plan row's id.
fn is_plan_id(id: &str) -> bool {
    id.split_once('-').is_some_and(|(area, number)| {
        area.len() == 3
            && area.chars().all(|c| c.is_ascii_uppercase())
            && number.len() == 3
            && number.chars().all(|c| c.is_ascii_digit())
    })
}

/// The divergences a case's `.triage` explains; none when it has no `.triage`.
pub(super) fn read_explained(
    path: &Path,
    documents: &Documents,
) -> Result<BTreeSet<Divergence>, String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(BTreeSet::new());
    };
    let mut explained = BTreeSet::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let entry = parse_entry(line, documents)
            .map_err(|e| format!("line {} of the triage: {e}", i + 1))?;
        for divergence in entry {
            let (place, kind) = &divergence;
            if explained.contains(&divergence) {
                return Err(format!("line {place} {kind} is explained twice"));
            }
            explained.insert(divergence);
        }
    }
    Ok(explained)
}

/// The most lines one range of an entry spans: more than the longest case
/// of the corpus has (10,006 lines).
const MAX_RANGE: usize = 100_000;

/// `line <n>[-<n>][, …] <kind>: <explanation>`: lines, or inclusive ranges
/// of lines, each of fewer than `MAX_RANGE` lines. In a case of several
/// files each names its file (`b.ts:12-14`).
fn parse_entry(entry: &str, documents: &Documents) -> Result<Vec<Divergence>, String> {
    let malformed =
        || format!("`{entry}` is not `line [<file>:]<n>[-<n>][, …] <kind>: <explanation>`");
    // (A file's name may hold a `:`, never one before a space.)
    let (head, explanation) = entry.split_once(": ").ok_or_else(malformed)?;
    let (lines, kind) = head
        .strip_prefix("line ")
        .and_then(|h| h.rsplit_once(' '))
        .ok_or_else(malformed)?;
    let kind = Kind::parse(kind).ok_or_else(|| {
        format!("`{kind}` is not a kind of divergence: `type`, `missed` or `extra`")
    })?;
    check_explanation(explanation.trim(), documents)?;
    let mut divergences = Vec::new();
    for item in lines.split(',').map(str::trim) {
        let (file, range) = match item.rsplit_once(':') {
            Some((file, range)) => (Some(file.to_string()), range),
            None => (None, item),
        };
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        let (Ok(first), Ok(last)) = (first.parse::<usize>(), last.parse::<usize>()) else {
            return Err(malformed());
        };
        if first > last {
            return Err(malformed());
        }
        if last - first >= MAX_RANGE {
            return Err(format!(
                "`{item}` is a range of more lines than a case has ({MAX_RANGE} or more)"
            ));
        }
        divergences.extend((first..=last).map(|line| {
            let file = file.clone();
            (Place { file, line }, kind)
        }));
    }
    Ok(divergences)
}

/// An explanation is a `docs/divergences.md` row that makes the difference,
/// or a `docs/plan.md` row that owns it, each with a note; or (`artifact
/// <note>`, as upstream's) the comparison's own: two spellings of one type
/// that the normalizer does not equate, or an entry `tsc` writes of what
/// the tree has no expression for.
fn check_explanation(explanation: &str, documents: &Documents) -> Result<(), String> {
    if let Some(note) = explanation.strip_prefix("artifact ") {
        return if note.trim().is_empty() {
            Err(format!("`{explanation}` has no note"))
        } else {
            Ok(())
        };
    }
    let mut words = explanation.splitn(3, ' ');
    let (reason, id, note) = (words.next(), words.next(), words.next());
    let has_note = note.is_some_and(|note| !note.trim().is_empty());
    let valid = match (reason, id) {
        (Some("row"), Some(id)) => documents.rows.contains(id),
        (Some("owner"), Some(id)) => documents.plan.contains(id),
        _ => false,
    };
    if valid && has_note {
        Ok(())
    } else {
        Err(format!(
            "`{explanation}` is not `row <docs/divergences.md row> <note>`, \
             `owner <docs/plan.md row> <note>` or `artifact <note>`"
        ))
    }
}

/// What diverges: an expression's types, or an error's message.
pub(super) enum Subject {
    Type {
        text: String,
        tsc: String,
        ours: String,
    },
    Error(String),
}

/// A rule of `triage.tsv`.
struct Rule {
    kind: Kind,
    case: String,
    fields: [String; 3],
    /// The divergences it explained.
    used: Cell<usize>,
    /// Its line in the table.
    line: usize,
}

/// The rules of `triage.tsv`.
pub(super) struct Rules {
    rules: Vec<Rule>,
    problems: Vec<String>,
}

impl Rules {
    pub(super) fn read(path: &Path, documents: &Documents) -> Self {
        Self::parse(&fs::read_to_string(path).unwrap_or_default(), documents)
    }

    fn parse(text: &str, documents: &Documents) -> Self {
        let mut rules = Vec::new();
        let mut problems = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let parsed = match fields.as_slice() {
                [kind, case, text, tsc, ours, explanation] => Kind::parse(kind)
                    .ok_or_else(|| format!("`{kind}` is not a kind of divergence"))
                    .and_then(|kind| {
                        let errors = matches!(kind, Kind::Missed | Kind::Extra);
                        if errors && !(tsc.is_empty() && ours.is_empty()) {
                            return Err("an error's rule has no types".to_string());
                        }
                        check_explanation(explanation, documents)?;
                        Ok(Rule {
                            kind,
                            case: (*case).to_string(),
                            fields: [(*text).to_string(), (*tsc).to_string(), (*ours).to_string()],
                            used: Cell::new(0),
                            line: i + 1,
                        })
                    }),
                _ => Err(
                    "not `<kind>\\t<case>\\t<text>\\t<tsc>\\t<ours>\\t<explanation>`".to_string(),
                ),
            };
            match parsed {
                Ok(rule) => rules.push(rule),
                Err(e) => problems.push(format!("--- triage.tsv ---\nline {}: {e}", i + 1)),
            }
        }
        Rules { rules, problems }
    }

    /// The problems of the table's lines.
    pub(super) fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Whether a rule explains `subject`, a divergence of `kind` in `case`.
    fn explains(&self, case: &str, kind: Kind, subject: &Subject) -> bool {
        let explaining = self.rules.iter().find(|rule| {
            rule.kind == kind
                && glob(&rule.case, case)
                && match subject {
                    Subject::Type { text, tsc, ours } => {
                        glob(&rule.fields[0], text)
                            && glob(&rule.fields[1], tsc)
                            && glob(&rule.fields[2], ours)
                    }
                    Subject::Error(message) => glob(&rule.fields[0], message),
                }
        });
        if let Some(rule) = explaining {
            rule.used.set(rule.used.get() + 1);
        }
        explaining.is_some()
    }

    /// A failure for each rule that explained nothing.
    pub(super) fn unused(&self) -> Vec<String> {
        self.rules
            .iter()
            .filter(|rule| rule.used.get() == 0)
            .map(|rule| {
                format!(
                    "--- triage.tsv ---\nline {}: the rule explains no divergence: remove it",
                    rule.line
                )
            })
            .collect()
    }
}

/// Whether `text` is `pattern`, each `*` of which stands for any text.
fn glob(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return text.is_empty();
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

/// What is wrong with a case's explanations: a divergence neither its
/// `.triage` nor a rule explains, and an explanation of a line that no longer
/// diverges.
pub(super) fn check_case(
    case: &str,
    subjects: &[(Divergence, Subject)],
    explained: &BTreeSet<Divergence>,
    rules: &Rules,
) -> Vec<String> {
    let describe = |(place, kind): &Divergence| format!("line {place} {kind}");
    let divergent: BTreeSet<Divergence> = subjects.iter().map(|(d, _)| d.clone()).collect();
    let mut unexplained = BTreeSet::new();
    for (divergence, subject) in subjects {
        if !explained.contains(divergence) && !rules.explains(case, divergence.1, subject) {
            unexplained.insert(divergence.clone());
        }
    }
    let new = unexplained.iter().map(|d| {
        format!(
            "{} diverges with no explanation: add a rule to `triage.tsv` or an entry to the case's `.triage`",
            describe(d)
        )
    });
    let stale = explained.difference(&divergent).map(|d| {
        format!(
            "{} is explained in the `.triage` but no longer diverges: remove the entry",
            describe(d)
        )
    });
    new.chain(stale).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn documents() -> Documents {
        Documents::of(
            "| ID | Meaning |\n|---|---|\n| `var` | a row |\n| narrowing-across-calls | x |\n\
             \n## Basis of each row\n| not-a-row | x |\n",
            "| ID | Status |\n|---|---|\n| INT-007 | Planned | x |\n| PRF-003 | Planned | y |\n\
             | INT-001 | Done | z |\n",
        )
    }

    #[test]
    fn the_documents_give_their_rows() {
        let documents = documents();
        assert!(documents.rows.contains("var"));
        assert!(documents.rows.contains("narrowing-across-calls"));
        assert!(!documents.rows.contains("not-a-row"));
        assert!(!documents.rows.contains("ID"));
        assert!(documents.is_plan_row("INT-007"));
        assert!(!documents.is_plan_row("ID"));
        assert!(!documents.is_plan_row("INT-999"));
        assert!(
            !documents.is_plan_row("INT-001"),
            "a row that is done owns nothing"
        );
    }

    #[test]
    fn an_entry_explains_each_listed_line() {
        let documents = documents();
        assert_eq!(
            parse_entry("line 3, 7 extra: row var a `var` is rejected", &documents),
            Ok(vec![(3.into(), Kind::Extra), (7.into(), Kind::Extra)]),
        );
        assert_eq!(
            parse_entry(
                "line 5 type: owner INT-007 I-12 an export's type",
                &documents
            ),
            Ok(vec![(5.into(), Kind::Type)]),
        );
        assert_eq!(
            parse_entry("line 6 type: artifact `tsc` prints the alias", &documents),
            Ok(vec![(6.into(), Kind::Type)]),
        );
    }

    #[test]
    fn an_entry_of_a_case_of_several_files_names_the_file_of_each_line() {
        let documents = documents();
        let at = |file: &str, line: usize| {
            let file = Some(file.to_string());
            (Place { file, line }, Kind::Extra)
        };
        assert_eq!(
            parse_entry("line b.ts:3-4, C:/c.ts:1 extra: row var a: b", &documents),
            Ok(vec![at("b.ts", 3), at("b.ts", 4), at("C:/c.ts", 1)]),
        );
        // Another file's line is not explained.
        let subjects = vec![(at("a.ts", 3), Subject::Error("x".to_string()))];
        let explained = BTreeSet::from([at("b.ts", 3)]);
        let failures = check_case("c.ts", &subjects, &explained, &Rules::parse("", &documents));
        assert_eq!(failures.len(), 2, "{failures:?}");
        assert!(failures[0].starts_with("line a.ts:3 extra diverges"));
        assert!(failures[1].starts_with("line b.ts:3 extra is explained"));
        for entry in [
            "line b.ts: extra: row var x",
            "line b.ts extra: row var x",
            "line b.ts:4-3 extra: row var x",
        ] {
            assert!(parse_entry(entry, &documents).is_err(), "{entry}");
        }
    }

    #[test]
    fn an_explanation_needs_its_row_and_a_note() {
        let documents = documents();
        for entry in [
            "line 3 type: row",
            "line 3 type: row var",
            "line 3 type: row not-a-row the basis is no row",
            "line 3 type: row unknown-row x",
            "line 3 type: owner",
            "line 3 type: owner INT-007",
            "line 3 type: owner INT-999 no such row",
            "line 3 type: owner INT-001 a row that is done",
            "line 3 type: owner ID a header",
            "line 3 type: bug SUB-1 upstream's form",
            "line 3 type: artifact",
            "line 3 type: artifact ",
            "line 3: row var x",
            "line 3 types: row var x",
            "line x type: row var x",
        ] {
            assert!(parse_entry(entry, &documents).is_err(), "{entry}");
        }
    }

    fn ty(text: &str, tsc: &str, ours: &str) -> Subject {
        Subject::Type {
            text: text.to_string(),
            tsc: tsc.to_string(),
            ours: ours.to_string(),
        }
    }

    #[test]
    fn every_divergence_is_explained_and_no_explanation_goes_stale() {
        let set = |items: &[Divergence]| items.iter().cloned().collect::<BTreeSet<_>>();
        let no_rules = Rules::parse("", &documents());
        let subjects = vec![
            ((1.into(), Kind::Type), ty("x", "number", "string")),
            (
                (2.into(), Kind::Missed),
                Subject::Error("TS2322: x".to_string()),
            ),
        ];
        let divergent = set(&[(1.into(), Kind::Type), (2.into(), Kind::Missed)]);
        assert!(check_case("c.ts", &subjects, &divergent, &no_rules).is_empty());
        let failures = check_case(
            "c.ts",
            &subjects,
            &set(&[(1.into(), Kind::Type), (3.into(), Kind::Extra)]),
            &no_rules,
        );
        assert_eq!(failures.len(), 2, "{failures:#?}");
        assert!(failures[0].starts_with("line 2 missed diverges"));
        assert!(failures[1].starts_with("line 3 extra is explained"));
    }

    #[test]
    fn a_range_explains_each_of_its_lines() {
        assert_eq!(
            parse_entry("line 3-5, 9 type: row var x", &documents()),
            Ok(vec![
                (3.into(), Kind::Type),
                (4.into(), Kind::Type),
                (5.into(), Kind::Type),
                (9.into(), Kind::Type)
            ]),
        );
        for entry in [
            "line 5-3 type: row var x",
            "line 3- type: row var x",
            "line -3 type: row var x",
            "line 1-4000000000 type: row var x",
        ] {
            assert!(parse_entry(entry, &documents()).is_err(), "{entry}");
        }
        let longest = format!("line 1-{MAX_RANGE} type: row var x");
        assert_eq!(
            parse_entry(&longest, &documents()).map(|lines| lines.len()),
            Ok(MAX_RANGE)
        );
    }

    #[test]
    fn a_rule_explains_the_divergences_its_fields_match() {
        let rules = Rules::parse(
            "# a comment\n\
             type\tcompiler/*\tx\tnumber\t* | undefined\trow var a note\n\
             extra\t*\t`*` is not allowed in a script\t\t\trow var a note\n\
             missed\t*\tTS2322: *\t\t\towner INT-007 a note\n\
             type\t*\tunused\t*\t*\trow var a note\n",
            &documents(),
        );
        assert!(rules.problems().is_empty(), "{:?}", rules.problems());
        assert!(rules.explains(
            "compiler/a.ts",
            Kind::Type,
            &ty("x", "number", "number | undefined")
        ));
        assert!(!rules.explains(
            "conformance/a.ts",
            Kind::Type,
            &ty("x", "number", "number | undefined")
        ));
        assert!(!rules.explains(
            "compiler/a.ts",
            Kind::Type,
            &ty("y", "number", "number | undefined")
        ));
        assert!(!rules.explains("compiler/a.ts", Kind::Type, &ty("x", "number", "number")));
        assert!(!rules.explains(
            "compiler/a.ts",
            Kind::Extra,
            &ty("x", "number", "number | undefined")
        ));
        let declare = Subject::Error("`declare` is not allowed in a script".to_string());
        assert!(rules.explains("any.ts", Kind::Extra, &declare));
        assert!(!rules.explains("any.ts", Kind::Missed, &declare));
        assert!(rules.explains(
            "any.ts",
            Kind::Missed,
            &Subject::Error("TS2322: x".to_string())
        ));
        let unused = rules.unused();
        assert_eq!(unused.len(), 1, "{unused:?}");
        assert!(unused[0].contains("line 5:"), "{unused:?}");
    }

    #[test]
    fn a_malformed_rule_is_a_problem() {
        for text in [
            "type\t*\tx\tnumber\tstring\n",
            "types\t*\tx\tnumber\tstring\trow var x\n",
            "extra\t*\tmessage\tnumber\t\trow var x\n",
            "type\t*\tx\tnumber\tstring\trow no-such-row x\n",
        ] {
            assert_eq!(
                Rules::parse(text, &documents()).problems().len(),
                1,
                "{text}"
            );
        }
    }

    #[test]
    fn a_glob_matches_whole_text() {
        for (pattern, text) in [
            ("a", "a"),
            ("*", ""),
            ("*", "anything"),
            ("a*", "abc"),
            ("*c", "abc"),
            ("a*c", "abc"),
            ("a*b*c", "a-b-c"),
            ("a*a", "aa"),
            ("", ""),
        ] {
            assert!(glob(pattern, text), "{pattern} {text}");
        }
        for (pattern, text) in [
            ("a", "ab"),
            ("a*c", "ab"),
            ("a*a", "a"),
            ("", "a"),
            ("a*b*c", "a-c-b"),
        ] {
            assert!(!glob(pattern, text), "{pattern} {text}");
        }
    }
}
