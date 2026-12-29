//! A write that gives a member what it has (I-900, PRF-213): `w.u = v.u`, where
//! the type of the predicate names one member `u` alone, and that of `v`. The
//! object `w` is then `v`, which has its own member again, or one of which the
//! type names no `u`. So nothing that was tested is undone.
//!
//! Of a name that was given the member before (`const u = v.u; w.u = u`), this
//! holds only while nothing else in the body writes what the type names, as the
//! value may have another member by then.
//!
//! What it does not own: what any other write undoes (`predicate_rules::writes`).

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

use super::{Act, Levels};
use crate::ast::is_optional_chain;
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_marks, write_of};
use crate::prelude::{Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The places of a type that are looked at for the member's name: past them, it
/// may be anywhere.
const PLACES: usize = 256;
/// The names, each given what the one before it is, that a member is read by.
const NAMES: usize = 4;

/// Whether a write gives a member what it has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Again {
    No,
    /// It does.
    Read,
    /// It does unless another write came between: what is given has a name.
    ByName,
}

impl Rules<'_, '_, '_> {
    /// Takes from `levels`, those of the writes `acts`, what is of a write that
    /// gives a member of the value `value`, of the type `ty`, what it has.
    pub(super) fn leave_written_again(
        &mut self,
        acts: &[Act],
        levels: &mut [(Levels, bool)],
        (value, ty): (Option<SymbolId>, TypeId),
    ) {
        let mut by_name = Vec::new();
        let mut is_other = false;
        for (act, known) in acts.iter().zip(levels.iter_mut()) {
            if known.0.is_none() {
                continue;
            }
            match self.gives_again(act, value, ty) {
                Again::Read => *known = (Levels::default(), false),
                Again::ByName => by_name.push(known),
                Again::No => is_other = true,
            }
        }
        if !is_other {
            for known in by_name {
                *known = (Levels::default(), false);
            }
        }
    }

    fn gives_again(&mut self, act: &Act, value: Option<SymbolId>, ty: TypeId) -> Again {
        let ast = self.ast;
        let (Some(value), Some(target)) = (value, act.target) else {
            return Again::No;
        };
        let target = past_marks(ast, target);
        let Some(write) = write_of(ast, target).filter(|write| {
            write.kind(ast) == SyntaxKind::BinaryExpression
                && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        }) else {
            return Again::No;
        };
        if target.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return Again::No;
        }
        let Some((path, is_named)) = self.path_given(write.right(ast), value) else {
            return Again::No;
        };
        let member = target.name(ast).text_name(ast);
        if path.last() != Some(&member) || !self.is_named_once(ty, member, &path) {
            return Again::No;
        }
        if is_named { Again::ByName } else { Again::Read }
    }

    /// The names of the members from the value `value` (`NIL` for `this`) to what
    /// `node` reads, and whether it is by a name that was given one.
    fn path_given(&mut self, node: Node, value: SymbolId) -> Option<(Vec<Name>, bool)> {
        let ast = self.ast;
        let mut path = Vec::new();
        let mut names = 0_usize;
        let mut at = past_casts(ast, node);
        loop {
            match at.kind(ast) {
                SyntaxKind::PropertyAccessExpression if !is_optional_chain(ast, at) => {
                    path.push(at.name(ast).text_name(ast));
                    at = past_casts(ast, at.expression(ast));
                }
                SyntaxKind::ThisKeyword if value == SymbolId::NIL => break,
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(at);
                    if symbol != SymbolId::NIL && symbol == value {
                        break;
                    }
                    names = names.checked_add(1).filter(|&names| names <= NAMES)?;
                    at = past_casts(ast, self.value_of_const(symbol)?);
                }
                _ => return None,
            }
        }
        path.reverse();
        Some((path, names > 0))
    }

    /// Whether the type `ty` names a member `name` at `path` alone: in no element
    /// of an array, and no other member of whatever name.
    fn is_named_once(&mut self, ty: TypeId, name: Name, path: &[Name]) -> bool {
        const PARTS: TypeFlags = TypeFlags::UNION.union(TypeFlags::INTERSECTION);
        let mut left = PLACES;
        // Each type, with the names of the members to it, where they tell one place.
        let mut stack = vec![(ty, Some(Vec::new()))];
        while let Some((ty, place)) = stack.pop() {
            let Some(fewer) = left.checked_sub(1).filter(|_| self.pay(1)) else {
                return false;
            };
            left = fewer;
            let flags = self.checker.ty(ty).flags;
            if flags.intersects(PARTS) {
                let parts = self.parts_of(ty, PARTS);
                stack.extend(parts.into_iter().map(|part| (part, place.clone())));
                continue;
            }
            if flags.intersects(TypeFlags::INSTANTIABLE) {
                return false;
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                continue;
            }
            if self.checker.is_array_or_tuple_type(ty) {
                let elements = self.checker.type_arguments_of(ty).to_vec();
                stack.extend(elements.into_iter().map(|element| (element, None)));
                continue;
            }
            let symbol = self.checker.ty(ty).symbol;
            if symbol != SymbolId::NIL && self.is_declared_apart(symbol) {
                continue;
            }
            if !self.checker.get_index_infos_of_type(ty).is_empty() {
                return false;
            }
            for property in self.checker.get_properties_of_type(ty).to_vec() {
                let member = self.checker.sym(property).name;
                let place = place.as_ref().map(|place| {
                    let mut place = place.clone();
                    place.push(member);
                    place
                });
                if member == name && place.as_deref() != Some(path) {
                    return false;
                }
                stack.push((self.checker.get_type_of_symbol(property), place));
            }
        }
        true
    }
}
