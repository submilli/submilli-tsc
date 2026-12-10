//! The text renderer (`docs/diagnostics.md`, "Renderers"): rustc style, by
//! upstream's rules (`submilli_front_end::diagnostics`): the severity and
//! code with the message, the message chain indented by its depth,
//! ` --> path:line:column` (1-based, the column in UTF-16 code units), the
//! excerpt with the line before and after the span and carets under it, a
//! `help:` block for each help, a `note:` block with its own excerpt for
//! each related location, and the rule's row.
//!
//! Output is bounded as upstream bounds its own (`RenderLimits`): 64 KiB a
//! diagnostic and 1 MiB a list, each cut with upstream's marker
//! (`[diagnostic output truncated]`). A line longer than
//! [`LINE_WINDOW`] bytes is shown in a window around the span, so each
//! excerpt costs a bounded walk whatever its line's length.

use submilli_front_end::rendering::{RenderLimits, TRUNCATED};
use submilli_front_end::{FileId, Span};
use unicode_width::UnicodeWidthStr;

use super::position::LineMap;
use super::{Diagnostic, Positions, Severity, SourceTable};

/// The most bytes of a source line an excerpt shows.
pub const LINE_WINDOW: usize = 200;

/// The bytes of a long line shown before the span's start.
const LEAD: usize = 60;

/// `diagnostics` rendered, a blank line between two, within upstream's
/// limits of a list.
#[must_use]
pub fn render(diagnostics: &[Diagnostic], sources: &SourceTable<'_>) -> String {
    render_with_limits(
        diagnostics,
        sources,
        RenderLimits::collection().bytes,
        RenderLimits::default().bytes,
    )
}

/// [`render`] within `list_bytes` for the list and `diagnostic_bytes` for
/// each diagnostic.
#[must_use]
pub fn render_with_limits(
    diagnostics: &[Diagnostic],
    sources: &SourceTable<'_>,
    list_bytes: usize,
    diagnostic_bytes: usize,
) -> String {
    let mut positions = Positions::new(sources);
    let mut text = String::new();
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        let separator = if index == 0 { "" } else { "\n" };
        let remaining = list_bytes
            .saturating_sub(text.len())
            .saturating_sub(separator.len())
            .saturating_sub(TRUNCATED.len());
        if remaining == 0 {
            text.push_str(TRUNCATED);
            text.push('\n');
            break;
        }
        let cap = diagnostic_bytes.min(remaining);
        let mut out = Out::new(cap);
        let complete = write_diagnostic(&mut out, diagnostic, &mut positions).is_ok();
        text.push_str(separator);
        text.push_str(&out.text);
        if !complete {
            text.push_str(TRUNCATED);
            text.push('\n');
            if cap < diagnostic_bytes {
                break;
            }
        }
    }
    text
}

/// A bounded output: past its cap it keeps what fits and says it is full.
struct Out {
    text: String,
    cap: usize,
}

/// The output is full.
struct Full;

impl Out {
    fn new(cap: usize) -> Self {
        Self {
            text: String::new(),
            cap,
        }
    }

    fn push(&mut self, piece: &str) -> Result<(), Full> {
        let room = self.cap.saturating_sub(self.text.len());
        if piece.len() <= room {
            self.text.push_str(piece);
            return Ok(());
        }
        let mut end = room;
        while !piece.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        self.text.push_str(piece.get(..end).unwrap_or_default());
        Err(Full)
    }

    /// `count` copies of `c`.
    fn repeat(&mut self, c: char, count: usize) -> Result<(), Full> {
        let room = self.cap.saturating_sub(self.text.len());
        let fits = count.min(room.checked_div(c.len_utf8()).unwrap_or(0));
        self.text.extend(std::iter::repeat_n(c, fits));
        if fits < count { Err(Full) } else { Ok(()) }
    }
}

fn write_diagnostic(
    out: &mut Out,
    diagnostic: &Diagnostic,
    positions: &mut Positions<'_, '_>,
) -> Result<(), Full> {
    let severity = match diagnostic.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    out.push(&format!(
        "{severity}[{}]: {}\n",
        diagnostic.code, diagnostic.message
    ))?;
    for chained in &diagnostic.chain {
        out.repeat(' ', chained.depth.saturating_mul(2))?;
        out.push(&chained.message)?;
        out.push("\n")?;
    }
    let width = gutter_width(diagnostic, positions);
    write_location(out, diagnostic.span, width, positions)?;
    for help in &diagnostic.help {
        out.push(&format!("{:width$} |\nhelp: {}\n", "", help.text()))?;
    }
    for related in &diagnostic.related {
        out.push(&format!("{:width$} |\nnote: {}\n", "", related.message))?;
        write_location(out, related.span, width, positions)?;
    }
    if let Some(row) = diagnostic.rule {
        out.push(&format!(
            "{:width$} |\nrule: `{row}` (docs/divergences.md)\n",
            ""
        ))?;
    }
    Ok(())
}

