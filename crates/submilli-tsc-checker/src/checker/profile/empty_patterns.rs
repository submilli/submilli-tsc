//! What a pattern reads of an element of an empty array, and what one, or a loop, writes in the
//! array (PRF-426, I-3782; D-2086): `const { length: n } = h;` of a `const h = w ? c[0]! :
//! "none"`, `[q[0]] = [1];` and `for (q[0] of [1]) {}`.
//!
//! A member that a pattern names is one that an access would read ([`super::empty_uses`]): each
//! type has it that the holder of the array gives the element. And an element that a pattern or a
//! loop assigns is one that `=` would: what it is given is of the type that the holder has.
//!
//! What it does not own: what the names of a pattern hold, which their reads are asked for
//! ([`super::held_empties`]).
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

use super::empty_reads::{Apart, Use};
use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::member_variance::ARRAY_INVARIANCE;
use super::pattern_values::{Step, Wanted, is_pattern};
use super::relations::{Outcome, RunOf};
use super::shared_parts::{Way, target_of};
use crate::prelude::*;

/// Most patterns within one another that are asked for the members that they read.
const LEVELS: usize = 16;

/// What an assignment gives an element of an array.
pub(super) struct Put {
    /// The value that it is, or is a part of.
    pub(super) value: Node,
    steps: Vec<Step>,
    pub(super) ty: TypeId,
    /// Whether an operator makes it of that (`+=`, `++`).
    is_made: bool,
}

