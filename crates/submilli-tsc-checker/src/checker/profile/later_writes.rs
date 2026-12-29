//! An operand of a condition that tested a value which a later operand of the
//! same condition replaced (PRF-159, D-1514), in `submilli` mode, row
//! `later-operand-write` (O-588): `k = (s === null && (s = d) !== "")` holds,
//! where it is true, by a test of the `s` before the write and one of the `s`
//! after it, and TypeScript narrows `s` by both. Where such an expression is a
//! branch's own condition the binder has the assignment between the two tests;
//! read as a value (the right side of an assignment, an assertion's argument,
//! a comparison with `true`), it is walked here by its operands alone.
//!
//! So where the outcome says that both sides of an `&&` or an `||` ran (a true
//! `&&`, a false `||`), the left one tells nothing of a reference that the
//! right one writes, or that is a member of what it writes. In the other
//! outcome each side tells what it did for itself: the one that ended the
//! condition ran last.
//!
//! What an operand writes is what the binder makes assignment nodes of in it:
//! the targets of its assignments, patterns', `++`'s and `--`'s, and a deleted
//! property. So too in a function that it calls at once, an `async` one as
//! well, which runs up to its first `await`, but in no other function.
//!
//! What it does not own: what the assignment that holds the condition writes
//! itself (row `assigned-condition-old-value`, [`super::left_ways`]), and a
//! `case`'s test (row `case-test-assignment`, [`super::case_writes`]).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::walk_ends::EndKind;
use crate::prelude::*;

impl<'a> Checker<'a> {
    /// Whether the left side of `test`, an `&&` that is true or an `||` that
    /// is false, tells nothing of the reference of `f`, a `t` before it, as
    /// the right side, which ran after it, writes that: an end of the walk.
    #[inline(never)]
    pub(crate) fn left_side_is_silent(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        test: Node,
        assume_true: bool,
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none()
            || f.is_the_pins()
            || !self.operand_writes(f, test.right(self.ast))
        {
            return false;
        }
        let left = test.left(self.ast);
        self.meet_test_end(f, t, (test, left), assume_true, EndKind::LaterWrite);
        true
    }

    /// Whether `operand` writes the reference of `f`, or what it is a member
    /// of.
    pub(super) fn operand_writes(&mut self, f: &mut FlowState<'a>, operand: Node) -> bool {
        let writes = self.writes_of_operand(operand);
        writes
            .iter()
            .any(|&target| self.writes_reference(f, target))
    }

    /// The targets that `operand` writes, read once for each operand.
    fn writes_of_operand(&mut self, operand: Node) -> Rc<[Node]> {
        if let Some(known) = self.left_ways.writes.get(&operand) {
            return known.clone();
        }
        let ast = self.ast;
        let mut targets = Vec::new();
        let mut pending = vec![operand];
        while let Some(at) = pending.pop() {
            match at.kind(ast) {
                SyntaxKind::BinaryExpression
                    if is_assignment_operator(at.operator_token(ast).kind(ast)) =>
                {
                    targets.push(at.left(ast));
                }
                SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression
                    if matches!(
                        at.operator(ast),
                        SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
                    ) =>
                {
                    targets.push(at.operand(ast));
                }
                SyntaxKind::DeleteExpression => targets.push(at.expression(ast)),
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => {
                    let turn = at.initializer(ast);
                    if turn.kind(ast) != SyntaxKind::VariableDeclarationList {
                        targets.push(turn);
                    }
                }
                _ if is_function_like(ast, at)
                    && (get_immediately_invoked_function_expression(ast, at).is_nil()
                        || at.asterisk_token(ast).is_some()) =>
                {
                    continue;
                }
                _ => {}
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        let targets: Rc<[Node]> = targets.into();
        self.left_ways.writes.insert(operand, targets.clone());
        targets
    }
}
