//! The walk of the parts a checker's type is made of, bounded (PRF-013:
//! shared by the lowering's covering and `feature_rules`), a union's members
//! and the type recorded for an expression, for the rules of the layer.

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

use rustc_hash::FxHashSet;

use crate::prelude::{Checker, Node, ObjectFlags, SignatureKind, SymbolId, TypeFlags, TypeId};

/// The members of the type `t` where it is a union, in its order, else `t`
/// alone.
pub(crate) fn union_members(checker: &Checker<'_>, t: TypeId) -> Vec<TypeId> {
    let ty = checker.ty(t);
    if ty.flags.intersects(TypeFlags::UNION) {
        ty.types().to_vec()
    } else {
        vec![t]
    }
}

/// The type the checker recorded for the expression `node`; none in a file
/// it does not check.
pub(crate) fn recorded_type(checker: &Checker<'_>, node: Node) -> Option<TypeId> {
    checker
        .typed_facts()
        .expression(node)
        .map(|facts| facts.ty)
        .filter(|ty| !ty.is_nil())
}

/// The most types `covering::holds_any` reaches (pushed to its walk) before it
/// stops undecided.
pub(crate) const MAX_HELD_TYPES: usize = 512;

/// Whether a part of `ty` (itself included) is one `is_part` takes, as
/// `covering::holds_any` walks the parts (`None` past [`MAX_HELD_TYPES`]). Shared
/// with the rules of features the checker tells (`feature_rules`).
pub(crate) fn holds_part(
    checker: &mut Checker<'_>,
    ty: TypeId,
    is_part: impl FnMut(&Checker<'_>, TypeId) -> bool,
) -> Option<bool> {
    holds_part_but(checker, ty, is_part, |_, _| false)
}

/// [`holds_part`], but not through a property `skip` takes (`any_rules`:
/// a class's `prototype`, whose type arguments TypeScript writes `any`).
pub(crate) fn holds_part_but(
    checker: &mut Checker<'_>,
    ty: TypeId,
    mut is_part: impl FnMut(&Checker<'_>, TypeId) -> bool,
    skip: fn(&Checker<'_>, SymbolId) -> bool,
) -> Option<bool> {
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut walk = HeldWalk {
        pending: vec![ty],
        reached: 1,
    };
    while let Some(t) = walk.pending.pop() {
        if !seen.insert(t) {
            continue;
        }
        if is_part(checker, t) {
            return Some(true);
        }
        held_parts_but(checker, t, &mut walk, skip)?;
    }
    Some(false)
}

/// Pushes onto `walk` the parts the checker's type `t` is made of, as
/// `covering::holds_any` and [`holds_itself`] walk them: a union's or an
/// intersection's members, a reference's type arguments, and of an
/// anonymous object type (an object literal's, a function type's) or a
/// mapped type of no generic (`Partial<{ a: any }>`, resolved to its
/// members), its properties', its signatures' returns' and parameters', and
/// its index infos' types. Each part is counted before it is asked for:
/// `None` past [`MAX_HELD_TYPES`].
pub(crate) fn held_parts(checker: &mut Checker<'_>, t: TypeId, walk: &mut HeldWalk) -> Option<()> {
    held_parts_but(checker, t, walk, |_, _| false)
}

/// [`held_parts`], but not a property `skip` takes.
fn held_parts_but(
    checker: &mut Checker<'_>,
    t: TypeId,
    walk: &mut HeldWalk,
    skip: fn(&Checker<'_>, SymbolId) -> bool,
) -> Option<()> {
    if let Some(data) = checker.ty(t).data.as_union_or_intersection_type() {
        let parts: Vec<TypeId> = data.types.iter().take(MAX_HELD_TYPES).copied().collect();
        for part in parts {
            walk.reach()?;
            walk.pending.push(part);
        }
    }
    let object_flags = checker.ty(t).object_flags;
    if object_flags.intersects(ObjectFlags::REFERENCE) {
        for part in checker.get_type_arguments(t).iter().copied() {
            walk.reach()?;
            walk.pending.push(part);
        }
        return Some(());
    }
    let anonymous = object_flags.intersects(ObjectFlags::ANONYMOUS);
    let resolved_mapped =
        object_flags.intersects(ObjectFlags::MAPPED) && !checker.is_generic_mapped_type(t);
    if !checker.ty(t).flags.intersects(TypeFlags::OBJECT) || !(anonymous || resolved_mapped) {
        return Some(());
    }
    for property in checker.get_properties_of_type(t).iter() {
        if skip(checker, *property) {
            continue;
        }
        walk.reach()?;
        walk.pending.push(checker.get_type_of_symbol(*property));
    }
    for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
        for signature in checker.get_signatures_of_type(t, kind).iter() {
            walk.reach()?;
            walk.pending
                .push(checker.get_return_type_of_signature(*signature));
            let parameters = checker.sig(*signature).parameters.clone();
            for parameter in parameters {
                walk.reach()?;
                walk.pending.push(checker.get_type_of_symbol(parameter));
            }
        }
    }
    for info in checker.get_index_infos_of_type(t).iter() {
        walk.reach()?;
        walk.pending.push(checker.index_info(*info).value_type);
    }
    Some(())
}

/// Whether the checker's type `ty` holds itself with no name between
/// (I-528): an anonymous object type (a function type's, an object
/// literal's), a union or an intersection, or a reference's type
/// arguments, met again inside itself before an alias, an interface or a
/// class names it, as the lowering's walk meets a type inside itself (a
/// function that returns itself, `typeof x & { p }` of an `x` that returns
/// that): a shape the lowering has no form for whatever its parts are.
/// Its parts are [`held_parts`]'. `None` past [`MAX_HELD_TYPES`] parts
/// reached, each counted before it is asked for: the walk is bounded
/// whatever the type's size, and each type is expanded once.
pub(crate) fn holds_itself(checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
    // (Each type entered with the parts it holds, and left once they are:
    // a type met again while it is entered holds itself.)
    let mut entered: FxHashSet<TypeId> = FxHashSet::default();
    let mut left: FxHashSet<TypeId> = FxHashSet::default();
    let mut walk = HeldWalk {
        pending: Vec::new(),
        reached: 1,
    };
    let mut stack: Vec<(TypeId, bool)> = vec![(ty, true)];
    while let Some((t, entering)) = stack.pop() {
        if !entering {
            entered.remove(&t);
            left.insert(t);
            continue;
        }
        // (A named type ends the walk, but where it starts: the lowering
        // writes its name, `type L = { n: L | null }`'s `L` inside itself.)
        if !entered.is_empty() && checker.ty(t).alias.is_some() {
            continue;
        }
        if entered.contains(&t) {
            return Some(true);
        }
        if left.contains(&t) {
            continue;
        }
        entered.insert(t);
        stack.push((t, false));
        held_parts(checker, t, &mut walk)?;
        stack.extend(
            std::mem::take(&mut walk.pending)
                .into_iter()
                .map(|part| (part, true)),
        );
    }
    Some(false)
}

/// The parts a walk of [`held_parts`] has yet to visit, and how many it
/// has reached.
pub(crate) struct HeldWalk {
    pub(crate) pending: Vec<TypeId>,
    pub(crate) reached: usize,
}

impl HeldWalk {
    /// Adds `part` to those to visit: `None` past [`MAX_HELD_TYPES`].
    pub(crate) fn push(&mut self, part: TypeId) -> Option<()> {
        self.reach()?;
        self.pending.push(part);
        Some(())
    }

    /// Counts one more part, before it is asked for: `None` past
    /// [`MAX_HELD_TYPES`].
    fn reach(&mut self) -> Option<()> {
        self.reached = self.reached.saturating_add(1);
        (self.reached <= MAX_HELD_TYPES).then_some(())
    }
}
