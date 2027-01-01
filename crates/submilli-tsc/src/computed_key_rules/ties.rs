//! What ties the value that a computed name writes to the key, so that it is
//! the member's of the key's name though its type is not each member's: a
//! type of the key's own type parameter (`S[K]` by a `k: K`), and a read of a
//! member by the same key (`o[k]`, `o[k]!`, `o[k] ?? d`, and a `const` of one).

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

use super::writes::{By, Key};
use super::{RELATION, Rules};
use crate::ast::skip_parentheses;
use crate::copy_rules::const_value;
use crate::flow_walks::{is_settled, left_by_the_walk, walk_container};
use crate::prelude::{AccessFlags, Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};
use crate::type_parts::{recorded_type, union_members};

/// Most expressions that a value is followed through: its conditionals, its
/// `??`, and what each gives (51 values of 50 `??`). Past them it is asked by
/// its type.
const MOST_WAYS: usize = 101;
/// Most `const`s that a way of it is, each by another, and most type
/// parameters that the type of one is bounded by.
const MOST_CONSTS: usize = 10;

/// A way that a value is given.
#[derive(Clone, Copy)]
struct Given {
    value: Node,
    /// Whether it is the value where it is neither `undefined` nor `null`
    /// alone.
    is_present: bool,
    /// Whether a `const` holds it, and so may others.
    is_held: bool,
}

/// What a member's read comes through to the value.
#[derive(Clone, Copy)]
enum Passed {
    /// A `!`.
    Present,
    /// The read of a `const`.
    Const(Node, SymbolId),
}

