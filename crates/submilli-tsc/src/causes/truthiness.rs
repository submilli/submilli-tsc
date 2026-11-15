//! The detectors of two causes of a value's truth (`docs/divergences.md`
//! §7): `and-falsy-operand` (O-129) and `object-type-truthiness` (O-131).

use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{Node, SyntaxKind, TypeFacts, TypeFlags, TypeId};

impl Scan<'_, '_> {
    /// `and-falsy-operand` (O-129): `a && b` whose left operand's type has
    /// a member whose falsy part the pin gives as `never` though a value
    /// of it may be falsy (`getDefinitelyFalsyPartOfType` is `never`, and
    /// its type facts hold `Falsy`: a type parameter's type, `unknown`,
    /// `{}`, a string mapping, an intersection with a primitive), or the
    /// type `number`, whose falsy part `0` leaves `NaN` out. The pin types
    /// the `&&` without that value; the row's rule gives it the union of
    /// both operands' types.
    pub(super) fn and_falsy_operand(&mut self) -> Result<(), CompilerFailure> {
        for node in self.of_kind(SyntaxKind::BinaryExpression) {
            if node.operator_token(self.ast).kind(self.ast) != SyntaxKind::AmpersandAmpersandToken {
                continue;
            }
            let left = node.left(self.ast);
            let Some(facts) = self.facts(left) else {
                continue;
            };
            let Some(member) = self
                .constituents(facts.ty)
                .into_iter()
                .find(|&member| self.falsy_left_out(member))
            else {
                continue;
            };
            let (operand, member) = (self.text(left), self.checker.type_to_string(member));
            self.found(
                Cause::AndFalsyOperand,
                node,
                format!(
                    "the left operand `{operand}` may be a falsy `{member}` the type leaves out"
                ),
            )?;
        }
        Ok(())
    }

    /// Whether the pin's falsy part of the type `member` leaves out a
    /// falsy value of it.
    fn falsy_left_out(&mut self, member: TypeId) -> bool {
        if member == self.checker.number_type {
            return true;
        }
        let falsy_part = self.checker.get_definitely_falsy_part_of_type(member);
        self.checker
            .ty(falsy_part)
            .flags
            .intersects(TypeFlags::NEVER)
            && self.checker.has_type_facts(member, TypeFacts::FALSY)
    }

    /// `object-type-truthiness` (O-131): a value whose truth or `typeof`
    /// is tested (a condition, `!`, the left operand of `&&` or `||`,
    /// `typeof`), of a type with a member (a type parameter's by its base
    /// constraint, as `getTypeFacts` reads it) that is an object type a
    /// `number`, `string`, `boolean` or `bigint` is assignable to and whose
    /// type facts say no value of it is falsy (`ObjectStrictFacts`; not
    /// `{}`). The pin takes such a value as always truthy and as an object
    /// to `typeof`; the row's rule gives the type `{}`'s facts.
    pub(super) fn object_type_truthiness(&mut self) -> Result<(), CompilerFailure> {
        let tested: Vec<Node> = self
            .nodes
            .iter()
            .copied()
            .filter(|&node| self.is_truth_or_kind_tested(node))
            .collect();
        for node in tested {
            let Some(facts) = self.facts(node) else {
                continue;
            };
            let Some(member) = self
                .constrained_constituents(facts.ty)
                .into_iter()
                .find(|&member| self.holds_a_primitive_as_an_object(member))
            else {
                continue;
            };
            let (value, member) = (self.text(node), self.checker.type_to_string(member));
            self.found(
                Cause::ObjectTypeTruthiness,
                node,
                format!(
                    "the truth or the kind of `{value}` is tested, and a primitive may be its `{member}`"
                ),
            )?;
        }
        Ok(())
    }

    /// Whether `member` is an object type that a primitive is assignable
    /// to, whose type facts say no value of it is falsy.
    fn holds_a_primitive_as_an_object(&mut self, member: TypeId) -> bool {
        if !self
            .checker
            .ty(member)
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
            || self.checker.has_type_facts(member, TypeFacts::FALSY)
        {
            return false;
        }
        let primitives = [
            self.checker.number_type,
            self.checker.string_type,
            self.checker.boolean_type,
            self.checker.bigint_type,
        ];
        primitives
            .into_iter()
            .any(|primitive| self.checker.is_type_assignable_to(primitive, member))
    }

    /// Whether the value of the expression `node` is tested for its truth
    /// or its kind: the condition of an `if`, a loop or `? :`, the operand
    /// of `!` or `typeof`, the left operand of `&&` or `||`, or the right
    /// one of an `&&` or `||` that is itself tested.
    fn is_truth_or_kind_tested(&self, node: Node) -> bool {
        if node.kind(self.ast) == SyntaxKind::ParenthesizedExpression {
            // The expression inside is the one tested.
            return false;
        }
        let mut node = node;
        while let Some((parent, child)) = self.up(node) {
            match parent.kind(self.ast) {
                SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                    return parent.expression(self.ast) == child;
                }
                SyntaxKind::ForStatement | SyntaxKind::ConditionalExpression => {
                    return parent.condition(self.ast) == child;
                }
                SyntaxKind::TypeOfExpression => return true,
                SyntaxKind::PrefixUnaryExpression => {
                    return parent.operator(self.ast) == SyntaxKind::ExclamationToken;
                }
                SyntaxKind::BinaryExpression
                    if matches!(
                        parent.operator_token(self.ast).kind(self.ast),
                        SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken
                    ) =>
                {
                    if parent.left(self.ast) == child {
                        return true;
                    }
                    node = parent;
                }
                _ => return false,
            }
        }
        false
    }
}
