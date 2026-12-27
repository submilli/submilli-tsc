//! What a ledger line may name of the repository's documents: the rows of
//! `docs/divergences.md`, decided or dropped by the operator or `Proposed`, the
//! rows of `docs/plan.md` that are still to do, the classes
//! `docs/integration-proof.md` gives the differences of the TypeScript
//! conformance, and the issues of the ledger of upstream's defects.

use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Default)]
pub struct Documents {
    /// The rows an operator decision holds: a row of the operator review
    /// that it did not drop, or one the basis table gives to an O-row or to
    /// "another operator decision".
    decided: BTreeSet<String>,
    /// The rows the operator dropped, or a decision of theirs did, among
    /// them those of the status `Dropped`, which are not decided: the
    /// program stays TypeScript's, whatever upstream says of it.
    dropped: BTreeSet<String>,
    /// The rows whose status is `Proposed`.
    proposed: BTreeSet<String>,
    /// The rows of the plan that are not `Done`.
    open: BTreeSet<String>,
    /// The classes of the TypeScript conformance's differences.
    classes: BTreeSet<String>,
    /// The issues of the defects of upstream's that a run test shows.
    defects: BTreeSet<String>,
}

impl Documents {
    pub fn read(repository: &Path) -> Self {
        let read = |name: &str| {
            let path = repository.join(name);
            std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        };
        Self::of(
            &read("docs/divergences.md"),
            &read("docs/plan.md"),
            &read("docs/integration-proof.md"),
            &read("crates/submilli-tsc-contract-parity/tests/lowering/upstream-defects.tsv"),
        )
    }

    pub fn of(divergences: &str, plan: &str, proof: &str, defects: &str) -> Self {
        let mut documents = Self {
            classes: classes(proof),
            defects: defects
                .lines()
                .filter(|line| !line.starts_with('#'))
                .filter_map(|line| line.split('\t').nth(1))
                .map(str::to_string)
                .collect(),
            ..Self::default()
        };
        // Rows whose status says TypeScript's behavior is kept, whatever the
        // words of their review ("Keep TypeScript", "Allowed").
        let mut kept = BTreeSet::new();
        let mut section = "";
        for line in divergences.lines() {
            if let Some(heading) = line.strip_prefix("## ") {
                section = heading;
            }
            let cells = cells(line);
            match (section, cells.as_slice()) {
                ("Operator review", [id, row, _, decision]) if id.starts_with("O-") => {
                    let rows = if decision.starts_with("Dropped") {
                        &mut documents.dropped
                    } else {
                        &mut documents.decided
                    };
                    // A review row may name several (`eq-null, loose-eq-as-strict`),
                    // with what it says of them after the names.
                    let names = row.split(" (").next().unwrap_or(row);
                    rows.extend(names.split(", ").map(|name| unquoted(name).to_string()));
                }
                (heading, [basis, rows])
                    if heading.starts_with("Basis of each row")
                        && (basis.starts_with("its O-row")
                            || *basis == "another operator decision") =>
                {
                    documents
                        .decided
                        .extend(rows.split('`').skip(1).step_by(2).map(str::to_string));
                }
                (heading, [basis, rows])
                    if heading.starts_with("Basis of each row")
                        && basis.starts_with("`Dropped` by") =>
                {
                    let named = rows.split('`').skip(1).step_by(2);
                    documents.dropped.extend(named.map(str::to_string));
                }
                (heading, [id, .., status])
                    if heading.starts_with(|c: char| c.is_ascii_digit()) =>
                {
                    if status.starts_with("Proposed") {
                        documents.proposed.insert(unquoted(id).to_string());
                    } else if status.starts_with("Dropped") {
                        kept.insert(unquoted(id).to_string());
                    }
                }
                _ => {}
            }
        }
        documents.decided.retain(|row| !kept.contains(row));
        documents.dropped.extend(kept);
        documents.open = plan
            .lines()
            .filter_map(|line| match cells(line).as_slice() {
                [id, status, ..] if is_issue(id) && *status != "Done" => Some((*id).to_string()),
                _ => None,
            })
            .collect();
        documents
    }

