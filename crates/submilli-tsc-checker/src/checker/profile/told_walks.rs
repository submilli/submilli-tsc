//! Which flow walks ask for no type that is not told, so that an operand's
//! own may be asked while another type is being inferred (I-1735): the walk
//! back from a read of a parameter or a variable that nothing assigns, to its
//! function's start, past tests of it against literals alone, and calls of
//! written results.
//!
//! A test of another variable, or an assignment to one, asks for nothing in
//! that walk. What this module does not tell (a loop, a `finally`, a guard's
//! call on the variable, a comparison with another value) may ask for the
//! type being inferred, a cycle that TypeScript, which does not walk there,
//! has not: the operand then keeps its stated type, wider and never wrong
//! ([`super::stated_types`]).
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

use super::stated_types::Stated;
use crate::prelude::*;

/// Most flow nodes and expressions read for one operand.
const STEPS: usize = 512;

/// What is left to read of a walk, and whose it is.
struct ToldWalk {
    /// The name of the variable whose walk it is.
    name: Name,
    left: usize,
}

impl ToldWalk {
    /// Takes one step; none is left past [`STEPS`].
    fn step(&mut self) -> Option<()> {
        self.left = self.left.checked_sub(1)?;
        Some(())
    }
}

impl Checker<'_> {
    /// Whether the flow walk of `operand`, a read of a variable that nothing
    /// assigns, asks for no type that is not told.
    pub(super) fn walk_is_told(&mut self, operand: Node) -> bool {
        let read = skip_parentheses(self.ast, operand);
        if read.kind(self.ast) != SyntaxKind::Identifier {
            return false;
        }
        let mut walk = ToldWalk {
            name: read.text_name(self.ast),
            left: STEPS,
        };
        self.walk_back_is_told(&mut walk, get_flow_node_of_node(self.ast, read))
            .is_some()
    }

    /// [`Self::walk_is_told`] from the flow node `from`; `None` where it is
    /// not.
    fn walk_back_is_told(&mut self, walk: &mut ToldWalk, from: FlowNodeId) -> Option<()> {
        let ast = self.ast;
        let mut seen = FxHashSet::default();
        let mut pending = vec![from];
        while let Some(flow) = pending.pop() {
            if flow.is_nil() {
                return None;
            }
            if !seen.insert(flow) {
                continue;
            }
            walk.step()?;
            let data = flow.get_flow(ast);
            let flags = data.flags;
            let untold = FlowFlags::SUBMILLI_CASE_WRITES
                | FlowFlags::SUBMILLI_LEFT_WAY
                | FlowFlags::LOOP_LABEL
                | FlowFlags::REDUCE_LABEL;
            if flags.intersects(untold) {
                return None;
            }
            if flags.intersects(FlowFlags::UNREACHABLE) {
                continue;
            }
            if flags.intersects(FlowFlags::START) {
                // (A function within another goes on where it is written.)
                if data.node.is_some() {
                    return None;
                }
                continue;
            }
            if flags.intersects(FlowFlags::BRANCH_LABEL) {
                pending.extend(data.antecedents.iter().copied());
                if data.antecedents.is_empty() {
                    pending.push(data.antecedent);
                }
                continue;
            }
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                self.assignment_is_told(walk, data.node)?;
            } else if flags.intersects(FlowFlags::CALL) {
                self.call_is_told(data.node)?;
            } else if flags.intersects(FlowFlags::CONDITION) {
                self.test_is_told(walk, data.node)?;
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                let statement = data.as_flow_switch_clause_data(ast).switch_statement;
                self.switch_is_told(walk, statement)?;
            }
            pending.push(data.antecedent);
        }
        Some(())
    }

    /// Whether the flow's assignment `target` is of another variable, or the
    /// declaration of the walk's with a first value whose type is told.
    fn assignment_is_told(&mut self, walk: &ToldWalk, target: Node) -> Option<()> {
        let ast = self.ast;
        let name = if matches!(
            target.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
        ) {
            target.name(ast)
        } else {
            target
        };
        if name.kind(ast) != SyntaxKind::Identifier || name.text_name(ast) != walk.name {
            return Some(());
        }
        if target.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let value = target.initializer(ast);
        (value.is_some()
            && (is_literal(ast, value)
                || self.is_call_of_a_told_result(skip_parentheses(ast, value))))
        .then_some(())
    }

    /// Whether each signature the call `call` of the flow may take writes its
    /// result, by which the walk tells an assertion and a call that never
    /// returns.
    fn call_is_told(&mut self, call: Node) -> Option<()> {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression || is_optional_chain(ast, call) {
            return None;
        }
        let Stated::Type(callee) = self.type_stated_of(call.expression(ast)) else {
            return None;
        };
        if self
            .ty(callee)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
            || !self.members_are_told(callee)
        {
            return None;
        }
        let signatures = self.get_signatures_of_type(callee, SignatureKind::CALL);
        signatures
            .iter()
            .all(|&signature| {
                let declaration = self.sig(signature).declaration;
                declaration.is_some()
                    && declaration.type_(ast).is_some()
                    && self.result_is_told(signature)
            })
            .then_some(())
    }

    /// Whether the condition `test` of the flow tests the walk's variable
    /// against literals alone, or not at all.
    fn test_is_told(&mut self, walk: &mut ToldWalk, test: Node) -> Option<()> {
        let ast = self.ast;
        let mut pending = vec![test];
        while let Some(at) = pending.pop() {
            walk.step()?;
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression => pending.push(at.expression(ast)),
                SyntaxKind::PrefixUnaryExpression
                    if at.operator(ast) == SyntaxKind::ExclamationToken =>
                {
                    pending.push(at.operand(ast));
                }
                SyntaxKind::Identifier => {
                    if at.text_name(ast) != walk.name {
                        // (The pin reads a constant's condition where the
                        // constant is tested.)
                        let symbol = self.get_resolved_symbol(at);
                        let value = self.condition_of_constant(symbol);
                        pending.extend(value);
                    }
                }
                SyntaxKind::BinaryExpression => match at.operator_token(ast).kind(ast) {
                    SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken => {
                        pending.push(at.left(ast));
                        pending.push(at.right(ast));
                    }
                    SyntaxKind::EqualsEqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsEqualsToken
                    | SyntaxKind::EqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsToken
                        if self.compares_with_a_literal(walk, at.left(ast), at.right(ast))
                            || self.compares_with_a_literal(walk, at.right(ast), at.left(ast)) => {}
                    _ => self.names_no_reference(walk, at)?,
                },
                _ => self.names_no_reference(walk, at)?,
            }
        }
        Some(())
    }

    /// Whether the `switch` `statement` is on the walk's variable, against
    /// literals alone.
    fn switch_is_told(&mut self, walk: &mut ToldWalk, statement: Node) -> Option<()> {
        let ast = self.ast;
        if !self.reads_reference(walk, statement.expression(ast)) {
            return None;
        }
        for clause in statement.case_block(ast).clauses(ast).nodes(ast).iter() {
            walk.step()?;
            if clause.kind(ast) == SyntaxKind::CaseClause
                && !is_literal(ast, clause.expression(ast))
            {
                return None;
            }
        }
        Some(())
    }

    /// Whether `left` is the walk's variable, or its `typeof`, and `right` a
    /// literal.
    fn compares_with_a_literal(&self, walk: &ToldWalk, left: Node, right: Node) -> bool {
        self.reads_reference(walk, left) && is_literal(self.ast, right)
    }

    /// Whether `expression` is the walk's variable, or its `typeof`.
    fn reads_reference(&self, walk: &ToldWalk, expression: Node) -> bool {
        let ast = self.ast;
        let mut at = skip_parentheses(ast, expression);
        if at.kind(ast) == SyntaxKind::TypeOfExpression {
            at = skip_parentheses(ast, at.expression(ast));
        }
        at.kind(ast) == SyntaxKind::Identifier && at.text_name(ast) == walk.name
    }

    /// The condition that `symbol`, a constant of no written type, stands for.
    fn condition_of_constant(&mut self, symbol: SymbolId) -> Option<Node> {
        if symbol.is_nil() || !self.is_constant_variable(symbol) {
            return None;
        }
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        (declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.type_(ast).is_nil()
            && declaration.initializer(ast).is_some())
        .then(|| declaration.initializer(ast))
    }

    /// Whether `expression` holds no read of the name of the walk's variable.
    fn names_no_reference(&self, walk: &mut ToldWalk, expression: Node) -> Option<()> {
        let ast = self.ast;
        let mut pending = vec![expression];
        while let Some(at) = pending.pop() {
            walk.step()?;
            if at.kind(ast) == SyntaxKind::Identifier && at.text_name(ast) == walk.name {
                return None;
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Some(())
    }
}

/// Whether `value` is a literal, or the name `undefined`: its type asks for
/// no other.
fn is_literal(ast: &Ast, value: Node) -> bool {
    let value = skip_parentheses(ast, value);
    is_string_or_numeric_literal_like(ast, value)
        || matches!(
            value.kind(ast),
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword | SyntaxKind::NullKeyword
        )
        || value.kind(ast) == SyntaxKind::Identifier && value.text(ast) == "undefined"
}
