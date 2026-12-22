//! The primitive views of the strict check (PRF-021, D-935): rows
//! `branded-primitive-object-view` (the operator's O-28) and
//! `primitive-weak-comparability` (O-29), hooks of PRF-004's strict
//! check (D-906), the latter at a site of its own, each comparison the pin
//! accepts.
//!
//! A brand is an intersection of a primitive and an object type
//! (`string & { __brand: "UserId" }`): its values are the primitive's, and
//! the object type's members are phantom. TypeScript relates it to an
//! object type by those members (`const o: { __brand: "UserId" } = u`,
//! `const r: { b?: number } = e.x`), so a value of the primitive is held at
//! a type whose members it does not have, and written through it. In the
//! strict assignability, a brand relates to an object type (an object
//! type, or `object`) only as its primitive members do (a string's own
//! `length` at `{ length: number }`); to another brand, its object part
//! relates to that brand's object members, which are phantom too
//! ([`Checker::hook_branded_target_member`]).
//!
//! TypeScript compares a primitive with a weak object type (all of its
//! members optional) through the primitive's apparent type
//! (`s === w` of a `string` and a `{ w?: string }`, `n === v` of a
//! `number` and a `{ b?: number }`). Where the weak type shares no member
//! with that apparent type, no value is both (the pin's weak type check,
//! TS2559, holds no primitive there), so the comparison is always false;
//! one that shares a member (`{ length?: number }` of a `string`) may hold
//! the primitive (row `primitive-object-view`, D-234) and is left alone.
//! At each equality comparison and `case` the pin accepts,
//! the strict comparability is checked again ([`Checker::strict_check_comparison`]),
//! with the hook that turns a primitive's comparability to a weak object
//! type false ([`Checker::hook_primitive_weak_comparability`]), and its
//! error is the pin's TS2367 (TS2678 of a `case`), naming the row. The
//! hook runs in every strict comparability but a cast's (whose
//! comparability is TypeScript's but for O-172, O-189): the comparisons'
//! sites and a `case`'s second try (`checkTypeComparableTo`, site 1).
//!
//! What it does not own: a write through a brand (row
//! `branded-primitive-object-view`'s other half, a rule after the check,
//! `member_rules.rs` of the product crate); a cast's proof (D-919), which
//! keeps the pin's answer.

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

use super::relations::{DeferredSite, FiredArgs, RunOf};
use crate::prelude::*;

/// Row `branded-primitive-object-view` (O-28).
const BRANDED_PRIMITIVE_OBJECT_VIEW: &str = "branded-primitive-object-view";
/// Row `primitive-weak-comparability` (O-29).
const PRIMITIVE_WEAK_COMPARABILITY: &str = "primitive-weak-comparability";

/// A primitive's flags that make an intersection a brand: every primitive
/// but `null`, `undefined` and `void`, which no object type intersects.
pub(super) const BRANDED: TypeFlags = TypeFlags(
    TypeFlags::PRIMITIVE.bits()
        & !(TypeFlags::NULL.bits() | TypeFlags::UNDEFINED.bits() | TypeFlags::VOID.bits()),
);

/// The flags of an object-represented type: an object type, `object`.
const OBJECT_REPRESENTED: TypeFlags =
    TypeFlags(TypeFlags::OBJECT.bits() | TypeFlags::NON_PRIMITIVE.bits());

/// The parts of a brand ([`Checker::brand_parts`]): the intersection of
/// its members that are no object types (its primitives, and any type
/// variable beside them), and of those that are.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Brand {
    primitive: TypeId,
    object: TypeId,
}

/// A comparison the pin accepts, a site of the strict comparability
/// (O-29, [`Checker::strict_check_comparison`]).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Comparison {
    /// An equality operator (`===`, `!==`, `==`, `!=`) of operands of the
    /// types `left` and `right`, reported at `node` (TS2367).
    Equality {
        left: TypeId,
        right: TypeId,
        node: Node,
    },
    /// A `case` of a `switch` (`checkSwitchStatement`): the switch's
    /// expression of type `expression` comparable to the case's of type
    /// `case`, reported at the case's expression `node` (TS2678).
    Case {
        expression: TypeId,
        case: TypeId,
        node: Node,
    },
}

