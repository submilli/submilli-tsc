//! What the errors of an assignment or an argument have the value be and what it
//! is checked against, as text: by them an error of TypeScript's own check of a program is
//! told from one that the wider type of a read brings (`typescripts_errors`,
//! D-1626).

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

use super::{Hinter, Located, locate};
use crate::global_scope::GlobalScope;
use crate::modules::Resolution;
use crate::prelude::{Node, SyntaxKind, TypeFormatFlags, TypeId};
use crate::program::{CheckerPool, Program};
use crate::sources::Files;

/// A value that is checked against a type, each type as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Misfit {
    pub(crate) source: String,
    pub(crate) target: String,
}

/// How a type is written: a name that an alias gives it does not tell what it
/// is of.
const WRITTEN: TypeFormatFlags =
    TypeFormatFlags::IN_TYPE_ALIAS.union(TypeFormatFlags::USE_ALIAS_DEFINED_OUTSIDE_CURRENT_SCOPE);

/// By the index of each of `reported`, what its value is and is checked against,
/// by the checker of `pool`; none where the error is at no value.
pub(crate) fn targets(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    resolution: &Resolution,
    reported: &[crate::prelude::Diagnostic],
) -> Vec<Option<Misfit>> {
    let ast = program.ast();
    let mut by_file: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    for (index, diagnostic) in reported.iter().enumerate() {
        by_file.entry(diagnostic.file).or_default().push(index);
    }
    let mut found = vec![None; reported.len()];
    let mut hinter = Hinter::new(program, pool, files, scope, resolution);
    for (root, indexes) in by_file {
        let Located { nodes, enclosing } = locate(ast, root, reported, &indexes);
        for index in indexes {
            let node = nodes.get(&index).or_else(|| enclosing.get(&index));
            let Some((source, target)) = node.and_then(|&node| hinter.misfit_at(node)) else {
                continue;
            };
            let mut text = |ty| {
                let checker = &mut hinter.checker;
                checker.type_to_string_ex(ty, Node::NIL, WRITTEN, None)
            };
            let (source, target) = (text(source), text(target));
            if let Some(found) = found.get_mut(index) {
                *found = Some(Misfit { source, target });
            }
        }
    }
    found
}

impl Hinter<'_, '_, '_, '_> {
    /// The type of the value at `node`, where an error is, and the one that it is
    /// checked against: of an argument, its parameter's in the signature that
    /// the call resolved to, whose type arguments the context of the argument
    /// may lack.
    fn misfit_at(&mut self, node: Node) -> Option<(TypeId, TypeId)> {
        let call = node.parent(self.ast);
        let is_call = matches!(
            call.kind(self.ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        );
        if is_call
            && let Some(at) = call
                .arguments(self.ast)
                .iter()
                .position(|argument| argument == node)
            && let Some(facts) = self.checker.typed_facts().expression(call)
            && let Some(signature) = facts.signature
        {
            let at = i32::try_from(at).ok()?;
            let target = self.checker.get_type_at_position(signature, at);
            let facts = self.checker.typed_facts();
            let argument = crate::ast::skip_parentheses(self.ast, node);
            return Some((facts.expression(argument)?.ty, target));
        }
        let checked = self.checked_against(node)?;
        // (What a logical assignment's value is checked against is its target's
        // type as a write has it; what the target holds may be more. It is of
        // the access within the parentheses, `(r[j]) = v`, I-2699.)
        let target = crate::ast::skip_parentheses(self.ast, node);
        let held = self.checker.type_held_at(target);
        Some((checked.source, held.unwrap_or(checked.target)))
    }
}
