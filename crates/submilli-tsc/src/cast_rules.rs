//! The writes through a cast (row `cast-write-target`, the operator's
//! O-150; STC0087; PRF-006), a rule of the layer after the check (D-231),
//! which only adds its errors in `submilli` mode.
//!
//! TypeScript takes the target of a write through parentheses, `!`, `as`,
//! `<T>` and `satisfies` (`checkReferenceExpression`). Through a cast it
//! checks the written value against the cast's type, which may be wider
//! than what the reference holds (`(a as unknown) = "s"` of an `a: number`),
//! and its flow walk does not narrow a member or an element by the write
//! (`isNarrowableReference` stops at a cast). So every write whose target
//! is a cast is an error: an assignment's, a compound or logical one's, the
//! operand of `++` and `--`, an element's of a destructuring assignment, a
//! `for…in` or `for…of` loop's target. A `!` or a `satisfies` around the
//! reference writes the reference (row `non-null`, D-401), but the operand
//! of `++` or `--` through a `satisfies` is an error too: TypeScript neither
//! checks the updated value against the reference's flow type nor narrows
//! by it (D-402). The repair writes the reference itself.
//!
//! What it does not own: a target the pin reports an error at or inside; a
//! receiver that is a cast (`(o as T).p = 1`), a read; the casts themselves
//! (rows `cast-erased` and `cast-targets`, which the lowering reports, as
//! it decides which casts are checked: `lowering/casts.rs`).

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

use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, skip_outer_expressions, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::member_rules::{Access, reference_kinds, written};
use crate::prelude::{Node, SyntaxKind};
use crate::quoting::quoted_source;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The STC0087 errors of the caller's sources, in the caller's order and by
/// position in each.
///
/// # Errors
///
/// An internal failure when a target's range is outside its file.
pub(crate) fn check(
    ast: &Ast,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found = Vec::new();
        let mut targets = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            written(ast, node, &mut targets);
            let updates = matches!(
                node.kind(ast),
                SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression
            );
            for (target, access) in std::mem::take(&mut targets) {
                if access == Access::Write
                    && let Some(through) = written_through(ast, target, updates)
                {
                    found.push((through, target));
                }
            }
        }
        found.sort_by_key(|(through, _)| through.pos(ast));
        for (through, target) in found {
            let start = get_token_pos_of_node(ast, through, root, false);
            let span = files.span(root, start, through.end(ast))?;
            if pin_errors.any_within(span) {
                continue;
            }
            let text = quoted_source(ast, root, through);
            let reference = quoted_source(
                ast,
                root,
                skip_outer_expressions(ast, target, reference_kinds()),
            );
            let (message, repair) = if through.kind(ast) == SyntaxKind::SatisfiesExpression {
                (
                    format!(
                        "`{text}` updates `{reference}` through a `satisfies`: TypeScript neither checks the updated value against the type `{reference}` is narrowed to nor narrows it by the update"
                    ),
                    format!("update the reference itself, `{reference}`"),
                )
            } else {
                (
                    format!(
                        "`{text}` writes `{reference}` through a cast: the value is checked against the cast's type, not against what `{reference}` holds"
                    ),
                    format!(
                        "write the reference itself, `{reference}`; cast the value written where it needs a cast (`{reference} = value as T`, checked at run time)"
                    ),
                )
            };
            diagnostics
                .push(Diagnostic::stc(Stc::CastWriteTarget, span, message).with_note(repair));
        }
    }
    Ok(diagnostics)
}

/// The cast the write of `target` goes through, the outermost; of an
/// update (`updates`) through no cast, the outermost `satisfies`.
fn written_through(ast: &Ast, target: Node, updates: bool) -> Option<Node> {
    let mut node = skip_parentheses(ast, target);
    let mut checked = None;
    loop {
        match node.kind(ast) {
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => return Some(node),
            SyntaxKind::NonNullExpression | SyntaxKind::SatisfiesExpression => {
                if updates && node.kind(ast) == SyntaxKind::SatisfiesExpression {
                    checked.get_or_insert(node);
                }
                node = skip_parentheses(ast, node.expression(ast));
            }
            _ => return checked,
        }
    }
}
