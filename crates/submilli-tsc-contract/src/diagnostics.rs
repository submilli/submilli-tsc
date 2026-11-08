use crate::source::{SourceError, Sources};
use crate::{LineIndex, Span};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub span: Span,
    pub message: String,
    /// Unanchored hint blocks rendered after the primary, before notes. Span-anchored secondaries go in `notes`.
    pub help: Vec<String>,
    pub notes: Vec<(Span, String)>,
}

use crate::rendering::{RenderError, RenderLimits, RenderedText, Writer};

/// Borrowed diagnostic fields for callers with a different owned diagnostic model.
pub struct DiagnosticView<'a> {
    pub severity: Severity,
    pub span: Span,
    pub message: &'a str,
    pub help: &'a [String],
    pub notes: &'a [(Span, String)],
}

impl<'a> From<&'a Diagnostic> for DiagnosticView<'a> {
    fn from(value: &'a Diagnostic) -> Self {
        Self {
            severity: value.severity,
            span: value.span,
            message: &value.message,
            help: &value.help,
            notes: &value.notes,
        }
    }
}

pub fn render(diagnostic: &Diagnostic, sources: &Sources) -> String {
    render_checked(diagnostic, sources).map_or_else(
        |error| crate::rendering::failure_text(&diagnostic.message, &error),
        |rendered| rendered.text,
    )
}

pub fn render_checked(
    diagnostic: &Diagnostic,
    sources: &Sources,
) -> Result<RenderedText, RenderError> {
    render_with_limits(diagnostic, sources, RenderLimits::default())
}

pub fn render_with_limits(
    diagnostic: &Diagnostic,
    sources: &Sources,
    limits: RenderLimits,
) -> Result<RenderedText, RenderError> {
    Writer::render(limits, |out| {
        write_diagnostic(out, &diagnostic.into(), sources)
    })
}

pub fn render_collection(
    diagnostics: &[Diagnostic],
    sources: &Sources,
) -> Result<RenderedText, RenderError> {
    render_collection_with_limits(diagnostics, sources, RenderLimits::collection())
}

pub fn render_collection_with_limits(
    diagnostics: &[Diagnostic],
    sources: &Sources,
    limits: RenderLimits,
) -> Result<RenderedText, RenderError> {
    render_views(
        diagnostics.iter().map(|diagnostic| Ok(diagnostic.into())),
        sources,
        limits,
    )
}

pub fn render_views<'a>(
    diagnostics: impl IntoIterator<Item = Result<DiagnosticView<'a>, RenderError>>,
    sources: &Sources,
    limits: RenderLimits,
) -> Result<RenderedText, RenderError> {
    Writer::render(limits, |out| {
        for diagnostic in diagnostics {
            out.step()?;
            let diagnostic = diagnostic?;
            let rendered = Writer::render(out.child_limits(), |child| {
                write_diagnostic(child, &diagnostic, sources)
            })?;
            out.append(rendered)?;
        }
        Ok(())
    })
}

fn write_diagnostic(
    out: &mut Writer,
    diagnostic: &DiagnosticView<'_>,
    sources: &Sources,
) -> Result<(), RenderError> {
    validate_span(sources, diagnostic.span)?;
    let severity = match diagnostic.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    let mut max_line = 1;
    let validation_allowance = out.remaining_steps() / 2;
    let mut validation_truncated = false;
    for (visited, span) in std::iter::once(diagnostic.span)
        .chain(diagnostic.notes.iter().map(|(span, _)| *span))
        .enumerate()
    {
        if visited >= validation_allowance {
            validation_truncated = true;
            break;
        }
        out.step()?;
        validate_span(sources, span)?;
        if let Some(source) = sources.get(span.file) {
            let index = source.line_index();
            let (line, _) = index.line_col(span.end)?;
            max_line = max_line.max(line.saturating_add(1).min(index.line_count()));
        }
    }
    out.format(format_args!("{severity}: {}\n", diagnostic.message))?;
    if validation_truncated {
        return Err(RenderError::Truncated);
    }
    let width = max_line.to_string().len();
    write_context(out, sources, diagnostic.span, width)?;
    for help in diagnostic.help {
        out.format(format_args!("{:width$} |\nhelp: {help}\n", ""))?;
    }
    for (span, message) in diagnostic.notes {
        out.format(format_args!("{:width$} |\nnote: {message}\n", ""))?;
        write_context(out, sources, *span, width)?;
    }
    Ok(())
}

pub(crate) fn validate_span(sources: &Sources, span: Span) -> Result<(), SourceError> {
    Span::new(span.file, span.start, span.end)?;
    if span.file.reserved_path().is_some() {
        return Ok(());
    }
    sources
        .get(span.file)
        .ok_or(SourceError::UnknownFile { file: span.file })?
        .span_text(span)?;
    Ok(())
}

