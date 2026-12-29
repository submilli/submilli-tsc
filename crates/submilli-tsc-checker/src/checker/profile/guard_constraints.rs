//! Row `guard-constraint-variance` (the operator's O-434, D-1448; PRF-112):
//! which type parameters of a signature its guards alone give.
//!
//! `filter<S extends T>(p: (x: T) => x is S): S[]` takes no value of the type
//! `S`: each that it gives back is one of `T` that the guard passed. So a guard
//! `i is { v: number }` of an `Item` of a `v: number | null` narrows an `Item`
//! where a signature takes it, as it does where an `if` calls it: the constraint
//! is not held to the rows of a writable place, O-20 and O-21, and to every
//! other row as before.
//!
//! That holds of a signature no value of the type `S` reaches: a guard's
//! parameter is of the constraint (of an `unknown`, the value was no `T`), and
//! what the signature gives back takes no `S` (a function of an `S`, an object
//! with such a method), as a caller could pass one that no guard saw. A place
//! that the caller may write one to (`S[]`) takes one too, where a function of
//! what is given back may read it afterwards; but not where the body of the
//! function or the class called makes the place at each call and keeps it nowhere
//! ([`super::given_values`]). (An `S[]` alone is the row's own form. A function
//! that also keeps it in a variable of its own may read it too: the signature does
//! not tell, and the row lets that through.)
//!
//! What it does not own: the relation of the constraint of any other type
//! parameter, which [`super::relations`] checks.
//!
//! SUBMILLI INTERVENTION (O-434): this module is Submilli's, a part of the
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

use super::iterable_members::ITERABLE;
use super::relations::{RunOf, Undecided};
use crate::prelude::*;

/// How many types within a signature's result are read ([`Checker::read_given`]).
const TYPES_READ: usize = 64;

/// The prelude's containers that are only read, by name. (A mutable one is
/// [`Checker::is_invariant_container`]'s.)
const READ: [&str; 2] = ["ReadonlyMap", "ReadonlySet"];

/// What is met within a signature's result ([`Checker::read_given`]).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Given {
    /// A function of the program's.
    function: bool,
    /// A place of the type parameter that a caller may write.
    written: bool,
}

impl Given {
    pub(super) const fn is_written(self) -> bool {
        self.written
    }
}

/// The type parameter that a question is of.
#[derive(Clone, Copy, Debug)]
pub(super) struct GivenBy {
    pub(super) parameter: TypeId,
    /// Maps it to another type, so that a type that names it is told.
    pub(super) elsewhere: MapperId,
    pub(super) constraint: TypeId,
}

