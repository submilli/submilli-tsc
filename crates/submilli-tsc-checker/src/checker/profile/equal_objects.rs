//! `x === y` of two object types of which one object can have both
//! (PRF-052), in `submilli` mode, row `narrowing-equality-overlap` (O-253):
//! in the equal branch TypeScript leaves out of each side's type the members
//! that are not comparable to the other's, though the one object both hold
//! may be of both (`{ a: 1, b: 2 }` of a `P` of `a` and a `Q` of `b`).
//!
//! `hook_equal_objects` keeps such a member where the other side has a
//! member that one object can share with it and that is assignable to
//! nothing that stays (where it is, the value is of what stays, as in
//! TypeScript). Two types share no object where
//!
//! - a value of one is a primitive (a type parameter is what its bound
//!   holds, and one of no bound any value);
//! - both are classes, of which neither is a base of the other (two
//!   instances of one generic class may be of one object);
//! - both require a property whose types are primitives, literals or enum
//!   members of no value in common (`kind: "circle"` and `kind: "square"`).
//!
//! It also keeps an `unknown` or a `{}` that equals a value of an interface
//! which a primitive satisfies (`{ readonly length: number }`), where
//! TypeScript makes it an `object`.
//!
//! The type of a property is asked only where its declarations state it
//! (`types_stated_for`). TypeScript asks none of these questions, so while
//! another type is being resolved, whose question this walk may be part of,
//! only what asks for no expression's type is asked, as in
//! [`super::stated_types`]: to infer one could ask for the other in turn, a
//! cycle that TypeScript has not (`k: ReturnType<typeof f>` within `f`).
//! Which properties a type has is told more often than their types, and may
//! tell enough (`lacks_what_each_requires`), as what a class extends does;
//! those of a mapped type that gives each its own type (`Readonly<K>`,
//! `Pick<K, "a">`) are told by the type it maps. Of two types whose properties
//! may tell them apart, once told, one object may be of both till then (I-1259).
//! Whether the other side's member is of what stays is TypeScript's answer
//! where it is not told. An answer of what is not told is kept for walks within
//! the same resolution alone: a later one may be told.
//!
//! The `case` of a `switch` compares by `===` too, and TypeScript narrows by
//! it with a comparison of its own (`narrowTypeBySwitchOnDiscriminant`): its
//! clauses keep the same members (PRF-159, D-1515; row
//! `switch-equality-overlap`, O-585).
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

use super::named_types::Asks;
use super::walk_ends::EndKind;
use crate::prelude::*;

/// Most mapped types one in another whose properties are told by the type the
/// innermost maps (`Readonly<Partial<K>>`).
const MAPPED_IN_ANOTHER: u32 = 8;

/// An equality test of the reference of a walk: its node, its operator and
/// the other side.
#[derive(Clone, Copy)]
pub(crate) struct Equality {
    pub(crate) at: Node,
    pub(crate) operator: SyntaxKind,
    pub(crate) value: Node,
}

/// What the hook gave for an equality.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EqualObjects {
    kept: TypeId,
    /// Where something was not told: how many types were being resolved, for
    /// as many of which the answer holds.
    untold_within: Option<usize>,
}

/// What tells one object type from another.
struct View {
    /// The class it is an instance type of, its generic target.
    class: Option<TypeId>,
    /// Its required properties whose types are primitives alone.
    required: FxHashMap<Name, FxHashSet<Primitive>>,
    /// Those whose types may not be asked here.
    untold: FxHashSet<Name>,
    /// Whether its members may be asked here: nothing is known of it if not.
    is_told: bool,
}

impl View {
    /// Of any object, or of one of which nothing is known.
    fn of_no_members(is_told: bool) -> Self {
        Self {
            class: None,
            required: FxHashMap::default(),
            untold: FxHashSet::default(),
            is_told,
        }
    }

    /// Whether a property that both require may tell them apart, once told.
    fn may_be_apart_from(&self, other: &View) -> bool {
        self.untold
            .iter()
            .any(|name| other.untold.contains(name) || other.required.contains_key(name))
    }
}

