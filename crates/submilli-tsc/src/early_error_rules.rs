//! Rows `early-error-rest-pattern` (the operator's O-183) and
//! `early-error-constructor-accessor` (O-184): JavaScript's early errors
//! that `tsc` accepts in these forms, rules of the layer after the check
//! (D-231; PRF-013, D-863), which only add their errors in `submilli` mode,
//! each with the row's repair. The lowering lowers both forms as
//! TypeScript means them (D-371, D-380): there is no refusal to cover.
//!
//! - **`early-error-rest-pattern`** (STC0060): an object rest of an
//!   assignment pattern (an object literal the pin's `isAssignmentTarget`
//!   finds the target of an assignment, of a `for … in` or of a
//!   `for … of`) whose target is an object or an array literal (through
//!   parentheses, as JavaScript's grammar parses it): `({ ...{ g } } = o)`.
//!   JavaScript requires an assignable reference after the `...`. The
//!   error is at the target; the pin's TS2501 at the same target, where
//!   the pattern's contextual type reaches it, is the error alone.
//! - **`early-error-constructor-accessor`** (STC0061): an accessor of a
//!   class, not `static`, named `constructor` by a string literal
//!   (`get "constructor"()`). JavaScript's "Class constructor may not be an
//!   accessor" holds for the name's value; the pin reports TS1341 for an
//!   identifier name only. The error is at the name. A `static` accessor
//!   so named is JavaScript's own (only `prototype` is a static early
//!   error), and a computed name (`get ["constructor"]()`) names no
//!   constructor.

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

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Node, SyntaxKind};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The error of an object rest whose target is a pattern.
const REST_PATTERN: &str = "An object rest whose target is a pattern is a syntax error in JavaScript and is excluded from this language profile.";

/// The repair of an object rest whose target is a pattern.
const REST_PATTERN_REPAIR: &str = "assign the rest to a variable and take that apart";

/// The error of a class accessor named `constructor` by a string.
const CONSTRUCTOR_ACCESSOR: &str = "A class accessor named 'constructor' is a syntax error in JavaScript and is excluded from this language profile.";

/// The repair of a class accessor named `constructor` by a string.
const CONSTRUCTOR_ACCESSOR_REPAIR: &str = "name the accessor otherwise";

/// A finding of the rules.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Finding {
    RestPattern,
    ConstructorAccessor,
}

impl Finding {
    const fn code(self) -> Stc {
        match self {
            Finding::RestPattern => Stc::RestPatternTarget,
            Finding::ConstructorAccessor => Stc::ConstructorAccessor,
        }
    }

    const fn message(self) -> &'static str {
        match self {
            Finding::RestPattern => REST_PATTERN,
            Finding::ConstructorAccessor => CONSTRUCTOR_ACCESSOR,
        }
    }

    const fn repair(self) -> &'static str {
        match self {
            Finding::RestPattern => REST_PATTERN_REPAIR,
            Finding::ConstructorAccessor => CONSTRUCTOR_ACCESSOR_REPAIR,
        }
    }
}

/// The errors of the two rows over the caller's sources, in the caller's
/// order and by position in each; none where the pin reports an error
/// (`pin_errors`) within the finding's node.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    ast: &Ast,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        let mut patterns = Patterns::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some((at, finding)) = finding(ast, &mut patterns, node) else {
                continue;
            };
            let start = get_token_pos_of_node(ast, at, root, false);
            let span = files.span(root, start, at.end(ast))?;
            if pin_errors.any_within(span) {
                continue;
            }
            found.push((start, at.end(ast), finding));
        }
        found.sort_unstable();
        for (start, end, finding) in found {
            diagnostics.push(
                Diagnostic::stc(
                    finding.code(),
                    files.span(root, start, end)?,
                    finding.message(),
                )
                .with_note(finding.repair()),
            );
        }
    }
    Ok(diagnostics)
}

/// The finding at `node`, if any, and the node its error is at.
fn finding(ast: &Ast, patterns: &mut Patterns, node: Node) -> Option<(Node, Finding)> {
    match node.kind(ast) {
        SyntaxKind::SpreadAssignment => {
            // (Through parentheses, as JavaScript's grammar reads a target:
            // of an array literal in them, the pin reports TS2701, which
            // the rule leaves.)
            let target = crate::ast::skip_parentheses(ast, node.expression(ast));
            let is_literal = matches!(
                target.kind(ast),
                SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
            );
            (is_literal && patterns.is_assignment_pattern(ast, node.parent(ast)))
                .then_some((node.expression(ast), Finding::RestPattern))
        }
        SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
            let name = node.name(ast);
            (name.kind(ast) == SyntaxKind::StringLiteral
                && name.text(ast) == "constructor"
                && crate::ast::is_class_like(ast, node.parent(ast))
                && !crate::ast::has_static_modifier(ast, node))
            .then_some((name, Finding::ConstructorAccessor))
        }
        _ => None,
    }
}

/// Whether each object or array literal asked about is an assignment
/// pattern, memoized along the chains of literals nested in one another.
#[derive(Default)]
pub(crate) struct Patterns {
    known: FxHashMap<Node, bool>,
}

impl Patterns {
    /// Whether the object literal `literal` is an assignment target: the
    /// pin's `is_assignment_target`, asked once for each chain of literals
    /// nested in one another (through the parents its walk climbs alike:
    /// parentheses, spreads, `!`, array literals and property values), so
    /// the rests of a deep pattern cost no climb each.
    pub(crate) fn is_assignment_pattern(&mut self, ast: &Ast, literal: Node) -> bool {
        let mut chain = Vec::new();
        let mut node = literal;
        let answer = loop {
            if let Some(&known) = self.known.get(&node) {
                break known;
            }
            if matches!(
                node.kind(ast),
                SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
            ) {
                chain.push(node);
            }
            let parent = node.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::NonNullExpression => node = parent,
                SyntaxKind::SpreadAssignment => node = parent.parent(ast),
                // (The pin's `isAssignmentTarget` climbs a property's value,
                // never its name, which no literal is: the condition is its.)
                SyntaxKind::PropertyAssignment if parent.name(ast) != node => {
                    node = parent.parent(ast);
                }
                _ => break crate::ast::is_assignment_target(ast, node),
            }
        };
        for literal in chain {
            self.known.insert(literal, answer);
        }
        answer
    }
}
