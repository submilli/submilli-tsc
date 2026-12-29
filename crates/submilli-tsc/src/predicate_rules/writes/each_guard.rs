//! What the calls of guards show past a write that undoes others of them
//! (D-1269 (7)): `if (!hasX(v)) return false; o.a = null; return hasA(v);`.
//! The walk of a proof ends at each write that goes against the predicate's
//! type ([`Rules::type_past_writes`]), and so drops all that was tested before
//! it. Where that does not show the type, each guard is asked again by its
//! own type: a write of no member that this names leaves the value of it.
//! One walk is of the guards that the same writes undo, or fewer; each is true
//! of the value where the body returns, so the value is of all their types.
//! So is what a discriminant or an `in` tells of a declared union, where no
//! write takes a value from one of its types to another. The types of two
//! guards that are unions are joined kind by kind, where all their pairs are
//! too many (D-1472).
//!
//! What it does not own: what a write undoes for one type (`writes`).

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::{Asking, Level, Levels, Writes};
use crate::predicate_rules::members::Tests;
use crate::predicate_rules::{Rules, Subject};
use crate::prelude::{FlowFlags, FlowNodeId, LeftOutTests, Name, Node, TypeFlags, TypeId};

/// The types of guards of one body that are asked apart: of more, only the
/// walk of them all.
const TYPES: usize = 16;
/// The members of the product of two unions that is asked of: of a larger one,
/// only the pairs of one kind, or what all the members of a union have in common.
const PRODUCT: usize = 256;

/// The calls of the guards of one type, and the writes against it.
pub(in crate::predicate_rules) struct Guard {
    ty: TypeId,
    calls: Vec<Node>,
    undone: Writes,
}

/// The guards of a body, by their types; empty of one that has more types than
/// [`TYPES`].
pub(in crate::predicate_rules) struct Guards {
    held: Vec<Guard>,
    /// The types that no write takes a value from, of those asked about.
    lasting: FxHashMap<TypeId, bool>,
    /// Whether the value's declared type is a union.
    of_union: bool,
}

/// What is undone of what a guard tells where the body returns.
struct Undoing {
    /// The place of the guard in [`Guards::held`].
    index: usize,
    /// The flow nodes of the writes that do on the ways there, in order.
    cuts: Vec<FlowNodeId>,
    /// The names given a value before one.
    names: FxHashSet<Node>,
}

impl Undoing {
    /// Whether all that undoes this undoes `other`.
    fn is_within(&self, other: &Self) -> bool {
        // (Both are in order.)
        let mut others = other.cuts.iter();
        self.cuts.len() <= other.cuts.len()
            && self.cuts.iter().all(|at| others.any(|cut| cut == at))
            && self.names.is_subset(&other.names)
    }
}

