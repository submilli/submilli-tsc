//! The caller's sources in a program of the API (`front_end`), the
//! projection of the program's diagnostics and ranges onto the contract's
//! structured [`Diagnostic`] and the contract's [`Span`], which the front end
//! and the lowering share,
//! and, re-exported from the core crate (`submilli_tsc_core::literal_text`),
//! the literal text of a source's strings as upstream's lexer writes it,
//! which the front end and module resolution share.
//!
//! The pin's diagnostics as structured ones (`diagnostic`, DIA-001): the
//! code `TS<n>`; the severity of the category (an error is `Error`, every
//! other category `Warning`); the span in the caller's file id with byte
//! offsets of the caller's text, or `Span::at(FileId::COMPILER)` for a
//! diagnostic of no source file of the caller's (a global one, or one in
//! the library); the pin's message text; its message chain in pre-order,
//! each entry with its depth; its related information as related
//! locations. The contract's projection of them is the model's
//! (`Diagnostic::project`).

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
use submilli_front_end::{FileId, Severity, Span};

use crate::diagnostic::{Chained, Code, Diagnostic, Related};

use crate::ast::Ast;
use crate::diagnostics::Category;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::Node;
use crate::program::{self, Program};
use submilli_tsc_core::byte_text::{UNIT_MARKER, text_bytes, unit_at};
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

/// `text` in the port form as a string whose byte offsets are the Go
/// bytes', for a renderer that shows a file at the program's spans: each
/// byte that is not of a UTF-8 sequence is one `?`, where [`text_of`]'s
/// U+FFFD takes three. A line and a UTF-16 column count it as one unit, as
/// the pin counts Go's `RuneError` of one byte.
pub fn text_at_byte_offsets(text: &str) -> String {
    let bytes = text_bytes(text);
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        out.extend(std::iter::repeat_n('?', chunk.invalid().len()));
    }
    out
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
    /// Each unit of the program's text (`byte_text::UNIT_MARKER`) wider
    /// than its Go bytes, in order: a U+FDD0, which the port form writes
    /// twice, or a byte that is not UTF-8 (a file the command line reads).
    units: Vec<Unit>,
    /// The caller's text, which the contract's spans index: none for a
    /// source made of the caller's by edits, whose text is not the
    /// caller's (a message quoting the caller's code leaves it out).
    caller_text: Option<&'t str>,
}

/// A unit of the program's text: its offset there, its bytes there, its
/// Go bytes (fewer), and the port bytes more than the Go bytes of the units
/// before it and itself.
#[derive(Clone, Copy, Debug)]
struct Unit {
    start: usize,
    end: usize,
    go_bytes: usize,
    shift_after: usize,
}

