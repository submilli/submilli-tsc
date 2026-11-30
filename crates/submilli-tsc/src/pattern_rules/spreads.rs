//! A circular read as a spread argument of a call or a `new` (INT-095,
//! I-461): the call's arguments as the spread makes them at its type, of
//! the signature's arity and parameters (`getEffectiveCallArguments`,
//! `hasCorrectArity`, `isSignatureApplicable`, `getSpreadArgumentType`).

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

use rustc_hash::FxHashMap;

use crate::ast::Ast;
use crate::prelude::{
    AccessFlags, Checker, ElementFlags, IterationUse, Node, SignatureId, SyntaxKind,
    TupleElementInfo, TypeFlags, TypeId,
};

use super::{Step, recorded, tuple_element_flags};

/// The calls the spreads' places asked of: each call's arguments as the
/// check recorded them ([`RecordedArguments`]), and which of them do not
/// fit their parameters where a spread's tuple moves them
/// ([`Calls::moved_misfits`]), each made once per call (and shift) for
/// every spread of it.
#[derive(Default)]
pub(super) struct Calls {
    calls: FxHashMap<Node, Option<Rc<RecordedArguments>>>,
    moved: FxHashMap<(Node, isize), Rc<Vec<usize>>>,
    /// The questions the moved arguments of each call asked, its shifts
    /// together (bounded by [`MAX_MOVED_CHECKS`]).
    moved_work: FxHashMap<Node, usize>,
}

/// How many questions of moved arguments a call's spreads may ask, every
/// shift of them together (each shift asks of the parameters before the
/// rest, which a tuple's rest may make many): past it a spread's place is
/// not decided (I-496).
const MAX_MOVED_CHECKS: usize = 1 << 16;

/// How many arguments a rest parameter of no array type (a union of
/// tuples) may take for a spread's place to be decided: each spread there
/// makes the tuple of them again, and the relation reads it whole.
const MAX_REST_ARGUMENTS: usize = 256;

