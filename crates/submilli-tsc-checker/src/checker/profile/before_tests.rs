//! Row `narrowed-reference-own-type` (the operator's O-435, D-1448; PRF-112):
//! the type a name or a path had before a test narrowed it to a narrower
//! array or shape.
//!
//! `if (row.every((c) => c !== null)) { return render(row); }` of a `row:
//! Cell[]` narrows `row` to a `string[]`, which rows `array-invariance`
//! (O-20) and `writable-member-invariance` (O-21) hold to no `Cell[]`, as a
//! write through one is none of the other's. But `row` is the `Cell[]` it was
//! at the line before: a test tells more of a value and makes no new one. So
//! where the strict assignability of a value fails by a hook, a reference in it
//! is related by the type it had before its tests, or by both types where its
//! place asks for each (`{ all: row, full: row }`): [`super::fresh_values`]
//! builds the value's type of its parts.
//!
//! That type is what a flow walk of its own gives
//! ([`WalkKind::BeforeTests`]): one in which a test picks the members of a
//! union, as in any other, and a type it makes of a member (the `string[]` of a
//! `Cell[]`) that is not assignable to that member leaves the member itself.
//! A value of an `unknown` or a primitive type is held at no place of that
//! type, so what a test makes of one stays: a `string[]` that a guard says of an
//! `unknown` was no `Cell[]`.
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

use super::WalkKind;
use super::relations::RunOf;
use crate::prelude::*;

impl<'a> Checker<'a> {
    /// [`Checker::type_before_tests`] of `value`, a part of a site's value; none
    /// where it is what a path or a call reads a member of, which is built for
    /// what it holds alone (each prefix of a path would else be walked again).
    pub(super) fn type_before_tests_of_part(&mut self, value: Node) -> Option<TypeId> {
        let ast = self.ast;
        let mut part = value;
        loop {
            let around = part.parent(ast);
            match around.kind(ast) {
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    if around.expression(ast) == part =>
                {
                    return None;
                }
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => part = around,
                _ => return self.type_before_tests(value),
            }
        }
    }

    /// The type of the reference `reference` as it was before the tests that
    /// narrowed it; none where they leave its type as it is, of what is no
    /// name or path, and while a check resolves types.
    pub(super) fn type_before_tests(&mut self, reference: Node) -> Option<TypeId> {
        if !self.strict_check.deciding
            || !matches!(
                reference.kind(self.ast),
                SyntaxKind::Identifier
                    | SyntaxKind::ThisKeyword
                    | SyntaxKind::PropertyAccessExpression
                    | SyntaxKind::ElementAccessExpression
            )
        {
            return None;
        }
        let stated = self.type_of_value(reference);
        if self.is_all_primitive(stated) {
            return None;
        }
        let around = self.strict_check.before_tests.replace(reference);
        let before = self.check_again(reference, None);
        self.strict_check.before_tests = around;
        (before != stated).then_some(before)
    }

    /// Whether a test may have narrowed the name `name`, or the path that it
    /// begins: what is read there has another type than the variable, or the
    /// path's last member, is declared with. (Checked again as an error's
    /// elaboration checks a value's parts: a hook made the site's relation
    /// fail.)
    pub(super) fn is_narrowed(&mut self, name: Node) -> bool {
        let ast = self.ast;
        let mut path = name;
        loop {
            let around = path.parent(ast);
            if !matches!(
                around.kind(ast),
                SyntaxKind::PropertyAccessExpression
                    | SyntaxKind::ElementAccessExpression
                    | SyntaxKind::ParenthesizedExpression
                    | SyntaxKind::NonNullExpression
            ) || around.expression(ast) != path
            {
                break;
            }
            path = around;
        }
        while matches!(
            path.kind(ast),
            SyntaxKind::NonNullExpression | SyntaxKind::ParenthesizedExpression
        ) {
            path = path.expression(ast);
        }
        if !path.flow_node(ast).is_some() {
            return false;
        }
        let stated = self.type_of_value(path);
        if self.is_all_primitive(stated) {
            return false;
        }
        let declared = match path.kind(ast) {
            SyntaxKind::Identifier => {
                let variable = self.get_resolved_symbol(path);
                self.get_type_of_symbol(variable)
            }
            SyntaxKind::PropertyAccessExpression => {
                let receiver = self.type_of_value(path.expression(ast));
                let member = path.name(ast).text_name(ast);
                // (Nil of no such member, and so another type.)
                self.get_type_of_property_of_type(receiver, &member)
            }
            _ => return true,
        };
        declared != stated
    }

    /// Which walk of `reference` one asked as `asked` is: the reference whose
    /// type before its tests is asked has a walk of its own, and so has one whose
    /// values are asked ([`Checker::walk_of_objects`], O-26).
    pub(crate) fn hook_walk_before_tests(&self, reference: Node, asked: WalkKind) -> WalkKind {
        if self.strict_check.before_tests == Some(reference) {
            WalkKind::BeforeTests
        } else {
            self.walk_of_objects(reference).unwrap_or(asked)
        }
    }

    /// Row `narrowed-reference-own-type` (O-435): what a test that narrows
    /// `before` to `after` leaves in the walk `f`: `after`, but in the walk of
    /// a reference before its tests, where each type of `after` that is not
    /// assignable to the member of `before` it is made of, by `submilli` mode's
    /// assignability, is that member.
    #[inline]
    pub(crate) fn hook_type_before_test(
        &mut self,
        f: &FlowState<'a>,
        before: TypeId,
        after: TypeId,
    ) -> TypeId {
        if f.walk == WalkKind::BeforeTests && before != after {
            self.type_a_test_was_of(before, after)
        } else {
            after
        }
    }

    // (In a function of its own, so that its locals are in no frame of the
    // walk.)
    #[inline(never)]
    fn type_a_test_was_of(&mut self, before: TypeId, after: TypeId) -> TypeId {
        if let Some(&known) = self.strict_check.tested_types.get(&(before, after)) {
            return known;
        }
        let held = self.union_members(before);
        let kept: FxHashSet<TypeId> = held.iter().copied().collect();
        let mut types = Vec::new();
        let mut decided = true;
        for narrowed in self.union_members(after) {
            if kept.contains(&narrowed) || self.is_all_primitive(narrowed) {
                types.push(narrowed);
                continue;
            }
            // (The value may be of a member that takes the narrowed type as
            // it is beside one that does not: it is then of either.)
            let (mut made, mut stays) = (false, false);
            for &member in &held {
                if self.is_all_primitive(member) || !self.is_type_assignable_to(narrowed, member) {
                    continue;
                }
                let related = self.strict_assignable(narrowed, member, RunOf::Plain);
                decided &= related.is_some();
                if related == Some(false) {
                    types.push(member);
                    made = true;
                } else {
                    stays = true;
                }
            }
            if stays || !made {
                types.push(narrowed);
            }
        }
        let was = self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL);
        if decided {
            self.strict_check.tested_types.insert((before, after), was);
        }
        was
    }
}
