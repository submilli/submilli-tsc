//! Which object a write is of, where that is not the value of the predicate,
//! nor a part of it, and whether it is ever run.
//!
//! - **By the values of a member's type** ([`Rules::are_apart`]): a write of an
//!   `a` that is declared as a number is of no `a` that a test found to be a
//!   string. That is told of what holds primitives alone, and not of the object
//!   itself: a cast, an `in`, or what a guard or a kind told before a write may
//!   have it held at a type that it is no longer of.
//! - **By its place** ([`Rules::note_late`]): `v.u.a = (v.u = other, "x")` writes
//!   into the object that `v.u` was before its right side ran (I-2154).
//! - **By where it is** ([`Rules::reached`]): past `if (DEBUG)`, of a
//!   `const` that is `false`, it never runs.
//!
//! What it does not own: how far a write goes (`writes`).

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::{Act, Effect, Key, Levels, PRIMITIVE, Place, Slots, Writes, is_index};
use crate::asserted::tests_asserted;
use crate::ast::{Ast, is_access_expression, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::past_negations;
use crate::prelude::{
    FlowFlags, FlowNodeId, Name, Node, SymbolFlags, SyntaxKind, TypeData, TypeFlags, TypeId,
};

/// The pairs of the members of two unions that are compared one by one.
const PAIRS: usize = 1 << 8;

/// Whether a write of `key` may be of the member `name`.
fn may_name(ast: &Ast, key: Key, name: Name) -> bool {
    match key {
        Key::Named(written) => written == name,
        Key::Element => is_index(ast.names.text(&name)),
        Key::Any => true,
    }
}

impl Rules<'_, '_, '_> {
    /// Whether no value is of both types: none is a primitive of the one that
    /// the other has not, nor an object. (Two object types that are not
    /// comparable may be one object's: `{ q: number }` and `{ t: string }`,
    /// I-2156.)
    fn are_apart(&mut self, first: TypeId, second: TypeId) -> bool {
        // (Whatever their type parameters stand for.)
        let first = self.checker.get_permissive_instantiation(first);
        let second = self.checker.get_permissive_instantiation(second);
        let firsts = self.parts_of(first, TypeFlags::UNION);
        let seconds = self.parts_of(second, TypeFlags::UNION);
        let is_told = |rules: &Self, ty: &TypeId| {
            !rules
                .checker
                .ty(*ty)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN | TypeFlags::INSTANTIABLE)
        };
        if !firsts.iter().chain(&seconds).all(|ty| is_told(self, ty)) {
            return false;
        }
        let is_primitive = |rules: &Self, ty: TypeId| {
            rules
                .parts_of(ty, TypeFlags::INTERSECTION)
                .iter()
                .any(|&part| rules.checker.ty(part).flags.intersects(PRIMITIVE))
        };
        if firsts.len().saturating_mul(seconds.len()) > PAIRS {
            return firsts.iter().chain(&seconds).all(|&part| {
                let flags = self.checker.ty(part).flags;
                is_primitive(self, part) && !flags.intersects(TypeFlags::ENUM_LIKE)
            }) && self.pay(firsts.len().saturating_mul(seconds.len()) / 4)
                && !self.checker.are_types_comparable(first, second);
        }
        firsts.iter().all(|&first| {
            seconds.iter().all(|&second| {
                (is_primitive(self, first) || is_primitive(self, second))
                    && !self.may_be_equal(first, second)
            })
        })
    }

    /// Whether a member of an enum of the one type may be a value of the other,
    /// though TypeScript compares the two never.
    pub(super) fn may_share_enum_value(&mut self, first: TypeId, second: TypeId) -> bool {
        let is_enum = |rules: &Self, ty: &TypeId| {
            let flags = rules.checker.ty(*ty).flags;
            flags.intersects(TypeFlags::ENUM_LIKE)
        };
        let firsts = self.parts_of(first, TypeFlags::UNION);
        let seconds = self.parts_of(second, TypeFlags::UNION);
        if !firsts.iter().chain(&seconds).any(|ty| is_enum(self, ty)) {
            return false;
        }
        let pairs = firsts.len().saturating_mul(seconds.len());
        if pairs > PAIRS || !self.pay(pairs / 16) {
            return true;
        }
        firsts.iter().any(|&first| {
            seconds.iter().any(|&second| {
                (is_enum(self, &first) || is_enum(self, &second))
                    && self.may_be_equal(first, second)
            })
        })
    }

    /// Whether a value of the one type, a primitive or not, may be one of the
    /// other: of two enums by what their members are, as no value tells which it
    /// is of.
    fn may_be_equal(&mut self, first: TypeId, second: TypeId) -> bool {
        let flags = [first, second].map(|ty| {
            let parts = self.parts_of(ty, TypeFlags::INTERSECTION);
            parts.iter().fold(TypeFlags::NONE, |flags, &part| {
                flags.union(self.checker.ty(part).flags)
            })
        });
        if !flags.iter().any(|of| of.intersects(TypeFlags::ENUM_LIKE)) {
            return self.checker.are_types_comparable(first, second);
        }
        let values = [first, second].map(|ty| match &self.checker.ty(ty).data {
            TypeData::Literal(literal) => literal.value.as_ref(),
            _ => None,
        });
        if let [Some(first), Some(second)] = values {
            return first == second;
        }
        // (An object type may have primitives too: `{ length: number }`.)
        if !flags.iter().all(|of| of.intersects(PRIMITIVE)) {
            return self.checker.are_types_comparable(first, second);
        }
        [TypeFlags::NUMBER_LIKE, TypeFlags::STRING_LIKE]
            .into_iter()
            .any(|kind| flags.iter().all(|of| of.intersects(kind)))
    }

    /// Whether `effect` may write a member named in `path`, of the type that
    /// `held`, if given, has for it: where the types of the program tell the
    /// members of an object, it is none that is declared with a type which has no
    /// value of the member's. They do not past an `unknown` or a cast.
    pub(super) fn may_be_of(
        &mut self,
        effect: Effect,
        path: &[Name],
        held: Option<&[Option<TypeId>]>,
    ) -> bool {
        let ast = self.ast;
        let is_told = !effect.through_cast && effect.cast_from.is_none();
        path.iter().enumerate().any(|(at, &name)| {
            may_name(ast, effect.key, name)
                && held
                    .and_then(|held| held.get(at).copied().flatten())
                    .zip(effect.target.filter(|_| is_told))
                    .is_none_or(|(held, target)| !self.are_apart(target, held))
        })
    }

    /// Whether `act` may write a member that the type of the members `named` has,
    /// by what each is declared with. `apart` are the types of the body that were
    /// asked about, each two with whether no value is of both.
    pub(super) fn may_be_held(
        &mut self,
        act: &Act,
        named: &Slots,
        apart: &mut FxHashMap<(TypeId, TypeId), bool>,
    ) -> bool {
        let ast = self.ast;
        let Some(writes) = self.writes_of(act.doing, act.through_cast) else {
            return true;
        };
        named.over
            || writes.into_iter().any(|effect| {
                let target = effect
                    .target
                    .filter(|_| !effect.through_cast && effect.cast_from.is_none());
                named.held.iter().any(|slot| match slot.place {
                    Place::Named(name) if effect.cut.is_none() => {
                        may_name(ast, effect.key, name)
                            && target.is_none_or(|target| {
                                !*apart
                                    .entry((target, slot.wanted))
                                    .or_insert_with(|| self.are_apart(target, slot.wanted))
                            })
                    }
                    _ => true,
                })
            })
    }

    /// Raises in `levels`, those of `acts`, each assignment to a member of a
    /// part of a value (`v.u.a = x`) where what is evaluated once that part is
    /// read may put another in its place, to the level of that: past it the
    /// member is what this one left, which [`Writes::is_late`] tells.
    pub(super) fn note_late(
        &mut self,
        undone: &mut Writes,
        acts: &[Act],
        levels: &mut [(Levels, bool)],
    ) {
        let ast = self.ast;
        let mut by_place: Vec<(i32, usize)> = acts
            .iter()
            .enumerate()
            .filter_map(|(index, act)| act.at.map(|at| (at.pos(ast), index)))
            .collect();
        by_place.sort_unstable();
        for (index, act) in acts.iter().enumerate() {
            let Some(target) = act.target.filter(|_| !act.given) else {
                continue;
            };
            let path = self.holders_of(target);
            if path.is_empty() {
                continue;
            }
            for part in evaluated_past(ast, target) {
                let first = by_place.partition_point(|&(at, _)| at < part.pos(ast));
                let within = by_place.get(first..).unwrap_or_default();
                for &(at, other) in within {
                    if at >= part.end(ast) {
                        break;
                    }
                    if other == index || !self.pay(1) {
                        continue;
                    }
                    let Some(replacing) = acts.get(other) else {
                        continue;
                    };
                    let replaces = self
                        .writes_of(replacing.doing, replacing.through_cast)
                        .is_none_or(|writes| {
                            writes.into_iter().any(|effect| {
                                path.iter().any(|name| {
                                    name.is_none_or(|name| may_name(ast, effect.key, name))
                                })
                            })
                        });
                    let Some(&(inner, fills)) = levels.get(other).filter(|_| replaces) else {
                        continue;
                    };
                    undone.late.insert(target);
                    if let Some((own, own_fills)) = levels.get_mut(index) {
                        *own = own.max(inner);
                        *own_fills |= fills;
                    }
                }
            }
        }
    }

    /// The names of the members that hold the member `target`, from what its path
    /// starts at (`u` of `v.u.a`); none for one that is not told.
    fn holders_of(&mut self, target: Node) -> Vec<Option<Name>> {
        let ast = self.ast;
        let mut names = Vec::new();
        let mut at = target;
        while let Some(object) = is_access_expression(ast, at).then(|| at.expression(ast)) {
            at = object;
            while matches!(
                at.kind(ast),
                SyntaxKind::ParenthesizedExpression
                    | SyntaxKind::NonNullExpression
                    | SyntaxKind::AsExpression
                    | SyntaxKind::TypeAssertionExpression
                    | SyntaxKind::SatisfiesExpression
            ) {
                at = at.expression(ast);
            }
            if is_access_expression(ast, at) {
                let (name, known) = self.checker.get_accessed_property_name(at);
                names.push(known.then_some(name));
            }
        }
        names
    }

    /// Those of the flow nodes `met`, all on the ways back from some places, that
    /// a run of the body comes to; none where it may come to each.
    pub(super) fn reached(&mut self, met: &FxHashSet<FlowNodeId>) -> Option<FxHashSet<FlowNodeId>> {
        let never: FxHashSet<FlowNodeId> = met
            .iter()
            .copied()
            .filter(|&at| self.is_never_taken(at))
            .collect();
        if never.is_empty() {
            return None;
        }
        let mut after: FxHashMap<FlowNodeId, Vec<FlowNodeId>> = FxHashMap::default();
        let mut stack = Vec::new();
        for &at in met.iter().filter(|at| !never.contains(at)) {
            let before = self.flows_before(at);
            if before.is_empty() || before.iter().any(|before| before.is_nil()) {
                stack.push(at);
            }
            for before in before {
                // (Of those that were not met, nothing is told.)
                if before.is_some() && !met.contains(&before) {
                    stack.push(at);
                }
                after.entry(before).or_default().push(at);
            }
        }
        let mut reached: FxHashSet<FlowNodeId> = FxHashSet::default();
        while let Some(at) = stack.pop() {
            if reached.insert(at)
                && let Some(after) = after.get(&at)
            {
                stack.extend(after.iter().copied());
            }
        }
        Some(reached)
    }

    /// Whether the flow node `at` is the way of a test that never comes out so:
    /// of a `const` that is written `true` or `false`.
    fn is_never_taken(&mut self, at: FlowNodeId) -> bool {
        let ast = self.ast;
        let data = at.get_flow(ast);
        if let Some(condition) = self.condition_asserted(data) {
            let tests = tests_asserted(ast, condition);
            return tests
                .into_iter()
                .any(|(tested, outcome)| self.is_never_so(tested, outcome));
        }
        if !data.flags.intersects(FlowFlags::CONDITION)
            || data.flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY)
        {
            return false;
        }
        let outcome = data.flags.intersects(FlowFlags::TRUE_CONDITION);
        self.is_never_so(data.node, outcome)
    }

    /// Whether the test `tested` never has the outcome `outcome`: a `const` that is
    /// written the other.
    fn is_never_so(&mut self, tested: Node, outcome: bool) -> bool {
        let ast = self.ast;
        let (tested, Some(outcome)) = past_negations(ast, tested, Some(outcome)) else {
            return false;
        };
        if tested.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(tested);
        self.value_of_const(symbol)
            .is_some_and(|value| match value.kind(ast) {
                SyntaxKind::TrueKeyword => !outcome,
                SyntaxKind::FalseKeyword => outcome,
                _ => false,
            })
    }
}

/// What an assignment to the member `target` evaluates once it has read what
/// holds the member: the keys of `target`, and the value it is given, or the
/// default of its part of a pattern (whose own value is there before).
fn evaluated_past(ast: &Ast, target: Node) -> Vec<Node> {
    let mut parts = Vec::new();
    let mut at = target;
    while is_access_expression(ast, at) || at.kind(ast) == SyntaxKind::NonNullExpression {
        if at.kind(ast) == SyntaxKind::ElementAccessExpression {
            parts.push(at.argument_expression(ast));
        }
        at = skip_parentheses(ast, at.expression(ast));
    }
    let mut whole = target;
    let mut write = target.parent(ast);
    while matches!(
        write.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        whole = write;
        write = write.parent(ast);
    }
    if write.kind(ast) == SyntaxKind::BinaryExpression && write.left(ast) == whole {
        parts.push(write.right(ast));
    }
    parts
}
