//! Structured diagnostics (DIA-001, `docs/diagnostics.md`, "Model"): every
//! diagnostic of a program (the pin's, the Submilli rules', the
//! lowering's, a program's failure) as one [`Diagnostic`] with its code,
//! severity, primary span, the pin's message and chain unchanged, its
//! related locations, its typed help and the `docs/divergences.md` row of
//! a Submilli rule.
//!
//! What it owns: the model, the STC catalog (`catalog`), positions
//! (`position`), the renderers (`text`, rustc style; `json`, versioned) and
//! the projection onto the contract's `Diagnostic`
//! ([`Diagnostic::project`]), which adds no field (CD-002). What it does
//! not: the pin's `.errors.txt` form, which the pin's own writer prints
//! from the pin's diagnostics (`frontend::diagnosticwriter`), and which
//! help never reaches; and the facts of a hint, which the site that
//! reports a diagnostic captures (principle 7): a renderer reads the
//! model and the sources' texts, never the checker.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

pub mod catalog;
pub mod json;
pub mod pin;
pub mod position;
pub mod text;

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

pub use catalog::Stc;
pub use submilli_front_end::Severity;
use submilli_front_end::{FileId, Span};

use crate::quoting::code;

/// A diagnostic's code: the pin's (`TS2339`) or Submilli's (`STC0025`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Code {
    Ts(i32),
    Stc(Stc),
}

impl Code {
    /// The pin's number of a `TS` code.
    #[must_use]
    pub const fn ts(self) -> Option<i32> {
        match self {
            Code::Ts(number) => Some(number),
            Code::Stc(_) => None,
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Code::Ts(number) => write!(f, "TS{number}"),
            Code::Stc(code) => code.fmt(f),
        }
    }
}

/// One diagnostic (`docs/diagnostics.md`, "Model").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub severity: Severity,
    /// The primary span: the caller's file and byte offsets of its text,
    /// or `Span::at(FileId::COMPILER)` for a diagnostic of no file of the
    /// caller's.
    pub span: Span,
    /// The pin's message text for a `TS` code.
    pub message: String,
    /// The pin's message chain, in pre-order, each entry with its depth
    /// (1 for the message's own elaborations).
    pub chain: Vec<Chained>,
    pub related: Vec<Related>,
    pub help: Vec<Help>,
    /// The `docs/divergences.md` row of a Submilli rule.
    pub rule: Option<&'static str>,
}

/// An entry of a message chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chained {
    pub depth: usize,
    pub message: String,
}

/// A related location: the pin's related information, or a Submilli
/// rule's note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Related {
    pub span: Span,
    pub message: String,
}

/// A typed hint (`docs/diagnostics.md`, "Model" and "Hint catalog").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Help {
    /// The best near miss.
    DidYouMean { name: String },
    /// What exists instead, ranked and capped: `items` of `total`.
    Candidates {
        kind: CandidateKind,
        items: Vec<String>,
        total: usize,
    },
    /// The callee as declared, with its documentation's summary.
    Signature { text: String, doc: Option<String> },
    /// The receiver's type, lifted, and where it is declared.
    Declaration { text: String, span: Option<Span> },
    /// The field-level difference of two object types.
    FieldDiff {
        missing: Vec<String>,
        extra: Vec<String>,
        mismatched: Vec<Mismatch>,
    },
    /// A mechanical edit: `span` replaced by `replacement`.
    Rewrite {
        span: Span,
        replacement: String,
        label: String,
    },
    /// One sentence: a choice, a repair in words, or a runtime fact.
    Note { text: String },
}

/// What a [`Help::Candidates`] lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateKind {
    Members,
    Names,
    Exports,
    Packages,
    /// The modules of a package (DIA-006).
    Modules,
    Overloads,
}

impl CandidateKind {
    /// The kind's name in JSON and in a help's text.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CandidateKind::Members => "members",
            CandidateKind::Names => "names",
            CandidateKind::Exports => "exports",
            CandidateKind::Packages => "packages",
            CandidateKind::Modules => "modules",
            CandidateKind::Overloads => "overloads",
        }
    }
}

