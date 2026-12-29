//! One fault, one error (DIA-004, D-1420): the errors of `submilli` mode's
//! rows that say again what another one says at its place, dropped once
//! every error is known.
//!
//! - Of a value and the assignment that gives it (`n ?? (s = { p: 1 })`),
//!   both held at the assignment's type, the assignment's error stays
//!   (I-811).
//! - Of a function literal and a default in its own parameters' pattern
//!   (`({ xs = nums }) => …`), whose value makes the function's type, the
//!   default's stays (I-806).
//! - Of a call whose type arguments a generic function's own parameters give
//!   (STC0036) and the place that holds its result at a generic type (row
//!   `shared-type-parameter-assignment`), the place's stays, as its repair is
//!   the call's too (I-819, I-821). Only of a call that gives the value held:
//!   one in a function's body, or for another argument, is another fault.
//!
//! No error of TypeScript's own is one of these: each names a row.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{FileId, Span};

use super::rank::Work;
use super::repairs::{Site, sites_of};
use super::rows::SHARED_TYPE_PARAMETER_ASSIGNMENT;
use crate::ast::{Ast, skip_parentheses};
use crate::diagnostic::{Code, Diagnostic, Stc};
use crate::prelude::{Node, SyntaxKind};
use crate::program::{CheckerPool, Program};
use crate::sources::Files;

/// The work of the search in one program.
const WORK: u64 = 4_000_000;

/// Drops the repeated errors of `diagnostics`.
///
/// # Errors
///
/// An internal failure when a span of a value is outside its file.
pub(crate) fn drop_repeats(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), CompilerFailure> {
    let ast = program.ast();
    // The errors that may repeat one another: of one row, code and message
    // in one file, and the calls beside a shared type parameter's.
    let mut alike: FxHashMap<(FileId, &str, Code, &str), Vec<usize>> = FxHashMap::default();
    let mut shared = Vec::new();
    let mut calls = Vec::new();
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        let Some(rule) = diagnostic.rule else {
            continue;
        };
        if diagnostic.code == Code::Stc(Stc::GenericFunctionValue) {
            calls.push(index);
        } else if matches!(diagnostic.code, Code::Ts(_)) {
            if rule == SHARED_TYPE_PARAMETER_ASSIGNMENT {
                shared.push(index);
            }
            alike
                .entry((
                    diagnostic.span.file,
                    rule,
                    diagnostic.code,
                    diagnostic.message.as_str(),
                ))
                .or_default()
                .push(index);
        }
    }
    let pairs: Vec<Vec<usize>> = alike
        .into_values()
        .filter(|indexes| indexes.len() > 1)
        .collect();
    let asks_calls = !shared.is_empty() && !calls.is_empty();
    if pairs.is_empty() && !asks_calls {
        return Ok(());
    }
    let mut wanted: FxHashMap<FileId, Vec<usize>> = FxHashMap::default();
    let asked = asks_calls.then_some(&shared).into_iter().flatten();
    for &index in pairs.iter().flatten().chain(asked) {
        if let Some(diagnostic) = diagnostics.get(index) {
            wanted.entry(diagnostic.span.file).or_default().push(index);
        }
    }
    let mut work = Work::new(WORK);
    let mut nodes: FxHashMap<usize, Node> = FxHashMap::default();
    for root in files.roots() {
        let Some(file) = files.file_of(root) else {
            continue;
        };
        let Some(indexes) = wanted.get(&file) else {
            continue;
        };
        let site = Site::of_file(root, file, files.caller_text(file).unwrap_or_default());
        let Some(sites) = sites_of(ast, site, diagnostics, indexes, &mut work) else {
            return Ok(());
        };
        nodes.extend(sites.into_iter().map(|(index, site)| (index, site.node)));
    }
    let span_of = |node: Node| -> Result<Span, CompilerFailure> {
        let root = crate::ast::get_source_file_of_node(ast, node);
        let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
        files.span(root, start, node.end(ast))
    };
    let mut repeated = vec![false; diagnostics.len()];
    // The places whose errors repeat one of the same words.
    for indexes in &pairs {
        let mut places: FxHashMap<Span, usize> = FxHashMap::default();
        for &index in indexes {
            if let Some(diagnostic) = diagnostics.get(index) {
                places.insert(diagnostic.span, index);
            }
        }
        for index in indexes {
            let Some(&node) = nodes.get(index) else {
                continue;
            };
            let other = match assigned_value(ast, node) {
                Some(value) => Some(value),
                None => defaulted_in(ast, node),
            };
            if let Some(other) = other
                && let Some(&at) = places.get(&span_of(other)?)
                && at != *index
                && let Some(repeats) = repeated.get_mut(at)
            {
                *repeats = true;
            }
        }
    }
    if asks_calls {
        let checker = pool.checker();
        let mut giving = FxHashSet::default();
        for index in &shared {
            let Some(value) = nodes.get(index).and_then(|&node| held_value(ast, node)) else {
                continue;
            };
            let mut values = vec![value];
            // (`const p = pipe(…); const b: typeof id = p;`.)
            let named = skip_parentheses(ast, value);
            if named.kind(ast) == SyntaxKind::Identifier {
                checker.begin_query();
                let symbol = checker.get_resolved_symbol(named);
                if symbol.is_some() {
                    let declaration = checker.sym(symbol).value_declaration;
                    if declaration.is_some()
                        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                        && declaration.initializer(ast).is_some()
                    {
                        values.push(declaration.initializer(ast));
                    }
                }
            }
            for value in values {
                let Some(calls) = giving_calls(ast, value, &mut work) else {
                    break;
                };
                for call in calls {
                    giving.insert(span_of(call)?);
                }
            }
        }
        for index in calls {
            if diagnostics
                .get(index)
                .is_some_and(|diagnostic| giving.contains(&diagnostic.span))
                && let Some(repeats) = repeated.get_mut(index)
            {
                *repeats = true;
            }
        }
    }
    let mut at = repeated.into_iter();
    diagnostics.retain(|_| !at.next().unwrap_or(false));
    Ok(())
}