/// The values of a primitive type: all of a kind, or one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Primitive {
    Undefined,
    Null,
    True,
    False,
    AnyNumber,
    /// By its bits, `-0` as `0`.
    Number(u64),
    AnyString,
    String(String),
    AnyBigInt,
    BigInt(PseudoBigIntKey),
    Symbol,
}

impl Primitive {
    /// The kind whose values hold this one, where there are others.
    fn kind(&self) -> Option<Primitive> {
        match self {
            Self::Number(_) => Some(Self::AnyNumber),
            Self::String(_) => Some(Self::AnyString),
            Self::BigInt(_) => Some(Self::AnyBigInt),
            _ => None,
        }
    }
}

/// Whether a value of `left` is one of `right`.
fn share_a_value(left: &FxHashSet<Primitive>, right: &FxHashSet<Primitive>) -> bool {
    let holds = |values: &FxHashSet<Primitive>, value: &Primitive| {
        values.contains(value) || value.kind().is_some_and(|kind| values.contains(&kind))
    };
    left.iter().any(|value| holds(right, value)) || right.iter().any(|value| holds(left, value))
}

impl<'a> Checker<'a> {
    /// `narrowTypeByEquality` of the reference of the walk `f` itself, a `t`
    /// before the test, with what `hook_equal_objects` keeps: an end of the
    /// walk, which one that no row ends does not meet.
    #[inline(never)]
    pub(crate) fn narrow_type_by_equality_in(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        test: Equality,
        assume_true: bool,
    ) -> TypeId {
        let narrowed = self.narrow_type_by_equality(t, test.operator, test.value, assume_true);
        if f.is_the_pins() {
            return narrowed;
        }
        let kept = self.hook_equal_objects(t, test, assume_true, narrowed);
        if kept != narrowed {
            f.meet_end_at(test.at, EndKind::EqualObjects, kept);
        }
        kept
    }

    /// The same of a `t` by the property that `access` reads, the test's
    /// operand: `narrowTypeByDiscriminant` with `narrowTypeByEquality` of the
    /// property's type and what `hook_equal_objects` keeps of it.
    #[inline(never)]
    pub(crate) fn narrow_type_by_property_equality_in(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        access: Node,
        test: Equality,
        assume_true: bool,
    ) -> TypeId {
        let the_pins = f.is_the_pins();
        let mut keeps = false;
        let narrowed = self.narrow_type_by_discriminant(t, access, &mut |c, property| {
            let narrowed =
                c.narrow_type_by_equality(property, test.operator, test.value, assume_true);
            if the_pins {
                return narrowed;
            }
            let kept = c.hook_equal_objects(property, test, assume_true, narrowed);
            keeps |= kept != narrowed;
            kept
        });
        if keeps {
            f.meet_end_at(test.at, EndKind::EqualObjects, narrowed);
        }
        narrowed
    }

    /// Row `narrowing-equality-overlap` (O-253): the type of a value, a `t`
    /// before the test `test` and `narrowed` by it in its branch
    /// `assume_true` as TypeScript narrows it, with the members that the one
    /// object of both sides may be of.
    pub(crate) fn hook_equal_objects(
        &mut self,
        t: TypeId,
        test: Equality,
        assume_true: bool,
        narrowed: TypeId,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() || narrowed == t {
            return narrowed;
        }
        let equal = matches!(
            test.operator,
            SyntaxKind::EqualsEqualsToken | SyntaxKind::EqualsEqualsEqualsToken
        );
        if equal != assume_true {
            return narrowed;
        }
        let value = self.get_type_of_expression(test.value);
        let flags = self.ty(value).flags;
        // (A comparison with `null` or `undefined` is a test for it.)
        if flags.intersects(TypeFlags::NULLABLE | TypeFlags::PRIMITIVE) {
            return narrowed;
        }
        if narrowed == self.non_primitive_type && flags.intersects(TypeFlags::OBJECT) {
            // (`unknown`, or a type that holds `{}`: TypeScript's filter.)
            if !self.is_told_throughout(value) {
                return narrowed;
            }
            if self.primitive_fit(value).assignable == 0 {
                return narrowed;
            }
            return self.filter_type(t, &mut |c: &mut Checker, member| {
                c.are_types_comparable(member, value)
            });
        }
        self.with_objects_shared_by(t, value, narrowed)
    }

