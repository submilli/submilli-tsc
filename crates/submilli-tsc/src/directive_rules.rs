//! Row `suppression-directives` (the operator's O-10): in `submilli` mode a
//! suppression directive suppresses nothing, and each is a warning, a rule
//! of the layer after the check (D-231; PRF-002, D-873).
//!
//! The program keeps every error a directive covers (the intervention in
//! `get_diagnostics_with_preceding_directives`, and a `// @ts-nocheck`'s
//! file is checked, `can_include_bind_and_check_diagnostics`). This rule
//! adds, over the caller's sources:
//!
//! - **STC0022**, a warning at each `// @ts-ignore` and
//!   `// @ts-expect-error` the scanner records and at a `// @ts-nocheck`
//!   pragma, with the repair of removing it.
//! - **The row named on each error a directive no longer hides**: a pin
//!   diagnostic of a source on a line a directive covers, by the pin's own
//!   criterion (the line after the directive, past blank and comment lines,
//!   `getDiagnosticsWithPrecedingDirectives`), or anywhere in a file of
//!   `// @ts-nocheck`, names the row (`Diagnostic::rule`, as the hook table
//!   has a `strict` intervention's TS-coded diagnostics do) and has the
//!   directive as a related location. An unused `@ts-expect-error` is the
//!   pin's TS2578 in both modes, but in a file of `// @ts-nocheck`, which
//!   the pin does not check: there it names the row too.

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
use submilli_front_end::compiler_error::CompilerFailure;

use submilli_front_end::{FileId, Severity, Span};

use crate::ast::Ast;
use crate::diagnostic::{Code, Diagnostic, Stc};
use crate::flags::CommentDirectiveKind;
use crate::prelude::Node;
use crate::sources::Files;

/// The row the rule reports.
const ROW: &str = "suppression-directives";

/// The repair of a directive.
const REPAIR: &str = "remove the directive: Submilli reports every error TypeScript reports, and a suppression directive hides none of them";

/// The pin's code of an unused `@ts-expect-error` directive.
const UNUSED_EXPECT_ERROR: i32 = 2578;

/// The related note of an error a directive no longer hides.
const NOT_HIDDEN: &str = "this suppression directive does not hide the error in Submilli";

/// A directive of a source: its span, its name, and what of the caller's
/// text it would hide the errors of at the pin.
struct Directive {
    at: Span,
    name: &'static str,
    covers: Covers,
}

/// What a directive's suppression reaches at the pin.
#[derive(Clone, Copy)]
enum Covers {
    /// The positions from `start` of its file, to `end` or, with none, to
    /// the file's end (the lines it covers).
    Lines { start: u32, end: Option<u32> },
    /// Nothing: a directive whose line another directive of the line
    /// covers from, or on the file's last line.
    Nothing,
    /// Its whole file (`// @ts-nocheck`).
    File,
}

/// Adds the rule's warnings to `reported`, and names the row, with the
/// directive as a related location, on each of `reported`'s pin
/// diagnostics a directive would hide at the pin.
///
/// # Errors
///
/// An internal failure when a directive's range is outside its file.
pub(crate) fn check(
    ast: &Ast,
    files: &Files<'_>,
    reported: &mut Vec<Diagnostic>,
) -> Result<(), CompilerFailure> {
    let mut directives = Vec::new();
    for root in files.roots() {
        directives_of(ast, files, root, &mut directives)?;
    }
    if directives.is_empty() {
        return Ok(());
    }
    // The files of a `// @ts-nocheck`, and the ranges of lines the others
    // cover, sorted: no two ranges of a file meet, so a position is in the
    // one that starts last at or before it, if in any.
    let mut whole: BTreeMap<FileId, Span> = BTreeMap::new();
    let mut ranges: Vec<(FileId, u32, Option<u32>, Span)> = Vec::new();
    for directive in &directives {
        match directive.covers {
            Covers::File => {
                whole.entry(directive.at.file).or_insert(directive.at);
            }
            Covers::Lines { start, end } => {
                ranges.push((directive.at.file, start, end, directive.at));
            }
            Covers::Nothing => {}
        }
    }
    ranges.sort_unstable_by_key(|&(file, start, _, _)| (file, start));
    let hiding = |span: Span| -> Option<Span> {
        if let Some(&at) = whole.get(&span.file) {
            return Some(at);
        }
        let after =
            ranges.partition_point(|&(file, start, _, _)| (file, start) <= (span.file, span.start));
        let &(file, _, end, at) = ranges.get(after.checked_sub(1)?)?;
        (file == span.file && end.is_none_or(|end| span.start < end)).then_some(at)
    };
    for diagnostic in reported.iter_mut() {
        let Code::Ts(code) = diagnostic.code else {
            continue;
        };
        // The pin's TS2578, an unused `@ts-expect-error`, is added after
        // its filter, so no comment directive hides it; but the pin checks
        // no file of a `// @ts-nocheck`, and reports none there.
        let at = if code == UNUSED_EXPECT_ERROR {
            whole.get(&diagnostic.span.file).copied()
        } else {
            hiding(diagnostic.span)
        };
        let Some(at) = at else {
            continue;
        };
        diagnostic.rule = Some(ROW);
        diagnostic.related.push(crate::diagnostic::Related {
            span: at,
            message: NOT_HIDDEN.to_string(),
        });
    }
    directives.sort_by_key(|directive| (directive.at.file, directive.at.start, directive.at.end));
    for directive in directives {
        let mut warning = Diagnostic::stc(
            Stc::SuppressionDirective,
            directive.at,
            format!(
                "Diagnostic suppression directive '{}' has no effect; fix the reported errors",
                directive.name
            ),
        )
        .with_note(REPAIR);
        warning.severity = Severity::Warning;
        reported.push(warning);
    }
    Ok(())
}

