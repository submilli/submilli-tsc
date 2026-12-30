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

use rustc_hash::FxHashSet;

use super::built_ins::GivenBuiltIn;
use super::guards::{Way, is_nominal};
use super::instances::InstanceMember;
use super::instantiations::{Given, Giving, Instantiations};
use super::{Beside, Copied, Form, Lost, Rules};
use crate::prelude::{
    ModifierFlags, Name, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId, SymbolTable,
    TypeFlags, TypeId,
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

/// What is left of [`MAX_LISTS_WITHIN`], for each of the two searches.
pub(super) struct ListsLeft {
    by_types: usize,
    by_ways: usize,
}

impl Default for ListsLeft {
    fn default() -> Self {
        Self {
            by_types: MAX_LISTS_WITHIN,
            by_ways: MAX_LISTS_WITHIN,
        }
    }
}

impl ListsLeft {
    /// Whether one more is left for the search by types or `by_ways`, and
    /// takes it.
    fn take_one(&mut self, by_ways: bool) -> bool {
        let left = if by_ways {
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
        // (Whether a call gives such a value at all is asked once for the
        // assigns of a source: their other arguments are each of its own type.)
        self.member_given_beside(source, &Beside::default())?;
        let found = self.member_given_beside(source, beside)?;
        let way = Way::to(self.ast, copied);
        let past = self.search(source, beside, Some(&way));
        // (A search that a bound ends tells nothing of the calls left.)
        past.found.or_else(|| past.is_cut.then_some(found))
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
        let mut pending: VecDeque<(Given, usize)> = VecDeque::new();
        for part in self.parts(source) {
            if self.parameter_of(part).is_some() {
                let given = Given {
                    types: with_first(part, &beside.types),
                    giving: Giving::Held,
                    way: way.cloned().unwrap_or_default(),
                };
                pending.push_back((given, 0));
            }
        }
        let mut is_cut = false;
        let mut seen = FxHashSet::default();
        // (The nearest calls first: past the bound none is followed.)
        while let Some((given, depth)) = pending.pop_front() {
            if seen.len() >= MAX_GIVEN_LISTS {
                is_cut = true;
                break;
            }
            let parameter = given
                .types
                .first()
                .and_then(|&part| self.parameter_of(part));
            let Some(parameter) = parameter.filter(|_| seen.insert(given.clone())) else {
                continue;
            };
            for given in self.given_for(parameter, &given, way.is_some()) {
                if given.giving == Giving::Literal {
                    continue;
                }
                let (found, within) = self.judged(&given, beside);
                if found.is_some() {
                    return Search { found, is_cut };
                }
                for given in within {
                    if depth >= MAX_CALLS_WITHIN
                        || pending.len() >= MAX_GIVEN_LISTS
                        || !self.lists_left.take_one(way.is_some())
                    {
                        is_cut = true;
                        break;
                    }
                    pending.push_back((given, depth.saturating_add(1)));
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
        for &member in &left {
            for part in self.parts(member) {
                if self.parameter_of(part).is_some() {
                    within.push(Given {
                        types: with_first(part, types),
                        giving: given.giving,
                        way: given.way.clone(),
                    });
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
        if is_held && within.is_empty() {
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
                if !self.guards.keep_out(self.checker, self.ast, reads, member) {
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
    /// function that is called alike is the value. (`undefined` and `null` give
    /// no value to read: O-709, `Proposed`.)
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

    /// The type parameter that the source type `part` is, or is a mapped type
    /// of each member of (`Readonly<T>`), where the value of an
    /// `Object.assign` is typed with all of it.
    fn parameter_of(&mut self, part: TypeId) -> Option<TypeId> {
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
        (parameter.is_some() && self.is_type_parameter(parameter) && self.is_added_whole(parameter))
            .then_some(parameter)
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
    fn given_for(&mut self, parameter: TypeId, given: &Given, has_guards: bool) -> Vec<Given> {
        let instantiations = self
            .instantiations
            .take()
            .unwrap_or_else(|| Instantiations::of(self.checker, self.ast, &self.roots));
        let given = if has_guards {
            let read = given
                .way
                .last()
                .and_then(|read| self.guards.parameter_read(self.checker, self.ast, read));
            let (checker, ast) = (&mut *self.checker, self.ast);
            instantiations.given_by_ways(checker, ast, parameter, given, read.as_ref())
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