    /// `narrowTypeBySwitchOnDiscriminant` of the reference of the walk `f`
    /// itself, a `t` before the clauses `clauses`, with what
    /// `hook_equal_case_objects` keeps: an end of the walk, as an equality's.
    #[inline(never)]
    pub(crate) fn narrow_type_by_switch_in(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        clauses: &FlowSwitchClauseData,
    ) -> TypeId {
        let narrowed = self.narrow_type_by_switch_on_discriminant(t, clauses);
        if f.is_the_pins() {
            return narrowed;
        }
        let kept = self.hook_equal_case_objects(t, clauses, narrowed);
        if kept != narrowed {
            let at = self.case_of_an_object(clauses);
            f.meet_end_at(at, EndKind::EqualObjects, kept);
        }
        kept
    }

    /// The same of a `t` by the property that `access` reads, the value of the
    /// `switch`: `narrowTypeByDiscriminant` with that narrowing of the
    /// property's type; TypeScript's where no walk asks.
    #[inline(never)]
    pub(crate) fn narrow_type_by_property_switch_in(
        &mut self,
        f: Option<&mut FlowState<'a>>,
        t: TypeId,
        access: Node,
        clauses: &FlowSwitchClauseData,
    ) -> TypeId {
        let walk = f.filter(|f| !f.is_the_pins());
        let mut keeps = false;
        let narrowed = self.narrow_type_by_discriminant(t, access, &mut |c, property| {
            let narrowed = c.narrow_type_by_switch_on_discriminant(property, clauses);
            if walk.is_none() {
                return narrowed;
            }
            let kept = c.hook_equal_case_objects(property, clauses, narrowed);
            keeps |= kept != narrowed;
            kept
        });
        if keeps && let Some(f) = walk {
            let at = self.case_of_an_object(clauses);
            f.meet_end_at(at, EndKind::EqualObjects, narrowed);
        }
        narrowed
    }

    /// Row `switch-equality-overlap` (O-585): the type of the value of a
    /// `switch`, a `t` before its clauses `clauses` and `narrowed` by them as
    /// TypeScript narrows it, with the members that the one object of the
    /// value and of a `case` may be of. (A `default` leaves every object in.)
    fn hook_equal_case_objects(
        &mut self,
        t: TypeId,
        clauses: &FlowSwitchClauseData,
        narrowed: TypeId,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() || narrowed == t {
            return narrowed;
        }
        let values = self.values_of_clauses(clauses);
        if values.is_empty() || values.contains(&self.never_type) {
            return narrowed;
        }
        if self.ty(t).flags.intersects(TypeFlags::UNKNOWN) {
            // (An object of a type that a primitive is assignable to:
            // TypeScript makes it an `object`.)
            for value in values {
                if self.ty(value).flags.intersects(TypeFlags::OBJECT)
                    && self.is_told_throughout(value)
                    && self.primitive_fit(value).assignable != 0
                {
                    return t;
                }
            }
            return narrowed;
        }
        let value = self.get_union_type(&values);
        if self.ty(value).flags.intersects(TypeFlags::PRIMITIVE) {
            return narrowed;
        }
        self.with_objects_shared_by(t, value, narrowed)
    }

    /// The types of the tests of `clauses`, `never` for a `default`.
    fn values_of_clauses(&mut self, clauses: &FlowSwitchClauseData) -> Vec<TypeId> {
        let types = self.get_switch_clause_types(clauses.switch_statement);
        let start = usize::try_from(clauses.clause_start).unwrap_or(0);
        let end = usize::try_from(clauses.clause_end).unwrap_or(0);
        types.get(start..end).unwrap_or_default().to_vec()
    }

