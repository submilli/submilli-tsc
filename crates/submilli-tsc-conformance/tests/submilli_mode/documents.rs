//! What the runner reads from the repository's documents: the hook table
//! of `docs/divergences.md` (each placed row's class, PRF-000), which
//! labels a case by the rows its diagnostics name, and
//! `conformance/submilli/explained.tsv`, which explains each difference
//! no Submilli rule's diagnostic names by a `model` or `relax` row.
//!
//! What it does not own: the comparison (`compare`) or the classification.

use std::collections::BTreeMap;

use crate::compare::{Difference, Side};
use crate::corpus::Place;

/// The header of the hook table's placement table.
const HEADER: &str = "| Row | Class | Decision | Placement | Site | Status |";

/// How a row labels a case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Label {
    /// A rejection of the syntax gate, a Cargo feature off, or a planned
    /// refusal of the lowering (`not-lowered`).
    Excluded,
    /// A rule that only adds diagnostics: `strict`, a rule of §13, or an
    /// accepted unsoundness.
    Strict,
    /// The checker types the program otherwise in `submilli` mode.
    Model,
    /// `submilli` mode accepts what TypeScript rejects.
    Relax,
}

impl Label {
    pub fn name(self) -> &'static str {
        match self {
            Label::Excluded => "excluded",
            Label::Strict => "strict",
            Label::Model => "model",
            Label::Relax => "relax",
        }
    }

    fn of_class(class: &str) -> Option<Label> {
        match class {
            "design" | "runtime-gap" | "flag" | "compiler-gap" => Some(Label::Excluded),
            "strict" | "rule" | "unsound" => Some(Label::Strict),
            "model" => Some(Label::Model),
            "relax" => Some(Label::Relax),
            _ => None,
        }
    }
}

/// A placed row of the hook table.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub label: Label,
    /// Whether the row is built (`Done`).
    pub done: bool,
    /// Whether the row has a Submilli site: a placement other than `pin`,
    /// `engine` or `none` (`scripts/check-hook-table.py`'s `NO_SITE`). Only
    /// such a row's rule may add a diagnostic.
    pub site: bool,
}

/// The rows of the hook table, by id.
pub struct HookTable(BTreeMap<String, Placed>);

impl HookTable {
    /// The placement table of `divergences` (the text of
    /// `docs/divergences.md`), and the problems reading it.
    pub fn read(divergences: &str) -> (HookTable, Vec<String>) {
        let mut rows = BTreeMap::new();
        let mut problems = Vec::new();
        let mut section = "";
        let mut inside = false;
        // The table is the lines from its header, under `## Hook table`, to
        // the first line that is no table line (as `check-hook-table.py`
        // reads it).
        for line in divergences.lines() {
            if let Some(heading) = line.strip_prefix("## ") {
                section = heading;
            }
            if line == HEADER && section == "Hook table" {
                inside = true;
                continue;
            }
            if !line.starts_with('|') {
                inside = false;
            }
            if !inside || line.starts_with("|---") {
                continue;
            }
            let cells: Vec<&str> = line
                .trim()
                .trim_matches('|')
                .split(" | ")
                .map(str::trim)
                .collect();
            let [row, class, _, placement, _, status] = cells.as_slice() else {
                problems.push(format!(
                    "--- docs/divergences.md ---\na malformed hook table line: {line}"
                ));
                continue;
            };
            let Some(label) = Label::of_class(class) else {
                problems.push(format!(
                    "--- docs/divergences.md ---\nrow `{row}` of the hook table has no class a case is labelled by: `{class}`"
                ));
                continue;
            };
            rows.insert(
                (*row).to_string(),
                Placed {
                    label,
                    done: *status == "Done",
                    site: !matches!(*placement, "pin" | "engine" | "none"),
                },
            );
        }
        if rows.is_empty() {
            problems.push("--- docs/divergences.md ---\nno hook table".to_string());
        }
        (HookTable(rows), problems)
    }

    pub fn get(&self, row: &str) -> Option<Placed> {
        self.0.get(row).copied()
    }

    #[cfg(test)]
    pub fn of(rows: &[(&str, Label, bool, bool)]) -> HookTable {
        HookTable(
            rows.iter()
                .map(|(row, label, done, site)| {
                    (
                        row.to_string(),
                        Placed {
                            label: *label,
                            done: *done,
                            site: *site,
                        },
                    )
                })
                .collect(),
        )
    }
}

