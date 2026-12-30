//! What `Object.assign` copies of a value that the program's calls give a type
//! parameter (rows `object-assign-held-instance`, O-582,
//! `object-assign-parameter-built-in`, O-637, and
//! `object-assign-of-built-in-interface`, O-670): the call is typed with all
//! that the parameter is, and the copy lacks a class's methods, what the
//! runtime makes, and all that a function or a primitive is.
//!
//! The calls are followed by their types first ([`Rules::member_given_beside`]),
//! which each copy of a source shares. Where they give such a value, they are
//! followed again with the tests on the value's way to this copy ([`Way`],
//! I-2398): what a test keeps from it is no error's.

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

use std::collections::VecDeque;

use rustc_hash::{FxHashMap, FxHashSet};

use super::built_ins::GivenBuiltIn;
use super::givings::Giving;
use super::guards::{PartOf, Root, Way, is_nominal};
use super::instances::InstanceMember;
use super::instantiations::{Given, Instantiations, type_before_tests};
use super::{Beside, Copied, Form, Lost, Rules};
use crate::prelude::{
    Checker, ModifierFlags, Name, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId,
    SymbolTable, TypeData, TypeFlags, TypeId,
};
use crate::type_parts::union_members;

/// What a copy lacks of a value that a call gives a type parameter.
#[derive(Clone, Copy)]
pub(super) enum GivenMember {
    /// The value is a class's instance.
    OfInstance(InstanceMember),
    /// The value is of the type `held`, an interface or an object type that an
    /// instance is of, and no literal makes it.
    OfHeld { held: TypeId, member: SymbolId },
    /// The runtime makes the value, or what it extends.
    OfBuiltIn(GivenBuiltIn),
    /// The value is of the type `function`, and is called, or only constructed.
    OfFunction { function: TypeId, is_called: bool },
    /// The value is of the primitive type `primitive`.
    OfPrimitive { primitive: TypeId },
}

/// The generic calls within one another that a type is followed through at
/// most: a function that gives itself a type of its own type parameter would
/// have no end.
const MAX_CALLS_WITHIN: usize = 32;

/// The lists of types that the calls within one another give a source and the
/// arguments beside it, of which a method is looked for at most: two calls in
/// each function of a chain double them. Past it the source is TypeScript's.
const MAX_GIVEN_LISTS: usize = 256;

/// The lists that calls within calls give, of all sources of a program at
/// most: each `Object.assign` of a chain of functions asks for its own.
const MAX_LISTS_WITHIN: usize = 2048;

/// The lists that a search follows beside those of [`MAX_GIVEN_LISTS`], with
/// these: of what is given beside the type that TypeScript infers of all.
const MAX_LISTS_ADDED: usize = 2 * MAX_GIVEN_LISTS;

/// The parts of a value that the ways of one list are followed for: a function
/// that calls itself with two parts of what it takes doubles them.
const MAX_PARTS_FOLLOWED: usize = 8;

/// A list that a search is to follow.
struct Followed {
    given: Given,
    /// The calls within one another that give it.
    depth: usize,
    /// Whether it is by what TypeScript infers alone, on the first way of each.
    is_told: bool,
}

/// What a search has followed of a list.
#[derive(Default)]
struct Seen {
    /// What the source is a part of.
    from: FxHashSet<Option<PartOf<Root>>>,
    /// [`Followed::is_told`].
    is_told: bool,
}

/// What is left of [`MAX_LISTS_WITHIN`], for each of the two searches, and for
/// the lists that [`MAX_LISTS_ADDED`] is of.
pub(super) struct ListsLeft {
    by_types: usize,
    by_ways: usize,
    added: usize,
}

impl Default for ListsLeft {
    fn default() -> Self {
        Self {
            by_types: MAX_LISTS_WITHIN,
            by_ways: MAX_LISTS_WITHIN,
            added: MAX_LISTS_WITHIN,
        }
    }
}