impl<'t> Source<'t> {
    pub fn new(
        root: Node,
        file: FileId,
        port_text: &str,
        caller_text: &'t str,
        edits: &[Edit],
    ) -> Self {
        // A unit starts at a marker; one marker alone is a real U+FDD0 of
        // its own bytes, which shifts nothing.
        let mut units = Vec::new();
        let mut shift = 0usize;
        let mut next = 0usize;
        for (at, _) in port_text.match_indices(UNIT_MARKER) {
            if at < next {
                continue;
            }
            let (unit, size) = unit_at(port_text, at);
            next = at.saturating_add(size);
            let go_bytes = unit.byte_len();
            if size > go_bytes {
                shift = shift.saturating_add(size.saturating_sub(go_bytes));
                units.push(Unit {
                    start: at,
                    end: next,
                    go_bytes,
                    shift_after: shift,
                });
            }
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
    /// unit's offset plus as many of its Go bytes as it is into it; a
    /// negative offset is kept.
    fn byte_offset(&self, pos: i32) -> i32 {
        let Ok(at) = usize::try_from(pos) else {
            return pos;
        };
        let before = self.units.partition_point(|unit| unit.end <= at);
        let shift = before
            .checked_sub(1)
            .and_then(|last| self.units.get(last))
            .map_or(0, |unit| unit.shift_after);
        let offset = match self.units.get(before) {
            Some(unit) if unit.start < at => unit
                .start
                .saturating_sub(shift)
                .saturating_add(at.saturating_sub(unit.start).min(unit.go_bytes)),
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

    /// Each of `diagnostics` as a structured one (see the module
    /// documentation).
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
        let related = diagnostic
            .related_information()
            .iter()
            .map(|related| {
                Ok(Related {
                    span: self.located_span(related)?,
                    message: text_of(&related.formatted_text_or_fail(self.ast)),
                })
            })
            .collect::<Result<_, CompilerFailure>>()?;
        Ok(Diagnostic {
            code: Code::Ts(diagnostic.code()),
            severity,
            span: self.located_span(diagnostic)?,
            message: text_of(&diagnostic.formatted_text_or_fail(self.ast)),
            chain: self.flattened_chain(diagnostic),
            related,
            help: Vec::new(),
            // A relation hook's strict check names its row (D-906).
            rule: diagnostic.submilli_rule,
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
    /// pin's flattened message prints them), each with its depth.
    fn flattened_chain(&self, diagnostic: &crate::prelude::Diagnostic) -> Vec<Chained> {
        let mut texts = Vec::new();
        // An explicit stack: a chain can be as deep as the relation that made it.
        let mut stack: Vec<(usize, &crate::prelude::Diagnostic)> = diagnostic
            .message_chain()
            .iter()
            .rev()
            .map(|entry| (1, entry))
            .collect();
        while let Some((depth, entry)) = stack.pop() {
            texts.push(Chained {
                depth,
                message: text_of(&entry.formatted_text_or_fail(self.ast)),
            });
            let below = depth.saturating_add(1);
            stack.extend(entry.message_chain().iter().rev().map(|next| (below, next)));
        }
        texts
    }
}

/// The byte range, within `trivia` (whitespace and comments, then
/// anything), of the last documentation comment before the first
/// character that is no trivia: `/**` not followed by `/`, to its `*/`
/// (the lowering's doc comments, and the hints' doc summaries).
pub(crate) fn last_doc_comment(trivia: &str) -> Option<(usize, usize)> {
    let mut last = None;
    let mut at = 0;
    loop {
        let rest = trivia.get(at..)?;
        // The pin's whitespace, which holds the byte-order mark.
        let skipped = rest.trim_start_matches(crate::scanner_util::is_white_space_like);
        at = trivia.len().saturating_sub(skipped.len());
        if let Some(after) = skipped.strip_prefix("//") {
            let line = after
                .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                .unwrap_or(after.len());
            at = at.saturating_add(2).saturating_add(line);
        } else if let Some(after) = skipped.strip_prefix("/*") {
            // Unterminated, it would be the file's last trivia, before no
            // token.
            let close = after.find("*/")?;
            let end = at.saturating_add(2).saturating_add(close).saturating_add(2);
            if after.starts_with('*') && !after.starts_with("*/") {
                last = Some((at, end));
            }
            at = end;
        } else {
            return last;
        }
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
        // Units of a file that is not UTF-8 (the command line's): bytes
        // that are not UTF-8, WTF-8 surrogates, a cut sequence, stray
        // continuation bytes, mixed with U+FDD0.
        for bytes in [
            b"\xff".to_vec(),
            b"a\xff\xfeb".to_vec(),
            b"\xed\xa0\x80x".to_vec(),
            b"\xed\xbf\xbf\xed\xa0\x80".to_vec(),
            b"\xf0\x9f\x98".to_vec(),
            "\u{FDD0}"
                .bytes()
                .chain(*b"\xff\n\xef\xb7\x90\x80")
                .collect(),
            b"\x80\x80a\xbf".to_vec(),
        ] {
            let port = submilli_tsc_core::byte_text::port_form_from_bytes(bytes.clone());
            let source = Source::new(Node::default(), FileId(0), &port, "", &[]);
            let end = i32::try_from(port.len()).unwrap();
            for pos in -2..=end + 3 {
                assert_eq!(
                    source.byte_offset(pos),
                    text_byte_offset(&port, pos),
                    "{bytes:?} at {pos}"
                );
            }
        }
    }
}