/// One line of `explained.tsv`: a difference of a case and the row that
/// explains it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Explanation {
    pub case: String,
    pub side: Side,
    pub code: String,
    pub place: Place,
    pub row: String,
}

impl Explanation {
    /// Whether this explains `difference` of `case`.
    pub fn explains(&self, case: &str, difference: &Difference) -> bool {
        self.case == case
            && self.side == difference.side
            && self.code == difference.code
            && self.place == difference.place
    }
}

/// The explanations of `text` (the content of `explained.tsv`: comment
/// lines start with `#`; each other line is `case`, `missing`, `extra` or `message`,
/// the code, the line (`b.ts:3` in a case of several files) and the row,
/// tab-separated), and the problems: a
/// malformed line, a row the hook table does not place, or one that is not
/// a built `model` or `relax` row placed at a Submilli site (only those may
/// explain a difference, D-852).
pub fn read_explained(text: &str, table: &HookTable) -> (Vec<Explanation>, Vec<String>) {
    let mut explanations = Vec::new();
    let mut problems = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let number = index + 1;
        let fields: Vec<&str> = line.split('\t').collect();
        let parsed =
            match fields.as_slice() {
                [case, side, code, line, row] => Side::parse(side)
                    .zip(line.parse::<Place>().ok())
                    .map(|(side, place)| Explanation {
                        case: (*case).to_string(),
                        side,
                        code: (*code).to_string(),
                        place,
                        row: (*row).to_string(),
                    }),
                _ => None,
            };
        let Some(explanation) = parsed else {
            problems.push(format!(
                "--- explained.tsv:{number} ---\nnot `case<TAB>missing|extra|message<TAB>code<TAB>line<TAB>row`: {line}"
            ));
            continue;
        };
        match table.get(&explanation.row) {
            Some(Placed {
                label: Label::Model | Label::Relax,
                done: true,
                site: true,
            }) => explanations.push(explanation),
            _ => problems.push(format!(
                "--- explained.tsv:{number} ---\n`{}` is no built `model` or `relax` row placed at a Submilli site",
                explanation.row
            )),
        }
    }
    (explanations, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "## Hook table\n\n| Row | Class | Decision | Placement | Site | Status |\n|---|---|---|---|---|---|\n\
        | catch-binding-error | model | O-19 | intervention | `hook` | Done |\n\
        | typed-json-slot | model | O-114 | intervention | planned | Planned |\n\
        | not-lowered | compiler-gap | D-173 | lowering | x | Planned |\n\
        | throw-error-only | strict | O-19 | layer | x | Done |\n\
        | unplaced-defect | relax | — | none | none | Planned |\n\
        | pins-own | strict | TypeScript's | pin | the pin's | Done |\n\
        | engines | rule | O-104 | engine | the engine | Elsewhere |\n\
        | built-unsited | relax | — | none | none | Done |\n\n### Hooks\n\n| Hook | Row | Site | In `submilli` mode |\n|---|---|---|---|\n| x | y | z | w |\n";

    #[test]
    fn the_hook_table_labels_each_row_by_its_class() {
        let (table, problems) = HookTable::read(TABLE);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            table.get("not-lowered").map(|p| p.label),
            Some(Label::Excluded)
        );
        assert_eq!(
            table.get("throw-error-only").map(|p| p.label),
            Some(Label::Strict)
        );
        assert!(table.get("catch-binding-error").is_some_and(|p| p.done));
        assert!(table.get("typed-json-slot").is_some_and(|p| !p.done));
        assert!(table.get("throw-error-only").is_some_and(|p| p.site));
        assert!(table.get("unplaced-defect").is_some_and(|p| !p.site));
        assert!(table.get("pins-own").is_some_and(|p| !p.site));
        assert!(table.get("engines").is_some_and(|p| !p.site));
        assert!(
            table
                .get("built-unsited")
                .is_some_and(|p| p.done && !p.site)
        );
        // A table after the hook table's section is not read.
        assert!(table.get("x").is_none());
    }

    #[test]
    fn each_class_has_its_label() {
        for class in ["design", "runtime-gap", "flag", "compiler-gap"] {
            assert_eq!(Label::of_class(class), Some(Label::Excluded), "{class}");
        }
        for class in ["strict", "rule", "unsound"] {
            assert_eq!(Label::of_class(class), Some(Label::Strict), "{class}");
        }
        assert_eq!(Label::of_class("model"), Some(Label::Model));
        assert_eq!(Label::of_class("relax"), Some(Label::Relax));
        assert_eq!(Label::of_class("keep"), None);
    }

    #[test]
    fn a_line_is_read_as_the_check_reads_it_whatever_its_trailing_space() {
        let text = TABLE.replace(
            "| throw-error-only | strict | O-19 | layer | x | Done |",
            "| throw-error-only | strict | O-19 | layer | x | Done |  ",
        );
        let (table, problems) = HookTable::read(&text);
        assert_eq!(problems, Vec::<String>::new());
        assert!(table.get("throw-error-only").is_some_and(|p| p.done));
    }

    #[test]
    fn a_placement_table_of_another_section_is_not_read() {
        let other = "## 12. Elsewhere\n\n| Row | Class | Decision | Placement | Site | Status |\n\
            |---|---|---|---|---|---|\n| zz | model | O-1 | gate | x | Done |\n\n";
        let (table, problems) = HookTable::read(&format!("{other}{TABLE}"));
        assert_eq!(problems, Vec::<String>::new());
        assert!(table.get("zz").is_none());
        assert!(table.get("catch-binding-error").is_some());
    }

    #[test]
    fn a_hook_table_line_of_other_cells_is_a_problem() {
        let text = TABLE.replace("| layer | x | Done |", "| layer | Done |");
        let (table, problems) = HookTable::read(&text);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("malformed"), "{problems:?}");
        assert!(table.get("throw-error-only").is_none());
    }

    #[test]
    fn a_class_no_case_is_labelled_by_is_a_problem() {
        let text = TABLE.replace(
            "| throw-error-only | strict |",
            "| throw-error-only | keep |",
        );
        assert_eq!(HookTable::read(&text).1.len(), 1);
        assert_eq!(HookTable::read("no table").1.len(), 1);
    }

    #[test]
    fn only_a_built_model_or_relax_row_explains() {
        let (table, _) = HookTable::read(TABLE);
        let text = "# comment\n\
            a.ts\tmissing\tTS18046\t3\tcatch-binding-error\n\
            a.ts\tmissing\tTS18046\t4\ttyped-json-slot\n\
            a.ts\textra\tTS2339\t4\tthrow-error-only\n\
            a.ts\textra\tTS2339\t4\tno-such-row\n\
            a.ts\tgone\tTS2339\t4\tcatch-binding-error\n\
            a.ts\textra\tTS2339\tfour\tcatch-binding-error\n\
            a.ts\tmessage\tTS2322\tb.ts:5\tcatch-binding-error\n\
            a.ts\tmissing\tTS2322\t6\tbuilt-unsited\n\
            \n\
            a.ts\textra\tTS2339\t4\n\
            a.ts\textra\tTS2339\t4\tcatch-binding-error\tx\n";
        let (explanations, problems) = read_explained(text, &table);
        assert_eq!(explanations.len(), 2);
        assert_eq!(explanations[0].place, Place::from(3));
        assert_eq!(explanations[1].side, Side::Message);
        assert_eq!(explanations[1].place.to_string(), "b.ts:5");
        assert_eq!(problems.len(), 8, "{problems:?}");
        assert!(problems[5].contains("built-unsited"), "{problems:?}");
        assert!(problems[6].contains("not `case<TAB>"), "{problems:?}");
        assert!(problems[7].contains("not `case<TAB>"), "{problems:?}");
    }

    #[test]
    fn an_explanation_matches_case_side_code_and_line() {
        let explanation = Explanation {
            case: "a.ts".to_string(),
            side: Side::Missing,
            code: "TS18046".to_string(),
            place: Place::from(3),
            row: "catch-binding-error".to_string(),
        };
        let difference = Difference {
            place: Place::from(3),
            side: Side::Missing,
            code: "TS18046".to_string(),
            rule: None,
            text: String::new(),
        };
        assert!(explanation.explains("a.ts", &difference));
        assert!(!explanation.explains("b.ts", &difference));
        let in_a_file = "b.ts:3".parse().unwrap();
        assert!(!explanation.explains(
            "a.ts",
            &Difference {
                place: in_a_file,
                ..difference.clone()
            }
        ));
        assert!(!explanation.explains(
            "a.ts",
            &Difference {
                place: Place::from(4),
                ..difference.clone()
            }
        ));
        assert!(!explanation.explains(
            "a.ts",
            &Difference {
                side: Side::Extra,
                ..difference.clone()
            }
        ));
        assert!(!explanation.explains(
            "a.ts",
            &Difference {
                code: "TS2339".to_string(),
                ..difference
            }
        ));
    }
}
