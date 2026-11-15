//! The errors reported before the lowering (INT-026, D-235): the
//! checker's, and those of the checks that run beside it (`unavailable`,
//! `modules`, `bindings`), by span. A program with an error is lowered
//! too: its tree comes back with every diagnostic, unfit to compile. What
//! an error is at, or what the checker typed with its error type, is a
//! placeholder of the tree (`null` typed `Type::Error`, upstream's own
//! form), and a construct the lowering would refuse for its facts while
//! an error lies inside it is covered by that error: it reports nothing
//! of its own (one root, no cascade). A construct refused for its syntax
//! alone is reported beside the errors, never instead of them.
//!
//! An expression the checker typed with its error type (a read of a name
//! whose declaration names an unresolved type, an operation on an
//! unresolved name) covers what holds it too: its root is an error
//! reported elsewhere.
//!
//! What it does not own: deciding what a construct is (the walk's), and
//! the errors themselves (the checks', reported as they are).

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Diagnostic, Severity, Span};

use crate::ast::Ast;
use crate::prelude::{Checker, Node};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use rustc_hash::FxHashMap;

/// The first token's start of each node start asked for: the nodes of a
/// left spine (a chain of operators, members or calls) share their start,
/// and each would rescan the trivia before it.
#[derive(Default)]
pub(crate) struct TokenStarts(FxHashMap<i32, i32>);

impl TokenStarts {
    /// The start of `node`'s first token in the file `root`.
    pub(crate) fn of(&mut self, ast: &Ast, node: Node, root: Node) -> i32 {
        // A missing node (of no width, the parser's recovery) starts at its
        // position, not at the token after it that a node of its position
        // starts at: it is not memoized.
        if node.end(ast) <= node.pos(ast) {
            return get_token_pos_of_node(ast, node, root, false);
        }
        *self
            .0
            .entry(node.pos(ast))
            .or_insert_with(|| get_token_pos_of_node(ast, node, root, false))
    }
}

/// The spans of the errors reported before the lowering, sorted, each by
/// its file, start and end. An error of no extent (one placed at a file's
/// start, `Span::at`) is at no node and covers none.
#[derive(Debug, Default)]
pub(crate) struct Covering {
    errors: Vec<(u32, u32, u32)>,
    /// The spans of the expressions the checker typed with its error
    /// type, sorted.
    recovered: Vec<(u32, u32, u32)>,
    /// Whether any error was reported, located or not: a tree with a
    /// placeholder is only made then.
    reported: bool,
}

impl Covering {
    /// The errors among `diagnostics`.
    pub(crate) fn new(diagnostics: &[Diagnostic]) -> Self {
        let errors: Vec<&Diagnostic> = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect();
        let mut spans: Vec<(u32, u32, u32)> = errors
            .iter()
            .filter(|diagnostic| diagnostic.span.end > diagnostic.span.start)
            .map(|diagnostic| {
                let span = diagnostic.span;
                (span.file.0, span.start, span.end)
            })
            .collect();
        spans.sort_unstable();
        spans.dedup();
        Covering {
            errors: spans,
            recovered: Vec::new(),
            reported: !errors.is_empty(),
        }
    }