impl ListsLeft {
    /// Whether one more is left for the search by types or `by_ways`, or, where
    /// it is not `is_told`, for those added, and takes it.
    fn take_one(&mut self, by_ways: bool, is_told: bool) -> bool {
        let left = if !is_told {
            &mut self.added
        } else if by_ways {
            &mut self.by_ways
        } else {
            &mut self.by_types
        };
        let Some(next) = left.checked_sub(1) else {
            return false;
        };
        *left = next;
        true
    }
}

/// What a search of the calls finds.
#[derive(Default)]
struct Search {
    found: Option<GivenMember>,
    /// Whether a bound ended it before each call was followed.
    is_cut: bool,
}

/// What the tests on a value's way leave of its type.
#[derive(Default)]
struct Left {
    /// The types of which a value may go on to the copy.
    left: Vec<TypeId>,
    /// The types that the tests take away, but whose values may be instances of
    /// a class that they let through.
    by_class: Vec<TypeId>,
}

/// The types within one another that [`type_parameters_in`] looks into at most.
const MAX_TYPES_WITHIN: usize = 64;

/// The type parameters that the keys of a mapped type, and what it maps, are
/// made of: themselves, by a `keyof`, a member's type or a condition (`Omit<T,
/// K>`).
fn type_parameters_in(checker: &Checker<'_>, types: [TypeId; 2]) -> Vec<TypeId> {
    let mut found = Vec::new();
    let mut seen = FxHashSet::default();
    let mut pending: Vec<TypeId> = types.into_iter().rev().collect();
    while let Some(ty) = pending.pop() {
        if ty.is_nil() || seen.len() >= MAX_TYPES_WITHIN || !seen.insert(ty) {
            continue;
        }
        match &checker.ty(ty).data {
            TypeData::TypeParameter(_) => found.push(ty),
            TypeData::Index(index) => pending.push(index.target),
            TypeData::IndexedAccess(access) => {
                pending.extend([access.index_type, access.object_type]);
            }
            TypeData::Conditional(conditional) => {
                pending.extend([conditional.extends_type, conditional.check_type]);
            }
            TypeData::Union(_) | TypeData::Intersection(_) => {
                pending.extend(checker.ty(ty).types().iter().rev().copied());
            }
            _ => {}
        }
    }
    found
}

/// `first` and `rest`, one after the other.
fn with_first(first: TypeId, rest: &[TypeId]) -> Vec<TypeId> {
    std::iter::once(first).chain(rest.iter().copied()).collect()
}