    pub fn is_decided(&self, row: &str) -> bool {
        self.decided.contains(row)
    }

    pub fn is_dropped(&self, row: &str) -> bool {
        self.dropped.contains(row)
    }

    pub fn is_proposed(&self, row: &str) -> bool {
        self.proposed.contains(row)
    }

    /// Whether `issue` is a row of the plan that is still to do.
    pub fn is_open(&self, issue: &str) -> bool {
        self.open.contains(issue)
    }

    /// Whether `class` is a class of the TypeScript conformance's
    /// differences.
    pub fn is_class(&self, class: &str) -> bool {
        self.classes.contains(class)
    }

    /// Whether `issue` is an upstream issue a run test is held to the
    /// defect of: it goes with the re-pin that brings the fix.
    pub fn is_defect(&self, issue: &str) -> bool {
        self.defects.contains(issue)
    }
}

/// The classes in the first column of the table of `proof`'s section "The
/// TypeScript conformance": the names a cell starts with, before what it
/// says of them.
fn classes(proof: &str) -> BTreeSet<String> {
    let mut classes = BTreeSet::new();
    let mut inside = false;
    for line in proof.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            inside = heading == "The TypeScript conformance";
        }
        if inside && let Some(cell) = cells(line).first().filter(|cell| cell.starts_with('`')) {
            let names = cell.split([':', '(']).next().unwrap_or(cell);
            classes.extend(names.split(", ").map(|name| unquoted(name).to_string()));
        }
    }
    classes
}

/// The cells of a table's line, split at the pipes no backslash escapes;
/// none for another line.
fn cells(line: &str) -> Vec<&str> {
    let Some(rest) = line.strip_prefix('|') else {
        return Vec::new();
    };
    let rest = rest.trim_end();
    let rest = rest.strip_suffix('|').unwrap_or(rest);
    let mut cells = Vec::new();
    let mut start = 0;
    for (at, _) in rest.match_indices('|') {
        if !rest[..at].ends_with('\\') {
            cells.push(rest[start..at].trim());
            start = at + 1;
        }
    }
    cells.push(rest[start..].trim());
    cells
}

fn unquoted(name: &str) -> &str {
    name.trim().trim_matches('`')
}