/// The digits of the largest line number the diagnostic's excerpts show.
fn gutter_width(diagnostic: &Diagnostic, positions: &mut Positions<'_, '_>) -> usize {
    let mut largest = 1usize;
    for span in std::iter::once(diagnostic.span).chain(diagnostic.related.iter().map(|r| r.span)) {
        let Some(map) = positions.map(span.file) else {
            continue;
        };
        let end = usize::try_from(span.end).unwrap_or(usize::MAX);
        let line = map.position(end).line;
        largest = largest.max(line.saturating_add(1).min(map.line_count()));
    }
    largest.to_string().len()
}

/// ` --> path:line:column` and the excerpt of `span`, or ` --> path` for a
/// span of a file the table has no text of.
fn write_location(
    out: &mut Out,
    span: Span,
    width: usize,
    positions: &mut Positions<'_, '_>,
) -> Result<(), Full> {
    let path = positions.table().path(span.file);
    let map = if span.file == FileId::COMPILER {
        None
    } else {
        positions.map(span.file)
    };
    let Some(map) = map else {
        return out.push(&format!("{:width$}--> {path}\n", ""));
    };
    let start = map.boundary(usize::try_from(span.start).unwrap_or(usize::MAX));
    let end = map
        .boundary(usize::try_from(span.end).unwrap_or(usize::MAX))
        .max(start);
    let first = map.position(start);
    let last = map.position(end);
    out.push(&format!(
        "{:width$}--> {path}:{}:{}\n{:width$} |\n",
        "", first.line, first.column, ""
    ))?;
    if let Some(before) = first.line.checked_sub(1).filter(|&line| line >= 1) {
        write_line(out, map, before, width, None)?;
    }
    for line in first.line..=last.line {
        let focus = (line == first.line).then_some(start);
        let shown = write_line(out, map, line, width, focus)?;
        let (line_start, line_end) = map.line_range(line);
        let from = if line == first.line {
            start
        } else {
            line_start
        };
        let to = if line == last.line { end } else { line_end };
        let from = from.max(shown.start).min(shown.end);
        let to = to.max(from).min(shown.end);
        let text = map.text();
        out.push(&format!("{:width$} | ", ""))?;
        // Columns as the line shows them: `…` is one, a tab goes to the
        // next stop (upstream's `display_column`).
        let shown_from = usize::from(shown.cut_before);
        let indent = display_column(text.get(shown.start..from).unwrap_or_default(), shown_from);
        let after = display_column(text.get(from..to).unwrap_or_default(), indent);
        out.repeat(' ', indent)?;
        out.repeat('^', after.saturating_sub(indent).max(1))?;
        out.push("\n")?;
    }
    if last.line < map.line_count() {
        write_line(out, map, last.line.saturating_add(1), width, None)?;
    }
    Ok(())
}

/// The part of a line an excerpt shows.
struct Shown {
    start: usize,
    end: usize,
    /// Whether text of the line before `start` is left out (shown as `…`).
    cut_before: bool,
}

/// Writes the 1-based `line` with its number: whole, or a window of
/// [`LINE_WINDOW`] bytes that shows `focus` (a byte offset of it) after up
/// to [`LEAD`] bytes before it, with `…` where text is left out.
fn write_line(
    out: &mut Out,
    map: &LineMap<'_>,
    line: usize,
    width: usize,
    focus: Option<usize>,
) -> Result<Shown, Full> {
    let (line_start, line_end) = map.line_range(line);
    let shown = if line_end.saturating_sub(line_start) <= LINE_WINDOW {
        Shown {
            start: line_start,
            end: line_end,
            cut_before: false,
        }
    } else {
        let start = match focus {
            Some(focus) if focus.saturating_sub(line_start) > LEAD => {
                map.boundary(focus.saturating_sub(LEAD))
            }
            _ => line_start,
        };
        Shown {
            start,
            end: map.boundary(start.saturating_add(LINE_WINDOW).min(line_end)),
            cut_before: start > line_start,
        }
    };
    out.push(&format!("{line:>width$} | "))?;
    let mut column = 0;
    if shown.cut_before {
        out.push("…")?;
        column = 1;
    }
    // Each tab to the next stop of 4 columns, as upstream's `write_line`.
    for (index, segment) in map
        .text()
        .get(shown.start..shown.end)
        .unwrap_or_default()
        .split('\t')
        .enumerate()
    {
        if index != 0 {
            let spaces = tab_width(column);
            out.repeat(' ', spaces)?;
            column = column.saturating_add(spaces);
        }
        out.push(segment)?;
        column = column.saturating_add(segment.width());
    }
    if shown.end < line_end {
        out.push("…")?;
    }
    out.push("\n")?;
    Ok(shown)
}