    /// The first test of `clauses` whose value may be an object, for a note.
    fn case_of_an_object(&mut self, clauses: &FlowSwitchClauseData) -> Node {
        let values = self.values_of_clauses(clauses);
        let ast = self.ast;
        let start = usize::try_from(clauses.clause_start).unwrap_or(0);
        clauses
            .switch_statement
            .case_block(ast)
            .clauses(ast)
            .nodes(ast)
            .iter()
            .skip(start)
            .zip(values)
            .find(|&(_, value)| {
                self.members_of(value)
                    .iter()
                    .any(|&member| !self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
            })
            .map_or(Node::NIL, |(clause, _)| clause.expression(ast))
    }

    /// `narrowed`, what TypeScript leaves of `t` where it equals a `value`,
    /// with the members that the object of both may be of, kept by the two
    /// types ([`Self::with_shared_objects`]). (`===` and a `case` leave of the
    /// same two types what differs.)
    fn with_objects_shared_by(&mut self, t: TypeId, value: TypeId, narrowed: TypeId) -> TypeId {
        let resolving = self.type_resolutions.len();
        if let Some(known) = self.equal_objects.get(&(t, value, narrowed))
            && known.untold_within.is_none_or(|within| within == resolving)
        {
            return known.kept;
        }
        let mut told = true;
        let kept = self.with_shared_objects(t, narrowed, value, &mut told);
        let answer = EqualObjects {
            kept,
            untold_within: (!told).then_some(resolving),
        };
        self.equal_objects.insert((t, value, narrowed), answer);
        kept
    }

    /// `narrowed` with the members of `t` that TypeScript left out of it and
    /// that a member of `value`, assignable to nothing in `narrowed`, can
    /// share an object with. `told` is unset where a question could not be
    /// asked here.
    fn with_shared_objects(
        &mut self,
        t: TypeId,
        narrowed: TypeId,
        value: TypeId,
        told: &mut bool,
    ) -> TypeId {
        let stays: FxHashSet<TypeId> = self.members_of(narrowed).into_iter().collect();
        let mut left_out = Vec::new();
        for member in self.members_of(t) {
            if !stays.contains(&member) {
                let views = self.object_views(member);
                if !views.is_empty() {
                    left_out.push((member, views));
                }
            }
        }
        if left_out.is_empty() {
            return narrowed;
        }
        let mut kept = vec![narrowed];
        for held in self.members_of(value) {
            let views = self.object_views(held);
            // (Whether it is of what stays is asked of one that shares.)
            let mut is_beyond = None;
            let mut rest = Vec::with_capacity(left_out.len());
            for (member, of_member) in left_out {
                let shares = is_beyond != Some(false)
                    && self.share_an_object(&of_member, &views).unwrap_or_else(|| {
                        *told = false;
                        true
                    });
                if shares && *is_beyond.get_or_insert_with(|| self.is_beyond(held, narrowed, told))
                {
                    kept.push(member);
                } else {
                    rest.push((member, of_member));
                }
            }
            left_out = rest;
            if left_out.is_empty() {
                break;
            }
        }
        if kept.len() == 1 {
            return narrowed;
        }
        self.get_union_type(&kept)
    }

    /// Whether `held`, a member of the other side, is assignable to nothing in
    /// `narrowed`, as far as it is told.
    fn is_beyond(&mut self, held: TypeId, narrowed: TypeId, told: &mut bool) -> bool {
        let stays = self.members_of(narrowed);
        if stays.contains(&held) {
            return false;
        }
        if let Some(extends) = self.is_of_a_class_in(held, &stays) {
            return !extends;
        }
        if !self.type_resolutions.is_empty() && self.lacks_what_each_requires(held, &stays) {
            return true;
        }
        if self.is_told_throughout(held) && self.is_told_throughout(narrowed) {
            return !self.is_type_assignable_to(held, narrowed);
        }
        *told = false;
        false
    }

    /// Whether an instance of the class `held` is of one of `stays`, by what
    /// classes extend alone (row `nominal-classes`, O-30): each a primitive's or
    /// a class, none generic; `None` where that does not tell.
    fn is_of_a_class_in(&mut self, held: TypeId, stays: &[TypeId]) -> Option<bool> {
        let is_class = |c: &mut Checker, t: TypeId| {
            c.ty(t).object_flags.intersects(ObjectFlags::CLASS) && c.type_arguments_of(t).is_empty()
        };
        if !is_class(self, held) {
            return None;
        }
        let mut is_told = true;
        for &stay in stays {
            if is_class(self, stay) {
                if self.has_base_type(held, stay) {
                    return Some(true);
                }
            } else {
                is_told &= self
                    .ty(stay)
                    .flags
                    .intersects(TypeFlags::PRIMITIVE | TypeFlags::NEVER);
            }
        }
        is_told.then_some(false)
    }

    /// Whether each type of `stays` is a primitive's, or requires a property
    /// that `held`, of objects, does not list: it is assignable to none then,
    /// whatever the types of its members. Only names are asked for.
    fn lacks_what_each_requires(&mut self, held: TypeId, stays: &[TypeId]) -> bool {
        let mut read = held;
        if self.ty(held).flags.intersects(TypeFlags::INSTANTIABLE) {
            read = self.get_base_constraint_of_type(held);
        }
        if read.is_nil() {
            return false;
        }
        let parts = self.parts_of(read);
        if !parts
            .iter()
            .all(|&part| self.ty(part).flags.intersects(TypeFlags::OBJECT))
            || !parts.iter().all(|&part| self.properties_are_told(part))
        {
            return false;
        }
        stays.iter().all(|&stay| {
            let of_stay = self.parts_of(stay);
            of_stay.into_iter().any(|part| {
                let flags = self.ty(part).flags;
                if !flags.intersects(TypeFlags::OBJECT) {
                    return flags.intersects(TypeFlags::PRIMITIVE | TypeFlags::NEVER);
                }
                self.properties_are_told(part)
                    && self
                        .get_properties_of_type(part)
                        .to_vec()
                        .into_iter()
                        .any(|required| {
                            let required = self.sym(required);
                            if required.flags.intersects(SymbolFlags::OPTIONAL) {
                                return false;
                            }
                            let name = required.name.clone();
                            parts
                                .iter()
                                .all(|&part| self.get_property_of_type(part, &name).is_nil())
                        })
            })
        })
    }

    /// The parts of the intersection `t`, itself where it is none.
    pub(super) fn parts_of(&self, t: TypeId) -> Vec<TypeId> {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            self.ty(t).types().to_vec()
        } else {
            vec![t]
        }
    }