/// `ABC-123`, the form of a plan row's id.
fn is_issue(id: &str) -> bool {
    id.split_once('-').is_some_and(|(area, number)| {
        area.len() == 3
            && area.bytes().all(|byte| byte.is_ascii_uppercase())
            && number.len() == 3
            && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const DIVERGENCES: &str = "\
## 6. Type relations

| ID | Difference | Class | Diagnostic | Owner | Status |
|---|---|---|---|---|---|
| array-invariance | `a \\| b` | strict | TS2322 | PRF-020 | Done |
| implicit-calls | a call | strict | STC— | PRF-005 | Proposed (D-900) |
| nested-function-tdz | a read | keep | none | INT-036 | Dropped |

## Basis of each row (D-173)

| Basis | Rows |
|---|---|
| its O-row (the operator review) | every row, among them `cast-erased` (O-40) |
| TypeScript's own behavior | `with` |
| `Dropped` by D-190 (the back end is no reason to refuse) | `generic-defaults`, `generic-main` (a gap) |
| another operator decision | `missing-value` (D-098), `definite-assignment` |

## Operator review

| # | Row | TypeScript | Decision |
|---|---|---|---|
| O-06 | annotations-required | sound | Dropped: infer as TypeScript |
| O-11 | eq-null, loose-eq-as-strict | sound | Reject |
| O-19 | nested-function-tdz | — | Keep TypeScript |
| O-20 | array-invariance (with its tuples) | unsound | Reject |
";
    const PLAN: &str = "\
| ID | Status | Issue | Depends on | Acceptance |
|---|---|---|---|---|
| INT-150 | Done | x | — | y |
| INT-157 | Planned | x \\| z | INT-150 | y |
| EXT-001 | Blocked | x | — | y |
";

    const PROOF: &str = "\
## The differences, by class

| Class | Tests |
|---|---|
| `wording`: the text | 40 |

## The TypeScript conformance

| Class | Lines (shared) | Record |
|---|---|---|
| `held-chain`: a part of a chain, `a` | 1 | `D-403` |
| `renamed` (INT-142): the text | 2 | D-167 |
| `fallthrough`, `unmatched` | 3 | rows |

## Fixed

| `gone`: a class | 0 | — |
";
    const DEFECTS: &str = "\
# test\tissue\tstage\tfailure\tconsole (of a run)
1_a.ts\tSUB-7\tresult\t0\t(nothing)
";

    /// The documents the ledger's tests read.
    pub fn sample() -> Documents {
        Documents::of(DIVERGENCES, PLAN, PROOF, DEFECTS)
    }

    #[test]
    fn a_class_is_of_the_typescript_conformances_table() {
        let documents = sample();
        for class in ["held-chain", "renamed", "fallthrough", "unmatched"] {
            assert!(documents.is_class(class), "{class}");
        }
        for other in ["wording", "gone", "a", "D-403", "Class", ""] {
            assert!(!documents.is_class(other), "{other}");
        }
    }

    #[test]
    fn a_defect_is_an_issue_of_the_ledger_of_upstreams_defects() {
        let documents = sample();
        assert!(documents.is_defect("SUB-7"));
        assert!(!documents.is_defect("SUB-8"));
        assert!(!documents.is_defect("issue"));
    }

    #[test]
    fn a_decided_row_is_the_operators_and_not_dropped() {
        let documents = sample();
        for row in [
            "eq-null",
            "loose-eq-as-strict",
            "array-invariance",
            "missing-value",
            "definite-assignment",
            "cast-erased",
        ] {
            assert!(documents.is_decided(row), "{row}");
        }
        for row in [
            "annotations-required",
            "implicit-calls",
            "with",
            "no-such-row",
            "O-11",
            "Row",
        ] {
            assert!(!documents.is_decided(row), "{row}");
        }
    }

    #[test]
    fn a_dropped_row_is_one_a_decision_dropped() {
        let documents = sample();
        for row in [
            "annotations-required",
            "generic-defaults",
            "generic-main",
            "nested-function-tdz",
        ] {
            assert!(documents.is_dropped(row), "{row}");
            assert!(!documents.is_decided(row), "{row}");
        }
        for row in [
            "array-invariance",
            "implicit-calls",
            "with",
            "missing-value",
        ] {
            assert!(!documents.is_dropped(row), "{row}");
        }
    }

    #[test]
    fn a_proposed_row_is_one_of_that_status() {
        let documents = sample();
        assert!(documents.is_proposed("implicit-calls"));
        assert!(!documents.is_proposed("array-invariance"));
        assert!(!documents.is_proposed("missing-value"));
    }

    #[test]
    fn an_open_issue_is_a_plan_row_not_done() {
        let documents = sample();
        assert!(documents.is_open("INT-157"));
        assert!(documents.is_open("EXT-001"));
        assert!(!documents.is_open("INT-150"));
        assert!(!documents.is_open("INT-999"));
        assert!(!documents.is_open("ID"));
    }

    #[test]
    fn the_repositorys_documents_are_read() {
        let documents = Documents::read(&crate::repository());
        assert!(documents.is_decided("array-invariance"));
        assert!(documents.is_decided("missing-value"));
        assert!(!documents.is_decided("not-lowered"));
        assert!(documents.is_dropped("unknown-condition"));
        assert!(documents.is_dropped("spread-host-backed"));
        assert!(!documents.is_open("INT-150"));
        assert!(!documents.open.is_empty());
    }
}