/// The calls whose results are `value`, or parts of a literal that `value` is:
/// none in a function's body or an argument. `None` once the budget is spent.
fn giving_calls(ast: &Ast, value: Node, work: &mut Work) -> Option<Vec<Node>> {
    let mut found = Vec::new();
    let mut stack = vec![value];
    while let Some(value) = stack.pop() {
        if !work.charge(1) {
            return None;
        }
        let value = skip_parentheses(ast, value);
        match value.kind(ast) {
            SyntaxKind::CallExpression => found.push(value),
            SyntaxKind::ConditionalExpression => {
                stack.extend([value.when_true(ast), value.when_false(ast)]);
            }
            SyntaxKind::BinaryExpression => match value.operator_token(ast).kind(ast) {
                SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                    stack.extend([value.left(ast), value.right(ast)]);
                }
                SyntaxKind::CommaToken
                | SyntaxKind::EqualsToken
                | SyntaxKind::AmpersandAmpersandToken => stack.push(value.right(ast)),
                _ => {}
            },
            SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SpreadElement => stack.push(value.expression(ast)),
            SyntaxKind::ArrayLiteralExpression => stack.extend(value.elements(ast).iter()),
            SyntaxKind::ObjectLiteralExpression => stack.extend(
                value
                    .properties(ast)
                    .iter()
                    .filter(|property| property.kind(ast) == SyntaxKind::PropertyAssignment)
                    .map(|property| property.initializer(ast)),
            ),
            _ => {}
        }
    }
    Some(found)
}

/// The value given to the assignment's target `node`.
fn assigned_value(ast: &Ast, node: Node) -> Option<Node> {
    let assignment = node.parent(ast);
    (assignment.is_some()
        && super::rows::is_assignment(ast, assignment)
        && assignment.left(ast) == node)
        .then(|| skip_parentheses(ast, assignment.right(ast)))
}

/// The function literal whose parameter's pattern has the default `node`
/// names or is.
fn defaulted_in(ast: &Ast, node: Node) -> Option<Node> {
    let mut element = if node.kind(ast) == SyntaxKind::BindingElement {
        node
    } else {
        node.parent(ast)
    };
    if element.is_nil()
        || element.kind(ast) != SyntaxKind::BindingElement
        || element.initializer(ast).is_nil()
    {
        return None;
    }
    while matches!(
        element.kind(ast),
        SyntaxKind::BindingElement
            | SyntaxKind::ObjectBindingPattern
            | SyntaxKind::ArrayBindingPattern
    ) {
        element = element.parent(ast);
    }
    let function = element.parent(ast);
    (element.kind(ast) == SyntaxKind::Parameter
        && matches!(
            function.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ))
    .then_some(function)
}

/// The value that the place `node` holds: a declaration's initializer, an
/// assignment's right side, or itself.
fn held_value(ast: &Ast, node: Node) -> Option<Node> {
    if let Some(value) = assigned_value(ast, node) {
        return Some(value);
    }
    let declaration = node.parent(ast);
    if declaration.is_some()
        && matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertyAssignment
        )
        && declaration.name(ast) == node
    {
        let value = declaration.initializer(ast);
        return value.is_some().then_some(value);
    }
    Some(node)
}
