//! The ways of a condition's left operand that TypeScript's flow lacks
//! (PRF-033, D-1017; PRF-035, D-1118), in `submilli` mode:
//!
//! - **a `??=` whose left side is falsy** (row
//!   `coalesce-assignment-narrowing`, O-205): the pin binds `if (a ??= b)`
//!   as `||=`, a left side that is not `null` or `undefined` to the true
//!   branch alone, though its value may be `0`, `""` or `false`, with `b`
//!   not run;
//! - **an `a && b`, or an `a &&= b`, whose member a chain reads** (rows
//!   `optional-chain-condition-narrowing`, O-206, and
//!   `and-assignment-narrowing`, O-210): `(a && b)?.c` reads the member of a
//!   falsy `a` that is there, though the pin gives that `a` the false branch
//!   alone;
//! - **a `??` whose left operand is a logical expression** (O-210): the value
//!   of `(a && b) ?? c` is a falsy `a` or `b` that is there, though the pin
//!   gives it the right side alone.
//!
//! The binder adds a node for each such operand
//! (`FlowFlags::SUBMILLI_LEFT_WAY`), which this module types: the operand is
//! falsy there, and neither `null` nor `undefined`; no reference has a type
//! where its stated type has no such value (an object). So all that
//! TypeScript narrows soundly stays: `if (!(this.user ??= load())) throw …`
//! leaves a `User`.
//!
//! And **what the right side of an assignment tells** where its value is
//! tested ([`Checker::right_side_is_silent`]): nothing where the value may be
//! the left side's, with the right one not run, elsewhere than as the
//! condition of a branch itself, whose left side has a way of its own
//! (O-205, O-210: a `const` that holds it, a `case` of a `switch (true)`, a
//! comma's right, a returned expression, an assertion's argument); and
//! nothing, anywhere, of what the assignment itself writes, as it ran
//! before (row `assigned-condition-old-value`, O-211: `if (b = !b)`). What a
//! later operand of the condition writes is [`super::later_writes`]'s.
//!
//! What it does not own: the types that an operand's declaration states
//! ([`super::stated_types`]), a `case` that did not run
//! ([`super::case_truth`]), and the note of a read these widen
//! (`walk_ends`).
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

use super::stated_types::{Stated, StatedTypes, Truth};
use super::walk_ends::EndKind;
use crate::prelude::*;

/// Most expressions read of an assigned value for the calls it asks for.
const VALUE_STEPS: usize = 256;

/// What the rows of a condition's operands ask of them, once told.
#[derive(Debug, Default)]
pub(crate) struct LeftWays {
    /// The answers of [`Checker::may_be_falsy_and_present`], by operand.
    operands: FxHashMap<Node, bool>,
    /// Those of [`super::case_truth`], by operand and what was asked of it.
    pub(super) other_truths: FxHashMap<(Node, Truth), bool>,
    /// What each operand of a condition writes ([`super::later_writes`]).
    pub(super) writes: FxHashMap<Node, Rc<[Node]>>,
    pub(super) stated: StatedTypes,
}

/// What a test of an assignment's value found it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Truthy,
    Falsy,
    /// Not `true`: falsy, or truthy and another value ([`super::case_truth`]).
    NotTrue,
    /// Not `false`: truthy, or falsy and another value.
    NotFalse,
}

impl Outcome {
    /// That of the branch `assume_true` of a condition.
    pub(crate) fn of_branch(assume_true: bool) -> Self {
        if assume_true {
            Self::Truthy
        } else {
            Self::Falsy
        }
    }
}

impl<'a> Checker<'a> {
    /// The type of the walk `f` at `data`, a way of an operand that the
    /// pin's flow lacks (`Binder::add_left_way`): an end of the walk, as it
    /// lets through what TypeScript's narrowing leaves out. A walk that
    /// gives TypeScript's type meets no such way.
    #[inline(never)]
    pub(crate) fn type_at_left_way(&mut self, f: &mut FlowState<'a>, data: &FlowNode) -> FlowType {
        let none = FlowType {
            t: self.unreachable_never_type,
            incomplete: false,
        };
        if f.is_the_pins() || !self.has_left_way(data) {
            return none;
        }
        let met = f.ends.kept();
        let around = std::mem::replace(&mut f.past_left_way, true);
        let flow_type = self.get_type_at_flow_node(f, data.antecedent);
        f.past_left_way = around;
        if self.ty(flow_type.t).flags.intersects(TypeFlags::NEVER) {
            return flow_type;
        }
        let before = self.finalize_evolving_array_type(flow_type.t);
        let t = self.type_of_present_falsy(f, before, way_operand(self.ast, data));
        self.narrow_walk_ends(f, met, before, t);
        f.meet_end_at(data.node, EndKind::LeftOperand, t);
        if t == before {
            // (An array that evolves does past a way that tells nothing of
            // it, as past the pin's condition nodes.)
            return flow_type;
        }
        self.new_flow_type(t, flow_type.incomplete)
    }