impl Rules<'_, '_, '_> {
    /// The guards of `tests` in the body of `function`, of a value of the type
    /// `declared`.
    fn guards_by_type(&mut self, function: Node, declared: TypeId, tests: &Tests) -> Guards {
        let mut types: Vec<(TypeId, Vec<Node>)> = Vec::new();
        for &(call, ty) in &tests.guards {
            if let Some((_, calls)) = types.iter_mut().find(|(known, _)| *known == ty) {
                calls.push(call);
            } else {
                types.push((ty, vec![call]));
            }
        }
        if types.len() > TYPES {
            types.clear();
        }
        let flags = self.checker.ty(declared).flags;
        Guards {
            held: types
                .into_iter()
                .map(|(ty, calls)| Guard {
                    ty,
                    calls,
                    undone: self.writes_in(function, (declared, ty), tests),
                })
                .collect(),
            lasting: FxHashMap::default(),
            of_union: flags.intersects(TypeFlags::UNION),
        }
    }

    /// The types that the value `subject`, declared with the type `declared`
    /// and at first of the type `initial`, is of at `flow`, past the outcome
    /// `condition`, by the guards of `tests` that no write past them undoes.
    /// Where `kept`, by what they tell of the value; otherwise by what they
    /// leave of one that is of the predicate's type past all the writes.
    /// `known` are the guards by their types, once they were asked.
    pub(in crate::predicate_rules) fn types_by_each_guard(
        &mut self,
        (known, tests): (&mut Option<Guards>, &Tests),
        function: Node,
        (subject, declared): (&Subject, TypeId),
        (initial, kept): (TypeId, bool),
        (flow, condition): (FlowNodeId, Option<(Node, bool)>),
    ) -> Vec<TypeId> {
        let guards = known.get_or_insert_with(|| self.guards_by_type(function, declared, tests));
        // (What a guard's `false` leaves is undone by a write that may make
        // the value one of the guard's type. Of what is no union it leaves
        // all, or no value.)
        let by_fills = !kept || guards.of_union;
        let undoes = |levels: Levels| levels.value >= Level::Breaks || by_fills && levels.fills;
        if !self.pay_walk(function) {
            return Vec::new();
        }
        let mut types = Vec::new();
        types.extend(self.type_of_union(
            &mut guards.lasting,
            tests,
            function,
            (subject, declared),
            (initial, kept),
            (flow, condition),
        ));
        if guards.held.is_empty() {
            return types;
        }
        let ast = self.ast;
        let mut undoings: Vec<Undoing> = Vec::new();
        for (index, Guard { undone, .. }) in guards.held.iter().enumerate() {
            let within = condition.map_or(Levels::default(), |(value, _)| {
                self.levels_within(undone, value)
            });
            if undoes(undone.everywhere) || undoes(within) {
                continue;
            }
            // (Only the writes on the ways there count, and the names given a
            // value before one of them, or by one.)
            let mut cuts: Vec<FlowNodeId> = Vec::new();
            if undone.cuts.values().any(|&levels| undoes(levels)) {
                if !self.pay_walk(function) {
                    return types;
                }
                cuts = self
                    .all_before(undone, vec![flow])
                    .into_iter()
                    .filter(|at| undone.cuts.get(at).is_some_and(|&levels| undoes(levels)))
                    .collect();
                cuts.sort_unstable();
            }
            let names = self
                .all_before(undone, cuts.clone())
                .iter()
                .filter(|at| at.get_flow(ast).flags.intersects(FlowFlags::ASSIGNMENT))
                .map(|at| at.get_flow(ast).node)
                .filter(|name| undone.names.get(name).is_some_and(|&levels| undoes(levels)))
                .collect();
            undoings.push(Undoing { index, cuts, names });
        }
        for (at, undoing) in undoings.iter().enumerate() {
            // (The same walk as one before it.)
            let is_asked = undoings
                .iter()
                .take(at)
                .any(|other| other.cuts == undoing.cuts && other.names == undoing.names);
            if is_asked {
                continue;
            }
            // The guards that no other write undoes.
            let within: Vec<&Guard> = undoings
                .iter()
                .filter(|other| other.is_within(undoing))
                .filter_map(|other| guards.held.get(other.index))
                .collect();
            let told: Vec<TypeId> = within.iter().map(|guard| guard.ty).collect();
            let kept: FxHashSet<Node> = within
                .iter()
                .flat_map(|guard| guard.calls.iter().copied())
                .collect();
            let calls: FxHashSet<Node> = tests
                .guards
                .iter()
                .map(|&(call, _)| call)
                .chain(tests.everies.iter().map(|&(call, _)| call))
                .filter(|call| !kept.contains(call))
                .collect();
            let Some(guard) = guards.held.get_mut(undoing.index) else {
                break;
            };
            let mut ends = FxHashMap::default();
            for &cut in &undoing.cuts {
                let Some(ty) = self.type_at_write(
                    &mut guard.undone,
                    Asking::Apart,
                    function,
                    subject,
                    initial,
                    cut,
                ) else {
                    return types;
                };
                ends.insert(cut, ty);
            }
            let mut left_out = LeftOutTests::new(ast, &calls, true, &undoing.names, ends);
            let Some(ty) = self.without(&mut left_out, |rules| {
                rules.type_at(function, subject, initial, flow, condition)
            }) else {
                return types;
            };
            types.push(ty);
            // (Of a union, what a guard told of each member, which is no union
            // itself.)
            if self.parts_of(ty, TypeFlags::UNION).len() > 1 {
                for told in told {
                    if self.parts_of(told, TypeFlags::UNION).len() == 1 && self.is_of(ty, told) {
                        types.push(told);
                    }
                }
            }
        }
        types
    }

    /// The type of a value that is of each of `types`; no more is told of it
    /// than they do, and less where they are unions of too many members
    /// ([`PRODUCT`]) that none tells apart. `None` where one is no type.
    pub(in crate::predicate_rules) fn joined(&mut self, mut types: Vec<TypeId>) -> Option<TypeId> {
        types.sort_by_cached_key(|&ty| self.parts_of(ty, TypeFlags::UNION).len());
        let mut types = types.into_iter();
        let mut joined = types.next()?;
        for ty in types {
            let before = self.parts_of(joined, TypeFlags::UNION).len();
            let parts = self.parts_of(ty, TypeFlags::UNION).len();
            if !self.pay(before.max(parts) / 16) {
                return None;
            }
            let is_small = before == 1 || parts == 1 || before.saturating_mul(parts) <= PRODUCT;
            let by_kind = if is_small {
                None
            } else {
                self.joined_by_kind(joined, ty)
            };
            joined = if let Some(joined) = by_kind {
                joined
            } else {
                let mut both = if is_small {
                    vec![ty]
                } else {
                    self.common_parts(ty)
                };
                both.push(joined);
                self.checker.get_intersection_type(&both)
            };
            // (An error's type is of every other.)
            if self.checker.ty(joined).flags.intersects(TypeFlags::ANY) {
                return None;
            }
        }
        Some(joined)
    }

    /// The type of a value that is of both of the unions `first` and `second`, by
    /// a member that tells the types of each apart: a value is of two of one kind
    /// alone. `None` where no member does, or too many are of one kind.
    fn joined_by_kind(&mut self, first: TypeId, second: TypeId) -> Option<TypeId> {
        let firsts = self.parts_of(first, TypeFlags::UNION);
        let seconds = self.parts_of(second, TypeFlags::UNION);
        let properties = self
            .checker
            .get_properties_of_type(*firsts.first()?)
            .to_vec();
        for property in properties {
            let name = self.checker.sym(property).name;
            if self.kind_of(*firsts.first()?, name).is_none()
                || self.kind_of(*seconds.first()?, name).is_none()
            {
                continue;
            }
            if !self.pay(firsts.len().saturating_add(seconds.len()) / 16) {
                return None;
            }
            let Some(kinds) = self.by_kinds(&seconds, name) else {
                continue;
            };
            let Some(own) = self.by_kinds(&firsts, name) else {
                continue;
            };
            let pairs = own.iter().fold(0_usize, |pairs, (kind, parts)| {
                let others = kinds.get(kind).map_or(0, Vec::len);
                pairs.saturating_add(parts.len().saturating_mul(others))
            });
            if pairs > PRODUCT.max(firsts.len().saturating_add(seconds.len()))
                || !self.pay(pairs / 4)
            {
                return None;
            }
            let mut both = Vec::new();
            // (In the order of the union.)
            for &first in &firsts {
                let kind = self.kind_of(first, name)?;
                for &second in kinds.get(&kind).into_iter().flatten() {
                    both.push(self.checker.get_intersection_type(&[first, second]));
                }
            }
            return Some(self.checker.get_union_type(&both));
        }
        None
    }

    /// The types `parts` by the kind that the member `name` gives each; none
    /// where one has no kind by it.
    fn by_kinds(&mut self, parts: &[TypeId], name: Name) -> Option<FxHashMap<TypeId, Vec<TypeId>>> {
        let mut kinds: FxHashMap<TypeId, Vec<TypeId>> = FxHashMap::default();
        for &part in parts {
            let kind = self.kind_of(part, name)?;
            kinds.entry(kind).or_default().push(part);
        }
        Some(kinds)
    }

    /// The types of which every member of the union `ty` is an intersection.
    fn common_parts(&self, ty: TypeId) -> Vec<TypeId> {
        let mut parts = self.parts_of(ty, TypeFlags::UNION).into_iter();
        let mut common = parts.next().map_or_else(Vec::new, |first| {
            self.parts_of(first, TypeFlags::INTERSECTION)
        });
        for part in parts {
            let held = self.parts_of(part, TypeFlags::INTERSECTION);
            common.retain(|one| held.contains(one));
        }
        common
    }

    /// Which types of the union `declared` the value `subject` is of, by what
    /// tells them apart (a discriminant, an `in`), where no write of the body
    /// may take it from one to another; where not `kept`, of those that a
    /// value of the type `initial` may be of.
    fn type_of_union(
        &mut self,
        lasting: &mut FxHashMap<TypeId, bool>,
        tests: &Tests,
        function: Node,
        (subject, declared): (&Subject, TypeId),
        (initial, kept): (TypeId, bool),
        (flow, condition): (FlowNodeId, Option<(Node, bool)>),
    ) -> Option<TypeId> {
        let all = self.parts_of(declared, TypeFlags::UNION);
        let asked = self.parts_of(initial, TypeFlags::UNION).len();
        if all.len() < 2
            || subject.declared != declared
            || !self.pay(all.len().saturating_mul(asked) / 16)
        {
            return None;
        }
        let known: FxHashSet<TypeId> = all.iter().copied().collect();
        let first = if kept {
            declared
        } else {
            let mut some = all;
            some.retain(|&part| self.checker.are_types_comparable(initial, part));
            self.checker.get_union_type(&some)
        };
        let calls: FxHashSet<Node> = tests
            .guards
            .iter()
            .map(|&(call, _)| call)
            .chain(tests.everies.iter().map(|&(call, _)| call))
            .collect();
        let names = FxHashSet::default();
        let mut left_out = LeftOutTests::new(self.ast, &calls, false, &names, FxHashMap::default());
        let shown = self.without(&mut left_out, |rules| {
            rules.type_at(function, subject, first, flow, condition)
        })?;
        let held = if kept { shown } else { first };
        if shown == first
            || !self
                .parts_of(held, TypeFlags::UNION)
                .iter()
                .all(|part| known.contains(part))
        {
            return None;
        }
        let lasts = *lasting.entry(held).or_insert_with(|| {
            let undone = self.writes_in(function, (declared, held), tests);
            undone.writes.iter().all(|write| {
                matches!(write.levels.value, Level::None | Level::May) && !write.levels.fills
            })
        });
        lasts.then_some(shown)
    }
}