/// The spread `spread` (`f(...s)`), of `value`, an argument of a call or
/// a `new`, by TypeScript's criterion (`checkSpreadExpression`, then
/// `hasCorrectArity` and `isSignatureApplicable` of the signature the call
/// resolved to): a value it can iterate (TS2488), and the call's
/// arguments as the spread makes them at its type ([`Spliced`]: a tuple's
/// elements are arguments of their own, which TypeScript did not make of
/// the read `any`) of the signature's arity (TS2556, TS2554) and each, from
/// the spread on, of its parameter's type (TS2345), a rest parameter of no
/// array type taking the arguments in its place as one type. A spread in
/// an array literal is not decided here (TypeScript types the literal
/// `any[]` from the read: row `any-ban`'s); nor one among more than
/// [`MAX_REST_ARGUMENTS`] arguments of a rest of no array type.
pub(super) fn spread_step(
    checker: &mut Checker<'_>,
    ast: &Ast,
    spread: Node,
    value: TypeId,
    places: &mut Calls,
) -> Step {
    let call = spread.parent(ast);
    if !matches!(
        call.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::NewExpression
    ) {
        return Step::Undecided;
    }
    let Some(facts) = checker.typed_facts().expression(call).copied() else {
        return Step::Undecided;
    };
    let Some(signature) = facts.signature else {
        return Step::Undecided;
    };
    // A call TypeScript did not resolve (the pin's error, the unknown
    // signature) or resolved untyped (`resolveUntypedCall` of a callee of
    // `any` or `Function`, the any signature) is a place of `any`. Another
    // is decided by its parameters, as an argument's place is, whatever its
    // return type: a declared `any` one has nothing of the read, and a type
    // argument inferred from the read makes the spread's parameters `any`,
    // places of `any` below. (The resolving signature is never recorded.)
    if signature == checker.unknown_signature || signature == checker.any_signature {
        return Step::AnyTyped;
    }
    let undefined = checker.undefined_type;
    let element = checker.get_iterated_type_or_element_type(
        IterationUse::SPREAD,
        value,
        undefined,
        Node::NIL,
        false,
    );
    if element.is_nil() {
        return Step::Decided(false);
    }
    let Some(index) = super::index_in(ast, call.arguments(ast), spread) else {
        return Step::Undecided;
    };
    let Some(recorded) = places.arguments_of(checker, ast, call) else {
        return Step::Undecided;
    };
    let mut own = Vec::new();
    spread_arguments(checker, value, &mut own);
    let arguments = Spliced::new(&recorded, index, &own);
    if !has_correct_arity(checker, signature, &arguments) {
        return Step::Decided(false);
    }
    // The arguments whose place the spread decides: its own, and, where a
    // tuple made it more or fewer than one, every later one, moved.
    let first = arguments.start;
    let end = first.saturating_add(own.len());
    let count = arguments.len();
    let rest = checker.get_non_array_rest_type(signature);
    let parameters = checker.get_parameter_count(signature);
    let checked = checked_count(rest.is_some(), parameters, count);
    for index in first..end.min(checked) {
        let Some(argument) = arguments.get(index) else {
            return Step::Undecided;
        };
        let Ok(position) = i32::try_from(index) else {
            return Step::Undecided;
        };
        let parameter = checker.get_type_at_position(signature, position);
        if checker.ty(parameter).flags.intersects(TypeFlags::ANY) {
            return Step::AnyTyped;
        }
        checker.begin_query();
        if !checker.is_type_assignable_to(argument.ty, parameter) {
            return Step::Decided(false);
        }
    }
    // (The spread may replace more than one recorded argument: the check
    // recorded a tuple of the read's place, `...o[s]` of an index
    // signature's tuple.)
    let Some(shift) = arguments.shift() else {
        return Step::Undecided;
    };
    let moved = shift != 0;
    if moved {
        let Some(misfits) = places.moved_misfits(checker, call, signature, &recorded, shift) else {
            return Step::Undecided;
        };
        // (A misfit from the arguments after the spread on.)
        let after = arguments.after;
        if misfits.partition_point(|old| *old < after) < misfits.len() {
            return Step::Decided(false);
        }
    }
    let last = if moved { count } else { end };
    if rest.is_nil() || last <= checked {
        return Step::Decided(true);
    }
    // The rest parameter of a type that is no array (a union of tuples):
    // the arguments in its place as one type (`getSpreadArgumentType`).
    if count.saturating_sub(checked) > MAX_REST_ARGUMENTS {
        return Step::Undecided;
    }
    let in_rest: Vec<Argument> = (checked..count)
        .filter_map(|index| arguments.get(index))
        .collect();
    let spread_ty = rest_argument_type(checker, &in_rest, rest);
    checker.begin_query();
    Step::Decided(checker.is_type_assignable_to(spread_ty, rest))
}

/// How many of `count` arguments `isSignatureApplicable` checks against
/// the parameters one by one: all, or, of a rest parameter of no array
/// type, those before it.
fn checked_count(non_array_rest: bool, parameters: i32, count: usize) -> usize {
    if non_array_rest {
        usize::try_from(parameters.saturating_sub(1))
            .unwrap_or(0)
            .min(count)
    } else {
        count
    }
}

