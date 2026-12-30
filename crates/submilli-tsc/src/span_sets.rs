//! Sets of spans asked in logarithmic time (the syntax gate's recovery,
//! D-859; the rules after the check, PRF-013): whether one of a set's spans
//! lies within a span.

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

use submilli_front_end::{FileId, Severity, Span};

use crate::diagnostic::{Code, Diagnostic};

/// Spans sorted by file and start, each with the least end of its file's
/// spans from it on: whether one lies within a span, in logarithmic time.
#[derive(Default)]
pub(crate) struct Inners {
    spans: Vec<Span>,
    least_end: Vec<u32>,
}

impl Inners {
    pub(crate) fn new(mut spans: Vec<Span>) -> Self {
        spans.sort_unstable();
        spans.dedup();
        let mut least_end = vec![0; spans.len()];
        let mut next: Option<(FileId, u32)> = None;
        for (span, slot) in spans.iter().zip(least_end.iter_mut()).rev() {
            let end = match next {
                Some((file, end)) if file == span.file => end.min(span.end),
                _ => span.end,
            };
            *slot = end;
            next = Some((span.file, end));
        }
        Self { spans, least_end }
    }

    /// The spans of the pin's errors among `reported` (of a `TS` code; the
    /// checks after it report `STC` codes): what a rule after the check
    /// leaves to the pin where one lies within its construct.
    pub(crate) fn pin_errors(reported: &[Diagnostic]) -> Self {
        Self::new(
            reported
                .iter()
                .filter(|diagnostic| {
                    diagnostic.severity == Severity::Error && matches!(diagnostic.code, Code::Ts(_))
                })
                .map(|diagnostic| diagnostic.span)
                .collect(),
        )
    }

    /// Whether one of the spans lies within `outer`: of those of its file
    /// that start at or after it, one ends at or before it.
    pub(crate) fn any_within(&self, outer: Span) -> bool {
        let first = self
            .spans
            .partition_point(|span| (span.file, span.start) < (outer.file, outer.start));
        matches!(
            (self.spans.get(first), self.least_end.get(first)),
            (Some(span), Some(&end)) if span.file == outer.file && end <= outer.end
        )
    }

    /// Whether `span` is one of the spans.
    pub(crate) fn contains(&self, span: Span) -> bool {
        self.spans.binary_search(&span).is_ok()
    }
}

/// Spans sorted by file and start, each with the greatest end of its file's
/// spans up to it: whether one has a place in common with a span, in
/// logarithmic time.
#[derive(Default)]
pub(crate) struct Meeting {
    spans: Vec<Span>,
    greatest_end: Vec<u32>,
}

impl Meeting {
    pub(crate) fn new(mut spans: Vec<Span>) -> Self {
        spans.sort_unstable();
        let mut greatest_end = Vec::with_capacity(spans.len());
        let mut last: Option<(FileId, u32)> = None;
        for span in &spans {
            let end = match last {
                Some((file, end)) if file == span.file => end.max(span.end),
                _ => span.end,
            };
            greatest_end.push(end);
            last = Some((span.file, end));
        }
        Self {
            spans,
            greatest_end,
        }
    }

    /// Whether one of the spans has a place in common with `other`: of those
    /// of its file that start before its end, one ends after its start.
    pub(crate) fn any_meets(&self, other: Span) -> bool {
        let after = self
            .spans
            .partition_point(|span| (span.file, span.start) < (other.file, other.end));
        let Some(last) = after.checked_sub(1) else {
            return false;
        };
        matches!(
            (self.spans.get(last), self.greatest_end.get(last)),
            (Some(span), Some(&end)) if span.file == other.file && end > other.start
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Inners, Meeting};
    use crate::diagnostic::{Diagnostic, Stc};
    use submilli_front_end::{FileId, Severity, Span};

    fn span(file: u32, start: u32, end: u32) -> Span {
        Span {
            file: FileId(file),
            start,
            end,
        }
    }

    #[test]
    fn inners_find_a_span_within_only_of_their_file() {
        // A long span starts first; a later short one lies within.
        let inners = Inners::new(vec![span(1, 10, 90), span(1, 40, 41), span(2, 0, 5)]);
        assert!(inners.any_within(span(1, 30, 50)));
        assert!(inners.any_within(span(1, 10, 90)));
        assert!(!inners.any_within(span(1, 30, 40)));
        assert!(!inners.any_within(span(1, 41, 200)));
        // The least end does not carry back from the next file.
        assert!(!inners.any_within(span(1, 50, 100)));
        assert!(inners.any_within(span(2, 0, 5)));
        assert!(!inners.any_within(span(2, 1, 5)));
        assert!(!Inners::default().any_within(span(1, 0, 100)));
        // Exactly one of them.
        assert!(inners.contains(span(1, 40, 41)));
        assert!(!inners.contains(span(1, 40, 42)));
        assert!(!inners.contains(span(2, 40, 41)));
    }

    #[test]
    fn a_span_meets_one_of_its_file_that_it_shares_a_place_with() {
        // A long span starts first; a later short one ends before it.
        let spans = Meeting::new(vec![span(1, 10, 90), span(1, 40, 41), span(2, 5, 9)]);
        assert!(spans.any_meets(span(1, 0, 11)));
        assert!(!spans.any_meets(span(1, 0, 10)));
        assert!(spans.any_meets(span(1, 80, 100)));
        assert!(!spans.any_meets(span(1, 90, 100)));
        assert!(spans.any_meets(span(1, 50, 60)));
        // The greatest end does not carry over to the next file.
        assert!(!spans.any_meets(span(2, 9, 20)));
        assert!(!spans.any_meets(span(2, 0, 5)));
        assert!(spans.any_meets(span(2, 8, 20)));
        assert!(!spans.any_meets(span(3, 0, 100)));
        assert!(!Meeting::default().any_meets(span(1, 0, 100)));
    }

    #[test]
    fn the_pin_errors_are_its_errors_alone() {
        let pin = Diagnostic {
            code: crate::diagnostic::Code::Ts(2322),
            ..Diagnostic::stc(Stc::Delete, span(1, 10, 20), "")
        };
        let warning = Diagnostic {
            code: crate::diagnostic::Code::Ts(6133),
            severity: Severity::Warning,
            ..Diagnostic::stc(Stc::Delete, span(1, 30, 40), "")
        };
        let rule = Diagnostic::stc(Stc::Delete, span(1, 50, 60), "");
        let errors = Inners::pin_errors(&[pin, warning, rule]);
        assert!(errors.any_within(span(1, 0, 100)));
        assert!(!errors.any_within(span(1, 25, 100)));
        assert!(!errors.any_within(span(1, 45, 100)));
    }
}
