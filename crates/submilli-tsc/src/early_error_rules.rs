//! Rows `early-error-rest-pattern` (the operator's O-183),
//! `early-error-constructor-accessor` (O-184) and `catch-block-function`
//! (O-591): JavaScript's early errors that `tsc` accepts in these forms,
//! rules of the layer after the check (D-231; PRF-013, D-863; PRF-158),
//! which only add their errors in `submilli` mode, each with the row's
//! repair. The lowering lowers each form as TypeScript means it (D-371,
//! D-380): there is no refusal to cover.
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
//! - **`catch-block-function`** (STC0371): a function declared in a catch
//!   clause's own block by the name of the clause's variable, or of one its
//!   pattern binds (`catch (e) { function e() {} }`). JavaScript lets no
//!   declaration of the block take the name; the pin reports a `let` or a
//!   `const` only (TS2492). The error is at the function's name. A function
//!   in a block of that block, which has its own names, is JavaScript's; an
//!   overload with no body declares nothing.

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

use rustc_hash::{FxHashMap, FxHashSet};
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

/// The error of a function named as the variable of its catch clause.
const CATCH_BLOCK_FUNCTION: &str = "A function declared in a catch block by the name of the clause's variable is a syntax error in JavaScript and is excluded from this language profile.";

/// The repair of a function named as the variable of its catch clause.
const CATCH_BLOCK_FUNCTION_REPAIR: &str = "rename the function or the clause's variable, or leave the variable out (`catch { … }`), which the block cannot read beside the function";

/// A finding of the rules.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Finding {
    RestPattern,
    ConstructorAccessor,
    CatchBlockFunction,
}

impl Finding {
    const fn code(self) -> Stc {
        match self {
            Finding::RestPattern => Stc::RestPatternTarget,
            Finding::ConstructorAccessor => Stc::ConstructorAccessor,
            Finding::CatchBlockFunction => Stc::CatchBlockFunction,
        }
    }

    const fn message(self) -> &'static str {
        match self {
            Finding::RestPattern => REST_PATTERN,
            Finding::ConstructorAccessor => CONSTRUCTOR_ACCESSOR,
            Finding::CatchBlockFunction => CATCH_BLOCK_FUNCTION,
        }
    }

    const fn repair(self) -> &'static str {
        match self {
            Finding::RestPattern => REST_PATTERN_REPAIR,
            Finding::ConstructorAccessor => CONSTRUCTOR_ACCESSOR_REPAIR,
            Finding::CatchBlockFunction => CATCH_BLOCK_FUNCTION_REPAIR,
        }
    }
}

/// The errors of the three rows over the caller's sources, in the caller's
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
            let one = finding(ast, &mut patterns, node);
            let functions = catch_block_functions(ast, node)
                .into_iter()
                .map(|name| (name, Finding::CatchBlockFunction));
            for (at, finding) in one.into_iter().chain(functions) {
                let start = get_token_pos_of_node(ast, at, root, false);
                let span = files.span(root, start, at.end(ast))?;
                if pin_errors.any_within(span) {
                    continue;
                }
                found.push((start, at.end(ast), finding));
            }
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

/// The names of the functions that `node`, a catch clause, declares in its
/// block by a name its variable binds.
fn catch_block_functions(ast: &Ast, node: Node) -> Vec<Node> {
    if node.kind(ast) != SyntaxKind::CatchClause || node.variable_declaration(ast).is_nil() {
        return Vec::new();
    }
    let functions: Vec<Node> = node
        .block(ast)
        .statements(ast)
        .iter()
        .filter(|statement| {
            statement.kind(ast) == SyntaxKind::FunctionDeclaration
                && statement.body(ast).is_some()
                && statement.name(ast).is_some()
        })
        .map(|function| function.name(ast))
        .collect();
    if functions.is_empty() {
        return functions;
    }
    let mut bound = FxHashSet::default();
    // An explicit stack: a pattern nests as deep as the parser allows.
    let mut targets = vec![node.variable_declaration(ast).name(ast)];
    while let Some(target) = targets.pop() {
        match target.kind(ast) {
            SyntaxKind::Identifier => {
                bound.insert(target.text(ast).to_owned());
            }
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                // (An element left out binds nothing.)
                targets.extend(
                    target
                        .elements(ast)
                        .iter()
                        .map(|element| element.name(ast))
                        .filter(|name| name.is_some()),
                );
            }
            _ => {}
        }
    }
    functions
        .into_iter()
        .filter(|name| bound.contains(name.text(ast)))
        .collect()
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