impl Checker<'_> {
    /// Whether the type argument `argument` of `parameter`, of the generic
    /// signature `generic`, which is not strictly assignable to the constraint
    /// `constraint` (its instance), satisfies it by row
    /// `guard-constraint-variance` (O-434): guards alone give `parameter`, and
    /// the strict assignability holds but for O-20 and O-21. Undecided until the
    /// deferred sites are checked, as what the signature returns may be what is
    /// being inferred (`again() { return first; }`, D-907). `call` is the call
    /// or the `new` of it; nil of none.
    pub(super) fn is_given_within(
        &mut self,
        (call, generic): (Node, SignatureId),
        parameter: TypeId,
        (argument, constraint): (TypeId, TypeId),
    ) -> Result<bool, Undecided> {
        if !self
            .strict_assignable(argument, constraint, RunOf::ReadingMembers)
            .ok_or(Undecided)?
        {
            return Ok(false);
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        Ok(self.is_given_by_guards_alone((call, generic), parameter))
    }

    /// Whether the generic signature `generic` is given its type parameter
    /// `parameter` by guards alone: a parameter of it whose type names
    /// `parameter` is a function of one signature, a guard `x is S` of an `x` of
    /// the constraint, and no other type parameter's constraint names it. Its
    /// result may, where it takes none ([`Checker::gives_alone`]).
    fn is_given_by_guards_alone(
        &mut self,
        (call, generic): (Node, SignatureId),
        parameter: TypeId,
    ) -> bool {
        let marker = self.marker_super_type;
        let elsewhere = self.new_simple_type_mapper(parameter, marker);
        for other in self.sig(generic).type_parameters.clone().iter().copied() {
            if other == parameter {
                continue;
            }
            let constraint = self.get_constraint_of_type_parameter(other);
            if constraint.is_some() && self.names_the_parameter(constraint, elsewhere) {
                return false;
            }
        }
        let mut guarded = false;
        for at in self.types_of_parameters(generic) {
            if !self.names_the_parameter(at, elsewhere) {
                continue;
            }
            if !self.is_guard_to(at, parameter, elsewhere) {
                return false;
            }
            guarded = true;
        }
        let constraint = self.get_constraint_of_type_parameter(parameter);
        let by = GivenBy {
            parameter,
            elsewhere,
            constraint,
        };
        guarded && self.gives_alone((call, generic), by)
    }

    /// Whether `callback`, the type of a parameter, is a guard `x is S` to the
    /// type parameter `parameter`, which `elsewhere` maps, of an `x` that is of
    /// its constraint; no parameter of the guard names it.
    fn is_guard_to(&mut self, callback: TypeId, parameter: TypeId, elsewhere: MapperId) -> bool {
        let callback = self.get_non_nullable_type(callback);
        let signature = self.get_single_call_signature(callback);
        if signature.is_nil() || !self.sig(signature).type_parameters.is_empty() {
            return false;
        }
        let predicate = self.get_type_predicate_of_signature(signature);
        if predicate.is_nil() {
            return false;
        }
        let said = self.pred(predicate);
        let (kind, of, index) = (said.kind, said.t, said.parameter_index);
        if kind != TypePredicateKind::IDENTIFIER || of != parameter {
            return false;
        }
        let tested = usize::try_from(index)
            .ok()
            .and_then(|index| self.sig(signature).parameters.get(index).copied());
        let Some(tested) = tested else {
            return false;
        };
        // (A `null` that the guard takes too is no `S`, or is of the constraint.)
        let tested = self.get_type_of_symbol(tested);
        let tested = self.get_non_nullable_type(tested);
        let constraint = self.get_constraint_of_type_parameter(parameter);
        constraint.is_some()
            && self.strict_assignable(tested, constraint, RunOf::Plain) == Some(true)
            && !self
                .types_of_parameters(signature)
                .into_iter()
                .any(|at| self.names_the_parameter(at, elsewhere))
    }

    /// Whether what the signature `generic` gives back, its result and what it
    /// says of an argument, takes no value of the type parameter that `by`
    /// tells: each type in it that names the
    /// parameter is the parameter, a container of the prelude's (`S[]`,
    /// `Iterable<S>`), an object of such members, or a function that gives one
    /// back and takes none; and it has no function of the program's beside a
    /// place that a caller may write such a value to, but where `call` makes the
    /// place ([`Checker::makes_what_it_gives`]).
    fn gives_alone(&mut self, (call, generic): (Node, SignatureId), by: GivenBy) -> bool {
        let pending = self.types_given_by(generic);
        // (Nothing of the parameter's type is given.)
        if !pending
            .iter()
            .any(|&given| self.names_the_parameter(given, by.elsewhere))
        {
            return true;
        }
        self.read_given(pending, by).is_some_and(|given| {
            !(given.function && given.written) || self.makes_what_it_gives(call, generic, by)
        })
    }

    /// What is met within the types `pending`, of the type parameter that `by`
    /// tells; none where one takes a value of it, or is not read.
    pub(super) fn read_given(&mut self, mut pending: Vec<TypeId>, by: GivenBy) -> Option<Given> {
        let mut given = Given::default();
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        while let Some(t) = pending.pop() {
            // (A value of the constraint is one that the guard is asked of.)
            let is_asked = t == by.constraint && !self.names_the_parameter(t, by.elsewhere);
            if is_asked || !met.insert(t) {
                continue;
            }
            if met.len() > TYPES_READ
                || !self.reads_given(t, by.elsewhere, &mut given, &mut pending)
            {
                return None;
            }
        }
        Some(given)
    }

    /// Reads the type `t` within a result for [`Checker::read_given`]: notes in
    /// `given` what it is and adds the types within it to `pending`. False where
    /// it takes a value of the parameter, or is a type that is not read.
    fn reads_given(
        &mut self,
        t: TypeId,
        elsewhere: MapperId,
        given: &mut Given,
        pending: &mut Vec<TypeId>,
    ) -> bool {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return true;
        }
        if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            pending.extend(self.ty(t).types().iter().copied());
            return true;
        }
        // (A value of a conditional type is one of a branch's:
        // `Exclude<T, S>` is a `T`.)
        if flags.intersects(TypeFlags::CONDITIONAL) {
            pending.push(self.get_true_type_from_conditional_type(t));
            pending.push(self.get_false_type_from_conditional_type(t));
            return true;
        }
        let names = self.names_the_parameter(t, elsewhere);
        if !flags.intersects(TypeFlags::OBJECT) || self.is_generic_mapped_type(t) {
            // (One that does not name the parameter may be a function's.)
            given.function |= flags.intersects(TypeFlags::INSTANTIABLE | TypeFlags::OBJECT);
            return !names;
        }
        if let Some(generic) = self.reference_target(t) {
            let symbol = self.ty(t).symbol;
            let is_the_preludes = symbol.is_some() && self.declared_by_the_prelude(symbol);
            // (An iterable's values may be given by a function of the program's.)
            let is_iterable = is_the_preludes && self.is_named(symbol, &[ITERABLE]);
            let is_written = self.is_invariant_container(generic)
                || self.is_array_or_tuple_type(t) && self.is_mutable_array_or_tuple(t);
            if is_written
                || is_iterable
                || self.is_array_or_tuple_type(t)
                || is_the_preludes && self.is_named(symbol, &READ)
            {
                given.written |= names && is_written;
                given.function |= is_iterable;
                pending.extend(self.get_type_arguments(t).to_vec());
                return true;
            }
            if is_the_preludes && !names {
                return true;
            }
        }
        self.reads_given_members(t, elsewhere, given, pending)
    }

    /// Whether the name of `symbol` is one of `names`.
    fn is_named(&self, symbol: SymbolId, names: &[&str]) -> bool {
        names.contains(&self.ast.names.text(&self.sym(symbol).name))
    }

    /// [`Checker::reads_given`] of the object type `t` by its signatures and its
    /// members, the private ones too: a static method of the class writes those of
    /// any instance.
    fn reads_given_members(
        &mut self,
        t: TypeId,
        elsewhere: MapperId,
        given: &mut Given,
        pending: &mut Vec<TypeId>,
    ) -> bool {
        for signature in self.get_signatures_of_type(t, SignatureKind::CALL).to_vec() {
            given.function = true;
            let gives = self.types_given_by(signature);
            let named: Vec<TypeId> = gives
                .into_iter()
                .chain(self.types_of_parameters(signature))
                .filter(|&at| self.names_the_parameter(at, elsewhere))
                .collect();
            if named.is_empty() {
                continue;
            }
            if !self.sig(signature).type_parameters.is_empty()
                || self
                    .types_of_parameters(signature)
                    .into_iter()
                    .any(|at| named.contains(&at))
            {
                return false;
            }
            pending.extend(named);
        }
        if !self
            .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
            .is_empty()
        {
            given.function = true;
            if self.names_the_parameter(t, elsewhere) {
                return false;
            }
        }
        for property in self.get_properties_of_object_type(t).to_vec() {
            let held = self.get_type_of_symbol(property);
            let flags = self.sym(property).flags;
            given.function |= flags.intersects(SymbolFlags::METHOD | SymbolFlags::ACCESSOR);
            // (No method is written, row `method-slot-write`, O-192.)
            if !flags.intersects(SymbolFlags::METHOD) && !self.is_readonly_symbol(property) {
                let taken = self.get_write_type_of_symbol(property);
                given.written |= self.names_the_parameter(taken, elsewhere);
            }
            pending.push(held);
        }
        for info in self.get_index_infos_of_type(t).to_vec() {
            let info = self.index_info(info);
            let (held, readonly) = (info.value_type, info.is_readonly);
            given.written |= !readonly && self.names_the_parameter(held, elsewhere);
            pending.push(held);
        }
        true
    }

    /// The type that `signature` returns, and the one that its predicate says
    /// of an argument.
    fn types_given_by(&mut self, signature: SignatureId) -> Vec<TypeId> {
        let mut given = vec![self.get_return_type_of_signature(signature)];
        let predicate = self.get_type_predicate_of_signature(signature);
        if predicate.is_some() {
            given.extend(Some(self.pred(predicate).t).filter(|said| said.is_some()));
        }
        given
    }

    /// The types of the parameters of `signature`, with its `this`.
    fn types_of_parameters(&mut self, signature: SignatureId) -> Vec<TypeId> {
        let this = self.sig(signature).this_parameter;
        let parameters = self.sig(signature).parameters.clone();
        std::iter::once(this)
            .filter(|this| this.is_some())
            .chain(parameters.iter().copied())
            .map(|parameter| self.get_type_of_symbol(parameter))
            .collect()
    }

    /// Whether the type `t` names the type parameter that `elsewhere` maps
    /// to another: its instance is then another type.
    pub(super) fn names_the_parameter(&mut self, t: TypeId, elsewhere: MapperId) -> bool {
        self.instantiate_type(t, elsewhere) != t
    }
}