    /// Whether the walk `f` came past a way of an operand to `written`, a
    /// declaration or a target of an assignment, whose value asks for the
    /// result of a function whose result is being resolved: TypeScript's walk
    /// does not come there, and to ask for it is a cycle (`let y: 0 | 1 | null
    /// = f(n); if ((y &&= g())?.toString()) { return y; }` within `f`,
    /// I-1196; `= n > 0 ? this.f(n - 1) : null`, I-1735).
    pub(crate) fn hook_untold_past_left_way(&mut self, f: &FlowState<'a>, written: Node) -> bool {
        if !f.past_left_way || self.type_resolutions.is_empty() {
            return false;
        }
        let ast = self.ast;
        let value = if written.kind(ast) == SyntaxKind::VariableDeclaration {
            written.initializer(ast)
        } else {
            let parent = written.parent(ast);
            if parent.kind(ast) != SyntaxKind::BinaryExpression || parent.left(ast) != written {
                return false;
            }
            parent.right(ast)
        };
        value.is_some() && self.asks_what_is_resolved(value)
    }

    /// Whether the type of `value` asks for the result of a function whose
    /// result is being resolved, by a call within `value` of that function's
    /// name or of the method so named of `this`. A call of a written result
    /// asks for no argument's type, where it is the value itself
    /// (`getTypeOfExpression`); a function within `value` for what it returns.
    fn asks_what_is_resolved(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let value = skip_parentheses(ast, value);
        if self.is_call_of_a_told_result(value) {
            return false;
        }
        let mut pending = vec![value];
        let mut left = VALUE_STEPS;
        while let Some(at) = pending.pop() {
            let Some(next) = left.checked_sub(1) else {
                return false;
            };
            left = next;
            if self.calls_what_is_resolved(at) {
                return true;
            }
            if !is_function_like(ast, at) && !is_class_like(ast, at) {
                at.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
        false
    }

    /// Whether `value` is a call, by its name or as a method of `this` or a
    /// static of a class by its name, of a function whose result is being resolved.
    fn calls_what_is_resolved(&mut self, value: Node) -> bool {
        let ast = self.ast;
        if value.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let callee = skip_parentheses(ast, value.expression(ast));
        match callee.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.get_resolved_symbol(callee);
                if symbol.is_nil() {
                    return false;
                }
                let mut function = self.sym(symbol).value_declaration;
                if function.is_some()
                    && function.kind(ast) == SyntaxKind::VariableDeclaration
                    && function.initializer(ast).is_some()
                {
                    function = skip_parentheses(ast, function.initializer(ast));
                }
                function.is_some()
                    && self.is_result_resolving(|_, declaration| declaration == function)
            }
            SyntaxKind::PropertyAccessExpression => {
                let receiver = skip_parentheses(ast, callee.expression(ast));
                let class = match receiver.kind(ast) {
                    SyntaxKind::ThisKeyword => get_containing_class(ast, value),
                    // (A static, by the class's name.)
                    SyntaxKind::Identifier => {
                        let symbol = self.get_resolved_symbol(receiver);
                        if symbol.is_nil() || !self.sym(symbol).flags.intersects(SymbolFlags::CLASS)
                        {
                            return false;
                        }
                        self.sym(symbol).value_declaration
                    }
                    _ => return false,
                };
                let name = callee.name(ast).text_name(ast);
                class.is_some()
                    && self.is_result_resolving(|ast, declaration| {
                        declaration.kind(ast) == SyntaxKind::MethodDeclaration
                            && declaration.parent(ast) == class
                            && declaration.name(ast).kind(ast) == callee.name(ast).kind(ast)
                            && declaration.name(ast).text_name(ast) == name
                    })
            }
            _ => false,
        }
    }

    /// Whether the result of a function whose declaration `is_it` is being
    /// resolved.
    fn is_result_resolving(&self, is_it: impl Fn(&Ast, Node) -> bool) -> bool {
        self.type_resolutions.iter().any(|resolution| {
            matches!(resolution.target, TypeSystemEntity::Signature(signature)
                if self.sig(signature).declaration.is_some()
                    && is_it(self.ast, self.sig(signature).declaration))
        })
    }

