//! The caller's sources in a program of the API (`front_end`), the
//! projection of the program's diagnostics and ranges onto the contract's
//! [`Diagnostic`] and [`Span`], which the front end and the lowering share,
//! and the literal text of a source's strings as upstream's lexer writes it
//! (`literal_text`), which the front end and module resolution share.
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

use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::source::SourceError;
use submilli_tsc_contract::{Diagnostic, FileId, Severity, Span};

use crate::ast::Ast;
use crate::diagnostics::Category;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::Node;
use crate::program::{self, Program};
use submilli_tsc_core::byte_text::{decode_js_string_rune_with_byte_len, text_bytes};

/// One source of a compile: the path the program gives it, the caller's
/// file id and its text.
#[derive(Clone, Copy, Debug)]
pub struct SourceModule<'a> {
    pub path: &'a str,
    pub file: FileId,
    pub text: &'a str,
}

/// `text` in the port form (`byte_text::UNIT_MARKER`) as a string: the Go
/// bytes it stands for, with each byte sequence that is not UTF-8 (a lone
/// surrogate) as U+FFFD.
pub fn text_of(text: &str) -> String {
    String::from_utf8_lossy(&text_bytes(text)).into_owned()
}

/// Upstream's escape of a lone surrogate in literal text (its
/// `literal_units`): the marker, then the code point naming the surrogate.
const LITERAL_MARKER: char = '\u{10FFFE}';
/// The code point after [`LITERAL_MARKER`] that names U+D800.
const LITERAL_SURROGATE_BASE: u32 = 0x10_0000;
const SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDFFF;
const HIGH_SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDBFF;
const LOW_SURROGATES: std::ops::RangeInclusive<u32> = 0xDC00..=0xDFFF;

/// The value of a string literal, given in the port form, as upstream's
/// lexer writes literal text: each lone surrogate as [`LITERAL_MARKER`] and
/// the code point naming it, a low half after a lone high half joined into
/// one character, and a genuine [`LITERAL_MARKER`] written twice (upstream's
/// `push_lone_surrogate` and `push_literal_char`). An import specifier is
/// this text, so the facade classifies imports as upstream does.
pub fn literal_text(port: &str) -> String {
    let mut out = String::with_capacity(port.len());
    let mut rest = port;
    while !rest.is_empty() {
        let (rune, size, _) = decode_js_string_rune_with_byte_len(rest);
        let Some(after) = rest.get(size..).filter(|_| size > 0) else {
            break;
        };
        rest = after;
        if SURROGATES.contains(&rune) {
            push_lone_surrogate(&mut out, rune);
        } else {
            push_literal_char(
                &mut out,
                char::from_u32(rune).unwrap_or(char::REPLACEMENT_CHARACTER),
            );
        }
    }
    out
}

/// Upstream's `push_lone_surrogate` for the surrogate `unit`.
fn push_lone_surrogate(out: &mut String, unit: u32) {
    let named = unit
        .checked_sub(0xD800)
        .and_then(|offset| LITERAL_SURROGATE_BASE.checked_add(offset))
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER);
    if LOW_SURROGATES.contains(&unit)
        && let Some(high) = trailing_high_surrogate(out)
        && let Ok(low) = u16::try_from(unit)
        && let Some(Ok(pair)) = char::decode_utf16([high, low]).next()
    {
        // Drop the marker and the name the high half was written as.
        out.pop();
        out.pop();
        push_literal_char(out, pair);
        return;
    }
    out.push(LITERAL_MARKER);
    out.push(named);
}

/// Upstream's `trailing_high_surrogate`: the lone high surrogate that ends
/// `out`, named after an odd run of markers.
fn trailing_high_surrogate(out: &str) -> Option<u16> {
    let mut tail = out.chars().rev();
    let high = tail.next().and_then(named_surrogate)?;
    if !HIGH_SURROGATES.contains(&u32::from(high)) {
        return None;
    }
    let markers = tail.take_while(|c| *c == LITERAL_MARKER).count();
    (markers & 1 == 1).then_some(high)
}

/// Upstream's `push_literal_char`: `c`, with [`LITERAL_MARKER`] escaped.
fn push_literal_char(out: &mut String, c: char) {
    out.push(c);
    if c == LITERAL_MARKER {
        out.push(LITERAL_MARKER);
    }
}

/// Upstream's `named_surrogate`: the surrogate a code point after
/// [`LITERAL_MARKER`] names.
fn named_surrogate(named: char) -> Option<u16> {
    u32::from(named)
        .checked_sub(LITERAL_SURROGATE_BASE)
        .and_then(|offset| offset.checked_add(0xD800))
        .filter(|unit| SURROGATES.contains(unit))
        .and_then(|unit| u16::try_from(unit).ok())
}

/// The caller's sources in a loaded program: their files, file ids and texts.
pub struct Files<'p> {
    ast: &'p Ast,
    /// The caller's sources, in the caller's order.
    sources: Vec<Source>,
    /// The index in `sources` of each source's file.
    by_root: BTreeMap<Node, usize>,
}

/// One of the caller's sources in a program.
struct Source {
    /// Its file (the SourceFile node).
    root: Node,
    /// The caller's file id.
    file: FileId,
    /// The program's offset of each U+FDD0 of the caller's text, which the
    /// program's text writes twice (`byte_text::UNIT_MARKER`), in order.
    units: Vec<usize>,
}

/// The bytes of one U+FDD0 in the caller's text, and in the program's.
const UNIT_BYTES: usize = 3;
const PORT_UNIT_BYTES: usize = 6;

impl Source {
    pub fn new(root: Node, file: FileId, port_text: &str) -> Self {
        // In the port form of valid UTF-8 each U+FDD0 is two markers in a row.
        let mut units = Vec::new();
        let mut markers = port_text.match_indices('\u{FDD0}').map(|(at, _)| at);
        while let Some(first) = markers.next() {
            units.push(first);
            markers.next();
        }
        Self { root, file, units }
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
        i32::try_from(offset).unwrap_or(i32::MAX)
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
        modules: &[SourceModule<'_>],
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
            ));
        }
        let by_root = sources
            .iter()
            .enumerate()
            .map(|(index, source)| (source.root, index))
            .collect();
        Ok(Self {
            ast,
            sources,
            by_root,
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
    fn literal_text_is_upstreams() {
        // Upstream's lexer: `"\uD800x"` is the marker, the name of U+D800
        // and `x`; a genuine marker is doubled; halves join.
        let lone = format!(
            "{}x",
            submilli_tsc_core::byte_text::encode_js_string_rune(0xD800)
        );
        assert_eq!(literal_text(&lone), "\u{10FFFE}\u{100000}x");
        let low = submilli_tsc_core::byte_text::encode_js_string_rune(0xDFFF);
        assert_eq!(literal_text(&low), "\u{10FFFE}\u{1007FF}");
        let halves = format!(
            "{}{}",
            submilli_tsc_core::byte_text::encode_js_string_rune(0xD83D),
            submilli_tsc_core::byte_text::encode_js_string_rune(0xDE00)
        );
        assert_eq!(literal_text(&halves), "\u{1F600}");
        assert_eq!(literal_text("a\u{10FFFE}"), "a\u{10FFFE}\u{10FFFE}");
        assert_eq!(
            literal_text(&port_form_from_utf8("\u{FDD0}".to_string())),
            "\u{FDD0}"
        );
        assert_eq!(literal_text("submilli:fs"), "submilli:fs");
        assert_eq!(literal_text(""), "");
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
            let source = Source::new(Node::default(), FileId(0), &port);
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