impl Comparison {
    pub(super) fn node(self) -> Node {
        match self {
            Self::Equality { node, .. } | Self::Case { node, .. } => node,
        }
    }
}

impl Checker<'_> {
    /// The parts of `t` where it is a brand: an intersection of a
    /// primitive (no `null`, `undefined` or `void`), or a type variable
    /// whose base constraint is one, and an object type (or `object`).
    /// Kept per type.
    fn brand_parts(&mut self, t: TypeId) -> Option<Brand> {
        if !self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            return None;
        }
        if let Some(&known) = self.strict_check.brands.get(&t) {
            return known;
        }
        let members = self.ty(t).types_list();
        let (objects, others): (Vec<TypeId>, Vec<TypeId>) = members
            .iter()
            .partition(|&&member| self.ty(member).flags.intersects(OBJECT_REPRESENTED));
        // A primitive, or a type variable of a primitive's constraint
        // (`T & { __tag: "t" }` of a `T extends string`) or a brand's
        // (`T extends UserId`), whose values are the primitive's.
        let branded = !objects.is_empty()
            && others.iter().any(|&member| {
                let flags = self.ty(member).flags;
                flags.intersects(BRANDED)
                    || (flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE) && {
                        let base = self.get_base_constraint_or_type(member);
                        self.is_primitive_or_brand(base)
                    })
            });
        let parts = branded.then(|| Brand {
            primitive: self.get_intersection_type(&others),
            object: self.get_intersection_type(&objects),
        });
        self.strict_check.brands.insert(t, parts);
        parts
    }

    /// Whether `t`, a type variable's base constraint, is a primitive of
    /// [`BRANDED`] or a brand ([`Checker::is_brand`]; a base constraint
    /// holds no type variable to look through again).
    fn is_primitive_or_brand(&self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(BRANDED) || self.is_brand(t)
    }

    /// Whether `t` is an intersection of a primitive of [`BRANDED`] and an
    /// object type (or `object`), row `branded-primitive-object-view`'s
    /// brand where no member is a type variable (the layer's rule of
    /// writes through a brand reads it at the receiver's base constraint).
    pub fn is_brand(&self, t: TypeId) -> bool {
        if !self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            return false;
        }
        let members = self.ty(t).types_list();
        members
            .iter()
            .any(|&member| self.ty(member).flags.intersects(BRANDED))
            && members
                .iter()
                .any(|&member| self.ty(member).flags.intersects(OBJECT_REPRESENTED))
    }

    /// Row `branded-primitive-object-view` (O-28): the strict
    /// assignability's answer of a structured relation from `source` to
    /// `target` for which the pin's gave `result`: where it holds, `source`
    /// is a brand and `target` an object type or `object`, the relation
    /// holds only as the brand's primitive part relates to `target` (a
    /// string's `length` at `{ length: number }`); else the row fired, and
    /// it fails.
    pub(crate) fn hook_branded_primitive_view(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target): (TypeId, TypeId),
        result: Ternary,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        if result == Ternary::FALSE
            || !self.member_hooks_run(r)
            || !self.ty(target).flags.intersects(OBJECT_REPRESENTED)
        {
            return result;
        }
        let Some(brand) = self.brand_parts(source) else {
            return result;
        };
        let viewed = self.is_related_to_ex(
            r,
            brand.primitive,
            target,
            RecursionFlags::SOURCE,
            false, /*reportErrors*/
            None,
            intersection_state,
        );
        if viewed != Ternary::FALSE {
            return result;
        }
        if report_errors {
            // The reason under the relater's head of the pair: the
            // primitive part's failure, as the pin reports it.
            self.is_related_to_ex(
                r,
                brand.primitive,
                target,
                RecursionFlags::SOURCE,
                true, /*reportErrors*/
                None,
                intersection_state,
            );
        }
        self.fire(
            BRANDED_PRIMITIVE_OBJECT_VIEW,
            diag::Type_0_is_not_assignable_to_type_1,
            FiredArgs::Types(source, target),
            report_errors,
        );
        Ternary::FALSE
    }

    /// Row `branded-primitive-object-view` (O-28): in the strict
    /// assignability, the relation of the brand `source` to `member`, an
    /// object type (or `object`) of the brand `target`: as `member` is
    /// phantom too, the brand's object part relates to it with no member
    /// or container hook (O-21's invariance and the like guard writes,
    /// which no phantom member takes), or its primitive part (a string's
    /// `length`); none where `source` or
    /// `target` is no brand or `member` no object type, and it is related
    /// as the pin relates it.
    pub(crate) fn hook_branded_target_member(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target, member): (TypeId, TypeId, TypeId),
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Option<Ternary> {
        if !self.member_hooks_run(r) || !self.ty(member).flags.intersects(OBJECT_REPRESENTED) {
            return None;
        }
        let brand = self.brand_parts(source)?;
        self.brand_parts(target)?;
        let primitive = self.is_related_to_ex(
            r,
            brand.primitive,
            member,
            RecursionFlags::TARGET,
            false, /*reportErrors*/
            None,
            intersection_state,
        );
        if primitive != Ternary::FALSE {
            return Some(primitive);
        }
        // (Phantom members hold no value, and no write reaches them, the
        // row's rule after the check: their member and container hooks do
        // not run, `StrictCheck::unhooked`, and the pairs are held by keys
        // of their own.)
        let saved = std::mem::replace(&mut self.strict_check.unhooked, true);
        let related = self.is_related_to_ex(
            r,
            brand.object,
            member,
            RecursionFlags::TARGET,
            report_errors,
            None,
            intersection_state,
        );
        self.strict_check.unhooked = saved;
        Some(related)
    }

    /// Row `branded-primitive-object-view` (O-28): before the pin's
    /// relation of the properties of `source` to those of the intersection
    /// `target` viewed as one object (`structuredTypeRelatedTo`'s extra
    /// property check), in the strict assignability: where both are
    /// brands, the phantom members relate with no member or container
    /// hook, as in [`Checker::hook_branded_target_member`]; the caller
    /// leaves with [`Checker::leave_branded_properties`].
    pub(crate) fn enter_branded_properties(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Option<bool> {
        if !self.member_hooks_run(r) {
            return None;
        }
        self.brand_parts(source)?;
        self.brand_parts(target)?;
        Some(std::mem::replace(&mut self.strict_check.unhooked, true))
    }

    /// After [`Checker::enter_branded_properties`].
    pub(crate) fn leave_branded_properties(&mut self, saved: Option<bool>) {
        if let Some(saved) = saved {
            self.strict_check.unhooked = saved;
        }
    }

    /// Row `branded-primitive-object-view` (O-28): in the strict
    /// assignability, the relation of `source` (the type `written`, as
    /// its apparent type) to `target`, a union of object types and
    /// intersections, by their discriminants
    /// (`typeRelatedToDiscriminatedType`, which relates the source's
    /// properties to each member's alone): a brand relates so to none, as
    /// its values are primitives; a source of no brand relates so to the
    /// union's members but its brands, whose values are primitives. Where
    /// the pin's relation holds and that fails, the row fired. None where
    /// neither is a brand, and the pin's relation runs.
    pub(crate) fn hook_branded_discriminated(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (written, source): (TypeId, TypeId),
        target: TypeId,
        report_errors: bool,
    ) -> Option<Ternary> {
        if !self.member_hooks_run(r) {
            return None;
        }
        let members = self.ty(target).types_list();
        let branded_source = self.brand_parts(written).is_some();
        let mut objects = Vec::with_capacity(members.len());
        for &member in members.iter() {
            if self.brand_parts(member).is_none() {
                objects.push(member);
            }
        }
        if !branded_source && objects.len() == members.len() {
            return None;
        }
        if !branded_source && objects.len() > 1 {
            let unbranded = self.get_union_type(&objects);
            if self.ty(unbranded).flags.intersects(TypeFlags::UNION) {
                let related = self.type_related_to_discriminated_type(r, source, unbranded);
                if related != Ternary::FALSE {
                    return Some(related);
                }
            }
        }
        if self.type_related_to_discriminated_type(r, source, target) == Ternary::FALSE {
            return Some(Ternary::FALSE);
        }
        self.fire(
            BRANDED_PRIMITIVE_OBJECT_VIEW,
            diag::Type_0_is_not_assignable_to_type_1,
            FiredArgs::Types(written, target),
            report_errors,
        );
        Some(Ternary::FALSE)
    }

    /// Row `primitive-weak-comparability` (O-29): whether a strict
    /// comparability that is no cast's turns false where the pin relates
    /// the primitive `source` (no `null`, `undefined` or `void`) to
    /// `target`, a weak object type (every member optional) or an
    /// intersection of them, that has no property in common with the
    /// primitive's apparent type (the pin's `hasCommonProperties`). A
    /// member of an intersection target is not judged on its own, as the
    /// pin's common-property check is not: the whole intersection is
    /// (`IntersectionState::TARGET`). A target whose members no
    /// resolution has
    /// reached, outside a deferred site's check, leaves the run undecided
    /// (D-907), as the pin's comparability of a primitive resolves them
    /// only in its structural comparison.
    pub(crate) fn hook_primitive_weak_comparability(
        &mut self,
        (strictness, kind): (Strictness, RelationKind),
        source: TypeId,
        target: TypeId,
        intersection_state: IntersectionState,
        report_errors: bool,
    ) -> bool {
        if strictness != Strictness::Strict
            || kind != RelationKind::Comparable
            || intersection_state.intersects(IntersectionState::TARGET)
            || self.strict_check.in_cast()
            || !self.ty(source).flags.intersects(BRANDED)
            || !self
                .ty(target)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
        {
            return false;
        }
        if self.weakness_is_undecided(target) {
            self.abandon_undecided();
            return true;
        }
        // A weak type that shares a member with the primitive's apparent
        // type holds the primitive's values (row `primitive-object-view`
        // keeps them, D-234): the comparison may be true. Where none is
        // common, the pin's TS2559 lets no primitive be held there.
        let weak = match self.strict_check.weak_comparisons.get(&(source, target)) {
            Some(&weak) => weak,
            None => {
                let weak = self.is_weak_type(target) && !self.has_common_properties(source, target);
                self.strict_check
                    .weak_comparisons
                    .insert((source, target), weak);
                weak
            }
        };
        if !weak {
            return false;
        }
        self.fire(
            PRIMITIVE_WEAK_COMPARABILITY,
            diag::Type_0_is_not_comparable_to_type_1,
            FiredArgs::Types(source, target),
            report_errors,
        );
        true
    }

    /// Whether `target`'s weakness would resolve members no
    /// resolution has reached ([`Checker::hook_primitive_weak_comparability`]):
    /// an object type of unresolved members, or an intersection of one,
    /// outside a deferred site's check.
    fn weakness_is_undecided(&self, target: TypeId) -> bool {
        if self.strict_check.deciding {
            return false;
        }
        let unresolved = |t: TypeId| {
            let data = self.ty(t);
            data.flags.intersects(TypeFlags::OBJECT)
                && !data.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED)
        };
        match &self.ty(target).data {
            TypeData::Intersection(intersection) => intersection
                .union_or_intersection
                .types
                .iter()
                .any(|&member| unresolved(member)),
            _ => unresolved(target),
        }
    }

    /// The site of row `primitive-weak-comparability` (O-29): in
    /// `submilli` mode, a comparison the pin accepts
    /// (`isTypeEqualityComparableTo` either way of an equality operator's
    /// operands; of a `case`, the switch's expression to the case's, or
    /// the case's to the expression's, the pin's second try) is checked
    /// again by the strict comparability, each way the pin's holds; where
    /// each fails and the row's hook is what turned it false, the pin's
    /// error of the comparison is reported, naming the row. A failure of
    /// another hook (the depth's, O-121) is no error here: the comparisons
    /// are this row's sites. Where a hook is undecided, the site is
    /// checked again as the source file's check ends.
    pub(crate) fn strict_check_comparison(&mut self, comparison: Comparison) {
        if self.compiler_options.submilli_scope().is_none()
            || self.skips_elaborated_site(comparison.node())
        {
            return;
        }
        if self.defers_nested(comparison.node()) {
            self.strict_check.deferred.push(DeferredSite::Comparison {
                comparison,
                elaborated: self.strict_check.elaborating,
            });
            return;
        }
        let ways = match comparison {
            Comparison::Equality { left, right, .. } => [(left, right), (right, left)],
            Comparison::Case {
                expression, case, ..
            } => [(expression, case), (case, expression)],
        };
        let mut failed = false;
        for (source, target) in ways {
            if !self.is_type_equality_comparable_to(source, target) {
                continue;
            }
            match self.strict_equality_comparable(source, target) {
                Strict::Holds => return,
                Strict::Undecided => {
                    // (Checked again as the file's check ends; while that
                    // check decides it, it is no site to defer again, so
                    // the rounds end, as the other sites' re-checks.)
                    if !self.strict_check.deciding {
                        self.strict_check.deferred.push(DeferredSite::Comparison {
                            comparison,
                            elaborated: self.strict_check.elaborating,
                        });
                    }
                    return;
                }
                Strict::Other => return,
                Strict::Fired => failed = true,
            }
        }
        if !failed {
            return;
        }
        let diagnostic = match comparison {
            Comparison::Equality { left, right, node } => {
                let (left_text, right_text) = self.get_type_names_for_error_display(left, right);
                new_diagnostic_for_node(
                    self.ast,
                    node,
                    diag::This_comparison_appears_to_be_unintentional_because_the_types_0_and_1_have_no_overlap,
                    args![left_text, right_text],
                )
            }
            Comparison::Case {
                expression,
                case,
                node,
            } => {
                let (case_text, expression_text) =
                    self.get_type_names_for_error_display(case, expression);
                new_diagnostic_for_node(
                    self.ast,
                    node,
                    diag::Type_0_is_not_comparable_to_type_1,
                    args![case_text, expression_text],
                )
            }
        };
        self.report_strict(vec![diagnostic], PRIMITIVE_WEAK_COMPARABILITY, None);
    }

    /// The strict `isTypeEqualityComparableTo` of `source` to `target`
    /// (O-29's site): a nullable target holds, as the pin's does; else the
    /// strict comparability, and which hook turned it false.
    fn strict_equality_comparable(&mut self, source: TypeId, target: TypeId) -> Strict {
        if self.ty(target).flags.intersects(TypeFlags::NULLABLE) {
            return Strict::Holds;
        }
        let run = self.run_strict(
            source,
            target,
            RelationKind::Comparable,
            RunOf::Plain,
            None,
            None,
            None,
        );
        if run.related {
            Strict::Holds
        } else if run.undecided {
            Strict::Undecided
        } else if run
            .fired
            .is_some_and(|fired| fired.row == PRIMITIVE_WEAK_COMPARABILITY)
        {
            Strict::Fired
        } else {
            Strict::Other
        }
    }
}

/// What the strict comparability of one way of a comparison found
/// ([`Checker::strict_equality_comparable`]).
enum Strict {
    Holds,
    Undecided,
    /// Row `primitive-weak-comparability`'s hook turned it false.
    Fired,
    /// Another hook did, or none.
    Other,
}