    /// Whether the way of an operand `data` is one a run may take: its value
    /// may be falsy and neither `null` nor `undefined`.
    pub fn has_left_way(&mut self, data: &FlowNode) -> bool {
        data.node.is_some() && self.may_be_falsy_and_present(way_operand(self.ast, data))
    }

    /// The type of the reference of `f`, a `t` before the condition node
    /// `flow`, whose data is `data`, past it: what the outcome of its
    /// condition leaves, or on a way of an operand
    /// (`FlowFlags::SUBMILLI_LEFT_WAY`), where its node's outcome is no test
    /// of its own, what the operand's does; `never` where no run takes that
    /// way.
    pub fn narrow_type_at_condition(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        flow: FlowNodeId,
        data: &FlowNode,
    ) -> TypeId {
        if data.flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
            return if self.has_left_way(data) {
                self.type_of_present_falsy(f, t, way_operand(self.ast, data))
            } else {
                self.never_type
            };
        }
        let assume_true = data.flags.intersects(FlowFlags::TRUE_CONDITION);
        f.enter_branch_of(self.ast, flow, data.node);
        let narrowed = self.narrow_type(f, t, data.node, assume_true);
        f.branch_of = Node::NIL;
        narrowed
    }

    /// The type of the reference of `f`, a `t` before it, where `operand` is
    /// falsy and its value is there.
    fn type_of_present_falsy(&mut self, f: &mut FlowState<'a>, t: TypeId, operand: Node) -> TypeId {
        let ast = self.ast;
        // (The left side of a `??=` is no test of its own to `narrow_type`,
        // but one for `null` and `undefined`.)
        let falsy = if is_coalesced(ast, operand) {
            self.narrow_type_by_truthiness(f, t, operand, false)
        } else {
            self.narrow_type(f, t, operand, false)
        };
        // (The target of an assignment holds its value.)
        let holder = if is_assignment_expression(ast, operand, false) {
            operand.left(ast)
        } else {
            operand
        };
        let mut present = self.narrow_type_by_optionality(f, falsy, holder, true);
        if self.optional_chain_contains_reference(operand, f.reference) {
            present = self.get_adjusted_type_with_facts(present, TypeFacts::NE_UNDEFINED_OR_NULL);
        }
        present
    }

    /// Whether `operand` may be `0`, `""`, `false` or another falsy value
    /// but `null` and `undefined`, by the type of what it reads
    /// ([`Self::operand_may`]); an operand of no stated type may be. Kept by
    /// the operand once it is told, for each walk past it; one not told yet
    /// may be told at a later walk.
    pub(super) fn may_be_falsy_and_present(&mut self, operand: Node) -> bool {
        if let Some(&known) = self.left_ways.operands.get(&operand) {
            return known;
        }
        let stated = |checker: &mut Self| checker.type_stated_of(operand);
        let Some(may) = self.operand_may(operand, stated, Truth::PresentFalsy) else {
            return true;
        };
        self.left_ways.operands.insert(operand, may);
        may
    }

    /// Whether `operand` may be falsy at all.
    fn may_be_falsy(&mut self, operand: Node) -> bool {
        let stated = |checker: &mut Self| checker.type_stated_of(operand);
        self.operand_may(operand, stated, Truth::Falsy)
            .unwrap_or(true)
    }

    /// Whether the right side of `node`, an assignment by `operator`, tells
    /// nothing of the reference of `f`, a `t`, where the value of `node` came
    /// out as `outcome`: an end of the walk, but for a comparison's with a
    /// boolean, which meets its own.
    #[inline(never)]
    pub(crate) fn right_side_is_silent(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        (node, operator): (Node, SyntaxKind),
        outcome: Outcome,
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none() || f.is_the_pins() {
            return false;
        }
        let end = if f.branch_of != node && self.may_be_left_sides(node, operator, outcome) {
            EndKind::LeftOperand
        } else if !tests_nothing(self.ast, node.right(self.ast))
            && self.writes_reference(f, node.left(self.ast))
        {
            EndKind::OldValue
        } else {
            return false;
        };
        if !matches!(outcome, Outcome::NotTrue | Outcome::NotFalse) {
            let test = (node, node.right(self.ast));
            self.meet_test_end(f, t, test, outcome == Outcome::Truthy, end);
        }
        true
    }

    /// Whether the value of `node`, an assignment by `operator`, that came
    /// out as `outcome` may be the one its left side had, with the right
    /// side not run (O-205, O-210).
    fn may_be_left_sides(&mut self, node: Node, operator: SyntaxKind, outcome: Outcome) -> bool {
        let left = node.left(self.ast);
        match (operator, outcome) {
            (
                SyntaxKind::BarBarEqualsToken | SyntaxKind::QuestionQuestionEqualsToken,
                Outcome::Truthy | Outcome::NotFalse,
            ) => true,
            (SyntaxKind::BarBarEqualsToken, Outcome::NotTrue) => {
                self.may_be_truthy_and_not_true(left)
            }
            (SyntaxKind::QuestionQuestionEqualsToken, Outcome::Falsy) => {
                self.may_be_falsy_and_present(left)
            }
            (SyntaxKind::QuestionQuestionEqualsToken, Outcome::NotTrue) => {
                self.may_be_falsy_and_present(left) || self.may_be_truthy_and_not_true(left)
            }
            (SyntaxKind::AmpersandAmpersandEqualsToken, Outcome::Falsy | Outcome::NotTrue) => {
                self.may_be_falsy(left)
            }
            (SyntaxKind::AmpersandAmpersandEqualsToken, Outcome::NotFalse) => {
                self.may_be_falsy_and_not_false(left)
            }
            _ => false,
        }
    }

    /// Whether an assignment to `target` writes the reference of `f`, or what
    /// it is a member of (O-211), as the binder's assignment nodes would:
    /// a pattern's targets, each.
    pub(super) fn writes_reference(&mut self, f: &mut FlowState<'a>, target: Node) -> bool {
        let ast = self.ast;
        let mut targets = vec![target];
        while let Some(target) = targets.pop() {
            let target = submilli_tsc_binder::binder::past_wrappers(ast, target);
            match target.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => targets.extend(target.elements(ast).iter()),
                SyntaxKind::ObjectLiteralExpression => {
                    for property in target.properties(ast).iter() {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                targets.push(property.initializer(ast));
                            }
                            SyntaxKind::ShorthandPropertyAssignment => {
                                targets.push(property.name(ast));
                            }
                            SyntaxKind::SpreadAssignment => targets.push(property.expression(ast)),
                            _ => {}
                        }
                    }
                }
                SyntaxKind::SpreadElement => targets.push(target.expression(ast)),
                // (A target with a default.)
                SyntaxKind::BinaryExpression => targets.push(target.left(ast)),
                _ => {
                    if self.is_matching_flow_reference(f, target)
                        || self.contains_matching_reference(f.reference, target)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// The operand whose way `data` is: of a `??=` in a condition, its left side
/// (`Binder::bind_falsy_left_way`), else the node itself.
fn way_operand(ast: &Ast, data: &FlowNode) -> Node {
    if data.flags.intersects(FlowFlags::FALSE_CONDITION) {
        data.node.left(ast)
    } else {
        data.node
    }
}

/// Whether `value` is a literal, which tells nothing of any reference.
fn tests_nothing(ast: &Ast, value: Node) -> bool {
    is_string_or_numeric_literal_like(ast, value)
        || matches!(
            value.kind(ast),
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword | SyntaxKind::NullKeyword
        )
}

/// Whether `operand` is the left side of a `??=` itself.
fn is_coalesced(ast: &Ast, operand: Node) -> bool {
    let parent = operand.parent(ast);
    parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.operator_token(ast).kind(ast) == SyntaxKind::QuestionQuestionEqualsToken
        && parent.left(ast) == operand
}

impl FlowState<'_> {
    /// The walk narrows by the condition `node` of the flow node `flow`:
    /// where that is the binder's node of a logical assignment itself,
    /// through parentheses and `!`, it is on the way past the right side,
    /// which has told (`Checker::right_side_is_silent`). A node the checker made of an
    /// expression (a returned one) has the ways of none.
    #[inline(never)]
    pub(crate) fn enter_branch_of(&mut self, ast: &Ast, flow: FlowNodeId, node: Node) {
        self.branch_of = Node::NIL;
        if node.is_nil() || flow.file_index() == SYNTHETIC_FLOW_FILE {
            return;
        }
        let mut at = node;
        loop {
            at = match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression => at.expression(ast),
                SyntaxKind::PrefixUnaryExpression
                    if at.operator(ast) == SyntaxKind::ExclamationToken =>
                {
                    at.operand(ast)
                }
                SyntaxKind::BinaryExpression => break,
                _ => return,
            };
        }
        self.branch_of = at;
    }

    /// Whether the walk gives TypeScript's own type of the reference, for a
    /// note.
    pub(super) fn is_the_pins(&self) -> bool {
        self.is_second() && self.is_for_a_note()
    }
}
