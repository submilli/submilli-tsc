//! The caller's sources in a program of the API (`front_end`), the
//! projection of the program's diagnostics and ranges onto the contract's
//! [`Diagnostic`] and [`Span`], which the front end and the lowering share,
//! and, re-exported from the core crate (`submilli_tsc_core::literal_text`),
//! the literal text of a source's strings as upstream's lexer writes it,
//! which the front end and module resolution share.
//!
//! The projection (`docs/diagnostics.md`, "Contract projection"; DIA-001
//! extends it): the severity of the category (an error is `Error`, every
//! other category `Warning`); the span in the caller's file id with the
//! pin's byte offsets, or `Span::at(FileId::COMPILER)` for a diagnostic of
//! no source file of the caller's (a global one, or one in the library); the
//! pin's message text; its message chain, flattened in order, as `help`; its
//! related information as `notes`.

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

use std::collections::BTreeMap;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::source::SourceError;
use submilli_front_end::{Diagnostic, FileId, Severity, Span};

use crate::ast::Ast;
use crate::diagnostics::Category;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::Node;
use crate::program::{self, Program};
use submilli_tsc_core::byte_text::text_bytes;
pub use submilli_tsc_core::literal_text::{literal_text, port_text};

/// One source of a compile: the path the program gives it, the caller's
/// file id and its text, with the edits that made the text of the
/// caller's (none but for a `config` module with overrides,
/// `package_config`).
#[derive(Clone, Copy, Debug)]
pub struct SourceModule<'a> {
    pub path: &'a str,
    pub file: FileId,
    pub text: &'a str,
    pub edits: &'a [Edit],
}

/// A region of a source's text that stands for a region of the caller's
/// (`package_config`'s substitution of a `config` module): byte ranges,
/// in order and apart from one another. An offset in the region is the
/// caller's region's start plus as far as it is into it, up to the
/// caller's region's end; an offset after it is moved by the difference
/// of their lengths; so every span of the text is one of the caller's
/// text, which the caller reads it in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The region in the source's text.
    pub text: (usize, usize),
    /// The region of the caller's text it stands for.
    pub caller: (usize, usize),
}

/// The caller's offset of the offset `at` of a text made by `edits` (see
/// [`Edit`]).
pub(crate) fn before_edits(edits: &[Edit], at: usize) -> usize {
    let after = edits.partition_point(|edit| edit.text.0 <= at);
    let Some(edit) = after.checked_sub(1).and_then(|index| edits.get(index)) else {
        return at;
    };
    if at < edit.text.1 {
        let into = at.saturating_sub(edit.text.0);
        edit.caller.0.saturating_add(into).min(edit.caller.1)
    } else {
        edit.caller.1.saturating_add(at.saturating_sub(edit.text.1))
    }
}

/// `text` in the port form (`byte_text::UNIT_MARKER`) as a string: the Go
/// bytes it stands for, with each byte sequence that is not UTF-8 (a lone
/// surrogate) as U+FFFD.
pub fn text_of(text: &str) -> String {
    String::from_utf8_lossy(&text_bytes(text)).into_owned()
}

/// The caller's sources in a loaded program: their files, file ids and texts.
pub struct Files<'p> {
    ast: &'p Ast,
    /// The caller's sources, in the caller's order.
    sources: Vec<Source<'p>>,
    /// The index in `sources` of each source's file.
    by_root: BTreeMap<Node, usize>,
    /// The index in `sources` of the first source of each file id.
    by_file: BTreeMap<FileId, usize>,
}

/// One of the caller's sources in a program.
struct Source<'t> {
    /// Its file (the SourceFile node).
    root: Node,
    /// The caller's file id.
    file: FileId,
    /// The edits that made the source's text of the caller's.
    edits: Vec<Edit>,
    /// The program's offset of each U+FDD0 of the caller's text, which the
    /// program's text writes twice (`byte_text::UNIT_MARKER`), in order.
    units: Vec<usize>,
    /// The caller's text, which the contract's spans index: none for a
    /// source made of the caller's by edits, whose text is not the
    /// caller's (a message quoting the caller's code leaves it out).
    caller_text: Option<&'t str>,
}

/// The bytes of one U+FDD0 in the caller's text, and in the program's.
const UNIT_BYTES: usize = 3;
const PORT_UNIT_BYTES: usize = 6;

