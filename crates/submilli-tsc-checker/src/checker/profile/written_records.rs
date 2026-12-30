//! What a write by a key onto the value of an `Object.assign` with a `Record`
//! may give it beside what TypeScript's signature has (I-2400, D-1587).
//!
//! A read of such a value by a key is of the named members' types too (row
//! `object-assign-record-source`, O-596), and its signature stays
//! TypeScript's, so that the value is a `Record<string, number>` wherever it is
//! given. What such a read gives may be written back by a key, `r[j] = r[i]`,
//! which TypeScript accepts, only where no one reads it by that signature:
//! where the program is followed to each use of the value, and none does
//! (`record_uses`). Everywhere else the write is an error, as the value would
//! hold a `string` where its type says a `number`.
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

use super::read_by_keys::HeldAtTarget;
use crate::prelude::*;

/// Most nodes read of the scope of one constant; past them it may be used in
/// any way.
pub(super) const NODES_OF_A_SCOPE: usize = 1 << 16;

impl Checker<'_> {
    /// The type of what the value that `target` writes by a key of the type
    /// `key` may hold there, where that is more than the `value` of its
    /// signature: the type of a read by such a key. `held` are the values of an
    /// `Object.assign` that it is one of.
    ///
    /// Of a target of an operator (`r[k]++`, `r[k] += 1`, `r[k] ||= 1`) it is
    /// what the operator reads, however the value is used: what it writes is
    /// made of what it read at the same key, or is its right side. That takes
    /// what a read gives only as an `=` does. Where the operator cannot be done
    /// on all that is held (a number's on a bigint, a `+=` on an object or on
    /// texts of some kinds alone) TypeScript's type stays, and the read of such
    /// a member throws.
    pub(super) fn held_beside_a_record(
        &mut self,
        target: Node,
        held: &[TypeId],
        (key, value): (TypeId, TypeId),
    ) -> Option<HeldAtTarget> {
        let ast = self.ast;
        let &[held] = held else {
            return None;
        };
        let writing = writing_of(ast, target)?;
        // What is written may be read by a member's name.
        let mut members = Vec::new();
        let mut are_primitive = true;
        for part in self.parts_of(held) {
            for property in self.get_properties_of_type(part) {
                if !self.is_told(property) && !self.type_stated_is_told(property) {
                    return None;
                }
                let member = self.get_type_of_symbol(property);
                let parts = self.members_of(member);
                are_primitive &= parts.into_iter().all(|part| {
                    let flags = self.ty(part).flags;
                    flags.intersects(TypeFlags::PRIMITIVE)
                        && !flags.intersects(TypeFlags::BIG_INT_LIKE | TypeFlags::ES_SYMBOL_LIKE)
                });
                if self.is_named_by_keys_of_type(property) && self.is_named_by(property, key) {
                    members.push(member);
                }
            }
        }
        let types: Vec<TypeId> = std::iter::once(value)
            .chain(members.iter().copied())
            .collect();
        let read = self.get_union_type(&types);
        if read == value {
            return None;
        }
        let mut takes_reads = || {
            let object = target.expression(ast);
            are_primitive
                && object.kind(ast) == SyntaxKind::Identifier
                && members
                    .iter()
                    .all(|&member| self.is_type_assignable_to(read, member))
                && self.is_read_by_keys_alone(object)
        };
        let (is_held, takes_reads) = match writing {
            Writing::Value => {
                let takes = takes_reads();
                (takes, takes)
            }
            Writing::Choice => (true, takes_reads()),
            Writing::Number => {
                let is_number = self.is_type_assignable_to_kind(value, TypeFlags::NUMBER_LIKE);
                (
                    is_number && self.is_done_by_an_operator(target, &members),
                    false,
                )
            }
        };
        is_held.then(|| HeldAtTarget {
            ty: read,
            takes_reads,
            beside_text: None,
        })
    }

    /// Whether the operator of numbers that writes `target` is done on a value
    /// of each of `members`, what the key may name, and gives one of its type.
    fn is_done_by_an_operator(&mut self, target: Node, members: &[TypeId]) -> bool {
        let mut left_out = TypeFlags::BIG_INT_LIKE | TypeFlags::ES_SYMBOL_LIKE;
        if is_target_of_a_sum(self.ast, target) {
            left_out |= TypeFlags::OBJECT;
        }
        let are_done = members.iter().all(|&member| {
            let mut parts = self.members_of(member).into_iter();
            parts.all(|part| !self.ty(part).flags.intersects(left_out))
        });
        are_done && self.member_beside_a_text(target, members).is_none()
    }

    /// The first of `members`, what the key of `target` may name, that has some
    /// texts and does not take every one, where a `+=` writes the target: what
    /// that joins to the member's text is no value of it.
    pub(super) fn member_beside_a_text(
        &mut self,
        target: Node,
        members: &[TypeId],
    ) -> Option<TypeId> {
        if !is_target_of_a_sum(self.ast, target) {
            return None;
        }
        members.iter().copied().find(|&member| {
            let has_texts = self
                .members_of(member)
                .into_iter()
                .any(|part| self.ty(part).flags.intersects(TypeFlags::STRING_LIKE));
            has_texts && !self.is_type_assignable_to(self.string_type, member)
        })
    }

    /// Whether the expression `key` is of the type `string` at every read, by
    /// the text: a variable of that written type that nothing narrows, or a
    /// string that is put together of what TypeScript has no value of. (A key
    /// of the type `number` reads a member of such a name alone, and the
    /// signature for every other.)
    pub(super) fn is_key_of_no_literal(
        &mut self,
        key: Node,
        keys: &mut FxHashSet<SymbolId>,
    ) -> bool {
        let ast = self.ast;
        let key = skip_parentheses(ast, key);
        match key.kind(ast) {
            SyntaxKind::Identifier => {
                if !self.is_of_a_keyword(key, &[SyntaxKind::StringKeyword]) {
                    return false;
                }
                let symbol = self.get_resolved_symbol(key);
                let known = &self.typed_facts.object_assign.never_narrowed;
                if known.contains(&symbol) {
                    return true;
                }
                // (A call that is not resolved yet may still tell nothing.)
                if keys.contains(&symbol) {
                    return false;
                }
                let is_never_narrowed = self.is_never_narrowed(key, NODES_OF_A_SCOPE);
                if is_never_narrowed {
                    let known = &mut self.typed_facts.object_assign.never_narrowed;
                    known.insert(symbol);
                } else {
                    keys.insert(symbol);
                }
                is_never_narrowed
            }
            SyntaxKind::AsExpression => key.type_(ast).kind(ast) == SyntaxKind::StringKeyword,
            // (TypeScript puts together a constant of no written type, and what
            // is made of such: `` `${c}` `` is the literal.)
            SyntaxKind::TemplateExpression => {
                key.template_spans(ast).nodes(ast).iter().any(|span| {
                    let part = skip_parentheses(ast, span.expression(ast));
                    let keywords = [SyntaxKind::StringKeyword, SyntaxKind::NumberKeyword];
                    part.kind(ast) == SyntaxKind::Identifier
                        && self.is_of_a_keyword(part, &keywords)
                })
            }
            // (`+` gives a `string` where a side is one, and no literal.)
            SyntaxKind::BinaryExpression => {
                key.operator_token(ast).kind(ast) == SyntaxKind::PlusToken
                    && [key.left(ast), key.right(ast)].into_iter().any(|side| {
                        let side = skip_parentheses(ast, side);
                        match side.kind(ast) {
                            SyntaxKind::StringLiteral
                            | SyntaxKind::NoSubstitutionTemplateLiteral
                            | SyntaxKind::TemplateExpression => true,
                            SyntaxKind::Identifier => {
                                self.is_of_a_keyword(side, &[SyntaxKind::StringKeyword])
                            }
                            _ => false,
                        }
                    })
            }
            _ => false,
        }
    }

    /// Whether the identifier `node` names a variable or a parameter whose
    /// written type is one of `keywords`.
    fn is_of_a_keyword(&mut self, node: Node, keywords: &[SyntaxKind]) -> bool {
        let ast = self.ast;
        let symbol = self.get_resolved_symbol(node);
        let declaration = self.sym(symbol).value_declaration;
        declaration.is_some()
            && matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            )
            && declaration.type_(ast).is_some()
            && keywords.contains(&declaration.type_(ast).kind(ast))
    }
}

/// Whether a `+=` writes the target `target`.
pub(super) fn is_target_of_a_sum(ast: &Ast, target: Node) -> bool {
    let by = get_assignment_target(ast, target);
    by.is_some()
        && by.kind(ast) == SyntaxKind::BinaryExpression
        && by.operator_token(ast).kind(ast) == SyntaxKind::PlusEqualsToken
}

/// What writes a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writing {
    /// An `=`, a pattern or a loop: any value.
    Value,
    /// A logical operator: what it reads, or any value.
    Choice,
    /// An operator that makes a number, or a text (`+=`), of what it reads.
    Number,
}

/// What writes the target `target`, where it is one of [`Writing`]'s.
fn writing_of(ast: &Ast, target: Node) -> Option<Writing> {
    let by = get_assignment_target(ast, target);
    if by.is_nil() {
        return None;
    }
    match by.kind(ast) {
        SyntaxKind::ForOfStatement => Some(Writing::Value),
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            Some(Writing::Number)
        }
        SyntaxKind::BinaryExpression => match by.operator_token(ast).kind(ast) {
            SyntaxKind::EqualsToken => Some(Writing::Value),
            SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => Some(Writing::Choice),
            _ => Some(Writing::Number),
        },
        _ => None,
    }
}