    /// Adds the expressions of the script `root` that the checker typed
    /// with its error type, found by one walk of its syntax, in a program
    /// with an error (in one without, there are none to add).
    ///
    /// # Errors
    ///
    /// An internal failure for a node whose range does not fit its file.
    pub(crate) fn add_recovered(
        &mut self,
        checker: &Checker<'_>,
        files: &Files<'_>,
        root: Node,
    ) -> Result<(), CompilerFailure> {
        if !self.reported {
            return Ok(());
        }
        let ast = files.ast();
        let mut starts = TokenStarts::default();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let error_typed = checker
                .typed_facts()
                .expression(node)
                .is_some_and(|facts| checker.is_error_type(facts.ty));
            if error_typed {
                let start = starts.of(ast, node, root);
                let span = files.span(root, start, node.end(ast))?;
                self.recovered.push((span.file.0, span.start, span.end));
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        self.recovered.sort_unstable();
        self.recovered.dedup();
        Ok(())
    }

    /// Whether an error was reported before the lowering.
    pub(crate) fn has_errors(&self) -> bool {
        self.reported
    }

    /// Whether an error is reported at exactly `span`.
    pub(crate) fn is_at(&self, span: Span) -> bool {
        self.errors
            .binary_search(&(span.file.0, span.start, span.end))
            .is_ok()
    }

    /// Whether an error, or an expression the checker typed with its
    /// error type, lies within `span`.
    pub(crate) fn is_within(&self, span: Span) -> bool {
        first_within(&self.errors, span, None).is_some()
            || first_within(&self.recovered, span, None).is_some()
    }

    /// Whether an error starts where `span` starts and lies within it:
    /// one the pin reports at a statement's first token
    /// (`grammarErrorOnFirstToken`) or at the whole statement.
    pub(crate) fn starts_at_within(&self, span: Span) -> bool {
        let file = span.file.0;
        let from = self
            .errors
            .partition_point(|error| *error < (file, span.start, 0));
        self.errors
            .get(from..)
            .into_iter()
            .flatten()
            .take_while(|(error_file, start, _)| *error_file == file && *start == span.start)
            .any(|(_, _, end)| *end <= span.end)
    }

    /// [`is_within`](Self::is_within), but for what lies within one of
    /// `holes`: spans inside `span` sorted by start that do not overlap (a
    /// call's arguments, an operator's operands), whose errors inside are
    /// their own; with `at_holes`, an error at a hole is not left out (at
    /// an operand is what the operator reads).
    pub(crate) fn is_within_outside(&self, span: Span, holes: &[Span], at_holes: bool) -> bool {
        let outside = |(file, start, end): &(u32, u32, u32)| {
            let index = holes.partition_point(|hole| hole.start <= *start);
            !index
                .checked_sub(1)
                .and_then(|before| holes.get(before))
                .is_some_and(|hole| {
                    hole.file.0 == *file
                        && *end <= hole.end
                        && !(at_holes && (hole.start, hole.end) == (*start, *end))
                })
        };
        [&self.errors, &self.recovered].into_iter().any(|sorted| {
            let file = span.file.0;
            let from = sorted.partition_point(|error| *error < (file, span.start, 0));
            sorted
                .get(from..)
                .into_iter()
                .flatten()
                .take_while(|(error_file, start, _)| *error_file == file && *start <= span.end)
                .any(|error| error.2 <= span.end && outside(error))
        })
    }

    /// Whether an error lies within `span` but not within `inner`, a span
    /// inside it.
    pub(crate) fn is_within_but_not(&self, span: Span, inner: Span) -> bool {
        first_within(&self.errors, span, Some(inner)).is_some()
    }
}

/// The first span of `sorted`, by start, that lies within `span` and not
/// within `inner`. The spans that start inside `span` are a range of the
/// sorted list; one that starts there and ends past it is passed over.
fn first_within(
    sorted: &[(u32, u32, u32)],
    span: Span,
    inner: Option<Span>,
) -> Option<(u32, u32, u32)> {
    let file = span.file.0;
    let from = sorted.partition_point(|error| *error < (file, span.start, 0));
    sorted
        .get(from..)?
        .iter()
        .take_while(|(error_file, start, _)| *error_file == file && *start <= span.end)
        .find(|(_, start, end)| {
            *end <= span.end
                && !inner.is_some_and(|inner| {
                    inner.file.0 == file && *start >= inner.start && *end <= inner.end
                })
        })
        .copied()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use submilli_front_end::FileId;

    fn error(file: u32, start: u32, end: u32) -> Diagnostic {
        Diagnostic {
            severity: Severity::Error,
            span: Span::new(FileId(file), start, end).unwrap(),
            message: String::new(),
            help: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn span(file: u32, start: u32, end: u32) -> Span {
        Span::new(FileId(file), start, end).unwrap()
    }

    #[test]
    fn an_error_covers_what_holds_it_and_is_at_its_own_span() {
        let covering = Covering::new(&[error(0, 10, 14), error(0, 30, 31)]);
        assert!(covering.has_errors());
        assert!(covering.is_at(span(0, 10, 14)));
        assert!(!covering.is_at(span(0, 10, 15)));
        assert!(covering.is_within(span(0, 8, 14)));
        assert!(covering.is_within(span(0, 10, 14)));
        assert!(!covering.is_within(span(0, 11, 20)));
        assert!(!covering.is_within(span(0, 15, 29)));
        // Another file's error covers nothing here.
        assert!(!covering.is_within(span(1, 0, 100)));
        // One that starts inside and ends past is passed over for the next.
        assert!(covering.is_within(span(0, 12, 31)));
        assert!(!covering.is_within(span(0, 12, 30)));
    }

    #[test]
    fn an_error_inside_a_hole_is_left_out() {
        let covering = Covering::new(&[error(0, 20, 22), error(0, 40, 41)]);
        let call = span(0, 10, 50);
        assert!(covering.is_within_outside(call, &[span(0, 18, 25)], false));
        assert!(!covering.is_within_outside(call, &[span(0, 18, 25), span(0, 30, 45)], false));
        assert!(covering.is_within_outside(call, &[span(0, 21, 25), span(0, 30, 45)], false));
        // An error at a hole: an argument's own, but at an operand.
        let at = [span(0, 20, 22), span(0, 30, 45)];
        assert!(!covering.is_within_outside(call, &at, false));
        assert!(covering.is_within_outside(call, &at, true));
        assert!(!covering.is_within_outside(span(0, 10, 30), &[span(0, 18, 25)], false));
    }

    #[test]
    fn an_error_inside_the_inner_span_is_left_out() {
        let covering = Covering::new(&[error(0, 20, 22)]);
        assert!(!covering.is_within_but_not(span(0, 10, 30), span(0, 18, 30)));
        assert!(covering.is_within_but_not(span(0, 10, 30), span(0, 23, 30)));
    }

    #[test]
    fn a_warning_or_an_error_of_no_extent_covers_nothing() {
        let mut warning = error(0, 10, 14);
        warning.severity = Severity::Warning;
        let covering = Covering::new(&[warning]);
        assert!(!covering.has_errors());
        assert!(!covering.is_within(span(0, 0, 100)));
        let covering = Covering::new(&[error(0, 0, 0)]);
        assert!(covering.has_errors());
        assert!(!covering.is_within(span(0, 0, 100)));
    }
}