impl Checker<'_> {
    /// The check that the pattern of `node`, a declaration or an assignment, reads members that
    /// each type has which the holder of an empty array gives an element that its value, or a
    /// part of it, may be.
    pub(super) fn strict_check_pattern(&mut self, node: Node) {
        let Some((pattern, value, start)) = self.pattern_over(node) else {
            return;
        };
        if !self.may_hold_an_empty_array(value) || self.is_told_where_given(value) {
            return;
        }
        let own = self.type_of_value(value);
        if own.is_nil() {
            return;
        }
        let found = self.empties_at(value);
        if found.is_empty() {
            return;
        }
        let mut pending = vec![(pattern, start)];
        while let Some((pattern, way)) = pending.pop() {
            if way.len() > LEVELS {
                continue;
            }
            let mut held: Vec<HeldPart> = found
                .iter()
                .filter_map(|held| self.part_held(held, &way))
                .collect();
            held.retain(|held| self.is_an_element(held));
            let path = way.iter().cloned().collect::<Option<Vec<Part>>>();
            let own = path.and_then(|path| self.type_of_the_part(own, &path));
            for (part, name, target) in self.parts_of_a_pattern(pattern) {
                if let Some(own) = own
                    && self.strict_check_member_named((&part, name), own, &held)
                {
                    return;
                }
                if is_pattern(self.ast, target) || is_binding_pattern(self.ast, target) {
                    let mut way = way.clone();
                    way.push(Some(part));
                    pending.push((target, way));
                }
            }
        }
    }

    /// The pattern of `node`, the value that it takes apart, and the way to what it is of: of a
    /// loop's, each element.
    fn pattern_over(&self, node: Node) -> Option<(Node, Node, Way)> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::VariableDeclaration if is_binding_pattern(ast, node.name(ast)) => {
                let value = node.initializer(ast);
                if value.is_some() {
                    return Some((node.name(ast), value, Way::new()));
                }
                let turn = node.parent(ast).parent(ast);
                (turn.kind(ast) == SyntaxKind::ForOfStatement).then(|| {
                    let each = Some(Part::Element);
                    (node.name(ast), turn.expression(ast), vec![each])
                })
            }
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && is_pattern(ast, node.left(ast)) =>
            {
                Some((node.left(ast), node.right(ast), Way::new()))
            }
            _ => None,
        }
    }

    /// The parts that `pattern` takes of its value, each with the node that names it and what
    /// it is given to: none of a rest, nor of a name that is not known.
    fn parts_of_a_pattern(&mut self, pattern: Node) -> Vec<(Part, Node, Node)> {
        let ast = self.ast;
        let is_declared = is_binding_pattern(ast, pattern);
        let is_of_members = matches!(
            pattern.kind(ast),
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ObjectLiteralExpression
        );
        let parts: Vec<Node> = if is_of_members && !is_declared {
            pattern.properties(ast).iter().collect()
        } else {
            pattern.elements(ast).iter().collect()
        };
        let mut found = Vec::new();
        for (position, part) in parts.into_iter().enumerate() {
            let target = if !is_declared {
                target_of(ast, part).unwrap_or(Node::NIL)
            } else if part.kind(ast) == SyntaxKind::BindingElement
                && part.dot_dot_dot_token(ast).is_nil()
            {
                part.name(ast)
            } else {
                Node::NIL
            };
            if target.is_nil()
                || matches!(
                    part.kind(ast),
                    SyntaxKind::SpreadAssignment | SyntaxKind::SpreadElement
                )
            {
                continue;
            }
            if !is_of_members {
                found.push((self.element_at(position), Node::NIL, target));
                continue;
            }
            let name = if is_declared && part.property_name(ast).is_some() {
                part.property_name(ast)
            } else {
                part.name(ast)
            };
            let is_known = matches!(
                name.kind(ast),
                SyntaxKind::Identifier | SyntaxKind::NumericLiteral
            ) || is_string_literal_like(ast, name);
            if is_known {
                found.push((Part::Member(name.text_name(ast)), name, target));
            }
        }
        found
    }

    /// Whether the member `part` that the pattern's `name` reads is none of a type that a holder
    /// of `held` gives the value, whose type is TypeScript's `own`: it is reported then.
    fn strict_check_member_named(
        &mut self,
        (part, name): (&Part, Node),
        own: TypeId,
        held: &[HeldPart],
    ) -> bool {
        let Part::Member(member) = part else {
            return false;
        };
        // (TypeScript has the error of a member that its own type has not.)
        if name.is_nil() || self.is_never(own) || !self.has_the_member(own, member, false) {
            return false;
        }
        for held in held {
            for place in self.types_of_an_element(held, own) {
                if self.has_the_member(place, member, false) {
                    continue;
                }
                let place = self.type_to_string_exported(place);
                let error = new_diagnostic_for_node(
                    self.ast,
                    name,
                    diag::Property_0_does_not_exist_on_type_1,
                    args![self.ast.names.text(member).to_string(), place],
                );
                self.report_of_an_empty_array(vec![error], Some(ARRAY_INVARIANCE), None);
                return true;
            }
        }
        false
    }

    /// Whether `held` is an element of an empty array, and the whole of a value that is surely
    /// told.
    pub(super) fn is_an_element(&self, held: &HeldPart) -> bool {
        held.way.is_empty()
            && self.is_never(held.own)
            && !held.is_unsure
            && !held.is_cast
            && held.holder != Holder::NoOne
    }

    /// The check that what gives `access`, an element of the array `held`, a value otherwise than
    /// by an `=` gives it one of the type that its holder has.
    pub(super) fn strict_check_put_otherwise(&mut self, access: Node, held: &HeldPart) -> Outcome {
        let place = (access, None);
        for put in self.puts_otherwise(access) {
            let outcome = match held.holder {
                Holder::Readers(reader) => {
                    let element = self.get_base_type_of_literal_type(put.ty);
                    self.strict_check_added((reader, element, Use::Adds), put.value, place)
                }
                _ => {
                    let array = self.members_of_a_value(held.place, held.own);
                    let Some(slot) = self.type_of_the_part(array, &[Part::Element]) else {
                        return Outcome::Held;
                    };
                    if !self.is_type_assignable_to(put.ty, slot) {
                        let apart = Apart::Unassignable(put.ty, slot);
                        self.report_apart(apart, put.value, place, None)
                    } else if put.is_made {
                        Outcome::Held
                    } else {
                        let value = (put.value, put.steps.as_slice());
                        self.strict_check_empties((slot, RunOf::Plain), value, place, None)
                    }
                }
            };
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// What a pattern, a loop or an operator's assignment gives `access`.
    pub(super) fn puts_otherwise(&mut self, access: Node) -> Vec<Put> {
        let ast = self.ast;
        let around = access.parent(ast);
        let is_made = match around.kind(ast) {
            SyntaxKind::BinaryExpression => self.made_by_the_assignment(access).is_some(),
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                is_assignment_target(ast, access)
            }
            _ => false,
        };
        if is_made {
            let ty = self.type_of_value(around);
            return (ty.is_some().then(|| Put {
                value: around,
                steps: Vec::new(),
                ty,
                is_made,
            }))
            .into_iter()
            .collect();
        }
        if !is_assignment_target(ast, access) {
            return Vec::new();
        }
        let Some(taken) = self.values_taken(access, Wanted::All) else {
            return Vec::new();
        };
        let mut puts = Vec::new();
        for part in taken.iter() {
            let whole = self.type_of_value(part.value);
            let ty = self.part_of_type(whole, &part.unwritten);
            if ty.is_some() {
                puts.push(Put {
                    value: part.value,
                    steps: part.unwritten.clone(),
                    ty,
                    is_made,
                });
            }
        }
        puts
    }
}
