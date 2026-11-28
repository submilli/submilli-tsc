//! A read TypeScript types `any` while its type is circular (the
//! operator's O-171, D-497; INT-076): a rule of the layer after the check
//! (D-231), which only adds its errors (STC0039) in `submilli` mode, with
//! its repair, and the reading of that read the lowering shares with it.
//!
//! In a default of a destructuring pattern, a read of an earlier name of
//! the same pattern (`const [s, t = id<{ k: number }>(s).k] = id(["x"])`)
//! is checked while that name's type waits for the pattern's initializer,
//! which TypeScript checks for the pattern's implied type
//! (`checkDeclarationInitializer` with the pattern as its contextual
//! type): it reads the name as `any` there, with no error, and caches what
//! it inferred from it, so nothing checks where its value goes (row
//! `circular-pattern-read`). The rule rejects such a read where its value
//! reaches a place the name's resolved type does not fit: an argument
//! whose parameter, at the signature the call resolved to, does not take
//! that type (`id<number>(s)` of a `string`). Where the parameter takes it
//! (`t = id(s)`, at `unknown`), the read is sound and the lowering reads
//! the name's slot; any other place (an operand, a cast, a member's
//! receiver) the rule does not decide, and the lowering refuses it
//! (owner INT-088; [`circular_pattern_read`]).
//!
//! What it does not own: a name whose type the check left `any` (circular
//! in its own initializer), which is the pin's error (TS7022), and the
//! lowering's refusal of a rejected read, which the rule's error covers
//! (`lowering::narrowing`, INT-026).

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
use submilli_front_end::{Diagnostic, Severity};

use crate::ast::Ast;
use crate::prelude::{Checker, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, text_of};

/// The STC0039 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, String)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if is_rejected_read(checker, ast, node) {
                found.push((
                    get_token_pos_of_node(ast, node, root, false),
                    node.end(ast),
                    text_of(&get_text_of_node(ast, node)),
                ));
            }
        }
        found.sort_by(|(start, end, _), (other_start, other_end, _)| {
            (start, end).cmp(&(other_start, other_end))
        });
        for (start, end, name) in found {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                span: files.span(root, start, end)?,
                message: format!(
                    "`{name}` is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and the value reaches a place of another type"
                ),
                help: vec![
                    format!(
                        "TypeScript checks this default before `{name}` has its type, and checks nothing of where the value goes"
                    ),
                    format!(
                        "destructure in two statements (declare `{name}` first, then read it), or annotate the pattern"
                    ),
                ],
                notes: Vec::new(),
            });
        }
    }
    Ok(diagnostics)
}

/// Whether `node` is a read the rule rejects: a name the check recorded
/// with no declared type, an argument whose parameter does not take its
/// resolved type ([`CircularRead::Rejected`]).
fn is_rejected_read(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> bool {
    if node.kind(ast) != SyntaxKind::Identifier {
        return false;
    }
    let Some(facts) = checker.typed_facts().expression(node).copied() else {
        return false;
    };
    let (None, Some(symbol)) = (facts.declared, facts.symbol) else {
        return false;
    };
    // (As the lowering reads it: an exported declaration's symbol.)
    let symbol = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
    circular_pattern_read(checker, ast, node, symbol, facts.ty) == Some(CircularRead::Rejected)
}

/// What [`circular_pattern_read`] finds of a read the check made while
/// its variable's type was circular.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CircularRead {
    /// An argument whose parameter, at the signature the call resolved
    /// to, takes the variable's resolved type: its plain read is sound.
    Sound,
    /// An argument whose parameter does not take it: the value reaches a
    /// place its resolved type does not fit, which the rule rejects.
    Rejected,
    /// Any other place (an operand, a cast, a member's receiver, a call
    /// of no recorded signature), which no rule decides: the lowering
    /// refuses it (owner INT-088).
    Undecided,
}

/// Whether the read `node` of the variable `symbol`, which the check
/// recorded at `ty` with no declared type, is one it made while the
/// variable's type was circular, and if so what its place is
/// ([`CircularRead`]); `None` for any other. Such a read is `any`, of a
/// variable a destructuring pattern declares, read in a default of the
/// pattern (`const [s, t = id(s)] = id(["x"])`), which TypeScript checks
/// for the pattern's implied type, the outer initializer's contextual
/// type, while `s`'s own type waits for that initializer: it reads `s` as
/// `any` there, with no error, and caches what it inferred from it (the
/// call's signature, `id(s)` of `unknown`), so no later check records the
/// read again (I-301). The variable's slot holds the type the check
/// resolved for it after: its plain read is sound where the value is an
/// argument whose parameter, at the signature the call resolved to,
/// takes that type; where the parameter does not, TypeScript's `any` lets
/// it reach a place of another type (`id<{ k: number }>(s).k`), which the
/// tree would type falsely: the rule rejects it.
pub(crate) fn circular_pattern_read(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    symbol: SymbolId,
    ty: TypeId,
) -> Option<CircularRead> {
    let declaration = checker.sym(symbol).value_declaration;
    if !checker.ty(ty).flags.intersects(TypeFlags::ANY)
        || declaration.is_nil()
        || declaration.kind(ast) != SyntaxKind::BindingElement
    {
        return None;
    }
    // A variable whose type the check left `any` (circular in its own
    // initializer, the pin's TS7022) has that error, which covers its
    // reads.
    let resolved = checker.get_type_of_symbol(symbol);
    if checker.ty(resolved).flags.intersects(TypeFlags::ANY) {
        return None;
    }
    // The argument the read is, out of parentheses (bounded by the
    // source's size), and its position.
    let mut at = node;
    while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = at.parent(ast);
    }
    let call = at.parent(ast);
    if call.kind(ast) != SyntaxKind::CallExpression {
        return Some(CircularRead::Undecided);
    }
    let Some(position) = call
        .arguments(ast)
        .iter()
        .position(|argument| argument == at)
    else {
        return Some(CircularRead::Undecided);
    };
    let Some(signature) = checker
        .typed_facts()
        .expression(call)
        .and_then(|facts| facts.signature)
    else {
        return Some(CircularRead::Undecided);
    };
    let Ok(position) = i32::try_from(position) else {
        return Some(CircularRead::Undecided);
    };
    let parameter = checker.get_type_at_position(signature, position);
    // (A question after the check, with its own instantiation count.)
    checker.begin_query();
    Some(if checker.is_type_assignable_to(resolved, parameter) {
        CircularRead::Sound
    } else {
        CircularRead::Rejected
    })
}