impl Calls {
    /// The recorded arguments of `call` that do not fit their parameter
    /// moved by `shift` places (a spread's tuple made more or fewer
    /// arguments than its one), in order; made once per call and shift.
    /// Only those among the parameters before the rest are asked: one moved
    /// among the rest parameter's, from among them, was checked at that
    /// type, and one past the arguments checked one by one is the rest's
    /// (`spread_step`). A shift of `-k` moves the arguments up to the
    /// parameters before the rest and `k` more into them, so those are
    /// asked (and one more of a shift of zero or more). `None` past
    /// [`MAX_MOVED_CHECKS`] questions for the call's shifts together.
    fn moved_misfits(
        &mut self,
        checker: &mut Checker<'_>,
        call: Node,
        signature: SignatureId,
        recorded: &RecordedArguments,
        shift: isize,
    ) -> Option<Rc<Vec<usize>>> {
        if let Some(misfits) = self.moved.get(&(call, shift)) {
            return Some(misfits.clone());
        }
        let parameters = checker.get_parameter_count(signature);
        let rest = checker.get_non_array_rest_type(signature);
        let length = recorded.arguments.len();
        let count = length.checked_add_signed(shift).unwrap_or(0);
        let checked = checked_count(rest.is_some(), parameters, count);
        let fixed = if checker.signature_has_rest_parameter(signature) {
            usize::try_from(parameters.saturating_sub(1)).unwrap_or(0)
        } else {
            usize::try_from(parameters).unwrap_or(0)
        };
        let back = shift
            .checked_neg()
            .and_then(|back| usize::try_from(back).ok());
        let window = length.min(fixed.saturating_add(back.unwrap_or(0).max(1)));
        let work = self.moved_work.entry(call).or_default();
        *work = work.saturating_add(window);
        if *work > MAX_MOVED_CHECKS {
            return None;
        }
        let mut misfits = Vec::new();
        for (old, argument) in recorded.arguments.iter().enumerate().take(window) {
            if let Some(position) = old.checked_add_signed(shift)
                && position < checked
                && (position < fixed || old < fixed)
                && let Ok(at) = i32::try_from(position)
            {
                let parameter = checker.get_type_at_position(signature, at);
                checker.begin_query();
                if !checker.is_type_assignable_to(argument.ty, parameter) {
                    misfits.push(old);
                }
            }
        }
        let misfits = Rc::new(misfits);
        self.moved.insert((call, shift), misfits.clone());
        Some(misfits)
    }

    /// The arguments of `call` as the check recorded them, made the first
    /// time a spread of the call asks; `None` where one's type was not
    /// recorded.
    fn arguments_of(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        call: Node,
    ) -> Option<Rc<RecordedArguments>> {
        if let Some(recorded) = self.calls.get(&call) {
            return recorded.clone();
        }
        let recorded = RecordedArguments::of(checker, ast, call).map(Rc::new);
        self.calls.insert(call, recorded.clone());
        recorded
    }
}

/// A call's arguments as TypeScript made them of the recorded types
/// (`getEffectiveCallArguments`: a spread of a tuple made into its
/// elements' arguments), where each written argument's start, and the
/// first spread before and from each position.
struct RecordedArguments {
    arguments: Vec<Argument>,
    starts: Vec<usize>,
    /// The first spread among `arguments[..i]`, at `i`.
    first_spread_before: Vec<Option<usize>>,
    /// The first spread among `arguments[i..]`, at `i`.
    first_spread_from: Vec<Option<usize>>,
}

impl RecordedArguments {
    fn of(checker: &mut Checker<'_>, ast: &Ast, call: Node) -> Option<Self> {
        let mut arguments = Vec::new();
        let mut starts = Vec::new();
        for argument in call.arguments(ast).iter() {
            starts.push(arguments.len());
            if argument.kind(ast) == SyntaxKind::SpreadElement {
                let ty = recorded(checker, ast, argument.expression(ast))?;
                spread_arguments(checker, ty, &mut arguments);
            } else {
                arguments.push(Argument {
                    ty: recorded(checker, ast, argument)?,
                    spread: None,
                });
            }
        }
        let mut first_spread_before = Vec::with_capacity(arguments.len().saturating_add(1));
        let mut first = None;
        first_spread_before.push(None);
        for (index, argument) in arguments.iter().enumerate() {
            if first.is_none() && argument.spread.is_some() {
                first = Some(index);
            }
            first_spread_before.push(first);
        }
        let mut first_spread_from = vec![None; arguments.len().saturating_add(1)];
        let mut next = None;
        for (index, argument) in arguments.iter().enumerate().rev() {
            if argument.spread.is_some() {
                next = Some(index);
            }
            if let Some(slot) = first_spread_from.get_mut(index) {
                *slot = next;
            }
        }
        Some(Self {
            arguments,
            starts,
            first_spread_before,
            first_spread_from,
        })
    }
}