impl Rules<'_, '_, '_> {
    /// Whether the type of the value of `key`, whose type is a type parameter,
    /// is of `expected` where that is given the name `name`. (A call may give
    /// it a union of names: TypeScript's own answer for an `S[K]` is kept.)
    pub(super) fn is_tied_by_type(&mut self, key: &Key, name: Name, expected: TypeId) -> bool {
        let Some(parameter) = key.names.parameter() else {
            return false;
        };
        let names = key.names.types_of(self.checker, self.ast, name);
        !names.is_empty()
            && names.into_iter().all(|name| {
                if !self.charge(RELATION) {
                    return true;
                }
                self.checker.begin_query();
                let mapper = self.checker.new_simple_type_mapper(parameter, name);
                let mut ty = key.ty;
                for _ in 0..MOST_CONSTS {
                    let there = self.checker.instantiate_type(ty, mapper);
                    if there != ty {
                        if !self.charge_instantiations() {
                            return true;
                        }
                        // (An object type's members are made as they are
                        // asked for.)
                        let is_told = self.is_told_of(there, expected);
                        return !self.charge_instantiations() || is_told;
                    }
                    // (A `V extends S[K]` is of what its bound is.)
                    let flags = self.checker.ty(ty).flags;
                    if !flags.intersects(TypeFlags::TYPE_PARAMETER) {
                        return false;
                    }
                    ty = self.checker.get_constraint_of_type(ty);
                    if ty.is_nil() {
                        return false;
                    }
                }
                false
            })
    }

    /// Whether the value of `key` is a member read by the same key, each way of
    /// it, and that of the name `name` is of `expected`.
    pub(super) fn is_tied_by_read(&mut self, key: &Key, name: Name, expected: TypeId) -> bool {
        let By::Name {
            value: Some(value), ..
        } = key.by
        else {
            return false;
        };
        let Some((_, variable)) = self.variable_of(key) else {
            return false;
        };
        let names = key.names.types_of(self.checker, self.ast, name);
        let mut is_tied = false;
        let mut pending = vec![Given {
            value,
            is_present: false,
            is_held: false,
        }];
        let mut left = MOST_WAYS;
        while let Some(way) = pending.pop() {
            let Some(less) = left.checked_sub(1).filter(|_| self.charge(RELATION)) else {
                return self.is_spent();
            };
            left = less;
            let Given {
                value,
                is_present,
                is_held,
            } = way;
            let value = skip_parentheses(self.ast, value);
            let Some(mut ty) = recorded_type(self.checker, value) else {
                return false;
            };
            if is_present {
                ty = self.checker.get_non_nullable_type(ty);
            }
            // (What a `const` holds, another may write to at a wider type than
            // the expression's own.)
            if (!is_held || self.is_primitive(ty)) && self.is_told_of(ty, expected) {
                continue;
            }
            if let Some(ways) = self.ways_from(value, way) {
                pending.extend(ways);
                continue;
            }
            if !is_held && self.takes_way_once(expected, value) {
                continue;
            }
            for &name in &names {
                match self.read_by_key(value, variable, name) {
                    Some(mut there) => {
                        if is_present {
                            there = self.checker.get_non_nullable_type(there);
                        }
                        if !self.is_told_of(there, expected) {
                            return false;
                        }
                        is_tied = true;
                    }
                    None => return self.is_spent(),
                }
            }
        }
        is_tied
    }

    /// The ways of the expression `value`, which is the one of `way`: of a
    /// conditional, of a `??`, and of a `const` of one of them; `None` of any
    /// other.
    fn ways_from(&mut self, value: Node, way: Given) -> Option<[Given; 2]> {
        let mut is_held = way.is_held;
        let mut at = value;
        for _ in 0..MOST_CONSTS {
            if at.kind(self.ast) != SyntaxKind::Identifier {
                break;
            }
            is_held = true;
            at = skip_parentheses(self.ast, const_value(self.checker, self.ast, at)?.1);
        }
        let to = |value, is_present| Given {
            value,
            is_present,
            is_held,
        };
        match at.kind(self.ast) {
            SyntaxKind::ConditionalExpression => Some([
                to(at.when_true(self.ast), way.is_present),
                to(at.when_false(self.ast), way.is_present),
            ]),
            SyntaxKind::BinaryExpression
                if at.operator_token(self.ast).kind(self.ast)
                    == SyntaxKind::QuestionQuestionToken =>
            {
                Some([
                    to(at.left(self.ast), true),
                    to(at.right(self.ast), way.is_present),
                ])
            }
            _ => None,
        }
    }

    /// The type of the expression `value`, a member read by the variable
    /// `variable`, where that is of the literal type `name`; `None` where it is
    /// no such read.
    fn read_by_key(&mut self, value: Node, variable: SymbolId, name: TypeId) -> Option<TypeId> {
        if let Some(&there) = self.tied.get(&(value, variable, name)) {
            return Some(there);
        }
        // The reads of `const`s that the value comes through, of the last one
        // first, and the `!`s of each.
        let mut steps = Vec::new();
        let mut at = value;
        let mut consts = 0_usize;
        let access = loop {
            at = skip_parentheses(self.ast, at);
            match at.kind(self.ast) {
                SyntaxKind::NonNullExpression => {
                    steps.push(Passed::Present);
                    at = at.expression(self.ast);
                }
                SyntaxKind::Identifier if consts < MOST_CONSTS => {
                    consts = consts.saturating_add(1);
                    let (symbol, held) = const_value(self.checker, self.ast, at)?;
                    steps.push(Passed::Const(at, symbol));
                    at = held;
                }
                SyntaxKind::ElementAccessExpression => break at,
                _ => return None,
            }
        };
        let by = skip_parentheses(self.ast, access.argument_expression(self.ast));
        let is_by_the_key = by.kind(self.ast) == SyntaxKind::Identifier
            && self.checker.get_resolved_symbol(by) == variable
            && is_settled(self.checker, by, variable);
        if !is_by_the_key {
            return None;
        }
        let object = recorded_type(self.checker, access.expression(self.ast))?;
        let mut there = self.member_of(object, name)?;
        let key = recorded_type(self.checker, by)?;
        let each = self.member_of(object, key);
        if self.may_be_narrowed(access, each) {
            there = self.left_at(access, None, there)?;
        }
        while let Some(step) = steps.pop() {
            there = match step {
                Passed::Present => self.checker.get_non_nullable_type(there),
                Passed::Const(read, symbol) => {
                    let declared = self.checker.get_type_of_symbol(symbol);
                    match self.may_be_narrowed(read, Some(declared)) {
                        true => self.left_at(read, Some(symbol), there)?,
                        false => there,
                    }
                }
            };
        }
        self.tied.insert((value, variable, name), there);
        Some(there)
    }

    /// The type of the member of a value of the type `object` by the key type
    /// `key`, where an `o?.[k]` may have none.
    fn member_of(&mut self, object: TypeId, key: TypeId) -> Option<TypeId> {
        self.checker.begin_query();
        let present = self.checker.get_non_nullable_type(object);
        let member = self.checker.get_indexed_access_type_or_undefined(
            present,
            key,
            AccessFlags::EXPRESSION_POSITION,
            Node::NIL,
            None,
        );
        if !self.charge_instantiations() || member.is_nil() {
            return None;
        }
        if present == object {
            return Some(member);
        }
        let missing = self.checker.undefined_type;
        Some(self.checker.get_union_type_exported(&[member, missing]))
    }

    /// Whether a test may leave less of the read `read` than the type
    /// `declared` that it is declared with. (TypeScript keeps an `O[K]` where
    /// one leaves less of its bound.)
    fn may_be_narrowed(&self, read: Node, declared: Option<TypeId>) -> bool {
        let Some(ty) = recorded_type(self.checker, read) else {
            return true;
        };
        let is_generic = self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INSTANTIABLE);
        is_generic || Some(ty) != declared
    }

    /// What the tests before the read `read`, of the variable `symbol` where it
    /// is of one, leave of it where it is of the type `ty`: TypeScript's own
    /// walk, had the value been declared so. `None` where no work is left for
    /// that, which is as long as what comes before it in the function that the
    /// walk goes back to the start of.
    fn left_at(&mut self, read: Node, symbol: Option<SymbolId>, ty: TypeId) -> Option<TypeId> {
        let function = match symbol {
            Some(symbol) => walk_container(self.checker, read, symbol),
            None => self.checker.get_control_flow_container(read),
        };
        let length = read.end(self.ast).saturating_sub(function.pos(self.ast));
        let length = usize::try_from(length).unwrap_or_default();
        if !self.charge(length.saturating_add(RELATION)) {
            return None;
        }
        Some(left_by_the_walk(
            self.checker,
            self.ast,
            (read, symbol),
            read,
            ty,
        ))
    }

    /// Whether each value of the type `ty` is a primitive one.
    fn is_primitive(&self, ty: TypeId) -> bool {
        let parts = union_members(self.checker, ty);
        let is_one = |part: TypeId| self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE);
        parts.into_iter().all(is_one)
    }

    /// Whether a value of the type `value` is of `expected`, where the type says
    /// what it is.
    fn is_told_of(&mut self, value: TypeId, expected: TypeId) -> bool {
        !self.checker.ty(value).flags.intersects(TypeFlags::ANY) && self.is_of(value, expected)
    }
}