impl<'t> Source<'t> {
    pub fn new(
        root: Node,
        file: FileId,
        port_text: &str,
        caller_text: &'t str,
        edits: &[Edit],
    ) -> Self {
        // In the port form of valid UTF-8 each U+FDD0 is two markers in a row.
        let mut units = Vec::new();
        let mut markers = port_text.match_indices('\u{FDD0}').map(|(at, _)| at);
        while let Some(first) = markers.next() {
            units.push(first);
            markers.next();
        }
        Self {
            root,
            file,
            edits: edits.to_vec(),
            units,
            caller_text: edits.is_empty().then_some(caller_text),
        }
    }

    /// The caller's byte offset of the program's offset `pos`: what
    /// `byte_text::text_byte_offset` gives, by a binary search over the units
    /// instead of a scan of the text. An offset inside a unit gives the
    /// unit's offset plus as many of its 3 bytes as it is into it; a negative
    /// offset is kept.
    fn byte_offset(&self, pos: i32) -> i32 {
        let Ok(at) = usize::try_from(pos) else {
            return pos;
        };
        let before = self
            .units
            .partition_point(|&start| start.saturating_add(PORT_UNIT_BYTES) <= at);
        let shift = before.saturating_mul(PORT_UNIT_BYTES - UNIT_BYTES);
        let offset = match self.units.get(before) {
            Some(&start) if start < at => start
                .saturating_sub(shift)
                .saturating_add(at.saturating_sub(start).min(UNIT_BYTES)),
            _ => at.saturating_sub(shift),
        };
        i32::try_from(before_edits(&self.edits, offset)).unwrap_or(i32::MAX)
    }
}

impl<'p> Files<'p> {
    /// The files of `modules` in `program`, found by their paths, in the
    /// order of `modules`.
    ///
    /// # Errors
    ///
    /// An internal failure at `stage` when the program has no file of a
    /// module: nothing of it would be checked or lowered.
    pub fn of(
        program: &'p Program,
        modules: &[SourceModule<'p>],
        stage: CompilerStage,
    ) -> Result<Self, CompilerFailure> {
        let ast = program.ast();
        let by_name: BTreeMap<&str, Node> = program::source_files(program)
            .into_iter()
            .map(|root| (FileLike::Source(root).file_name(ast), root))
            .collect();
        let mut sources = Vec::with_capacity(modules.len());
        for module in modules {
            let Some(&root) = by_name.get(module.path) else {
                return Err(CompilerFailure::Internal {
                    stage,
                    span: Some(Span::at(module.file)),
                    message: "the program has no file of a module of the compile".to_string(),
                });
            };
            sources.push(Source::new(
                root,
                module.file,
                &FileLike::Source(root).text(ast),
                module.text,
                module.edits,
            ));
        }
        let by_root = sources
            .iter()
            .enumerate()
            .map(|(index, source)| (source.root, index))
            .collect();
        let mut by_file = BTreeMap::new();
        for (index, source) in sources.iter().enumerate() {
            by_file.entry(source.file).or_insert(index);
        }
        Ok(Self {
            ast,
            sources,
            by_root,
            by_file,
        })
    }

    /// The program's syntax trees.
    pub fn ast(&self) -> &'p Ast {
        self.ast
    }