/// The directives of the source `root`, added to `found`: its
/// `// @ts-nocheck` pragma and its comment directives, each with the lines
/// it covers, by the pin's criterion. One pass over the lines.
fn directives_of(
    ast: &Ast,
    files: &Files<'_>,
    root: Node,
    found: &mut Vec<Directive>,
) -> Result<(), CompilerFailure> {
    let info = crate::ast::source_file_info(ast, root);
    if let Some(pragma) = info.check_js_directive.filter(|pragma| !pragma.enabled) {
        found.push(Directive {
            at: files.span(root, pragma.range.pos(), pragma.range.end())?,
            name: "@ts-nocheck",
            covers: Covers::File,
        });
    }
    if info.comment_directives.is_empty() {
        return Ok(());
    }
    let line_starts = crate::scanner_util::get_ecma_line_starts(ast, root);
    let text = crate::ast::source_file_text(ast, root);
    // Each directive with its line, by line and in position order (the
    // scanner's) within one: a stable sort.
    let mut lines: Vec<(i32, _)> = info
        .comment_directives
        .iter()
        .map(|directive| {
            (
                crate::scanner_util::compute_line_of_position(&line_starts, directive.loc.pos()),
                directive,
            )
        })
        .collect();
    lines.sort_by_key(|&(line, _)| line);
    let line_start = |line: i32| -> Option<i32> {
        usize::try_from(line)
            .ok()
            .and_then(|line| line_starts.get(line))
            .copied()
    };
    // The pin walks back from the line before a diagnostic's: the
    // directive's line hides it, a blank or comment line lets the walk go
    // on, any other line stops it. So a directive at line `d` covers the
    // lines after it up to and with the first that is neither, or the
    // next directive's line, whose own covering starts there.
    let mut next = lines.iter().peekable();
    while let Some(&(line, directive)) = next.next() {
        let at = files.span(root, directive.loc.pos(), directive.loc.end())?;
        let next_directive = next.peek().map(|&&(line, _)| line);
        // Two directives of one line: the line's later one covers what
        // either would.
        if next_directive == Some(line) {
            found.push(Directive {
                at,
                name: name(directive.kind),
                covers: Covers::Nothing,
            });
            continue;
        }
        let mut last = line.saturating_add(1);
        while next_directive.is_none_or(|next| last < next)
            && line_start(last).is_some_and(|start| {
                usize::try_from(start).is_ok_and(|start| is_comment_or_blank_line(&text, start))
            })
        {
            last = last.saturating_add(1);
        }
        // The positions from the next line's start to the start of the
        // line after the last one covered (to the file's end past it).
        let Some(start) = line_start(line.saturating_add(1)) else {
            // A directive on the last line covers no line.
            found.push(Directive {
                at,
                name: name(directive.kind),
                covers: Covers::Nothing,
            });
            continue;
        };
        let end = match line_start(last.saturating_add(1)) {
            Some(end) => Some(files.span(root, end, end)?.start),
            None => None,
        };
        found.push(Directive {
            at,
            name: name(directive.kind),
            covers: Covers::Lines {
                start: files.span(root, start, start)?.start,
                end,
            },
        });
    }
    Ok(())
}

/// The name of a directive of `kind`.
fn name(kind: CommentDirectiveKind) -> &'static str {
    if kind == CommentDirectiveKind::EXPECT_ERROR {
        "@ts-expect-error"
    } else {
        "@ts-ignore"
    }
}

/// Whether the line at `pos` of `text` is blank or a line comment (the
/// pin's `isCommentOrBlankLine`).
fn is_comment_or_blank_line(text: &str, pos: usize) -> bool {
    let Some(rest) = text.as_bytes().get(pos..) else {
        return false;
    };
    let blanks = rest
        .iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count();
    let rest = rest.get(blanks..).unwrap_or_default();
    rest.is_empty() || matches!(rest.first(), Some(b'\r' | b'\n')) || rest.starts_with(b"//")
}