    /// The members of `t`, itself where it is no union.
    pub(super) fn members_of(&self, t: TypeId) -> Vec<TypeId> {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            self.ty(t).types().to_vec()
        } else {
            vec![t]
        }
    }

    /// The object types a value of `t` may be of: none where it is a
    /// primitive; those of its bound where it is a type parameter, or
    /// another type that depends on one.
    fn object_views(&mut self, t: TypeId) -> Vec<View> {
        let mut read = t;
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::INSTANTIABLE | TypeFlags::INTERSECTION)
        {
            let bound = self.get_base_constraint_of_type(t);
            read = if bound.is_nil() {
                self.unknown_type
            } else {
                bound
            };
        }
        let mut views = Vec::new();
        for member in self.members_of(read) {
            let flags = self.ty(member).flags;
            if flags.intersects(TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NON_PRIMITIVE) {
                views.push(View::of_no_members(true));
            } else if flags.intersects(TypeFlags::OBJECT)
                || flags.intersects(TypeFlags::INTERSECTION) && !self.is_primitive_part(member)
            {
                views.push(self.view_of(member));
            }
        }
        views
    }

    /// Whether the intersection `t` has a primitive for a part (a brand).
    fn is_primitive_part(&self, t: TypeId) -> bool {
        self.ty(t)
            .types()
            .iter()
            .any(|&part| self.ty(part).flags.intersects(TypeFlags::PRIMITIVE))
    }

    /// The view of the object type `t`, or intersection of them.
    fn view_of(&mut self, t: TypeId) -> View {
        let parts = self.parts_of(t);
        if !parts.iter().all(|&part| self.properties_are_told(part)) {
            return View::of_no_members(false);
        }
        // (The property of an intersection asks for its parts' as it is made.)
        if parts.len() > 1 && !self.type_resolutions.is_empty() {
            for part in parts {
                for property in self.get_properties_of_type(part).to_vec() {
                    if !self.type_stated_is_told(property) {
                        return View::of_no_members(false);
                    }
                }
            }
        }
        let mut view = View::of_no_members(true);
        let target = self.get_target_type(t);
        view.class = self
            .ty(target)
            .object_flags
            .intersects(ObjectFlags::CLASS)
            .then_some(target);
        for property in self.get_properties_of_type(t).to_vec() {
            let flags = self.sym(property).flags;
            if flags.intersects(SymbolFlags::OPTIONAL | SymbolFlags::METHOD)
                || self.types_stated_for(property).is_none()
            {
                continue;
            }
            if !self.type_stated_is_told(property) {
                view.untold.insert(self.sym(property).name.clone());
                continue;
            }
            let ty = self.get_type_of_symbol(property);
            if let Some(values) = self.primitive_values(ty) {
                view.required
                    .insert(self.sym(property).name.clone(), values);
            }
        }
        view
    }

    /// Whether the properties of `t`, no union and no intersection, may be
    /// asked for here, with its class's bases; those of a mapped type by the
    /// type it maps and its keys.
    pub(super) fn properties_are_told(&mut self, t: TypeId) -> bool {
        let mut read = t;
        for _ in 0..MAPPED_IN_ANOTHER {
            let flags = self.ty(read).object_flags;
            if self.type_resolutions.is_empty() || flags.intersects(ObjectFlags::MEMBERS_RESOLVED) {
                return true;
            }
            if !flags.intersects(ObjectFlags::MAPPED) {
                return self.members_are_told(read);
            }
            match self.type_mapped_by(read) {
                Some(mapped) => read = mapped,
                None => return false,
            }
        }
        false
    }

    /// The type whose properties the mapped type `t` maps, by names that ask
    /// for no other: `K` of a `Readonly<K>` or a `Pick<K, "a">`, no union, no
    /// intersection and no type parameter. None of one that renames them.
    fn type_mapped_by(&mut self, t: TypeId) -> Option<TypeId> {
        let ast = self.ast;
        let declaration = self.ty(t).as_mapped_type().declaration();
        if declaration.name_type(ast).is_some()
            || !self.ask_written(|checker, names| checker.asks_no_expression(declaration, names))
        {
            return None;
        }
        if !self.is_mapped_type_with_keyof_constraint_declaration(t) {
            let keys = self.get_constraint_type_from_mapped_type(t);
            let are_literals = self.members_of(keys).into_iter().all(|key| {
                self.ty(key)
                    .flags
                    .intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE)
            });
            if !are_literals {
                return None;
            }
        }
        let mapped = self.get_modifiers_type_from_mapped_type(t);
        self.ty(mapped)
            .flags
            .intersects(TypeFlags::OBJECT)
            .then_some(mapped)
    }

    /// The property of the type that a mapped type maps whose own type
    /// `property`, the mapped type's, has (`T[P]`); none where the mapped type
    /// gives its properties another.
    fn property_mapped_as_it_is(&mut self, property: SymbolId) -> Option<SymbolId> {
        let ast = self.ast;
        let of = self
            .value_symbol_links
            .try_get_without_id(property)
            .map(|links| links.containing_type)
            .filter(|of| of.is_some())?;
        self.type_mapped_by(of)?;
        let declaration = self.ty(of).as_mapped_type().declaration();
        let given = skip_type_parentheses(ast, declaration.type_(ast));
        if given.is_nil() || given.kind(ast) != SyntaxKind::IndexedAccessType {
            return None;
        }
        let declared = self.get_type_from_mapped_type_node(declaration);
        let key = self.get_type_parameter_from_mapped_type(declared);
        let mapped = self.get_modifiers_type_from_mapped_type(declared);
        let given = self.get_type_from_type_node(given);
        if !self.ty(given).flags.intersects(TypeFlags::INDEXED_ACCESS) {
            return None;
        }
        let access = self.ty(given).as_indexed_access_type();
        if access.object_type != mapped || access.index_type != key {
            return None;
        }
        let origin = self.mapped_symbol_links.get(property).synthetic_origin;
        origin.is_some().then_some(origin)
    }

    /// The type nodes by which the declarations of `property` state its
    /// type, a literal's by itself, or none where one does not. The parts of
    /// an object literal's type are known with it.
    fn types_stated_for(&self, property: SymbolId) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut stated = Vec::new();
        for &declaration in &self.sym(property).declarations {
            match declaration.kind(ast) {
                SyntaxKind::PropertySignature
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::Parameter
                    if declaration.type_(ast).is_nil() =>
                {
                    if !is_literal_value(ast, declaration.initializer(ast), &mut stated) {
                        return None;
                    }
                }
                SyntaxKind::PropertySignature
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::GetAccessor
                    if declaration.type_(ast).is_some() =>
                {
                    stated.push(declaration.type_(ast));
                }
                SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {}
                _ => return None,
            }
        }
        Some(stated)
    }

    /// Whether the type of `property` may be asked here: where no other is
    /// being resolved, or it is known, or stated by types that ask for no
    /// expression's.
    pub(super) fn type_stated_is_told(&mut self, property: SymbolId) -> bool {
        let mut property = property;
        for _ in 0..MAPPED_IN_ANOTHER {
            match self.is_type_known(property) {
                Some(is_told) => return is_told,
                None => match self.property_mapped_as_it_is(property) {
                    Some(origin) => property = origin,
                    None => return false,
                },
            }
        }
        false
    }

    /// [`Self::type_stated_is_told`] of a `property`, or `None` of a mapped
    /// type's, which the one it maps tells.
    fn is_type_known(&mut self, property: SymbolId) -> Option<bool> {
        if self.type_resolutions.is_empty()
            || self
                .value_symbol_links
                .try_get_without_id(property)
                .is_some_and(|links| links.resolved_type.is_some())
        {
            return Some(true);
        }
        let flags = self.sym(property).check_flags;
        if flags.intersects(CheckFlags::MAPPED) {
            return None;
        }
        // (Made of another type's, which no declaration of its own states.)
        if flags.intersects(CheckFlags::REVERSE_MAPPED | CheckFlags::DEFERRED_TYPE) {
            return Some(false);
        }
        let is_instantiated = flags.intersects(CheckFlags::INSTANTIATED);
        let Some(stated) = self.types_stated_for(property) else {
            return Some(false);
        };
        Some(self.ask_written(|checker, names| {
            stated
                .iter()
                .all(|&written| match checker.asks(written, names) {
                    Asks::Nothing => true,
                    // (`T["x"]` of the member of a type argument.)
                    Asks::Members => !is_instantiated,
                    Asks::Expressions => false,
                })
        }))
    }

    /// The types of the members of `t`, an object type made of another's (a
    /// mapped type, an instance of a generic alias), where each may be asked
    /// for here and it has no signature.
    pub(super) fn member_types_told(&mut self, t: TypeId) -> Option<Vec<TypeId>> {
        if !self.properties_are_told(t) || self.type_has_call_or_construct_signatures(t) {
            return None;
        }
        let mut types = Vec::new();
        for property in self.get_properties_of_type(t).to_vec() {
            if !self.type_stated_is_told(property) {
                return None;
            }
            types.push(self.get_type_of_symbol(property));
        }
        for info in self.get_index_infos_of_type(t).to_vec() {
            types.push(self.index_info(info).value_type);
        }
        Some(types)
    }

    /// The values of `t` where each is a primitive, or `None`.
    fn primitive_values(&self, t: TypeId) -> Option<FxHashSet<Primitive>> {
        self.members_of(t)
            .into_iter()
            .map(|member| self.primitive_value(member))
            .collect()
    }

    /// The value, or the kind of value, that the type `t`, no union, holds;
    /// `None` where it is no primitive. A brand's is its primitive part's.
    fn primitive_value(&self, t: TypeId) -> Option<Primitive> {
        let mut read = t;
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            read = self
                .ty(t)
                .types()
                .iter()
                .copied()
                .find(|&part| self.ty(part).flags.intersects(TypeFlags::PRIMITIVE))?;
        }
        let flags = self.ty(read).flags;
        Some(if flags.intersects(TypeFlags::UNDEFINED) {
            Primitive::Undefined
        } else if flags.intersects(TypeFlags::NULL) {
            Primitive::Null
        } else if flags.intersects(TypeFlags::BOOLEAN_LITERAL) {
            if read == self.true_type || read == self.regular_true_type {
                Primitive::True
            } else {
                Primitive::False
            }
        } else if flags.intersects(TypeFlags::STRING_LITERAL) {
            Primitive::String(self.get_string_literal_value_ref(read).to_owned())
        } else if flags.intersects(TypeFlags::NUMBER_LITERAL) {
            let value = self.get_number_literal_value(read).0;
            Primitive::Number(if value == 0.0 { 0.0_f64 } else { value }.to_bits())
        } else if flags.intersects(TypeFlags::BIG_INT_LITERAL) {
            Primitive::BigInt((&self.get_big_int_literal_value(read)).into())
        } else if flags.intersects(TypeFlags::STRING_LIKE) {
            Primitive::AnyString
        } else if flags.intersects(TypeFlags::NUMBER_LIKE) {
            Primitive::AnyNumber
        } else if flags.intersects(TypeFlags::BIG_INT_LIKE) {
            Primitive::AnyBigInt
        } else if flags.intersects(TypeFlags::ES_SYMBOL_LIKE) {
            Primitive::Symbol
        } else {
            return None;
        })
    }

    /// Whether one object can be of a type of `left` and of one of `right`;
    /// `None` where it is not told.
    fn share_an_object(&mut self, left: &[View], right: &[View]) -> Option<bool> {
        let mut told = true;
        for left in left {
            for right in right {
                match self.may_be_one_object(left, right) {
                    Some(true) => return Some(true),
                    Some(false) => {}
                    None => told = false,
                }
            }
        }
        told.then_some(false)
    }

    /// [`Self::share_an_object`] of two types.
    fn may_be_one_object(&mut self, left: &View, right: &View) -> Option<bool> {
        if !left.is_told || !right.is_told {
            return None;
        }
        if let (Some(left), Some(right)) = (left.class, right.class)
            && !self.has_base_type(left, right)
            && !self.has_base_type(right, left)
        {
            return Some(false);
        }
        let (few, many) = if left.required.len() <= right.required.len() {
            (&left.required, &right.required)
        } else {
            (&right.required, &left.required)
        };
        if few.iter().any(|(name, values)| {
            many.get(name)
                .is_some_and(|others| !share_a_value(values, others))
        }) {
            return Some(false);
        }
        if left.may_be_apart_from(right) || right.may_be_apart_from(left) {
            None
        } else {
            Some(true)
        }
    }
}

/// Whether `value`, a property's initializer, is a literal, whose type no
/// other expression tells; `stated` gets the types it is asserted to be of.
fn is_literal_value(ast: &Ast, value: Node, stated: &mut Vec<Node>) -> bool {
    let mut at = value;
    while at.is_some() {
        match at.kind(ast) {
            SyntaxKind::ParenthesizedExpression => at = at.expression(ast),
            SyntaxKind::AsExpression | SyntaxKind::SatisfiesExpression => {
                if !is_const_assertion(ast, at) {
                    stated.push(at.type_(ast));
                }
                at = at.expression(ast);
            }
            SyntaxKind::PrefixUnaryExpression => at = at.operand(ast),
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword => return true,
            _ => return false,
        }
    }
    false
}
