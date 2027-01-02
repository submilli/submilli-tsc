//! What a call makes of an empty array (PRF-399, D-1988, D-1989, D-1993): what it gives back,
//! what its callbacks are called with, and what its parameters take.
//!
//! TypeScript resolved the call for a `never[]`. For each holder of an array that is its
//! receiver, an argument, or what a function given to it returns, the call is typed again with
//! the holder's type of it ([`Checker::calls_held`]), beside what it is of an array of no
//! element: the parts that the two do not have in common are the holder's.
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

use super::empty_reads::{Apart, DEPTH, Test, Within};
use super::fresh_values::Filled;
use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::pattern_values::index_named;
use super::put_values::gives_its_container;
use super::relations::{Outcome, PairPlace, RunOf};
use super::written_values::{past_transparent, returns_as_written, values_of_returns};
use crate::prelude::*;

/// The methods of an array that give those of its elements that a test passes.
const TESTED: [&str; 3] = ["filter", "find", "findLast"];

/// Most members of an object that are asked for a function, and how deep.
const MEMBERS: usize = 64;
const LEVELS: usize = 4;

/// A call as the holder of an empty array sees it: with that array of the holder's type.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct CallHeld {
    signature: SignatureId,
    /// The same as TypeScript sees the array: with no element.
    own: SignatureId,
    pub(super) holder: Holder,
    /// Whether the call has a copy of the array, or gives one.
    pub(super) is_copied: bool,
    /// See [`HeldPart::is_unsure`].
    pub(super) is_unsure: bool,
    /// See [`HeldPart::is_made`].
    pub(super) is_made: bool,
}

/// A type with a part of an empty array: at the type of what holds that, and at TypeScript's.
#[derive(Clone, Copy)]
pub(super) struct Around {
    pub(super) at_the_holders: TypeId,
    pub(super) own: TypeId,
}

/// The type arguments of a generic function as a call that takes an empty array gives them.
struct Instance {
    generic: SignatureId,
    /// TypeScript's; and where it is inferred from the array, that of what holds the array, and
    /// what it is of an array of no element.
    arguments: Vec<(TypeId, Option<(TypeId, TypeId)>)>,
    /// Whether one that is inferred from more than the array is of both.
    is_widened: bool,
}

impl Instance {
    /// Whether no type argument is inferred from the arrays of both.
    fn is_apart_from(&self, other: &Self) -> bool {
        self.arguments
            .iter()
            .zip(&other.arguments)
            .all(|((_, one), (_, other))| one.is_none() || other.is_none())
    }

    /// Takes what is inferred from the array of `other` too.
    fn join(&mut self, other: Self) {
        for ((_, known), (_, changed)) in self.arguments.iter_mut().zip(other.arguments) {
            *known = known.or(changed);
        }
        self.is_widened |= other.is_widened;
    }
}