/// A call's recorded arguments with those of its written argument at
/// `index` (the circular read's spread, one argument of `any` as the check
/// made it) replaced by `own`, read in place, with no copy.
struct Spliced<'a> {
    recorded: &'a [Argument],
    own: &'a [Argument],
    /// Where `own` starts.
    start: usize,
    /// Where the recorded arguments after the replaced one start.
    after: usize,
    first_spread_before: Option<usize>,
    first_spread_from: Option<usize>,
}

impl<'a> Spliced<'a> {
    fn new(recorded: &'a RecordedArguments, index: usize, own: &'a [Argument]) -> Self {
        let start = recorded
            .starts
            .get(index)
            .copied()
            .unwrap_or(recorded.arguments.len());
        let after = recorded
            .starts
            .get(index.saturating_add(1))
            .copied()
            .unwrap_or(recorded.arguments.len());
        Self {
            recorded: &recorded.arguments,
            own,
            start,
            after,
            first_spread_before: recorded.first_spread_before.get(start).copied().flatten(),
            first_spread_from: recorded.first_spread_from.get(after).copied().flatten(),
        }
    }

    fn len(&self) -> usize {
        self.recorded
            .len()
            .saturating_sub(self.after.saturating_sub(self.start))
            .saturating_add(self.own.len())
    }

    fn get(&self, index: usize) -> Option<Argument> {
        if index < self.start {
            return self.recorded.get(index).copied();
        }
        let in_own = index.checked_sub(self.start)?;
        if let Some(argument) = self.own.get(in_own) {
            return Some(*argument);
        }
        let past = in_own.checked_sub(self.own.len())?;
        self.recorded.get(self.after.checked_add(past)?).copied()
    }

    /// How many places the arguments after the spread's move: its own
    /// against the one the check made of the read `any`.
    fn shift(&self) -> Option<isize> {
        let own = isize::try_from(self.own.len()).ok()?;
        let replaced = isize::try_from(self.after.checked_sub(self.start)?).ok()?;
        own.checked_sub(replaced)
    }

    /// The first spread of the arguments.
    fn first_spread(&self) -> Option<usize> {
        self.first_spread_before
            .or_else(|| {
                self.own
                    .iter()
                    .position(|argument| argument.spread.is_some())
                    .and_then(|index| self.start.checked_add(index))
            })
            .or_else(|| {
                self.first_spread_from.and_then(|index| {
                    index
                        .checked_sub(self.after)?
                        .checked_add(self.start)?
                        .checked_add(self.own.len())
                })
            })
    }
}

/// `getSpreadArgumentType` of the arguments `arguments` in the place of the
/// rest parameter of the type `rest`: a spread alone at the end, its array
/// made mutable (or an array of its elements); otherwise a tuple of the
/// arguments, a spread's array a variadic element (or its elements a rest
/// element), another argument of its type, a literal's regular type where
/// the rest's element there is a primitive's and its widened one
/// otherwise. (Of the recorded types: the check typed each argument by its
/// own place, which a spread of a tuple may move.)
fn rest_argument_type(checker: &mut Checker<'_>, arguments: &[Argument], rest: TypeId) -> TypeId {
    if let [only] = arguments
        && let Some(array) = only.spread
    {
        return if checker.is_array_like_type(array) {
            checker.get_mutable_array_or_tuple_type(array)
        } else {
            checker.create_array_type(only.ty)
        };
    }
    let mut types = Vec::with_capacity(arguments.len());
    let mut infos = Vec::with_capacity(arguments.len());
    for (index, argument) in arguments.iter().enumerate() {
        let (ty, flags) = match argument.spread {
            Some(array) if checker.is_array_like_type(array) => (array, ElementFlags::VARIADIC),
            Some(_) => (argument.ty, ElementFlags::REST),
            None => {
                let position =
                    crate::jsnum::Number(f64::from(u32::try_from(index).unwrap_or(u32::MAX)));
                let literal = checker.get_number_literal_type(position);
                let contextual = checker.get_indexed_access_type_or_undefined(
                    rest,
                    literal,
                    AccessFlags::CONTEXTUAL,
                    Node::NIL,
                    None,
                );
                let primitive = !contextual.is_nil()
                    && checker.maybe_type_of_kind(
                        contextual,
                        TypeFlags::PRIMITIVE
                            | TypeFlags::INDEX
                            | TypeFlags::TEMPLATE_LITERAL
                            | TypeFlags::STRING_MAPPING,
                    );
                let ty = if primitive {
                    checker.get_regular_type_of_literal_type(argument.ty)
                } else {
                    checker.get_widened_literal_type(argument.ty)
                };
                (ty, ElementFlags::REQUIRED)
            }
        };
        types.push(ty);
        infos.push(TupleElementInfo {
            flags,
            labeled_declaration: Node::NIL,
        });
    }
    checker.create_tuple_type_ex(&types, &infos, false)
}