/// A field whose types differ: the expected and the actual type's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub name: String,
    pub expected: String,
    pub actual: String,
}

impl Help {
    /// The help's kind, as JSON names it.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Help::DidYouMean { .. } => "did_you_mean",
            Help::Candidates { .. } => "candidates",
            Help::Signature { .. } => "signature",
            Help::Declaration { .. } => "declaration",
            Help::FieldDiff { .. } => "field_diff",
            Help::Rewrite { .. } => "rewrite",
            Help::Note { .. } => "note",
        }
    }

    /// The help as one string: a `help` line of the contract's projection
    /// and of the text renderer. A signature, a declaration and a field
    /// difference may take several lines.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Help::DidYouMean { name } => format!("did you mean {}?", code(name)),
            // The total when the items are fewer (the list is capped).
            Help::Candidates { kind, items, total } if *total > items.len() => {
                format!("{}: {} ({total})", kind.name(), items.join(", "))
            }
            Help::Candidates { kind, items, .. } => {
                format!("{}: {}", kind.name(), items.join(", "))
            }
            Help::Signature { text, doc } => match doc {
                Some(doc) => format!("/** {doc} */\n{text}"),
                None => text.clone(),
            },
            Help::Declaration { text, .. } => text.clone(),
            Help::FieldDiff {
                missing,
                extra,
                mismatched,
            } => {
                let quoted =
                    |names: &[String]| names.iter().map(code).collect::<Vec<_>>().join(", ");
                let mut lines = Vec::new();
                if !missing.is_empty() {
                    lines.push(format!("missing: {}", quoted(missing)));
                }
                if !extra.is_empty() {
                    lines.push(format!("extra: {}", quoted(extra)));
                }
                for Mismatch {
                    name,
                    expected,
                    actual,
                } in mismatched
                {
                    lines.push(format!(
                        "{}: expected {}, got {}",
                        code(name),
                        code(expected),
                        code(actual)
                    ));
                }
                lines.join("\n")
            }
            Help::Rewrite {
                replacement, label, ..
            } => {
                // A replacement that ends its line (an import) is shown
                // without the line's end.
                if replacement.is_empty() {
                    format!("{label}: remove it")
                } else {
                    format!("{label}: {}", code(replacement.trim_end()))
                }
            }
            Help::Note { text } => text.clone(),
        }
    }
}

impl Diagnostic {
    /// An error of the Submilli rule `code` at `span`, naming the code's row
    /// when it has one only.
    #[must_use]
    pub fn stc(code: Stc, span: Span, message: impl Into<String>) -> Self {
        Self {
            code: Code::Stc(code),
            severity: Severity::Error,
            span,
            message: message.into(),
            chain: Vec::new(),
            related: Vec::new(),
            help: Vec::new(),
            rule: code.row(),
        }
    }

    /// The diagnostic with `help` after its helps.
    #[must_use]
    pub fn with_help(mut self, help: Help) -> Self {
        self.help.push(help);
        self
    }

    /// The diagnostic with a [`Help::Note`] of `text` after its helps.
    #[must_use]
    pub fn with_note(self, text: impl Into<String>) -> Self {
        self.with_help(Help::Note { text: text.into() })
    }

    /// The diagnostic with each of `texts` as a [`Help::Note`].
    #[must_use]
    pub fn with_notes(self, texts: impl IntoIterator<Item = String>) -> Self {
        texts.into_iter().fold(self, Self::with_note)
    }

    /// The diagnostic with a related location after its others.
    #[must_use]
    pub fn with_related(mut self, span: Span, message: impl Into<String>) -> Self {
        self.related.push(Related {
            span,
            message: message.into(),
        });
        self
    }

    /// The diagnostic of the Submilli rule's row `row` (of a code of
    /// several rows).
    #[must_use]
    pub fn with_rule(mut self, row: &'static str) -> Self {
        self.rule = Some(row);
        self
    }