fn write_context(
    out: &mut Writer,
    sources: &Sources,
    span: Span,
    width: usize,
) -> Result<(), RenderError> {
    if let Some(path) = span.file.reserved_path() {
        return out.format(format_args!("{:width$}--> {path}\n", ""));
    }
    let source = sources
        .get(span.file)
        .ok_or(SourceError::UnknownFile { file: span.file })?;
    let index = source.line_index();
    let (line, col) = index.line_col(span.start)?;
    out.format(format_args!(
        "{:width$}--> {}:{line}:{col}\n{:width$} |\n",
        "", source.path, ""
    ))?;
    write_source_block(out, index, span, width)
}

pub(crate) fn write_source_block(
    out: &mut Writer,
    index: &LineIndex,
    span: Span,
    width: usize,
) -> Result<(), RenderError> {
    span.text(index.source(), span.file)?;
    let (start, start_col) = index.line_col(span.start)?;
    let (end, end_col) = index.line_col(span.end)?;
    if start > 1 {
        write_line(out, index, start.saturating_sub(1), width)?;
    }
    for line in start..=end {
        out.step()?;
        let text = index.line_text(line)?;
        write_line(out, index, line, width)?;
        let indent = if line == start {
            display_column(out, text, start_col.saturating_sub(1))?
        } else {
            0
        };
        let last = if line == end {
            end_col.saturating_sub(1)
        } else {
            u32::MAX
        };
        let carets = display_column(out, text, last)?
            .saturating_sub(indent)
            .max(1);
        out.format(format_args!("{:width$} | ", ""))?;
        out.repeat(' ', indent)?;
        out.repeat('^', carets)?;
        out.push("\n")?;
    }
    if end < index.line_count() {
        write_line(out, index, end.saturating_add(1), width)?;
    }
    Ok(())
}

fn write_line(
    out: &mut Writer,
    index: &LineIndex,
    line: u32,
    width: usize,
) -> Result<(), RenderError> {
    use unicode_width::UnicodeWidthStr;
    out.format(format_args!("{line:>width$} | "))?;
    let text = index.line_text(line)?;
    let mut column = 0usize;
    for (i, segment) in text.split('\t').enumerate() {
        out.step()?;
        if i != 0 {
            // `column % 4` is below 4.
            let spaces = 4usize.saturating_sub(column.checked_rem(4).unwrap_or(0));
            out.repeat(' ', spaces)?;
            column = column.checked_add(spaces).ok_or(RenderError::Formatting)?;
        }
        // The byte limit is checked before scanning potentially huge text for width.
        out.push(segment)?;
        column = column
            .checked_add(segment.width())
            .ok_or(RenderError::Formatting)?;
    }
    out.push("\n")
}

fn display_column(out: &mut Writer, line: &str, offset: u32) -> Result<usize, RenderError> {
    use unicode_width::UnicodeWidthStr;
    let mut end = (offset as usize).min(line.len());
    while !line.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    let text = line.get(..end).ok_or(RenderError::Formatting)?;
    let mut column = 0usize;
    for (i, segment) in text.split('\t').enumerate() {
        out.step()?;
        if i != 0 {
            column = column
                .checked_add(4usize.saturating_sub(column.checked_rem(4).unwrap_or(0)))
                .ok_or(RenderError::Formatting)?;
        }
        // A line successfully emitted above is already bounded by the output limit.
        column = column
            .checked_add(segment.width())
            .ok_or(RenderError::Formatting)?;
    }
    Ok(column)
}

/// Individually rendered warnings with a shared collection byte/work allowance.
pub fn render_list(
    diagnostics: &[Diagnostic],
    sources: &Sources,
) -> Result<Vec<String>, RenderError> {
    let mut result = Vec::new();
    let mut remaining = RenderLimits::collection().bytes;
    let mut steps = RenderLimits::collection().steps;
    for diagnostic in diagnostics.iter().take(RenderLimits::collection().steps) {
        if remaining < crate::rendering::TRUNCATED.len().saturating_mul(2) || steps == 0 {
            break;
        }
        let rendered = render_with_limits(
            diagnostic,
            sources,
            RenderLimits {
                bytes: remaining
                    .min(RenderLimits::default().bytes)
                    .saturating_sub(crate::rendering::TRUNCATED.len()),
                steps,
                ..RenderLimits::default()
            },
        )?;
        steps = steps.saturating_sub(rendered.steps());
        remaining = remaining.saturating_sub(rendered.text.len());
        result.try_reserve(1).map_err(|_| RenderError::Allocation)?;
        result.push(rendered.text);
    }
    if result.len() < diagnostics.len() {
        result.try_reserve(1).map_err(|_| RenderError::Allocation)?;
        result.push(crate::rendering::TRUNCATED.into());
    }
    Ok(result)
}