/// The columns a tab at `column` advances to the next stop of 4
/// (upstream's `tab_width`).
fn tab_width(column: usize) -> usize {
    4usize.saturating_sub(column.checked_rem(4).unwrap_or(0))
}

/// The column after `text` shown from `column`: each character's display
/// width (`unicode-width`, as upstream measures it), each tab to the next
/// stop.
fn display_column(text: &str, mut column: usize) -> usize {
    for (index, segment) in text.split('\t').enumerate() {
        if index != 0 {
            column = column.saturating_add(tab_width(column));
        }
        column = column.saturating_add(segment.width());
    }
    column
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::diagnostic::tests::{every_help, span};
    use crate::diagnostic::{Chained, Code, Stc};

    fn table(text: &str) -> SourceTable<'_> {
        let mut table = SourceTable::new();
        table.add(FileId(0), "probe.ts", text);
        table
    }

    #[test]
    fn a_diagnostic_with_every_help_renders_as_the_golden() {
        let text = "m.add(\"x\", 1);\nconst m = 1;\n";
        let rendered = render(&[every_help()], &table(text));
        assert_eq!(
            rendered,
            "error[TS2339]: Property 'add' does not exist on type 'Map<string, number>'.\n  Elaborated.\n --> probe.ts:1:3\n  |\n1 | m.add(\"x\", 1);\n  |   ^^^\n2 | const m = 1;\n  |\nhelp: did you mean `set`?\n  |\nhelp: members: get, set (9)\n  |\nhelp: /** Adds an entry. */\nset(key: string, value: number): this\n  |\nhelp: interface Map<K, V> { … }\n  |\nhelp: missing: `a`\nextra: `b`\n`c`: expected `number`, got `string`\n  |\nhelp: call the method that exists: `set`\n  |\nhelp: a `Map` adds an entry with `set`\n  |\nnote: 'm' is declared here.\n --> probe.ts:1:1\n  |\n1 | m.add(\"x\", 1);\n  | ^\n2 | const m = 1;\n"
        );
    }

    #[test]
    fn a_rule_a_span_of_no_file_and_a_warning() {
        let diagnostic =
            Diagnostic::stc(Stc::NotLowered, Span::at(FileId::COMPILER), "cannot").with_note("why");
        let rendered = render(&[diagnostic], &table(""));
        assert_eq!(
            rendered,
            "error[STC0025]: cannot\n --> <compiler>\n  |\nhelp: why\n  |\nrule: `not-lowered` (docs/divergences.md)\n"
        );
        let mut warning = Diagnostic::stc(Stc::SuppressionDirective, span(0, 0), "directive");
        warning.severity = Severity::Warning;
        warning.rule = None;
        assert_eq!(
            render(&[warning], &table("// @ts-ignore\n")),
            "warning[STC0022]: directive\n --> probe.ts:1:1\n  |\n1 | // @ts-ignore\n  | ^\n2 | \n"
        );
    }

    #[test]
    fn a_span_over_lines_columns_in_utf16_and_tabs() {
        let text = "a\n\té😀 = [\n  1,\n];\nz";
        // From inside `😀` (bytes 5 to 9; the span starts at its start) to
        // the `]` (byte 19).
        let diagnostic = Diagnostic {
            code: Code::Ts(1),
            ..Diagnostic::stc(Stc::NotLowered, span(6, 20), "m")
        };
        let diagnostic = Diagnostic {
            rule: None,
            ..diagnostic
        };
        assert_eq!(
            render(&[diagnostic], &table(text)),
            // The tab to the stop at 4, `é` one column, `😀` two (the
            // display width, as upstream measures it).
            "error[TS1]: m\n --> probe.ts:2:3\n  |\n1 | a\n2 |     é😀 = [\n  |      ^^^^^^\n3 |   1,\n  | ^^^^\n4 | ];\n  | ^\n5 | z\n"
        );
    }

    #[test]
    fn two_diagnostics_are_apart_and_a_long_line_shows_a_window() {
        let long = format!("{}x{}", "a".repeat(500), "b".repeat(500));
        let one = Diagnostic {
            rule: None,
            ..Diagnostic::stc(Stc::NotLowered, span(500, 501), "x")
        };
        let rendered = render(&[one.clone(), one], &table(&long));
        let expected_line = format!("1 | …{}x{}…\n", "a".repeat(60), "b".repeat(139));
        let caret_line = format!("  |  {}^\n", " ".repeat(60));
        let one_text =
            format!("error[STC0025]: x\n --> probe.ts:1:501\n  |\n{expected_line}{caret_line}");
        assert_eq!(rendered, format!("{one_text}\n{one_text}"));
        // A span near the line's start: the window from it, cut after.
        let early = Diagnostic {
            rule: None,
            ..Diagnostic::stc(Stc::NotLowered, span(10, 11), "x")
        };
        let rendered = render(&[early], &table(&long));
        assert_eq!(
            rendered,
            format!(
                "error[STC0025]: x\n --> probe.ts:1:11\n  |\n1 | {}…\n  | {}^\n",
                "a".repeat(200),
                " ".repeat(10)
            )
        );
    }

    #[test]
    fn output_past_the_limits_is_cut_with_upstreams_marker() {
        let text = "let a = 1;\n";
        let many: Vec<Diagnostic> = (0..1000)
            .map(|_| Diagnostic::stc(Stc::NotLowered, span(4, 5), "x".repeat(100)))
            .collect();
        let rendered = render_with_limits(&many, &table(text), 2_000, 500);
        assert!(
            rendered.len() <= 2_000 + TRUNCATED.len() + 1,
            "{}",
            rendered.len()
        );
        assert!(rendered.ends_with(&format!("{TRUNCATED}\n")), "{rendered}");
        let one = Diagnostic::stc(Stc::NotLowered, span(4, 5), "é".repeat(1_000));
        let rendered = render_with_limits(&[one], &table(text), 10_000, 101);
        assert!(rendered.starts_with("error[STC0025]: é"));
        assert!(rendered.ends_with(&format!("{TRUNCATED}\n")));
    }

    #[test]
    fn a_diagnostic_cut_by_its_own_limit_is_followed_by_the_next() {
        // Its own limit cuts the first (the list has room): the marker,
        // then the second in full. Cut by the list's limit, the list ends.
        let text = "let a = 1;\n";
        let long = Diagnostic::stc(Stc::NotLowered, span(4, 5), "x".repeat(1_000));
        let short = Diagnostic::stc(Stc::NotLowered, span(4, 5), "short");
        let both = [long, short.clone()];
        let rendered = render_with_limits(&both, &table(text), 100_000, 200);
        let (first, second) = rendered.split_once(&format!("{TRUNCATED}\n")).unwrap();
        assert!(first.starts_with("error[STC0025]: xxx"), "{rendered}");
        assert_eq!(
            second,
            format!(
                "\n{}",
                render_with_limits(&[short], &table(text), 100_000, 200)
            )
        );
        let rendered = render_with_limits(&both, &table(text), 300, 100_000);
        assert!(rendered.ends_with(&format!("{TRUNCATED}\n")), "{rendered}");
        assert!(!rendered.contains("short"), "{rendered}");
    }

    #[test]
    fn a_list_with_no_room_for_the_next_diagnostic_ends_with_the_marker() {
        // The first fills the list but for the separator and the marker:
        // the marker follows it, with no separator.
        let text = "let a = 1;\n";
        let one = Diagnostic::stc(Stc::NotLowered, span(4, 5), "x".repeat(100));
        let alone = render_with_limits(&[one.clone()], &table(text), usize::MAX, usize::MAX);
        let list = alone.len() + 1 + TRUNCATED.len();
        let rendered = render_with_limits(&[one.clone(), one], &table(text), list, 500);
        assert_eq!(rendered, format!("{alone}{TRUNCATED}\n"));
    }

    #[test]
    fn a_deep_chains_indentation_is_cut_by_the_limit() {
        // 100 columns of indentation, 10 of room past the header.
        let mut deep = Diagnostic::stc(Stc::NotLowered, Span::at(FileId::COMPILER), "x");
        deep.chain.push(Chained {
            depth: 50,
            message: "m".to_string(),
        });
        let header = "error[STC0025]: x\n";
        let rendered = render_with_limits(&[deep], &table(""), usize::MAX, header.len() + 10);
        assert_eq!(rendered, format!("{header}{}{TRUNCATED}\n", " ".repeat(10)));
    }

    #[test]
    fn many_diagnostics_on_one_long_line_render_in_bounded_time() {
        // 600 KB on one line and 100,000 diagnostics along it: each excerpt
        // shows a window, and positions are binary searches.
        let text = "y; ".repeat(200_000);
        let many: Vec<Diagnostic> = (0..100_000u32)
            .map(|index| Diagnostic::stc(Stc::NotLowered, span(index * 6, index * 6 + 1), "m"))
            .collect();
        let started = std::time::Instant::now();
        let rendered = render_with_limits(&many, &table(&text), usize::MAX, 64 * 1024);
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        assert_eq!(rendered.matches("error[STC0025]").count(), 100_000);
    }
}