    /// Whether the diagnostic is an error.
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// The projection onto the contract's `Diagnostic` (`docs/diagnostics.md`,
    /// "Contract projection"; CD-002): the severity, the span and the
    /// message as they are; the chain's messages, then each help as one
    /// string ([`Help::text`]), as `help`, in order; each related location
    /// as a note. The code, the rule and a rewrite's span are left out: the
    /// contract has no field of them.
    #[must_use]
    pub fn project(&self) -> submilli_front_end::Diagnostic {
        submilli_front_end::Diagnostic {
            severity: self.severity,
            span: self.span,
            message: self.message.clone(),
            help: self
                .chain
                .iter()
                .map(|chained| chained.message.clone())
                .chain(self.help.iter().map(Help::text))
                .collect(),
            notes: self
                .related
                .iter()
                .map(|related| (related.span, related.message.clone()))
                .collect(),
        }
    }
}

/// Each of `diagnostics` projected ([`Diagnostic::project`]).
#[must_use]
pub fn project_all(diagnostics: &[Diagnostic]) -> Vec<submilli_front_end::Diagnostic> {
    diagnostics.iter().map(Diagnostic::project).collect()
}

/// Whether one of `diagnostics` is an error.
#[must_use]
pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(Diagnostic::is_error)
}

/// The files a renderer reads: for each file id, the path it shows and the
/// text the spans index. A span of a file the table lacks is shown by its
/// reserved path or its id, without an excerpt.
#[derive(Clone, Debug, Default)]
pub struct SourceTable<'t> {
    files: BTreeMap<FileId, (String, &'t str)>,
}

impl<'t> SourceTable<'t> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds (or replaces) `file`, shown as `path`, of the text `text`.
    pub fn add(&mut self, file: FileId, path: impl Into<String>, text: &'t str) {
        self.files.insert(file, (path.into(), text));
    }

    /// The path and text of `file`.
    #[must_use]
    pub fn get(&self, file: FileId) -> Option<(&str, &'t str)> {
        self.files
            .get(&file)
            .map(|(path, text)| (path.as_str(), *text))
    }

    /// The path a renderer shows for `file`: its own, a reserved file's
    /// (`<compiler>`), or `<file N>`.
    #[must_use]
    pub fn path(&self, file: FileId) -> String {
        if let Some((path, _)) = self.files.get(&file) {
            return path.clone();
        }
        match file.reserved_path() {
            Some(path) => path.to_string(),
            None => {
                let mut path = String::new();
                let _ = write!(path, "<file {}>", file.0);
                path
            }
        }
    }
}

/// The line maps of a table's files, built once each as a renderer first
/// asks for a position in them.
pub(crate) struct Positions<'s, 't> {
    table: &'s SourceTable<'t>,
    maps: BTreeMap<FileId, position::LineMap<'t>>,
}

impl<'s, 't> Positions<'s, 't> {
    pub(crate) fn new(table: &'s SourceTable<'t>) -> Self {
        Self {
            table,
            maps: BTreeMap::new(),
        }
    }