impl Rules<'_, '_, '_> {
    /// The member of a value that a call of the program gives where a source of
    /// an `Object.assign`, `copied`, is of a type parameter, in the type
    /// `source`, that its copy lacks, and that none of the arguments `beside`
    /// gives the value in that call. None of a value that a test keeps from
    /// the copy.
    pub(super) fn member_given(
        &mut self,
        source: TypeId,
        copied: Node,
        beside: &Beside,
    ) -> Option<GivenMember> {
        if let Some(before) = type_before_tests(self.checker, self.ast, copied) {
            return self.member_past_tests(before, copied, beside);
        }
        // (Whether a call gives such a value at all is asked once for the
        // assigns of a source: their other arguments are each of its own type.)
        self.member_given_beside(source, &Beside::default())?;
        let found = self.member_given_beside(source, beside)?;
        let way = self.way_to(copied);
        let past = self.search(source, beside, Some(&way));
        // (A search that a bound ends tells nothing of the calls left.)
        past.found.or_else(|| past.is_cut.then_some(found))
    }

    /// The way of the value of the expression `copied` to its copy.
    fn way_to(&mut self, copied: Node) -> Way {
        let sources = (self.ast, self.roots.as_slice());
        self.guards.way_to(self.checker, sources, copied)
    }

    /// [`Self::member_given`] of a name that TypeScript narrows to `never` where
    /// it is copied, whose type before its tests is `before`: a value whose class
    /// only has the members of the one tested may be there.
    fn member_past_tests(
        &mut self,
        before: TypeId,
        copied: Node,
        beside: &Beside,
    ) -> Option<GivenMember> {
        if super::is_made_by_literal(self.checker, self.ast, copied) {
            return None;
        }
        let given = Given {
            types: with_first(before, &beside.types),
            giving: Giving::Held,
            way: self.way_to(copied),
        };
        let (found, within) = self.judged(&given, beside);
        found.or_else(|| self.followed(within, beside, true).found)
    }

    /// [`Self::member_given`] by the types alone, for one list of other
    /// arguments.
    fn member_given_beside(&mut self, source: TypeId, beside: &Beside) -> Option<GivenMember> {
        let asked = (with_first(source, &beside.types), beside.made.clone());
        if let Some(&known) = self.given.get(&asked) {
            return known;
        }
        let found = self.search(source, beside, None).found;
        self.given.insert(asked, found);
        found
    }

    /// The first member that the copy lacks of what the calls give: by their
    /// types or, with the `way` of the value copied, of what the tests on it
    /// leave.
    fn search(&mut self, source: TypeId, beside: &Beside, way: Option<&Way>) -> Search {
        let mut first = Vec::new();
        for part in self.parts(source) {
            if self.is_typed_whole(part) && self.followed_in(part).is_some() {
                let given = Given {
                    types: with_first(part, &beside.types),
                    giving: Giving::Held,
                    way: way.cloned().unwrap_or_default(),
                };
                first.push(given);
            }
        }
        self.followed(first, beside, way.is_some())
    }

    /// [`Self::search`] from what `first` gives, by the types or `by_ways`.
    ///
    /// What a value is given beside the type that TypeScript infers of all, and
    /// the ways that differ in nothing but the part of a value that they are
    /// of, are followed within bounds of their own: past them only what they
    /// would tell is not told.
    fn followed(&mut self, first: Vec<Given>, beside: &Beside, by_ways: bool) -> Search {
        let mut pending: VecDeque<Followed> = first
            .into_iter()
            .map(|given| Followed {
                given,
                depth: 0,
                is_told: true,
            })
            .collect();
        let mut told_pending = pending.len();
        let mut told = 0_usize;
        let mut is_cut = false;
        let mut seen: FxHashMap<Given, Seen> = FxHashMap::default();
        // (The nearest calls first: past the bound none is followed.)
        while let Some(mut next) = pending.pop_front() {
            if next.is_told {
                told_pending = told_pending.saturating_sub(1);
                if told >= MAX_GIVEN_LISTS {
                    is_cut = true;
                    break;
                }
            }
            let first = next.given.types.first().copied();
            let Some(parameter) = first.and_then(|part| self.followed_in(part)) else {
                continue;
            };
            let from = next.given.way.take_from();
            let is_full = seen.len() >= MAX_LISTS_ADDED;
            let known = match seen.get_mut(&next.given) {
                Some(known) => known,
                None if is_full && !next.is_told => continue,
                None => seen.entry(next.given.clone()).or_default(),
            };
            let from = from.filter(|_| known.from.len() < MAX_PARTS_FOLLOWED);
            let is_first_told = next.is_told && !known.is_told;
            if !known.from.insert(from.clone()) && !is_first_told {
                continue;
            }
            known.is_told |= next.is_told;
            told = told.saturating_add(usize::from(is_first_told));
            next.given.way.set_from(from);
            // (The lists that differ in their part alone are one of those told.)
            let mut told_here = FxHashSet::default();
            for (given, is_told) in self.given_for(parameter, &next.given, by_ways) {
                if given.giving == Giving::Literal {
                    continue;
                }
                let (found, within) = self.judged(&given, beside);
                if found.is_some() {
                    return Search { found, is_cut };
                }
                let is_told = is_told && is_first_told && told_here.insert(given.without_from());
                for given in within {
                    let is_past = next.depth >= MAX_CALLS_WITHIN
                        || is_told && told_pending >= MAX_GIVEN_LISTS
                        || !self.lists_left.take_one(by_ways, is_told);
                    if is_past {
                        is_cut |= is_told;
                        break;
                    }
                    told_pending = told_pending.saturating_add(usize::from(is_told));
                    pending.push_back(Followed {
                        given,
                        depth: next.depth.saturating_add(1),
                        is_told,
                    });
                }
            }
        }
        Search {
            found: None,
            is_cut,
        }
    }

    /// The member that the copy lacks of what one call gives, `given`, with the
    /// arguments `beside` it; and what is given by a type parameter of the
    /// caller's, which its own calls tell.
    fn judged(&mut self, given: &Given, beside: &Beside) -> (Option<GivenMember>, Vec<Given>) {
        let Some((&source, types)) = given.types.split_first() else {
            return (None, Vec::new());
        };
        let beside = Beside {
            types: types.to_vec(),
            made: beside.made.clone(),
        };
        let reads = given.way.reads();
        let Left { left, by_class } = self.left_of(source, reads);
        let mut within = Vec::new();
        // (Of what a caller's type parameter is, its own calls alone tell.)
        let mut is_told_within = false;
        for &member in &left {
            for part in self.parts(member) {
                if self.followed_in(part).is_some() {
                    within.push(Given {
                        types: with_first(part, types),
                        giving: given.giving,
                        way: given.way.clone(),
                    });
                }
                if self.parameter_in(part).is_some() {
                    is_told_within = true;
                } else if let Some(found) = self.lacked_of(part, &beside) {
                    return (Some(found), within);
                }
            }
        }
        let is_held = given.giving == Giving::Held;
        for &member in &by_class {
            if (is_held || self.lacked_of(member, &beside).is_some())
                && let Some(found) = self.member_of_given(&beside, |rules, kept| {
                    rules.member_of_class(member, reads, kept)
                })
            {
                return (Some(found), within);
            }
        }
        if is_held && !is_told_within {
            for &member in &left {
                let found = self.member_of_given(&beside, |rules, kept| {
                    rules.member_of_held(member, reads, kept)
                });
                if found.is_some() {
                    return (found, within);
                }
            }
        }
        (None, within)
    }

    /// What the tests of `reads` leave of a value of the type `source`: itself
    /// where they take none of its union's members away.
    fn left_of(&mut self, source: TypeId, reads: &[Node]) -> Left {
        let mut found = Left::default();
        if !reads.is_empty() {
            for member in union_members(self.checker, source) {
                let sources = (self.ast, self.roots.as_slice());
                if !self.guards.keep_out(self.checker, sources, reads, member) {
                    found.left.push(member);
                } else if !is_nominal(self.checker, member) {
                    found.by_class.push(member);
                }
            }
            if found.left.len() < union_members(self.checker, source).len() {
                return found;
            }
        }
        found.left = vec![source];
        found
    }

    /// What the copy of a value of the type `part`, no type parameter, lacks
    /// whatever makes the value, and none of the arguments `beside` gives it.
    fn lacked_of(&mut self, part: TypeId, beside: &Beside) -> Option<GivenMember> {
        self.member_of_given(beside, |rules, kept| rules.member_lacked_by(part, kept))
            .or_else(|| self.no_object(part, beside))
    }

    /// The function or the primitive that a value of the type `part` is, whose
    /// copy is an object: neither is one of its properties. A target of a
    /// function that is called alike is the value. (`undefined` and `null` are
    /// TypeScript's: O-709, D-1746.)
    fn no_object(&mut self, part: TypeId, beside: &Beside) -> Option<GivenMember> {
        let flags = self.checker.ty(part).flags;
        if flags.intersects(TypeFlags::PRIMITIVE)
            && !flags.intersects(TypeFlags::NULLABLE | TypeFlags::VOID)
        {
            let primitive = self.checker.get_base_type_of_literal_type(part);
            return Some(GivenMember::OfPrimitive { primitive });
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        let calls = self
            .checker
            .get_signatures_of_type(part, SignatureKind::CALL);
        let constructs = self
            .checker
            .get_signatures_of_type(part, SignatureKind::CONSTRUCT);
        if calls.is_empty() && constructs.is_empty() {
            return None;
        }
        if let Some(&target) = beside.types.first() {
            let alone = self.checker.new_anonymous_type(
                SymbolId::NIL,
                SymbolTable::NIL,
                &calls,
                &constructs,
                &[],
            );
            if self.checker.is_type_assignable_to(target, alone) {
                return None;
            }
        }
        Some(GivenMember::OfFunction {
            function: part,
            is_called: !calls.is_empty(),
        })
    }

    /// The member that `lacked` finds of a value given by a call, whose copy
    /// lacks it, and which none of the arguments `beside` gives the value.
    fn member_of_given(
        &mut self,
        beside: &Beside,
        lacked: impl Fn(&mut Self, &FxHashSet<Name>) -> Option<GivenMember>,
    ) -> Option<GivenMember> {
        lacked(self, &FxHashSet::default())?;
        let kept = self.given_beside(beside);
        lacked(self, &kept)
    }

    /// The member, of none of the names `kept`, that the copy of a value of
    /// the type `part` lacks whatever makes the value: a method or an accessor
    /// of the instance that it is (`P`, `Readonly<P>`), or what the prelude
    /// declares of a value the runtime makes.
    fn member_lacked_by(&mut self, part: TypeId, kept: &FxHashSet<Name>) -> Option<GivenMember> {
        let instance = self
            .method_of_instance(part, kept)
            .or_else(|| self.mapped_instance(part, kept));
        if let Some(instance) = instance {
            return Some(GivenMember::OfInstance(instance));
        }
        let given = self
            .built_ins
            .first_given(self.checker, self.ast, part, kept)?;
        Some(GivenMember::OfBuiltIn(given))
    }

    /// The member, of none of the names `kept`, that the copy of a value of
    /// the type `held` may lack, which no literal makes: that of a class's
    /// instance, which the tests of `reads` let through, that a source of
    /// `Object.assign` of that type is an error for, or a built-in's.
    fn member_of_held(
        &mut self,
        held: TypeId,
        reads: &[Node],
        kept: &FxHashSet<Name>,
    ) -> Option<GivenMember> {
        let copied = Copied {
            form: Form::Assign,
            at: Node::NIL,
            value: None,
            left_out: kept,
            given: Some(reads),
        };
        match self.lost(held, &copied)? {
            Lost::OfBuiltIn { held, member } => Some(GivenMember::OfBuiltIn(GivenBuiltIn {
                value: held,
                member,
                of_interface: true,
            })),
            lost => Some(GivenMember::OfHeld {
                held,
                member: lost.member()?,
            }),
        }
    }

    /// The member, of none of the names `kept`, of a class whose instance a
    /// value of the type `held` may be, which the tests of `reads` let through.
    fn member_of_class(
        &mut self,
        held: TypeId,
        reads: &[Node],
        kept: &FxHashSet<Name>,
    ) -> Option<GivenMember> {
        let found = self.instance_let_through(held, reads, kept)?;
        Some(GivenMember::OfHeld {
            held,
            member: found.member,
        })
    }

    /// Whether the value of an `Object.assign` of a source of the type `part` is
    /// typed with all of it, whatever a type parameter in it is.
    fn is_typed_whole(&mut self, part: TypeId) -> bool {
        self.parameter_in(part)
            .is_none_or(|parameter| self.is_added_whole(parameter))
    }

    /// The type parameter that the type `part` is, or is a mapped type of each
    /// member of (`Readonly<T>`).
    fn parameter_in(&mut self, part: TypeId) -> Option<TypeId> {
        let parameter = if self
            .checker
            .ty(part)
            .object_flags
            .intersects(ObjectFlags::MAPPED)
        {
            self.checker.get_homomorphic_type_variable(part)
        } else {
            part
        };
        (parameter.is_some() && self.is_type_parameter(parameter)).then_some(parameter)
    }

    /// The type parameter whose calls tell what the type `part` is:
    /// [`Self::parameter_in`], or one that names the members of a mapped type or
    /// what it maps (`Pick<P, K>`).
    fn followed_in(&mut self, part: TypeId) -> Option<TypeId> {
        if let Some(parameter) = self.parameter_in(part) {
            return Some(parameter);
        }
        let data = self.checker.ty(part);
        if !data.object_flags.intersects(ObjectFlags::MAPPED)
            || !self.checker.could_contain_type_variables(part)
        {
            return None;
        }
        let of_keys = self.checker.get_constraint_type_from_mapped_type(part);
        let mapped = self.checker.get_modifiers_type_from_mapped_type(part);
        let parameters = type_parameters_in(self.checker, [of_keys, mapped]);
        let instantiations = self.instantiations();
        parameters
            .into_iter()
            .find(|&parameter| instantiations.gives(parameter))
    }

    /// What the caller's calls give, once asked for.
    fn instantiations(&mut self) -> &Instantiations {
        let Self {
            instantiations,
            checker,
            ast,
            roots,
            ..
        } = self;
        instantiations.get_or_insert_with(|| Instantiations::of(checker, ast, roots))
    }

    /// Whether the value of an `Object.assign` of a source of the type
    /// parameter `parameter` is typed with all of it: one bounded by a class's
    /// instance, an array or a primitive the checker's hook reads by its bound
    /// (O-215 to O-217).
    fn is_added_whole(&mut self, parameter: TypeId) -> bool {
        let bound = self.bound_of(parameter);
        union_members(self.checker, bound).into_iter().all(|part| {
            !self.checker.adds_nothing(part) && !self.checker.is_more_than_its_properties(part)
        })
    }

    /// What each type of `given` is in the caller's calls that give a type for
    /// the type parameter `parameter`; where `has_guards`, with the way of the
    /// value through each.
    fn given_for(
        &mut self,
        parameter: TypeId,
        given: &Given,
        has_guards: bool,
    ) -> Vec<(Given, bool)> {
        let instantiations = self
            .instantiations
            .take()
            .unwrap_or_else(|| Instantiations::of(self.checker, self.ast, &self.roots));
        let given = if has_guards {
            let sources = (self.ast, self.roots.as_slice());
            let guards = &mut self.guards;
            instantiations.given_by_ways(self.checker, sources, guards, (parameter, given))
        } else {
            instantiations.given_for(self.checker, parameter, given)
        };
        self.instantiations = Some(instantiations);
        given.into_iter().collect()
    }

    /// The first method or accessor of the instances of the class type `ty`
    /// that a reader of a value typed so may use, of none of the names
    /// `left_out`.
    fn method_of_instance(
        &mut self,
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<InstanceMember> {
        if !self.checker.is_class_instance(ty) || self.checker.is_built_in_value(ty) {
            return None;
        }
        let members = self.checker.get_properties_of_type(ty);
        let member = members.iter().copied().find(|&member| {
            let hidden = ModifierFlags::PRIVATE | ModifierFlags::PROTECTED;
            let modifiers = self
                .checker
                .get_declaration_modifier_flags_from_symbol(member);
            let symbol = self.checker.sym(member);
            !symbol.flags.intersects(SymbolFlags::OPTIONAL)
                && !left_out.contains(&symbol.name)
                && !modifiers.intersects(hidden)
                && !self.checker.is_private_identifier_symbol(member)
                && !self.checker.is_spreadable_property(member)
        })?;
        Some(InstanceMember {
            class: self.checker.ty(ty).symbol,
            member,
        })
    }
}