impl Checker<'_> {
    /// Adds to `found` who holds what `call` gives of the empty arrays that it is of, or is
    /// given: at the type that the call has of each holder's.
    pub(super) fn empties_of_a_call(
        &mut self,
        call: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        if self.out_of_work() {
            return;
        }
        let own = self.type_of_value(call);
        if own.is_nil() {
            return;
        }
        // (Of an element or `undefined`, as `pop` gives, TypeScript leaves the `undefined`. A
        // type argument may have more than what the array gives it, `or(c[0], "a")`.)
        let is_told = self.ty(own).flags.intersects(TypeFlags::UNDEFINED)
            || self.has_an_empty_array(own)
            || self.is_inferred(call);
        let before = found.len();
        let method = self.method_of_the_library(call);
        // (What it is called on is followed once: a chain of calls is as long as its budget.)
        let mut around = None;
        if method.is_none() && self.empties_read(call).is_none() {
            around = self.empties_of_the_receiver(call, (&mut *steps, depth));
            self.empties_of_the_result((call, around.as_deref()), (&mut *steps, depth), found);
        }
        // (A method may be one of an array that has more than what the empty one gives it.)
        if !is_told && method.is_none() {
            return;
        }
        if method.is_some() {
            self.empties_put_by(call, (&mut *steps, depth), found);
        }
        let filled = method.and_then(|method| self.fills_an_array(method));
        let is_receiver = method.is_some() && gives_its_container(self.ast, call);
        if is_receiver || filled.is_some_and(Filled::is_receiver) {
            if let Some(receiver) = self.receiver_of(call) {
                self.empties_of(receiver, (steps, depth), found);
            }
            return;
        }
        let makes_an_array = filled.is_some() && self.is_of_never(own);
        if makes_an_array {
            found.extend(self.made_empty(call));
        }
        if let Some(Filled::ByCallback(position) | Filled::ByCallbacksArrays(position)) = filled {
            let is_of_arrays = matches!(filled, Some(Filled::ByCallbacksArrays(_)));
            // (Of any other than a function that is surely known, its type says what it returns.)
            if let Some(given) = self.given_by_a_callback(call, position) {
                for held in given {
                    found.extend(if is_of_arrays {
                        self.part_flattened(held)
                    } else {
                        Some(held.within(Part::Element))
                    });
                }
                return;
            }
        }
        if let Some(method) = method
            && (makes_an_array || filled.is_some() && self.has_an_empty_array(own))
        {
            self.empties_added_by((call, method), (&mut *steps, depth), found);
        }
        for held in self.calls_held((call, around), (steps, depth), None) {
            let place = self.get_return_type_of_signature(held.signature);
            let own = self.get_return_type_of_signature(held.own);
            let Some(own) = self.own_beside(place, own) else {
                continue;
            };
            let mut held = HeldPart::of_a_call(&held, place, own);
            held.is_copied |= filled.is_some() && self.is_array_type(place);
            let held = self.left_by_a_test(call, held);
            // (What its method returns may be told already: twice at each call of a chain.)
            if !found.iter().skip(before).any(|known| *known == held) {
                found.push(held);
            }
        }
    }

    /// Adds to `found` who holds what the arguments of `call`, of the library's `method` that
    /// makes an array of them too, put in it (`xs.concat(c)`).
    fn empties_added_by(
        &mut self,
        (call, method): (Node, Node),
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let from = match self.names_of_a_librarys(method) {
            Some((_, "concat")) => 0,
            Some((_, "with")) => 1,
            Some((_, "toSpliced")) => 2,
            _ => return,
        };
        let is_of_arrays = from == 0;
        for argument in call.arguments(self.ast).iter().skip(from) {
            let is_spread = is_spread_element(self.ast, argument);
            let value = if is_spread {
                argument.expression(self.ast)
            } else {
                argument
            };
            let mut inner = Vec::new();
            self.empties_of(value, (&mut *steps, depth), &mut inner);
            for held in inner {
                let held = if is_spread {
                    self.element_held(&held)
                } else {
                    Some(held)
                };
                let Some(held) = held else { continue };
                // (`concat` takes an array apart, and adds any other value.)
                let is_apart = is_of_arrays
                    && (!held.way.is_empty() || {
                        let own = self.array_of_never(held.own);
                        self.is_array_type(own)
                    });
                found.extend(if is_apart {
                    self.part_spread(held)
                } else {
                    Some(held.within(Part::Element))
                });
            }
        }
    }

    /// Adds to `found` the function `function` of no written result, by who holds what it
    /// returns.
    pub(super) fn empties_of_a_function(&mut self, function: Node, found: &mut Vec<HeldPart>) {
        let ty = if matches!(
            function.kind(self.ast),
            SyntaxKind::MethodDeclaration | SyntaxKind::FunctionDeclaration
        ) {
            let symbol = self.get_symbol_of_declaration(function);
            self.get_type_of_symbol(symbol)
        } else {
            self.type_of_value(function)
        };
        let Some(result) = self.result_of(ty) else {
            return;
        };
        for held in self.empties_declared(function).iter() {
            if let Some(around) = self.around_held(result, held) {
                let place = self.function_giving(around.at_the_holders);
                let own = self.function_giving(around.own);
                found.push(HeldPart {
                    way: Vec::new(),
                    place,
                    own,
                    is_told_there: false,
                    ..held.clone()
                });
            }
        }
    }

    /// Adds to `found` who holds what the function that `call` calls returns, where that is what
    /// another expression gives (`memo(() => c[0]!)()`): `around` has the places that hold an
    /// empty array of what it is a method of.
    fn empties_of_the_result(
        &mut self,
        (call, around): (Node, Option<&[HeldPart]>),
        bounds: (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        if call.kind(self.ast) != SyntaxKind::CallExpression {
            return;
        }
        let callee = call.expression(self.ast);
        let mut inner = Vec::new();
        if let Some(around) = around {
            let access = past_transparent(self.ast, callee);
            self.empties_of_a_member((access, false), around, &mut inner);
        } else {
            self.empties_of(callee, bounds, &mut inner);
        }
        for held in inner {
            if !held.way.is_empty() {
                continue;
            }
            // (Of an element, TypeScript calls what the value may be besides.)
            if self.is_never(held.own) {
                if let Some(given) = self.part_of_a_reader(&held, Within::Result) {
                    found.push(HeldPart {
                        is_given: true,
                        ..given
                    });
                    continue;
                }
                let place = self.get_non_nullable_type(held.place);
                if let Some(place) = self.result_of(place) {
                    found.push(HeldPart {
                        place,
                        is_given: true,
                        ..held
                    });
                }
                continue;
            }
            let results = (self.result_of(held.place), self.result_of(held.own));
            if let (Some(place), Some(own)) = results
                && let Some(own) = self.own_beside(place, own)
            {
                found.push(HeldPart {
                    place,
                    own,
                    is_given: true,
                    ..held
                });
            }
        }
    }

    /// Whether `call` is of a generic function whose type arguments TypeScript infers.
    fn is_inferred(&mut self, call: Node) -> bool {
        call.type_arguments(self.ast).is_empty()
            && self.resolved_call(call).is_some_and(|resolved| {
                let generic = self.sig(resolved).target;
                generic.is_some() && !self.sig(generic).type_parameters.is_empty()
            })
    }

    /// TypeScript's type of what a call gives of an array of no element, as `own` says, where it
    /// is `place` of the holder's. Of a union that has more than the elements of the array
    /// (`T | D`), that is of the part that TypeScript leaves out; none where both are the same.
    fn own_beside(&mut self, place: TypeId, own: TypeId) -> Option<TypeId> {
        self.own_beside_within((place, own), DEPTH)
    }

    /// See [`Checker::own_beside`], of a function that gives functions to `left` levels: one that
    /// gives itself (`type F = () => F`) has no last.
    fn own_beside_within(&mut self, (place, own): (TypeId, TypeId), left: usize) -> Option<TypeId> {
        if place.is_nil() || own.is_nil() || place == own {
            return None;
        }
        if self.ty(own).flags.intersects(TypeFlags::UNDEFINED) {
            return Some(self.never_type);
        }
        if self.has_an_empty_array(own) || self.has_a_function_that_gives_one(own) {
            return Some(own);
        }
        if let (Some(place), Some(result)) = (self.result_of(place), self.result_of(own)) {
            let left = left.checked_sub(1)?;
            let result = self.own_beside_within((place, result), left)?;
            return Some(self.function_giving(result));
        }
        let own = self.members_of_a_value(own, own);
        if self.is_array_type(own) {
            return Some(self.create_array_type(self.never_type));
        }
        self.is_all_primitive(own).then_some(self.never_type)
    }

    /// Whether a member of an object of the type `ty` (`{ v: g }`) is a function that gives an empty
    /// array, or an element of one.
    fn has_a_function_that_gives_one(&mut self, ty: TypeId) -> bool {
        let mut pending = vec![(ty, 0_usize)];
        let mut left = MEMBERS;
        while let Some((ty, level)) = pending.pop() {
            for object in self.objects_of(ty) {
                if !(self.ty(object).object_flags).intersects(ObjectFlags::ANONYMOUS) {
                    continue;
                }
                for property in self.get_properties_of_type(object).to_vec() {
                    let Some(rest) = left.checked_sub(1) else {
                        return false;
                    };
                    left = rest;
                    let member = self.get_type_of_symbol(property);
                    let given = self.result_of(member);
                    if given.is_some_and(|given| self.has_an_empty_array(given)) {
                        return true;
                    }
                    if level < LEVELS {
                        pending.push((member, level.saturating_add(1)));
                    }
                }
            }
        }
        false
    }

    /// `held`, of what `call` gives, where it is of the elements that a test passes (`filter`,
    /// `find`): as the test leaves their type.
    fn left_by_a_test(&mut self, call: Node, mut held: HeldPart) -> HeldPart {
        let ast = self.ast;
        let is_of_a_test = self
            .method_of_the_library(call)
            .and_then(|method| self.names_of_a_librarys(method))
            .is_some_and(|(_, name)| TESTED.contains(&name));
        let test = call.arguments(ast).iter().next();
        let (true, Some(test)) = (is_of_a_test, test) else {
            return held;
        };
        let ty = self.type_of_value(test);
        let signature = self.get_single_call_signature(ty);
        if signature.is_nil() {
            return held;
        }
        let test = Test::Function(signature);
        let is_an_array = self.is_array_type(held.place);
        if is_an_array {
            held.place = self.element_type(held.place, None);
        }
        held = self.past_test(held, test);
        // (A `find` gives `undefined` where nothing passes.)
        held.place = if is_an_array {
            self.create_array_type(held.place)
        } else {
            let missing = self.undefined_type;
            self.get_union_type(&[held.place, missing])
        };
        held
    }

    /// Who holds what the callback at `position` of the arguments of `call` returns; none where it is
    /// not surely known which function that is.
    fn given_by_a_callback(&mut self, call: Node, position: usize) -> Option<Vec<HeldPart>> {
        let ast = self.ast;
        let callback = call.arguments(ast).iter().nth(position)?;
        let ty = self.type_of_value(callback);
        let signature = self.get_single_call_signature(ty);
        if signature.is_nil() {
            return None;
        }
        let function = self.sig(signature).declaration;
        if function.is_nil()
            || !returns_as_written(ast, function)
            || !self.is_surely(callback, function)
        {
            return None;
        }
        Some(self.empties_declared(function).to_vec())
    }

    /// The places that hold an empty array of what `call` is of a method of; none where it is of
    /// no method.
    fn empties_of_the_receiver(
        &mut self,
        call: Node,
        bounds: (&mut usize, usize),
    ) -> Option<Vec<HeldPart>> {
        if call.kind(self.ast) != SyntaxKind::CallExpression {
            return None;
        }
        let receiver = self.receiver_of(call)?;
        let mut found = Vec::new();
        self.empties_of(receiver, bounds, &mut found);
        self.name_by_its_collection(receiver, &mut found);
        Some(found)
    }

    /// `call` as it is of a value of the type of each holder of an empty array that it is a
    /// method of, those of `around` where they are known, or that a generic function takes: of
    /// the arguments that are functions, only of those before the position `until`, whose
    /// results are asked for.
    pub(super) fn calls_held(
        &mut self,
        (call, around): (Node, Option<Vec<HeldPart>>),
        (steps, depth): (&mut usize, usize),
        until: Option<usize>,
    ) -> Vec<CallHeld> {
        let ast = self.ast;
        let mut calls = Vec::new();
        let Some(resolved) = self.resolved_call(call) else {
            return calls;
        };
        if call.kind(ast) == SyntaxKind::CallExpression
            && let Some(receiver) = self.receiver_of(call)
        {
            let name = past_transparent(ast, call.expression(ast))
                .name(ast)
                .text_name(ast);
            let found = match around {
                Some(around) => around,
                None => self
                    .empties_of_the_receiver(call, (&mut *steps, depth))
                    .unwrap_or_default(),
            };
            for held in found {
                let whole = self.type_of_value(receiver);
                if let Some(around) = self.around_held(whole, &held)
                    && let Some(signature) =
                        self.method_at((around.at_the_holders, held.is_made), &name, resolved)
                {
                    calls.push(CallHeld {
                        signature,
                        own: resolved,
                        holder: held.holder,
                        is_copied: false,
                        is_unsure: held.is_unsure,
                        is_made: held.is_made,
                    });
                }
            }
        }
        let generic = self.sig(resolved).target;
        if generic.is_nil() || self.sig(generic).type_parameters.is_empty() {
            return calls;
        }
        let mut instances: Vec<(Instance, Holder, (bool, bool, bool))> = Vec::new();
        // (A function of the library that gives an array makes it.)
        let given = self.get_return_type_of_signature(resolved);
        let is_made = self.is_prelude_declaration(self.sig(generic).declaration)
            && self.is_array_or_tuple_type(given);
        let is_in_a_collection = call.kind(ast) == SyntaxKind::NewExpression
            && self.is_prelude_type(given)
            && self.has_an_empty_array(given);
        for (index, argument) in call.arguments(ast).iter().enumerate() {
            let Ok(position) = i32::try_from(index) else {
                break;
            };
            let mut found = Vec::new();
            let is_spread = is_spread_element(ast, argument);
            let function = self.function_of_no_result_type(argument);
            match function {
                _ if is_spread => {
                    // (Each is an argument: one of the rest, where the first is.)
                    let whole = argument.expression(ast);
                    self.empties_of(whole, (&mut *steps, depth), &mut found);
                    self.name_by_its_collection(whole, &mut found);
                    let elements = found.iter().filter_map(|held| self.element_held(held));
                    found = elements.collect();
                }
                Some(_) if until.is_some_and(|until| index >= until) => continue,
                Some(function) => found.extend(self.empties_declared(function).iter().cloned()),
                None => self.empties_of(argument, (&mut *steps, depth), &mut found),
            }
            // (What is made there, no variable has as it is: each read at a key names it.)
            if is_in_a_collection && !is_spread {
                let whole = self.type_of_value(argument);
                self.name_empties((argument, call), whole, &mut found);
            }
            for held in found {
                let Some(instance) = self.call_at((call, position), argument, &held) else {
                    continue;
                };
                // (A function that only reads its parameter gives a copy at most.)
                let place = PairPlace::Argument(position);
                let is_copied = held.is_copied
                    || function.is_none()
                        && (is_made
                            || matches!(self.run_of_argument(call, place), Ok(RunOf::OnlyRead)));
                let of = (is_copied, held.is_unsure, held.is_made);
                // (With another argument's, where each is of a type argument of its own.)
                let beside = instances.iter_mut().find(|(known, holder, known_of)| {
                    (*holder, *known_of) == (held.holder, of) && known.is_apart_from(&instance)
                });
                match beside {
                    Some((known, _, _)) => known.join(instance),
                    None => instances.push((instance, held.holder, of)),
                }
            }
            // (No position tells an argument past a spread.)
            if is_spread {
                break;
            }
        }
        for (instance, holder, (is_copied, is_unsure, is_made)) in instances {
            let (signature, own) = self.signatures_of(&instance);
            calls.push(CallHeld {
                signature,
                own,
                holder,
                is_copied,
                is_unsure,
                is_made,
            });
        }
        let mut met: FxHashSet<CallHeld> = FxHashSet::default();
        calls.retain(|held| met.insert(*held));
        calls
    }

    /// The instance that `call` is of its generic function, where its argument `argument` at
    /// `position`, or what that function returns, has `held`: by what holds that, and as
    /// TypeScript sees it.
    fn call_at(
        &mut self,
        (call, position): (Node, i32),
        argument: Node,
        held: &HeldPart,
    ) -> Option<Instance> {
        let resolved = self.resolved_call(call)?;
        let generic = self.sig(resolved).target;
        if generic.is_nil() {
            return None;
        }
        let parameter = self.try_get_type_at_position(generic, position);
        let ty = if is_spread_element(self.ast, argument) {
            let array = self.type_of_value(argument.expression(self.ast));
            if array.is_nil() {
                return None;
            }
            self.type_of_a_step(array)
        } else {
            self.type_of_value(argument)
        };
        let given = if self.function_of_no_result_type(argument).is_some() {
            let signature = self.get_single_call_signature(ty);
            if signature.is_nil() {
                return None;
            }
            let result = self.get_return_type_of_signature(signature);
            let result = self.around_held(result, held)?;
            Around {
                at_the_holders: self.function_giving(result.at_the_holders),
                own: self.function_giving(result.own),
            }
        } else {
            self.around_held(ty, held)?
        };
        let is_inferred = call.type_arguments(self.ast).is_empty();
        let of = (resolved, is_inferred, held.is_made);
        self.instance_of(of, parameter, given)
    }

    /// The type of a function of no parameter that returns a `result`.
    fn function_giving(&mut self, result: TypeId) -> TypeId {
        let signature = self.new_signature(
            SignatureFlags::NONE,
            Node::NIL,
            &[],
            SymbolId::NIL,
            &[],
            result,
            TypePredicateId::NIL,
            0,
        );
        let members = self.symbols.new_table();
        self.new_anonymous_type(SymbolId::NIL, members, &[signature], &[], &[])
    }

    /// The type of the parameter at `position` of `call` that `argument` with `held` is given
    /// to, by the call as what holds that sees it: a type argument that TypeScript infers says
    /// nothing of an array that it is inferred from. `target` is TypeScript's: so it is for the
    /// array itself where another argument, or another part of this one, is held at that and not
    /// at the holder's too (`both(c, b)`).
    pub(super) fn slot_of_an_argument(
        &mut self,
        (call, position): (Node, i32),
        (argument, held): (Node, &HeldPart),
        target: TypeId,
    ) -> TypeId {
        let Some(instance) = self.call_at((call, position), argument, held) else {
            return target;
        };
        let (signature, _) = self.signatures_of(&instance);
        let slot = self.try_get_type_at_position(signature, position);
        let others = !self.is_the_array(held);
        if slot.is_nil()
            || instance.is_widened && !self.takes_the_arguments(call, signature, others)
        {
            return target;
        }
        if self.function_of_no_result_type(argument).is_none() {
            return slot;
        }
        let slot = self.get_non_nullable_type(slot);
        let called = self.get_single_call_signature(slot);
        if called.is_nil() {
            target
        } else {
            self.get_return_type_of_signature(called)
        }
    }

    /// Whether the instance `signature` of the function that `call` calls takes each of its
    /// arguments, as TypeScript has it: of a function, what it returns, as what it is called
    /// with is asked elsewhere ([`Checker::strict_check_callbacks`]). Where `others` alone are
    /// asked for, one with a part of an empty array is not, as TypeScript infers its type without
    /// what that holds, nor is a spread, whose elements no position tells.
    fn takes_the_arguments(&mut self, call: Node, signature: SignatureId, others: bool) -> bool {
        let known = &self.strict_check.held_empties.taken;
        let asked = (call, signature, others);
        if let Some(&known) = known.get(&asked) {
            return known;
        }
        let ast = self.ast;
        let is_taken = call
            .arguments(ast)
            .iter()
            .enumerate()
            .all(|(index, value)| {
                if others && (is_spread_element(ast, value) || !self.empties_at(value).is_empty()) {
                    return true;
                }
                !is_spread_element(ast, value)
                    && i32::try_from(index).is_ok_and(|position| {
                        let slot = self.try_get_type_at_position(signature, position);
                        slot.is_nil() || self.takes_the_argument((call, position), value, slot)
                    })
            });
        let known = &mut self.strict_check.held_empties.taken;
        known.insert(asked, is_taken);
        is_taken
    }

    /// See [`Checker::takes_the_arguments`], of the argument `value` at `position`, whose
    /// parameter is of the type `slot`.
    fn takes_the_argument(
        &mut self,
        (call, position): (Node, i32),
        value: Node,
        slot: TypeId,
    ) -> bool {
        let source = self.type_of_value(value);
        if source.is_nil() {
            return true;
        }
        let present = self.get_non_nullable_type(slot);
        let functions = (
            self.get_single_call_signature(source),
            self.get_single_call_signature(present),
        );
        if functions.0.is_some() && functions.1.is_some() {
            let given = self.get_return_type_of_signature(functions.0);
            let slot = self.get_return_type_of_signature(functions.1);
            if self.ty(slot).flags.intersects(TypeFlags::VOID) {
                return true;
            }
            return match self.function_of_no_result_type(value) {
                Some(function) => {
                    let values = values_of_returns(self.ast, function);
                    values.into_iter().all(|value| {
                        let given = self.type_of_value(value);
                        given.is_nil() || self.is_taken_by((given, slot), value)
                    })
                }
                None => self.is_type_assignable_to(given, slot) && self.is_held_as(given, slot),
            };
        }
        match self.run_of_argument(call, PairPlace::Argument(position)) {
            Ok(RunOf::OnlyRead) => {
                self.is_type_assignable_to(source, slot) && self.is_only_read_as(source, slot)
            }
            _ => self.is_taken_by((source, slot), value),
        }
    }

    /// The type `whole` of a value with the part that `held` is of at the type of its holder,
    /// and of what is around it no more than leads there; and the same with TypeScript's type
    /// of the part. None where no one holds it, or where the way there is not known.
    pub(super) fn around_held(&mut self, whole: TypeId, held: &HeldPart) -> Option<Around> {
        if held.holder == Holder::NoOne {
            return None;
        }
        let mut ty = whole;
        let mut levels = Vec::with_capacity(held.way.len());
        for part in &held.way {
            let part = part.clone()?;
            let object = *self.objects_of(ty).first()?;
            ty = self.part_type(object, &part)?;
            levels.push((object, part));
        }
        let place = self.members_of_a_value(held.place, held.own);
        Some(Around {
            at_the_holders: self.type_around(&levels, place)?,
            own: self.type_around(&levels, held.own)?,
        })
    }

    /// A type of `part`, by the types that `levels` leads through, and the part of each.
    /// That of an object literal stays one, whose members an index signature takes
    /// (`Object.values({ a: c[0]! })`).
    pub(super) fn type_around(
        &mut self,
        levels: &[(TypeId, Part)],
        part: TypeId,
    ) -> Option<TypeId> {
        let mut around = part;
        for (object, part) in levels.iter().rev() {
            let object = *object;
            around = match part {
                Part::Member(name) if self.is_tuple_type(object) => {
                    let position = index_named(self.ast.names.text(name))?;
                    let mut elements = self.get_type_arguments(object).to_vec();
                    *elements.get_mut(position)? = around;
                    let target = self.ty(object).target();
                    self.create_type_reference(target, &elements)
                }
                Part::Member(name) if !self.is_array_type(object) => {
                    let property = self.get_property_of_type(object, name);
                    if property.is_nil() {
                        return None;
                    }
                    let member = self.create_symbol_with_type(property, around);
                    let members = self.symbols.new_table();
                    self.symbols.set(members, name, member);
                    let symbol = self.symbol_of_a_literals(object);
                    let made = self.new_anonymous_type(symbol, members, &[], &[], &[]);
                    self.strict_check.held_empties.made_around.insert(made);
                    made
                }
                Part::Value(_) => self.map_of_values(object, around)?,
                _ => self.create_array_type(around),
            };
        }
        Some(around)
    }

    /// The symbol of the object literal that `ty` is of; nil where it is of none.
    fn symbol_of_a_literals(&self, ty: TypeId) -> SymbolId {
        let symbol = self.ty(ty).symbol;
        let is_one =
            symbol.is_some() && (self.sym(symbol).flags).intersects(SymbolFlags::OBJECT_LITERAL);
        if is_one { symbol } else { SymbolId::NIL }
    }

    /// The signature of the method `name` of the type `receiver` that the call resolved to
    /// `resolved` of another instance of the same declaration.
    pub(super) fn method_at(
        &mut self,
        (receiver, is_made): (TypeId, bool),
        name: &Name,
        resolved: SignatureId,
    ) -> Option<SignatureId> {
        // (The program calls a method of the array that it made.)
        let receiver = self.get_non_nullable_type(receiver);
        let receiver = self.as_written_to(receiver);
        let method = self.get_type_of_property_of_type(receiver, name);
        if method.is_nil() {
            return None;
        }
        let declaration = self.declared_as(resolved);
        let signatures = self.get_signatures_of_type(method, SignatureKind::CALL);
        let signature = signatures.iter().copied().find(|&signature| {
            declaration.is_some() && self.declared_as(signature) == declaration
        })?;
        if self.sig(signature).type_parameters.is_empty() {
            return Some(signature);
        }
        let (generic, mapper) = (self.sig(resolved).target, self.sig(resolved).mapper);
        if generic.is_nil() || mapper.is_nil() {
            return None;
        }
        // (`flat` infers what it gives from the array that it is a method of.)
        let this = self.get_this_type_of_signature(generic);
        if this.is_some() {
            let own = self.create_array_type(self.never_type);
            let given = Around {
                at_the_holders: receiver,
                own,
            };
            let instance = self.instance_of((resolved, true, is_made), this, given)?;
            return Some(self.signatures_of(&instance).0);
        }
        let parameters = self.sig(generic).type_parameters.clone();
        let arguments: Vec<TypeId> = parameters
            .into_iter()
            .map(|parameter| self.instantiate_type(parameter, mapper))
            .collect();
        (arguments.len() == self.sig(signature).type_parameters.len())
            .then(|| self.get_signature_instantiation(signature, &arguments, &[], 0))
    }

    /// The instance of the generic function that a call resolved to its instance `resolved`,
    /// where the parameter of the type `parameter` is `given` a value with an empty array: each
    /// type argument that says nothing of that is inferred again from the holder's type of it;
    /// and the same instance as TypeScript sees the array. Where the type arguments
    /// `are_inferred`, one that has more than the array gives it (`or(c[0], "a")`) is of both.
    /// None where no type argument is of the array.
    fn instance_of(
        &mut self,
        (resolved, are_inferred, is_made): (SignatureId, bool, bool),
        parameter: TypeId,
        given: Around,
    ) -> Option<Instance> {
        let (generic, mapper) = (self.sig(resolved).target, self.sig(resolved).mapper);
        if generic.is_nil()
            || mapper.is_nil()
            || parameter.is_nil()
            || !self.could_contain_type_variables(parameter)
        {
            return None;
        }
        let inferred = self.inferred_from(generic, parameter, given.at_the_holders);
        let of_its_own = self.inferred_from(generic, parameter, given.own);
        let type_parameters = self.sig(generic).type_parameters.clone();
        let mut arguments = Vec::new();
        let mut is_widened = false;
        for ((type_parameter, inferred), own) in
            type_parameters.into_iter().zip(inferred).zip(of_its_own)
        {
            let argument = self.instantiate_type(type_parameter, mapper);
            let mut changed = None;
            if let Some(inferred) = inferred
                && Some(inferred) != own
                && !self.ty(argument).flags.intersects(TypeFlags::ANY)
            {
                if self.has_an_empty_array(argument) {
                    changed = (inferred != argument).then_some((inferred, argument));
                } else if are_inferred {
                    let own = own.unwrap_or(self.never_type);
                    // (TypeScript inferred its own of what an operator made of a `never`.)
                    let given = if is_made {
                        inferred
                    } else {
                        self.joined(argument, inferred)
                    };
                    changed = Some((given, own));
                    is_widened = true;
                }
            }
            arguments.push((argument, changed));
        }
        let is_changed = arguments.iter().any(|(_, changed)| changed.is_some());
        is_changed.then_some(Instance {
            generic,
            arguments,
            is_widened,
        })
    }

    /// The signature that `instance` is by the holders of the array, and as TypeScript sees it.
    fn signatures_of(&mut self, instance: &Instance) -> (SignatureId, SignatureId) {
        let (places, owns): (Vec<TypeId>, Vec<TypeId>) = instance
            .arguments
            .iter()
            .map(|&(argument, changed)| changed.unwrap_or((argument, argument)))
            .unzip();
        (
            self.get_signature_instantiation(instance.generic, &places, &[], 0),
            self.get_signature_instantiation(instance.generic, &owns, &[], 0),
        )
    }

    /// What each type parameter of the function `generic` is inferred to be from a value of the
    /// type `given` at a parameter of the type `parameter`.
    fn inferred_from(
        &mut self,
        generic: SignatureId,
        parameter: TypeId,
        given: TypeId,
    ) -> Vec<Option<TypeId>> {
        let context = self.new_inference_context_of_signature(generic, InferenceFlags::NONE);
        self.infer_types(context, given, parameter, InferencePriority::NONE, false);
        let count = self.sig(generic).type_parameters.len();
        (0..count)
            .map(|index| {
                let position = i32::try_from(index).ok()?;
                self.has_inference_candidates(context, index)
                    .then(|| self.get_inferred_type(context, position))
            })
            .collect()
    }

    /// The type of a value of the type `one` or `other`, by the wider one where it is so.
    fn joined(&mut self, one: TypeId, other: TypeId) -> TypeId {
        if self.is_type_assignable_to(one, other) {
            other
        } else if self.is_type_assignable_to(other, one) {
            one
        } else {
            self.get_union_type(&[one, other])
        }
    }

    /// What the parameter `parameter` of a callback takes of the empty arrays of the call that
    /// it is given to.
    pub(super) fn empties_of_a_parameter(
        &mut self,
        parameter: Node,
        bounds: (&mut usize, usize),
    ) -> Vec<HeldPart> {
        let ast = self.ast;
        let mut found = Vec::new();
        let function = parameter.parent(ast);
        if !matches!(
            function.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) || parameter.dot_dot_dot_token(ast).is_some()
        {
            return found;
        }
        let mut argument = function;
        while argument.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            argument = argument.parent(ast);
        }
        let call = argument.parent(ast);
        if !matches!(
            call.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return found;
        }
        let at = call.arguments(ast).iter().position(|each| each == argument);
        let index = function
            .parameters(ast)
            .iter()
            .position(|each| each == parameter);
        let (Some(Ok(position)), Some(Ok(index))) =
            (at.map(i32::try_from), index.map(i32::try_from))
        else {
            return found;
        };
        if !self.is_any_given() {
            return found;
        }
        let (steps, depth) = bounds;
        let around = self.empties_of_the_receiver(call, (&mut *steps, depth));
        let receiver = around.as_deref().unwrap_or_default();
        found.extend(self.elements_called_with((call, receiver), (position, index)));
        if !self.may_be_of_an_empty_array(call) {
            return found;
        }
        // (What a function returns that is given before it, TypeScript infers first.)
        for held in self.calls_held((call, around), (steps, depth), at) {
            let callbacks = (
                self.callback_of(held.signature, position),
                self.callback_of(held.own, position),
            );
            let (Some(callback), Some(own)) = callbacks else {
                continue;
            };
            let place = self.try_get_type_at_position(callback, index);
            let own = self.try_get_type_at_position(own, index);
            if let Some(own) = self.own_beside(place, own) {
                found.push(HeldPart::of_a_call(&held, place, own));
            }
        }
        found
    }

    /// What of the elements of its receiver, in an array that no one holds yet, which `around` has
    /// the empty arrays of, `call`, of a method of the library's array, calls its callback at the first of `positions` with, as the
    /// second of its parameters (`[{ x: [] }].forEach((c) => ..)`).
    fn elements_called_with(
        &mut self,
        (call, around): (Node, &[HeldPart]),
        (position, index): (i32, i32),
    ) -> Vec<HeldPart> {
        if around.iter().all(|held| held.holder != Holder::NoOne)
            || call.kind(self.ast) != SyntaxKind::CallExpression
            || self.method_of_the_library(call).is_none()
        {
            return Vec::new();
        }
        let (Some(receiver), Some(resolved)) = (self.receiver_of(call), self.resolved_call(call))
        else {
            return Vec::new();
        };
        let array = self.type_of_value(receiver);
        let Some(callback) = self.callback_of(resolved, position) else {
            return Vec::new();
        };
        let taken = self.try_get_type_at_position(callback, index);
        if array.is_nil() || !self.is_array_like_type(array) || {
            let element = self.type_of_a_step(array);
            element.is_nil()
                || !self.is_type_assignable_to(element, taken)
                || !self.is_type_assignable_to(taken, element)
        } {
            return Vec::new();
        }
        around
            .iter()
            .filter(|held| held.holder == Holder::NoOne)
            .filter_map(|held| self.element_held(held))
            .collect()
    }

    /// The signature of the callback that `signature` takes at `position`.
    fn callback_of(&mut self, signature: SignatureId, position: i32) -> Option<SignatureId> {
        let taken = self.try_get_type_at_position(signature, position);
        if taken.is_nil() {
            return None;
        }
        let taken = self.get_non_nullable_type(taken);
        Some(self.get_single_call_signature(taken)).filter(|callback| callback.is_some())
    }

    /// The relation of each callback that `call` is given to what the call gives it of the empty
    /// arrays that a place holds: the types that the program writes for its parameters.
    pub(super) fn strict_check_callbacks(&mut self, call: Node, arguments: &[Node]) -> Outcome {
        let ast = self.ast;
        // (A tagged template's strings are no node of the program.)
        let is_a_call = matches!(
            call.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        );
        let takes_one = is_a_call && self.may_be_of_an_empty_array(call);
        if !takes_one || arguments.iter().any(|&each| is_spread_element(ast, each)) {
            return Outcome::Held;
        }
        let mut callbacks = Vec::new();
        for (position, &argument) in arguments.iter().enumerate() {
            let ty = self.type_of_value(argument);
            let signature = if ty.is_some() {
                self.get_single_call_signature(ty)
            } else {
                SignatureId::NIL
            };
            if signature.is_some()
                && self.sig(signature).type_parameters.is_empty()
                && !self.sig(signature).parameters.is_empty()
                && let Ok(position) = i32::try_from(position)
            {
                callbacks.push((position, argument, (ty, signature)));
            }
        }
        if callbacks.is_empty() {
            return Outcome::Held;
        }
        if !self.strict_check.deciding {
            return Outcome::Undecided;
        }
        for held in self.calls_held_there(call) {
            for &(position, argument, callback) in &callbacks {
                let called = (
                    self.callback_of(held.own, position),
                    self.callback_of(held.signature, position),
                );
                let (Some(own), Some(at_the_holders)) = called else {
                    continue;
                };
                let outcome =
                    self.strict_check_callback((argument, callback), (own, at_the_holders), &held);
                if outcome != Outcome::Held {
                    return outcome;
                }
            }
        }
        Outcome::Held
    }

    /// The positions of those parameters of the function that `argument` is written as which
    /// have no written type.
    fn parameters_of_no_written_type(&self, argument: Node) -> Vec<i32> {
        let ast = self.ast;
        let function = past_transparent(ast, argument);
        if !matches!(
            function.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) {
            return Vec::new();
        }
        (0..)
            .zip(function.parameters(ast).iter())
            .filter(|(_, parameter)| parameter.type_(ast).is_nil())
            .map(|(index, _)| index)
            .collect()
    }

    /// The signature `called`, where the elements that `reader` stands for are of the type
    /// `element`: for an error to name.
    fn signature_read(
        &mut self,
        called: SignatureId,
        (reader, element): (TypeId, TypeId),
    ) -> SignatureId {
        let mapper = self.new_simple_type_mapper(reader, element);
        let mut parameters = Vec::new();
        for parameter in self.sig(called).parameters.clone() {
            let ty = self.get_type_of_symbol(parameter);
            let ty = self.type_read(ty, mapper, DEPTH);
            parameters.push(self.create_symbol_with_type(parameter, ty));
        }
        let result = self.get_return_type_of_signature(called);
        let result = self.type_read(result, mapper, DEPTH);
        let signature = self.sig(called);
        let (flags, required) = (signature.flags, signature.min_argument_count);
        let declaration = signature.declaration;
        self.new_signature(
            flags,
            declaration,
            &[],
            SymbolId::NIL,
            &parameters,
            result,
            TypePredicateId::NIL,
            required,
        )
    }

    /// `ty` by `mapper`, within the objects too that [`Checker::type_around`] made, which are no
    /// type of the program's that the checker instantiates.
    pub(super) fn type_read(&mut self, ty: TypeId, mapper: MapperId, depth: usize) -> TypeId {
        let Some(depth) = depth.checked_sub(1) else {
            return ty;
        };
        if self.strict_check.held_empties.made_around.contains(&ty) {
            let members = self.symbols.new_table();
            for property in self.get_properties_of_type(ty).to_vec() {
                let member = self.get_type_of_symbol(property);
                let member = self.type_read(member, mapper, depth);
                let member = self.create_symbol_with_type(property, member);
                let name = self.sym(property).name.clone();
                self.symbols.set(members, &name, member);
            }
            let symbol = self.symbol_of_a_literals(ty);
            let made = self.new_anonymous_type(symbol, members, &[], &[], &[]);
            self.strict_check.held_empties.made_around.insert(made);
            return made;
        }
        if self.is_array_type(ty) || self.is_tuple_type(ty) {
            let mut elements = self.get_type_arguments(ty).to_vec();
            for element in &mut elements {
                *element = self.type_read(*element, mapper, depth);
            }
            let target = self.ty(ty).target();
            return self.create_type_reference(target, &elements);
        }
        self.instantiate_type(ty, mapper)
    }

    /// See [`Checker::strict_check_callbacks`]: `argument`, a callback of the type and the
    /// signature `callback`, which is called as `own` by TypeScript, and as `called` by what
    /// holds the array.
    fn strict_check_callback(
        &mut self,
        (argument, (ty, callback)): (Node, (TypeId, SignatureId)),
        (own, called): (SignatureId, SignatureId),
        held: &CallHeld,
    ) -> Outcome {
        let head = Some(diag::Argument_of_type_0_is_not_assignable_to_parameter_of_type_1);
        let error_node = self.get_effective_check_node(argument);
        self.forget_views(held.holder, error_node);
        let count = i32::try_from(self.sig(callback).parameters.len()).unwrap_or(i32::MAX);
        let mut parts = Vec::new();
        let mut is_written = true;
        let untyped = self.parameters_of_no_written_type(argument);
        for index in 0..count {
            // (TypeScript gives it the type that the call infers, and its reads are related.)
            if untyped.contains(&index) {
                is_written = false;
                continue;
            }
            let taken = self.try_get_type_at_position(callback, index);
            let given = self.try_get_type_at_position(own, index);
            let place = self.try_get_type_at_position(called, index);
            if taken.is_nil() || given.is_nil() || place.is_nil() {
                continue;
            }
            let Some(given) = self.own_beside(place, given) else {
                continue;
            };
            is_written &= !self.has_an_empty_array(taken);
            parts.push((taken, HeldPart::of_a_call(held, place, given)));
        }
        // (With each parameter's type written, the function is what the error is of: of the first
        // that does not agree with what it is called with.)
        let is_apart = is_written.then(|| {
            parts.iter().find_map(|(taken, part)| {
                let taken = (*taken, RunOf::Plain);
                match held.holder {
                    Holder::NoOne => None,
                    Holder::Place => self.apart(taken, part, DEPTH).map(|_| called),
                    Holder::Readers(reader) => {
                        let (element, _) = self.apart_from_readers(taken, part, reader)?;
                        let element = self.elements_read(reader, element);
                        Some(self.signature_read(called, (reader, element)))
                    }
                }
            })
        });
        if let Some(called) = is_apart.flatten() {
            let place = self.get_or_create_type_from_signature(called);
            let apart = if self.is_type_assignable_to(ty, place) {
                Apart::Held(ty, place)
            } else {
                Apart::Unassignable(ty, place)
            };
            let outcome = self.report_apart(apart, argument, (error_node, head), None);
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        for (taken, part) in parts {
            let taken = (taken, RunOf::Plain);
            let outcome = self.relate_held_empty(taken, (argument, part), (error_node, None), None);
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }
}