    /// The line map of `file`, when the table has its text.
    pub(crate) fn map(&mut self, file: FileId) -> Option<&position::LineMap<'t>> {
        let (_, text) = self.table.get(file)?;
        Some(
            self.maps
                .entry(file)
                .or_insert_with(|| position::LineMap::new(text)),
        )
    }

    /// The start and end positions of `span`, when the table has its file.
    pub(crate) fn of(&mut self, span: Span) -> Option<(position::Position, position::Position)> {
        let map = self.map(span.file)?;
        let start = usize::try_from(span.start).ok()?;
        let end = usize::try_from(span.end).ok()?;
        Some((map.position(start), map.position(end)))
    }

    pub(crate) fn table(&self) -> &'s SourceTable<'t> {
        self.table
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod programs;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn span(start: u32, end: u32) -> Span {
        Span::new(FileId(0), start, end).unwrap()
    }

    /// One diagnostic with every kind of help.
    pub(crate) fn every_help() -> Diagnostic {
        Diagnostic {
            code: Code::Ts(2339),
            severity: Severity::Error,
            span: span(2, 5),
            message: "Property 'add' does not exist on type 'Map<string, number>'.".to_string(),
            chain: vec![Chained {
                depth: 1,
                message: "Elaborated.".to_string(),
            }],
            related: vec![Related {
                span: span(0, 1),
                message: "'m' is declared here.".to_string(),
            }],
            help: vec![
                Help::DidYouMean {
                    name: "set".to_string(),
                },
                Help::Candidates {
                    kind: CandidateKind::Members,
                    items: vec!["get".to_string(), "set".to_string()],
                    total: 9,
                },
                Help::Signature {
                    text: "set(key: string, value: number): this".to_string(),
                    doc: Some("Adds an entry.".to_string()),
                },
                Help::Declaration {
                    text: "interface Map<K, V> { … }".to_string(),
                    span: None,
                },
                Help::FieldDiff {
                    missing: vec!["a".to_string()],
                    extra: vec!["b".to_string()],
                    mismatched: vec![Mismatch {
                        name: "c".to_string(),
                        expected: "number".to_string(),
                        actual: "string".to_string(),
                    }],
                },
                Help::Rewrite {
                    span: span(2, 5),
                    replacement: "set".to_string(),
                    label: "call the method that exists".to_string(),
                },
                Help::Note {
                    text: "a `Map` adds an entry with `set`".to_string(),
                },
            ],
            rule: None,
        }
    }

    #[test]
    fn candidates_name_their_total_only_when_the_list_is_capped() {
        let candidates = |total| Help::Candidates {
            kind: CandidateKind::Members,
            items: vec!["get".to_string(), "set".to_string()],
            total,
        };
        assert_eq!(candidates(9).text(), "members: get, set (9)");
        assert_eq!(candidates(2).text(), "members: get, set");
    }

    #[test]
    fn the_projection_keeps_the_chain_then_every_help_line_in_order() {
        let projected = every_help().project();
        assert_eq!(
            projected.help,
            [
                "Elaborated.",
                "did you mean `set`?",
                "members: get, set (9)",
                "/** Adds an entry. */\nset(key: string, value: number): this",
                "interface Map<K, V> { … }",
                "missing: `a`\nextra: `b`\n`c`: expected `number`, got `string`",
                "call the method that exists: `set`",
                "a `Map` adds an entry with `set`",
            ]
        );
        assert_eq!(
            projected.notes,
            [(span(0, 1), "'m' is declared here.".to_string())]
        );
        assert_eq!(projected.message, every_help().message);
        assert_eq!(projected.span, span(2, 5));
        assert_eq!(projected.severity, Severity::Error);
    }

    #[test]
    fn a_rule_names_its_codes_one_row() {
        let not_lowered = Diagnostic::stc(Stc::NotLowered, span(0, 1), "m");
        assert_eq!(not_lowered.rule, Some("not-lowered"));
        assert_eq!(not_lowered.code.to_string(), "STC0025");
        let class_form = Diagnostic::stc(Stc::ClassForm, span(0, 1), "m");
        assert_eq!(class_form.rule, None);
        assert_eq!(
            class_form.with_rule("this-spread").rule,
            Some("this-spread")
        );
        assert_eq!(Code::Ts(2322).to_string(), "TS2322");
        assert_eq!(Code::Ts(2322).ts(), Some(2322));
        assert_eq!(Code::Stc(Stc::Var).ts(), None);
    }

    #[test]
    fn a_rewrite_of_nothing_says_remove() {
        let removal = Help::Rewrite {
            span: span(0, 3),
            replacement: String::new(),
            label: "drop the `var`".to_string(),
        };
        assert_eq!(removal.text(), "drop the `var`: remove it");
        let candidates = Help::Signature {
            text: "f(): void".to_string(),
            doc: None,
        };
        assert_eq!(candidates.text(), "f(): void");
    }

    #[test]
    fn a_file_the_table_lacks_is_shown_by_its_reserved_path_or_id() {
        let mut table = SourceTable::new();
        table.add(FileId(0), "a.ts", "x");
        assert_eq!(table.path(FileId(0)), "a.ts");
        assert_eq!(table.path(FileId::COMPILER), "<compiler>");
        assert_eq!(table.path(FileId(7)), "<file 7>");
    }
}