/// An argument of a call as TypeScript makes them
/// (`getEffectiveCallArguments`): of its type, and, of a spread of no
/// tuple (an element of a variable part of a tuple too), the type it
/// spreads (`checkSyntheticExpression` reads its elements).
#[derive(Clone, Copy)]
struct Argument {
    ty: TypeId,
    spread: Option<TypeId>,
}

/// Pushes the arguments a spread of a value of `ty` makes: a tuple's
/// elements, each of its type (a rest element's spread as its array, a
/// variadic one's as its type); another value spread whole.
fn spread_arguments(checker: &mut Checker<'_>, ty: TypeId, arguments: &mut Vec<Argument>) {
    if !checker.is_tuple_type(ty) {
        let undefined = checker.undefined_type;
        let element = checker.get_iterated_type_or_element_type(
            IterationUse::SPREAD,
            ty,
            undefined,
            Node::NIL,
            false,
        );
        let any = checker.any_type;
        arguments.push(Argument {
            ty: if element.is_nil() { any } else { element },
            spread: Some(ty),
        });
        return;
    }
    let elements = checker.get_element_types(ty).to_vec();
    let flags = tuple_element_flags(checker, ty).unwrap_or_default();
    for (element, flags) in elements.into_iter().zip(flags) {
        if flags.intersects(ElementFlags::VARIABLE) {
            let array = if flags.intersects(ElementFlags::REST) {
                checker.create_array_type(element)
            } else {
                element
            };
            let number = checker.number_type;
            let read = checker.get_indexed_access_type(array, number);
            arguments.push(Argument {
                ty: read,
                spread: Some(array),
            });
        } else {
            arguments.push(Argument {
                ty: element,
                spread: None,
            });
        }
    }
}

/// `hasCorrectArity` of a call's `arguments` to `signature`: a spread at
/// or past the required parameters, within them or of a rest parameter;
/// with none, no more arguments than the parameters but of a rest, and no
/// fewer than the required ones but those that take `void`. (Fewer: a
/// spread the check recorded as a tuple of more elements than its tuple
/// at the resolved type, `...o[s]` of an index signature's tuple.)
fn has_correct_arity(
    checker: &mut Checker<'_>,
    signature: SignatureId,
    arguments: &Spliced<'_>,
) -> bool {
    let parameters = checker.get_parameter_count(signature);
    let rest = checker.has_effective_rest_parameter(signature);
    if let Some(index) = arguments.first_spread() {
        let required = checker.get_min_argument_count(signature);
        let Ok(index) = i32::try_from(index) else {
            return false;
        };
        return index >= required && (rest || index < parameters);
    }
    let Ok(count) = i32::try_from(arguments.len()) else {
        return false;
    };
    if !rest && count > parameters {
        return false;
    }
    let required = checker.get_min_argument_count(signature);
    for position in count..required {
        let parameter = checker.get_type_at_position(signature, position);
        let void = checker.filter_type(parameter, &mut |c: &mut Checker, t: TypeId| {
            c.accepts_void(t)
        });
        if checker.ty(void).flags.intersects(TypeFlags::NEVER) {
            return false;
        }
    }
    true
}