    /// The caller's files, in the caller's order.
    pub fn roots(&self) -> impl Iterator<Item = Node> + '_ {
        self.sources.iter().map(|source| source.root)
    }

    /// The one source of a parse.
    pub fn only(&self) -> Result<Node, CompilerFailure> {
        match self.sources.as_slice() {
            [source] => Ok(source.root),
            _ => Err(CompilerFailure::Internal {
                stage: CompilerStage::Parse,
                span: None,
                message: format!(
                    "front_end::parse: the program has {} files of the script, not one",
                    self.sources.len()
                ),
            }),
        }
    }

    /// The caller's id of the file `root`, if it is one of the caller's.
    pub fn file_of(&self, root: Node) -> Option<FileId> {
        let index = self.by_root.get(&root)?;
        Some(self.sources.get(*index)?.file)
    }

    /// The caller's text of the file `file`, if it is one of the caller's
    /// and its source is that text (no edits made it).
    pub fn caller_text(&self, file: FileId) -> Option<&'p str> {
        let index = self.by_file.get(&file)?;
        self.sources.get(*index)?.caller_text
    }

    /// Whether `file` is one of the caller's files.
    pub fn is_source(&self, file: Node) -> bool {
        self.by_root.contains_key(&file)
    }

    /// The contract's span of the range `pos..end` of `file`, or
    /// `Span::at(FileId::COMPILER)` when `file` is none of the caller's.
    ///
    /// # Errors
    ///
    /// An internal failure for a range that does not fit the file's text.
    pub fn span(&self, file: Node, pos: i32, end: i32) -> Result<Span, CompilerFailure> {
        let Some(source) = self
            .by_root
            .get(&file)
            .and_then(|&index| self.sources.get(index))
        else {
            return Ok(Span::at(FileId::COMPILER));
        };
        let bad = || {
            SourceError::InvalidSpan {
                span: Span::at(source.file),
                reason: "a diagnostic's range is outside its file",
            }
            .into_compiler_failure(CompilerStage::Infer)
        };
        let start = u32::try_from(source.byte_offset(pos)).map_err(|_| bad())?;
        let end = u32::try_from(source.byte_offset(end)).map_err(|_| bad())?;
        Span::new(source.file, start, end)
            .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))
    }

    /// Each of `diagnostics` projected (see the module documentation).
    pub fn project_all(
        &self,
        diagnostics: &[crate::prelude::Diagnostic],
    ) -> Result<Vec<Diagnostic>, CompilerFailure> {
        diagnostics
            .iter()
            .map(|diagnostic| self.project(diagnostic))
            .collect()
    }

    fn project(
        &self,
        diagnostic: &crate::prelude::Diagnostic,
    ) -> Result<Diagnostic, CompilerFailure> {
        let severity = match diagnostic.category() {
            Category::Error => Severity::Error,
            Category::Warning | Category::Suggestion | Category::Message => Severity::Warning,
        };
        let notes = diagnostic
            .related_information()
            .iter()
            .map(|related| {
                Ok((
                    self.located_span(related)?,
                    text_of(&related.formatted_text_or_fail(self.ast)),
                ))
            })
            .collect::<Result<_, CompilerFailure>>()?;
        Ok(Diagnostic {
            severity,
            span: self.located_span(diagnostic)?,
            message: text_of(&diagnostic.formatted_text_or_fail(self.ast)),
            help: self.flattened_chain(diagnostic),
            notes,
        })
    }

    fn located_span(
        &self,
        diagnostic: &crate::prelude::Diagnostic,
    ) -> Result<Span, CompilerFailure> {
        let loc = diagnostic.loc();
        self.span(diagnostic.file, loc.pos(), loc.end())
    }

    /// The texts of `diagnostic`'s message chain, in order (pre-order, as the
    /// pin's flattened message prints them).
    fn flattened_chain(&self, diagnostic: &crate::prelude::Diagnostic) -> Vec<String> {
        let mut texts = Vec::new();
        // An explicit stack: a chain can be as deep as the relation that made it.
        let mut stack: Vec<&crate::prelude::Diagnostic> =
            diagnostic.message_chain().iter().rev().collect();
        while let Some(entry) = stack.pop() {
            texts.push(text_of(&entry.formatted_text_or_fail(self.ast)));
            stack.extend(entry.message_chain().iter().rev());
        }
        texts
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use submilli_tsc_core::byte_text::{port_form_from_utf8, text_byte_offset};

    #[test]
    fn an_offset_of_an_edited_text_is_the_callers() {
        // The caller's `a = 100; b;` made `a = 7  ; b = 12345;`: a
        // literal over a longer one, padded, and one inserted after `b`.
        let edits = [
            Edit {
                text: (4, 7),
                caller: (4, 7),
            },
            Edit {
                text: (10, 18),
                caller: (10, 10),
            },
        ];
        let caller: Vec<usize> = (0..=19).map(|at| before_edits(&edits, at)).collect();
        assert_eq!(
            caller,
            [
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 10, 10, 10, 10, 10, 10, 10, 10, 11
            ]
        );
        // A literal longer than its place: its offsets stop at the place's
        // end, and what follows moves back by the difference.
        let longer = [Edit {
            text: (2, 8),
            caller: (2, 4),
        }];
        let caller: Vec<usize> = (0..=10).map(|at| before_edits(&longer, at)).collect();
        assert_eq!(caller, [0, 1, 2, 3, 4, 4, 4, 4, 4, 5, 6]);
        // No edit: the offset itself.
        assert_eq!(before_edits(&[], 7), 7);
    }

    #[test]
    fn the_offset_table_gives_what_the_scan_gives() {
        for text in [
            "",
            "abc",
            "\u{FDD0}",
            "a\u{FDD0}b\u{FDD0}\u{FDD0}c",
            "\u{FDD0}é\u{FDD0}\nline\u{FDD0}",
        ] {
            let port = port_form_from_utf8(text.to_string());
            let source = Source::new(Node::default(), FileId(0), &port, "", &[]);
            let end = i32::try_from(port.len()).unwrap();
            for pos in -2..=end + 3 {
                assert_eq!(
                    source.byte_offset(pos),
                    text_byte_offset(&port, pos),
                    "{text:?} at {pos}"
                );
            }
        }
    }
}
