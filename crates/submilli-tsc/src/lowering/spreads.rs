//! Spread arguments (INT-044, D-315): `f(...xs)`, a call's arguments
//! that a value's elements give, as upstream's front end writes them
//! (`docs/runtime-contract.md` §2.1, §2.6: `call_spread_values`,
//! `tuple_call_spread_sources`, `call_spread_index_reads`).
//!
//! JavaScript evaluates a call's arguments in order, each spread's value
//! iterated where it is, and binds the list it makes to the parameters by
//! position. A call of spreads is bound so:
//!
//! - **Into the rest parameter** (every spread past the fixed parameters,
//!   which the written arguments before it fill): the fixed parameters
//!   take their written arguments, and the rest parameter's array holds
//!   the others, each spread its value's elements (`Spread`; its source in
//!   `call_spread_values`, upstream's `pack_rest_tail`).
//! - **Into fixed parameters** (a spread at a fixed parameter's position,
//!   or a call of no rest parameter): every argument is an element of one
//!   array (`ArrayLiteral` of `unknown` elements, in
//!   `tuple_call_spread_sources`: evaluated once), each fixed parameter
//!   the read of its position (in `call_spread_index_reads`: one past the
//!   end gives `undefined`), and the rest parameter the array's elements
//!   from its position (`slice`; upstream's `collect_call_arguments`). A
//!   built-in's parameter that tells no argument from `undefined`
//!   (`DefaultValue::OmittedNumber`, `OmittedString`: `Date.UTC(...ymd)`,
//!   INT-155) takes its default where the arguments end before it
//!   (`position < arguments.length ? read : default`).
//!   The positions are the run time's, so a tuple with optional elements
//!   fills them as JavaScript does (row `call-spread-optional-tuple`).
//! - **Into no parameter** (a callee of none, which TypeScript passes an
//!   empty tuple's spread): the call passes nothing, and the back end
//!   evaluates its written arguments after the callee, from its
//!   `authored_arguments` (upstream's `emit_discarded_call_arguments`).
//!
//! A spread's source is its value where it is an array or a tuple, and
//! any other iterable collected into an array first (`literals`'
//! `lower_array_spread`, as an array literal's spread is). The call's
//! written arguments are its `authored_arguments`, a spread one `Spread`.
//! The arity the pin checks is the defence of every form: a call it
//! rejects is covered by its error (TypeScript's `hasCorrectArity`, a
//! tuple's elements counted).

use submilli_front_end::typed_ast::{TypedArrayElement, TypedExprKind};
use submilli_front_end::types::TupleType;
use submilli_front_end::{BinOp, DefaultValue, ExprId, Ident, Member, ObjectField, Param, Type};

use super::declared::ParameterFacts;
use super::dispatch::Temporary;
use super::script::{Lowerer, Step, Stop};
use super::templates::Argument;
use super::validate::{Arity, MethodKey};
use crate::prelude::{ElementFlags, Node, SignatureId, SyntaxKind, TypeData, TypeId};

/// What a call's rest parameter takes of the arguments past the fixed
/// ones.
#[derive(Clone, Debug)]
pub(super) enum Packing {
    /// The callee has no rest parameter.
    None,
    /// An array of elements of this type (an array, a readonly one, or an
    /// alias of one).
    Array(Type),
    /// The tuple a rest parameter of a tuple's type holds: the written
    /// arguments a tuple of their positions' element types.
    Tuple(TupleType),
    /// The value of a type parameter's type (`T`), which a rest parameter
    /// of that type takes where the call does not instantiate it (a call
    /// in `T`'s scope, through a function type of the rest parameter `T`):
    /// TypeScript accepts only the spread of a value of that type there,
    /// which the call passes as a copy, as JavaScript packs it (INT-050).
    Generic(Type),
    /// The tuple of the arguments' own types, viewed as the rest
    /// parameter's union `view`, no member of which alone the arguments
    /// are of though TypeScript finds them of the union (a discriminated
    /// union's, `f(k, 1)` of a `k: "a" | "b"` at `["a", number] | ["b",
    /// number]`; I-250, D-479): the packed tuple is a `Cast` to `view` with
    /// no check, which TypeScript's assignability proves.
    Viewed { tuple: TupleType, view: Type },
    /// The array of the arguments, of `unknown` elements, viewed as the
    /// rest parameter's union `view`, where the arguments are of the union
    /// and of no one member, and of no one tuple either: a spread of a
    /// value of a union of tuples (`u(...v)` of a `v: [number] | [string,
    /// string]` at that union) or of `never`, whose copy the array is
    /// (I-409, D-485). The packed array is a `Cast` to `view` with no
    /// check, which TypeScript's assignability of the arguments' tuple to
    /// the union proves, as of [`Packing::Viewed`]'s; the back end's
    /// arrays and tuples are one representation, each element boxed as it
    /// is.
    ViewedArray { view: Type },
}

impl Packing {
    /// Whether the callee has a rest parameter.
    pub(super) fn has_rest(&self) -> bool {
        !matches!(self, Packing::None)
    }

    /// The fewest and the most arguments past the `fixed` parameters
    /// that the rest parameter takes (`None`, as many as are written).
    fn rest_arity(&self) -> (usize, Option<usize>) {
        match self {
            Packing::None => (0, Some(0)),
            Packing::Array(_) | Packing::Generic(_) | Packing::ViewedArray { .. } => (0, None),
            // A variadic tuple's (`[string, ...U]`) takes its fixed
            // elements and any number of the variadic one's (INT-091).
            Packing::Tuple(tuple) | Packing::Viewed { tuple, .. } if tuple.is_variadic() => {
                (required_arguments(tuple), None)
            }
            Packing::Tuple(tuple) | Packing::Viewed { tuple, .. } => {
                (required_arguments(tuple), Some(tuple.elements.len()))
            }
        }
    }

    /// The type of the rest parameter's value of the arguments the call
    /// writes as elements of an array literal that holds a spread: the
    /// array's element type (`unknown` for a tuple's) and its own.
    fn spread_array(&self) -> Option<(Type, Type)> {
        match self {
            Packing::None => None,
            Packing::Array(element) => {
                Some((element.clone(), Type::Array(Box::new(element.clone()))))
            }
            Packing::Tuple(tuple) | Packing::Viewed { tuple, .. } => {
                Some((Type::Unknown, Type::Tuple(tuple.clone())))
            }
            Packing::Generic(ty) => Some((Type::Unknown, ty.clone())),
            Packing::ViewedArray { .. } => {
                Some((Type::Unknown, Type::Array(Box::new(Type::Unknown))))
            }
        }
    }

    /// The rest parameter's union the packed arguments are viewed as
    /// ([`Packing::Viewed`], [`Packing::ViewedArray`]).
    pub(super) fn view(&self) -> Option<&Type> {
        match self {
            Packing::Viewed { view, .. } | Packing::ViewedArray { view } => Some(view),
            Packing::None | Packing::Array(_) | Packing::Tuple(_) | Packing::Generic(_) => None,
        }
    }
}

/// The fewest arguments a call writes for a rest parameter of the tuple
/// `tuple`: its required elements, less the last ones that accept `void`,
/// which a call may leave out (TypeScript's `getMinArgumentCount`, `f()` of a
/// `...args: [void, ...U]`, I-584). What JavaScript holds there is the
/// arguments written, of no element for those left out (D-1846). (One with
/// elements after its variadic one takes its last arguments as these, so
/// leaves none out.)
pub(super) fn required_arguments(tuple: &TupleType) -> usize {
    let required = tuple.required_len();
    if tuple.is_variadic() && tuple.suffix_len() > 0 {
        return required;
    }
    let accepts_void = |ty: &Type| match ty.peel() {
        Type::Void => true,
        Type::Union(members) => members.iter().any(|member| *member.peel() == Type::Void),
        _ => false,
    };
    let left_out = tuple
        .elements
        .iter()
        .take(required)
        .rev()
        .take_while(|element| accepts_void(element))
        .count();
    required.saturating_sub(left_out)
}

/// The tuple of the elements of `tuple` that `count` written arguments
/// fill, from the first (as many as it has), each of its position's type:
/// what a call that writes them packs for a rest parameter of the type
/// `tuple`. Of a variadic tuple (`[string, ...U, boolean]`), the written
/// arguments past its fixed prefix and before its suffix fill the
/// variadic element, of no declared position: `None` there, of the
/// argument's own type (INT-091).
pub(super) fn written_slots(tuple: &TupleType, count: usize) -> Vec<Option<Type>> {
    if !tuple.is_variadic() {
        return tuple
            .elements
            .iter()
            .take(count)
            .cloned()
            .map(Some)
            .collect();
    }
    let prefix = tuple.fixed_prefix_len();
    let suffix = tuple.elements.get(prefix..).unwrap_or_default();
    let middle = count.saturating_sub(prefix).saturating_sub(suffix.len());
    tuple
        .elements
        .iter()
        .take(prefix.min(count))
        .cloned()
        .map(Some)
        .chain(std::iter::repeat_n(None, middle))
        .chain(suffix.iter().cloned().map(Some))
        .take(count)
        .collect()
}

/// How many levels below the call an argument packed into the rest
/// parameter's value is: one below its array, and one more where the array
/// is viewed as the rest's union ([`Packing::view`]).
pub(super) fn packed_levels(packing: &Packing) -> u32 {
    if packing.view().is_some() { 2 } else { 1 }
}

/// The callee a call binds its arguments to (`calls`' `bind_packing`):
/// its parameters, their facts, what its rest parameter takes, and the
/// signature the call resolved to, whose types are the checker's.
pub(super) struct Callee<'c> {
    pub(super) params: &'c [Param],
    pub(super) facts: &'c ParameterFacts,
    pub(super) packing: Packing,
    pub(super) signature: Option<SignatureId>,
    pub(super) generic_defaults: GenericDefaults,
}

/// What a call that leaves out an argument of a default `[]` whose slot
/// names the callee's type parameters (`xs: T[] = []`) does with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum GenericDefaults {
    /// Splices `[]` of that declared slot (a generic function or a generic
    /// class's constructor of a package, `GenericCall`, INT-050).
    Spliced,
    /// Refuses the call (a method, whose calls pass no such slot's type
    /// arguments as a function's do).
    Refused,
}

/// How many arguments TypeScript reads a spread's value as
/// (`getEffectiveCallArguments`): a tuple's elements before its first
/// rest or variadic element, each one argument, and whether any number
/// follow (an element of the kind, or a value of no tuple type).
pub(super) struct Width {
    pub(super) leading: usize,
    pub(super) open: bool,
}

/// The arguments TypeScript reads a call's written arguments as.
enum Effective {
    /// This many.
    Exact(usize),
    /// Any number from this position on (after this many known ones).
    OpenFrom(usize),
}

/// Whether `param` tells no argument from an `undefined`, as only a
/// built-in's does.
fn tells_omitted(param: &Param) -> bool {
    matches!(
        param.default,
        Some(DefaultValue::OmittedNumber { .. } | DefaultValue::OmittedString(_))
    )
}

/// The fewest arguments a call of the parameters `facts`, whose rest
/// parameter takes what `packing` says, passes (TypeScript's
/// `getMinArgumentCount`): the declaration's, or past the fixed
/// parameters the required elements of a rest parameter's tuple where it
/// has any.
pub(super) fn fewest_arguments(facts: &ParameterFacts, packing: &Packing) -> usize {
    match packing.rest_arity() {
        (0, _) => facts.required,
        (required, _) => facts.fixed.saturating_add(required),
    }
}

/// The fewest arguments before a spread of no tuple of a call such as
/// [`fewest_arguments`] counts (`hasCorrectArity`'s spread position): of a
/// rest parameter of a variadic tuple (`[...U, number]`), the required
/// elements before its variadic one, as `getMinArgumentCount` counts a
/// tuple's (its first element that is not required ends them), since the
/// spread may fill the elements past it (INT-091).
fn fewest_before_open_spread(facts: &ParameterFacts, packing: &Packing) -> usize {
    match packing {
        Packing::Tuple(tuple) | Packing::Viewed { tuple, .. } if tuple.is_variadic() => {
            match tuple.required_prefix_len().min(tuple.fixed_prefix_len()) {
                0 => facts.required,
                required => facts.fixed.saturating_add(required),
            }
        }
        _ => fewest_arguments(facts, packing),
    }
}

/// The most arguments such a call passes, if it passes no more than some
/// (TypeScript's parameter count of a callee of no rest element). A
/// dispatched call (`held`) passes what the union's signature takes, which
/// may be more than a group's callee does: the extra arguments are
/// evaluated (held), and passed where the callee has a rest parameter.
pub(super) fn most_arguments(
    facts: &ParameterFacts,
    packing: &Packing,
    held: bool,
) -> Option<usize> {
    if held {
        return None;
    }
    packing
        .rest_arity()
        .1
        .map(|rest| facts.fixed.saturating_add(rest))
}

/// Whose arity a call's spread arguments are held to
/// ([`Lowerer::refuse_spread_arity`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SpreadArity {
    /// The callee's parameters, as written.
    Written,
    /// A dispatched call's held arguments: any number past the fixed
    /// parameters (the union's signature may take more than a group's).
    Held,
    /// A field's function viewed as a cast's signature: the cast's
    /// parameters, which TypeScript checked the call against.
    CastView,
}

impl<'l> Lowerer<'l, '_> {
    /// The arguments of the call `node` for `params`, of which the written
    /// argument `first` is the first spread ([`Self::bind_packing`] of a
    /// call with one; see the module documentation); `held` the
    /// temporaries of its written arguments, where they are held (a spread
    /// one of its source, `hold_arguments`).
    pub(super) fn bind_spread(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        held: Option<&[Temporary]>,
        first: usize,
    ) -> Step<Vec<ExprId>> {
        let arguments: Vec<Node> = node.arguments(self.ast).iter().collect();
        // A field's function viewed as a cast's signature (`CastCallView::
        // fields_at`, I-446) takes the cast's parameters, which TypeScript
        // checked the call against: its arity is theirs, held or not, and no
        // member's past them (a call TypeScript rejects is covered by its
        // error).
        let cast_view = callee.signature.is_some()
            && self.cast_calls.get(&node).and_then(|view| view.fields_at) == callee.signature;
        let arity = if cast_view {
            SpreadArity::CastView
        } else if held.is_some() {
            SpreadArity::Held
        } else {
            SpreadArity::Written
        };
        self.refuse_spread_arity(node, callee, &arguments, arity)?;
        // (A rest parameter of a type parameter's type takes the copy of
        // one spread alone: after spreads of empty tuples at its position
        // (`f(...e, ...xs)`), the tail of the arguments, I-250, D-479.)
        let spreads = arguments
            .iter()
            .filter(|argument| argument.kind(self.ast) == SyntaxKind::SpreadElement)
            .count();
        let generic_tail = matches!(callee.packing, Packing::Generic(_)) && spreads > 1;
        if callee.packing.has_rest() && first >= callee.facts.fixed && !generic_tail {
            self.pack_spread(node, callee, held, &arguments)
        } else {
            let written: Vec<Argument> = arguments.iter().copied().map(Argument::Written).collect();
            self.collect_spread(node, callee, held, &written)
        }
    }

    /// A defence: the call `node` of `arguments` passes the arguments the
    /// callee's parameters take, as the pin counts them
    /// (`hasCorrectArity`): a tuple's elements one argument each; from a
    /// spread of no tuple on, any number, which must start past the
    /// required parameters and at a parameter (any number past the fixed
    /// ones where the call holds its arguments). A call the pin rejects
    /// (TS2554, TS2555, TS2556) is covered by its error.
    fn refuse_spread_arity(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        arguments: &[Node],
        arity: SpreadArity,
    ) -> Step<()> {
        let required = fewest_arguments(callee.facts, &callee.packing);
        let most = most_arguments(callee.facts, &callee.packing, arity == SpreadArity::Held);
        let effective = self.effective_arguments(arguments);
        let fits = match effective {
            Effective::OpenFrom(at) => {
                at >= fewest_before_open_spread(callee.facts, &callee.packing)
                    && most.is_none_or(|most| at < most)
            }
            Effective::Exact(count) => count >= required && most.is_none_or(|most| count <= most),
        };
        if fits {
            return Ok(());
        }
        // A member's call through a cast passes the arguments the cast's
        // signature takes (I-395): bound as JavaScript binds them, every
        // argument in the arguments' array (`collect_spread`), the ones
        // past the parameters not read, a parameter they may not reach
        // `undefined`, which its type must hold
        // ([`Self::refuse_cast_call_unreached`]).
        if self.is_cast_call(node) && arity != SpreadArity::CastView {
            // (Every argument that is no spread fills a position whatever the
            // spreads hold: `f(1, ...xs, 3)` reaches two at least.)
            let written = arguments
                .iter()
                .filter(|argument| argument.kind(self.ast) != SyntaxKind::SpreadElement)
                .count();
            let reached = match effective {
                Effective::OpenFrom(at) => at.max(written),
                Effective::Exact(count) => count,
            };
            return self.refuse_cast_call_unreached(node, callee, reached);
        }
        Err(self.refuse_arity(node))
    }

    /// Whether the call `node` is a member's call through a cast, lowered
    /// as the member's own call (`casts`' view, `lower_cast_viewed_call`,
    /// I-340).
    pub(super) fn is_cast_call(&self, node: Node) -> bool {
        self.cast_calls.contains_key(&node)
    }

    /// The arguments of the call `node` of a member through a cast that
    /// passes more arguments than the member takes or fewer than it
    /// requires, as the cast's signature lets it (I-395): bound as
    /// JavaScript binds them, every written argument evaluated in order
    /// into the arguments' array and each fixed parameter the read of its
    /// position ([`Self::collect_spread`]): an argument past the
    /// parameters evaluated and not read, a parameter left out reading
    /// `undefined` (its default where it has one). Of a member of no
    /// parameter, nothing is passed, and the back end evaluates the
    /// written arguments after the callee (`authored_arguments`). A
    /// dispatched call reads its held arguments (`held`), which the
    /// dispatch evaluated in order. A parameter left out must be of a type
    /// that holds `undefined` ([`Self::refuse_cast_call_unreached`]). A
    /// tagged template's arguments are its template object and its
    /// substitutions (`templates`).
    pub(super) fn bind_cast_call_arguments(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        held: Option<&[Temporary]>,
    ) -> Step<Vec<ExprId>> {
        let arguments = self.call_arguments(node);
        self.refuse_cast_call_unreached(node, callee, arguments.len())?;
        self.collect_spread(node, callee, held, &arguments)
    }

    /// The refusal of the call `node` of a member through a cast whose
    /// arguments reach its parameters up to the position `reached` (a
    /// spread of no tuple may reach none past it), where a parameter past
    /// it that is not omittable is of a type that does not hold
    /// `undefined`: TypeScript's assignability takes a function of more
    /// required parameters at a cast to a type that passes fewer (a rest
    /// parameter's, `(...x: number[]) => number`), and JavaScript passes
    /// `undefined` there, a value of no type of the parameter's, which the
    /// body then reads by its type (`??`, `?.`). No tree is both
    /// TypeScript's type and JavaScript's value. Row
    /// `cast-call-missing-argument` (O-172) rejects such a cast where the
    /// cast's type has the position as an optional or a rest parameter, in
    /// `submilli` mode (the strict check's hook, PRF-004, D-906), and row
    /// `cast-call-absent-argument` (O-189, PRF-021, D-935) where it has
    /// none (`(C.n as () => number)()`); their error covers this refusal,
    /// which keeps the rows' note (D-271's form). The types are the
    /// member's at the call (its signature's, at the cast's instance).
    fn refuse_cast_call_unreached(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        reached: usize,
    ) -> Step<()> {
        for (position, param) in callee
            .params
            .iter()
            .enumerate()
            .take(callee.facts.fixed)
            .skip(reached)
        {
            if param.is_omittable() {
                continue;
            }
            let ty = match (callee.signature, i32::try_from(position)) {
                (Some(signature), Ok(position)) => {
                    self.checker.begin_query();
                    self.checker.get_type_at_position(signature, position)
                }
                _ => TypeId::NIL,
            };
            if self.admits_undefined(ty) {
                continue;
            }
            let construct = format!(
                "a call through a cast that may leave out the argument `{}`, of a type that holds no `undefined`",
                param.name
            );
            let note = format!(
                "TypeScript lets the cast pass fewer arguments than the member requires, and JavaScript then passes `undefined` for `{}`, which its type does not hold; row `cast-call-missing-argument` (O-172) rejects such a cast where its type has the position as an optional or a rest parameter, and row `cast-call-absent-argument` (O-189) where it has none: pass every argument the member requires, or cast to a type of its own parameters",
                param.name
            );
            return Err(self.refuse_with_note(node, &construct, note));
        }
        Ok(())
    }

    /// The arguments TypeScript reads `arguments` as
    /// (`getEffectiveCallArguments`): each written one an argument, a
    /// spread of a tuple its elements up to a rest or variadic one, and
    /// any number from a spread of such a tuple's rest or of no tuple on.
    fn effective_arguments(&mut self, arguments: &[Node]) -> Effective {
        let mut count = 0usize;
        for argument in arguments {
            let width = if argument.kind(self.ast) == SyntaxKind::SpreadElement {
                self.spread_width(argument.expression(self.ast))
            } else {
                Width {
                    leading: 1,
                    open: false,
                }
            };
            count = count.saturating_add(width.leading);
            if width.open {
                return Effective::OpenFrom(count);
            }
        }
        Effective::Exact(count)
    }

    /// How many arguments the spread of `operand` passes, as TypeScript
    /// reads it: the checker's type of the operand.
    pub(super) fn spread_width(&mut self, operand: Node) -> Width {
        let unknown = Width {
            leading: 0,
            open: true,
        };
        let Some((_, flags)) = self.spread_tuple(operand) else {
            return unknown;
        };
        let leading = flags
            .iter()
            .take_while(|flags| !flags.intersects(ElementFlags::REST | ElementFlags::VARIADIC))
            .count();
        Width {
            leading,
            open: leading < flags.len(),
        }
    }

    /// The fewest arguments that a run of a call of `arguments` passes: the
    /// written ones and the required elements of the spread tuples, up to
    /// the first spread whose length a run alone tells.
    pub(super) fn certain_arguments(&mut self, arguments: &[Argument]) -> usize {
        let mut count = 0usize;
        for argument in arguments {
            if !self.is_spread(argument) {
                count = count.saturating_add(1);
                continue;
            }
            let operand = argument.node().expression(self.ast);
            let Some((_, flags)) = self.spread_tuple(operand) else {
                break;
            };
            let required = flags
                .iter()
                .take_while(|flags| flags.intersects(ElementFlags::REQUIRED))
                .count();
            count = count.saturating_add(required);
            if required < flags.len() {
                break;
            }
        }
        count
    }

    /// The checker's type of a spread's operand `operand` and the flags of
    /// its elements, where it is of a tuple's type.
    fn spread_tuple(&mut self, operand: Node) -> Option<(TypeId, Vec<ElementFlags>)> {
        let operand = super::expressions::skip_parentheses(self.ast, operand);
        let ty = self.expression_facts(operand)?.ty;
        self.tuple_type_flags(ty)
    }

    /// The checker's tuple type `ty` and the flags of its elements; `None`
    /// for a type of no tuple.
    pub(super) fn tuple_type_flags(&mut self, ty: TypeId) -> Option<(TypeId, Vec<ElementFlags>)> {
        if !self.checker.is_tuple_type(ty) {
            return None;
        }
        let target = match &self.checker.ty(ty).data {
            TypeData::TypeReference(reference) => reference.object.target,
            _ => ty,
        };
        let TypeData::Tuple(tuple) = &self.checker.ty(target).data else {
            return None;
        };
        let flags = tuple.element_infos.iter().map(|info| info.flags).collect();
        Some((ty, flags))
    }

    /// How many arguments the pin reads the spread of `operand` as where it
    /// is a tuple of no rest or variadic element (an optional one counted:
    /// `getEffectiveCallArguments`), as the checker types the operand.
    pub(super) fn closed_spread_width(&mut self, operand: Node) -> Option<usize> {
        let (_, flags) = self.spread_tuple(operand)?;
        flags
            .iter()
            .all(|flags| !flags.intersects(ElementFlags::REST | ElementFlags::VARIADIC))
            .then_some(flags.len())
    }

    /// The elements of the tuple a spread's operand `operand` is of, as
    /// the pin's `getEffectiveCallArguments` makes them arguments (`calls`'
    /// `arguments_tuple`): each element's type and flags, a required or an
    /// optional one required (an optional one's type with `undefined`).
    /// `None` for an operand of no tuple type.
    pub(super) fn spread_tuple_elements(
        &mut self,
        operand: Node,
    ) -> Option<Vec<(TypeId, ElementFlags)>> {
        let (ty, flags) = self.spread_tuple(operand)?;
        self.checker.begin_query();
        let element_types = self.checker.get_element_types(ty);
        if element_types.len() != flags.len() {
            return None;
        }
        let mut elements = Vec::with_capacity(flags.len());
        for (element, flags) in element_types.iter().zip(flags) {
            let element = if flags.intersects(ElementFlags::OPTIONAL) {
                (
                    self.checker.get_optional_type(*element, false),
                    ElementFlags::REQUIRED,
                )
            } else {
                (*element, flags)
            };
            elements.push(element);
        }
        Some(elements)
    }

    /// The written argument `index` of a call, `argument`, as an element
    /// of the array it is bound into, at the current level: a spread's
    /// source (`Spread`), any other its value (`Value`); read from its
    /// temporary where the call holds its arguments.
    fn call_element(
        &mut self,
        argument: Node,
        index: usize,
        held: Option<&[Temporary]>,
    ) -> Step<TypedArrayElement> {
        let spread = argument.kind(self.ast) == SyntaxKind::SpreadElement;
        let lowered = match held {
            Some(held) => self.read_held(argument, held.get(index))?,
            None if spread => self.lower_array_spread(argument)?,
            None => self.lower_expression(argument)?.0,
        };
        Ok(if spread {
            TypedArrayElement::Spread(lowered)
        } else {
            TypedArrayElement::Value(lowered)
        })
    }

    /// The arguments of a call whose spreads are all past the fixed
    /// parameters, the written ones before them filling these: the fixed
    /// ones, then the rest parameter's array of the others, a level below
    /// the call, each a level below the array.
    fn pack_spread(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        held: Option<&[Temporary]>,
        arguments: &[Node],
    ) -> Step<Vec<ExprId>> {
        let fixed = callee.facts.fixed;
        let mut args = Vec::with_capacity(fixed.saturating_add(1));
        let mut elements = Vec::with_capacity(arguments.len().saturating_sub(fixed));
        let mut authored = Vec::with_capacity(arguments.len());
        for (index, argument) in arguments.iter().enumerate() {
            if index < fixed {
                let lowered = match held {
                    Some(held) => self.read_held(*argument, held.get(index))?,
                    None => self.lower_expression(*argument)?.0,
                };
                args.push(lowered);
                authored.push(TypedArrayElement::Value(lowered));
                continue;
            }
            let levels = packed_levels(&callee.packing);
            let element = self.below(*argument, levels, |lowerer| {
                lowerer.call_element(*argument, index, held)
            })?;
            if let TypedArrayElement::Spread(source) = element {
                self.keep_call_spread_value(source);
            }
            authored.push(element.clone());
            elements.push(element);
        }
        let span = self.span(node)?;
        self.keep_authored_arguments(node, held.is_some(), authored)?;
        // A defence: the caller packs only for a rest parameter.
        let Some((element_ty, ty)) = callee.packing.spread_array() else {
            return Err(self.refuse_kind(node));
        };
        let array = self.push_spliced(
            node,
            TypedExprKind::ArrayLiteral {
                elements,
                element_ty,
            },
            ty,
        )?;
        args.push(self.view_packed(node, array, &callee.packing)?);
        Ok(args)
    }

    /// The rest parameter's value of the call `node`, the packed array
    /// `array`: viewed as the rest's union where `packing` says
    /// ([`Packing::Viewed`]: a `Cast` with no check, which TypeScript's
    /// assignability of the arguments to the union proves; the validator's
    /// `packed_views`), the array itself otherwise.
    pub(super) fn view_packed(
        &mut self,
        node: Node,
        array: ExprId,
        packing: &Packing,
    ) -> Step<ExprId> {
        let Some(view) = packing.view() else {
            return Ok(array);
        };
        self.externals.packed_views.insert(array);
        self.push_spliced(
            node,
            TypedExprKind::Cast {
                value: array,
                target_ty: view.clone(),
                check: None,
            },
            view.clone(),
        )
    }

    /// The arguments of a call with a spread at a fixed parameter's
    /// position, or of no rest parameter: the array of every written
    /// argument, a level below each read of it (two below the call, its
    /// elements three), each fixed parameter the read of its position, of
    /// the parameter's slot (with `undefined` where a call may leave it
    /// out), and the rest parameter its elements from there.
    fn collect_spread(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        held: Option<&[Temporary]>,
        arguments: &[Argument],
    ) -> Step<Vec<ExprId>> {
        let fixed = callee.facts.fixed;
        let reads = fixed.saturating_add(usize::from(callee.packing.has_rest()));
        // A call of no parameter reads nothing of its arguments, which the
        // back end evaluates from its `authored_arguments`, each a level
        // below the call, after the callee or the receiver (upstream's
        // `emit_discarded_call_arguments`): a held call evaluated them
        // where it held them.
        if reads == 0 {
            if held.is_none() {
                let elements = self.call_elements(arguments, None)?;
                let span = self.span(node)?;
                self.keep_authored_arguments(node, false, elements)?;
            }
            return Ok(Vec::new());
        }
        // The positions from the first spread on: a tuple's length at run
        // time may differ from its type's (it may be written through a view
        // of it as an array), so whether an argument reaches one is decided
        // there.
        let spread_from = arguments
            .iter()
            .position(|argument| self.is_spread(argument))
            .unwrap_or(arguments.len());
        let chooses =
            |position: usize, param: &Param| position >= spread_from && tells_omitted(param);
        // (A choice reads the array's length three levels below itself, one
        // more than a read of a position is below the call.)
        let levels = if callee
            .params
            .iter()
            .take(fixed)
            .enumerate()
            .any(|(position, param)| chooses(position, param))
        {
            2
        } else {
            0
        };
        let collected = self.below(node, levels, |lowerer| {
            lowerer.collected_arguments(node, held, arguments)
        })?;
        let mut args = Vec::with_capacity(reads);
        for (position, param) in callee.params.iter().take(fixed).enumerate() {
            let declared = self.parameter_at(node, callee.signature, position, &param.ty)?;
            let slot = ObjectField::widen_optional(param.is_omittable(), declared);
            args.push(if chooses(position, param) {
                self.spread_read_or_default(node, collected, position, slot, param)?
            } else {
                self.spread_read(node, collected, position, slot)?
            });
        }
        // A spread at a fixed position before a rest parameter of a type
        // parameter's type the call does not instantiate (`f(...pair,
        // ...xs)`, I-250): the spreads before the last are of tuples of
        // required elements that fill the fixed parameters (`calls`'
        // `spreads_the_rest_alone`), so the elements from the rest's
        // position are the last spread's, the value of the rest's type,
        // whose copy the call passes as one of the rest's own type
        // ([`Packing::Generic`]).
        if let Packing::Generic(rest) = &callee.packing {
            args.push(self.spread_tail(node, collected, fixed, rest.clone())?);
            return Ok(args);
        }
        if callee.packing.has_rest() {
            let packing = match callee.signature {
                Some(signature) => self.rest_packing(node, Some(signature), fixed)?,
                None => callee.packing.clone(),
            };
            // A defence: the rest parameter's type is the callee's kind.
            let Some((_, ty)) = packing.spread_array() else {
                return Err(self.refuse_kind(node));
            };
            // The tail, of the arguments' tuple, viewed as the rest's union
            // where they are of no one member (after a spread at a fixed
            // position, `f(...one, k, 2)`, I-409, D-485): a level below its
            // view.
            let levels = packed_levels(&packing).saturating_sub(1);
            let tail = self.below(node, levels, |lowerer| {
                lowerer.spread_tail(node, collected, fixed, ty)
            })?;
            args.push(self.view_packed(node, tail, &packing)?);
        }
        Ok(args)
    }

    /// The type of the parameter at `position` of the call `node` as the
    /// checker reads it at the signature the call resolved to, of the
    /// call's type arguments (`getTypeAtPosition`: a generic callee's
    /// parameter is the caller's type, as upstream instantiates it);
    /// `declared` where no signature is known.
    fn parameter_at(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        position: usize,
        declared: &Type,
    ) -> Step<Type> {
        let (Some(signature), Ok(position)) = (signature, i32::try_from(position)) else {
            return Ok(declared.clone());
        };
        // A position past the signature's parameters (of no rest): a
        // dispatch group's function of more parameters than the union's
        // signature the call resolved to (`u.m(...t)` of an `A | B` whose
        // `B` holds `(x: 1, y?: string) => number`, I-447), which TypeScript
        // passes no argument at (its arity check), so the position holds
        // what the function's own parameter is given, `undefined`: of its
        // declared type, not the `any` the checker reads past them.
        self.checker.begin_query();
        if position >= self.checker.get_parameter_count(signature)
            && !self
                .checker
                .has_effective_rest_parameter_exported(signature)
        {
            return Ok(declared.clone());
        }
        let ty = self.checker.get_type_at_position(signature, position);
        self.lower_type_at(ty, node)
    }

    /// The array of the written arguments `arguments` of the call `node`
    /// (each an element, a spread's source spread), two levels below the
    /// call, its elements three; listed as evaluated once, and the call's
    /// `authored_arguments`.
    fn collected_arguments(
        &mut self,
        node: Node,
        held: Option<&[Temporary]>,
        arguments: &[Argument],
    ) -> Step<ExprId> {
        // The reads' level, then the array's.
        self.enter(node)?;
        let built = self.enter(node).and_then(|()| {
            let elements = self.call_elements(arguments, held);
            self.leave();
            elements
        });
        self.leave();
        let elements = built?;
        let span = self.span(node)?;
        self.keep_authored_arguments(node, held.is_some(), elements.clone())?;
        let collected = self.push_expr(
            TypedExprKind::ArrayLiteral {
                elements,
                element_ty: Type::Unknown,
            },
            span,
            Type::Array(Box::new(Type::Unknown)),
        )?;
        self.keep_tuple_call_spread_source(collected);
        Ok(collected)
    }

    /// The written arguments `arguments` as elements of the array they are
    /// bound into, each at the current level ([`Self::call_element`]).
    fn call_elements(
        &mut self,
        arguments: &[Argument],
        held: Option<&[Temporary]>,
    ) -> Step<Vec<TypedArrayElement>> {
        let mut elements = Vec::with_capacity(arguments.len());
        for (index, argument) in arguments.iter().enumerate() {
            elements.push(match argument {
                Argument::Written(written) => self.call_element(*written, index, held)?,
                // A tagged template's template object (a member's call
                // through a cast, `bind_cast_call_arguments`).
                Argument::TemplateObject(template) => TypedArrayElement::Value(match held {
                    Some(held) => self.read_held(*template, held.get(index))?,
                    None => self.lower_argument(*argument)?.0,
                }),
            });
        }
        Ok(elements)
    }

    /// The arguments of the call `node` of `JSON.stringify` with a spread
    /// (upstream's `infer_json_stringify_call` of one): the value, the
    /// replacer and the indent, each the read of its position of the array
    /// of the written arguments, as far as they may reach (all three past
    /// a spread of no tuple); the value of its type (its written argument's,
    /// or its tuple element's), which the back end writes the text by, the
    /// others of `unknown`.
    pub(super) fn stringify_spread_arguments(&mut self, node: Node) -> Step<Vec<ExprId>> {
        let arguments: Vec<Node> = node.arguments(self.ast).iter().collect();
        // A defence: the pin takes one to three arguments (TS2554,
        // TS2556).
        let reaches = match self.effective_arguments(&arguments) {
            Effective::OpenFrom(at) if (1..3).contains(&at) => 3,
            Effective::Exact(count) if (1..=3).contains(&count) => count,
            _ => return Err(self.refuse_arity(node)),
        };
        let written: Vec<Argument> = arguments.iter().copied().map(Argument::Written).collect();
        let collected = self.collected_arguments(node, None, &written)?;
        let value = self.first_argument_type(collected)?;
        let mut args = Vec::with_capacity(reaches);
        for position in 0..reaches {
            let slot = if position == 0 {
                value.clone()
            } else {
                Type::Unknown
            };
            args.push(self.spread_read(node, collected, position, slot)?);
        }
        Ok(args)
    }

    /// The type of the first argument the array `collected` of a call's
    /// arguments holds: its first element's, a spread tuple's first
    /// element's (an empty tuple's passes none), or `unknown` past a spread
    /// of no tuple.
    fn first_argument_type(&mut self, collected: ExprId) -> Step<Type> {
        let elements = match &self.expression(collected)?.kind {
            TypedExprKind::ArrayLiteral { elements, .. } => elements.clone(),
            _ => Vec::new(),
        };
        for element in elements {
            match element {
                TypedArrayElement::Value(value) => return self.expression_type(value),
                TypedArrayElement::Spread(source) => match self.expression_type(source)?.peel() {
                    Type::Tuple(tuple) => {
                        if let Some(first) = tuple.elements.first() {
                            return Ok(first.clone());
                        }
                    }
                    _ => return Ok(Type::Unknown),
                },
            }
        }
        Ok(Type::Unknown)
    }

    /// The read of the position `position` of the array `collected` of the
    /// call `node`'s arguments, of the type `slot`, a level below the
    /// call, its index two.
    fn spread_read(
        &mut self,
        node: Node,
        collected: ExprId,
        position: usize,
        slot: Type,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let index = self.position_number(node, position);
        self.leave();
        let read = self.push_spliced(
            node,
            TypedExprKind::IndexAccess {
                receiver: collected,
                index: index?,
            },
            slot,
        )?;
        self.keep_call_spread_index_read(read);
        Ok(read)
    }

    /// The argument at `position` of the array `collected` of the call
    /// `node`'s arguments, or the default `param` has for no argument where
    /// they end before it: `position < collected.length ? read : default`,
    /// of the type `slot`, a level below the call.
    fn spread_read_or_default(
        &mut self,
        node: Node,
        collected: ExprId,
        position: usize,
        slot: Type,
        param: &Param,
    ) -> Step<ExprId> {
        let Some(array) = self.library.prelude_type("Array") else {
            return Err(self.refuse_kind(node));
        };
        let name = Ident {
            name: "length".into(),
            span: self.span(node)?,
        };
        let Some(length) = self.interface_property_of(collected, array, name) else {
            return Err(self.refuse_kind(node));
        };
        let (cond, then_, else_) = self.below(node, 1, |lowerer| {
            let (lhs, rhs) = lowerer.below(node, 1, |lowerer| {
                let at = lowerer.position_number(node, position)?;
                Ok((at, lowerer.push_spliced(node, length, Type::Number)?))
            })?;
            let test = TypedExprKind::Binary {
                op: BinOp::Lt,
                lhs,
                rhs,
            };
            let cond = lowerer.push_spliced(node, test, Type::Boolean)?;
            let read = lowerer.spread_read(node, collected, position, slot.clone())?;
            let (kind, ty) =
                lowerer.default_argument(node, param, false, GenericDefaults::Refused)?;
            Ok((cond, read, lowerer.push_spliced(node, kind, ty)?))
        })?;
        self.push_spliced(node, TypedExprKind::Ternary { cond, then_, else_ }, slot)
    }

    /// Whether `argument` is written as a spread.
    pub(super) fn is_spread(&self, argument: &Argument) -> bool {
        argument
            .written()
            .is_some_and(|written| written.kind(self.ast) == SyntaxKind::SpreadElement)
    }

    /// The elements of the array `collected` of the call `node`'s
    /// arguments from the position `fixed` on, as the rest parameter's
    /// value of the type `ty` (`collected.slice(fixed, Infinity)`, the
    /// prelude's `Array` method, upstream's form), a level below the
    /// call, its arguments two.
    fn spread_tail(
        &mut self,
        node: Node,
        collected: ExprId,
        fixed: usize,
        ty: Type,
    ) -> Step<ExprId> {
        let Some(array) = self.library.prelude_type("Array") else {
            return Err(self.refuse_kind(node));
        };
        let iface = array.mangled_name.clone();
        let span = self.span(node)?;
        self.enter(node)?;
        let bounds = self.position_number(node, fixed).and_then(|start| {
            let end =
                self.push_spliced(node, TypedExprKind::Number(f64::INFINITY), Type::Number)?;
            Ok(vec![start, end])
        });
        self.leave();
        let args = bounds?;
        self.externals
            .methods
            .entry((iface.clone(), MethodKey::Named("slice".into())))
            .or_default()
            .insert(Arity {
                params: 2,
                packs_rest: false,
                type_arguments: 0,
                predicate: false,
                defaults_to_array: false,
            });
        self.push_spliced(
            node,
            TypedExprKind::MethodCall {
                private_name: None,
                receiver: collected,
                iface,
                member: Member::Named(Ident {
                    name: "slice".into(),
                    span,
                }),
                args,
                type_predicate: None,
            },
            ty,
        )
    }

    /// The number `position`, a level below the current one.
    fn position_number(&mut self, node: Node, position: usize) -> Step<ExprId> {
        // A defence: a call has fewer arguments than a `u32` counts.
        let Ok(position) = u32::try_from(position) else {
            return Err(self.refuse_kind(node));
        };
        self.push_spliced(
            node,
            TypedExprKind::Number(f64::from(position)),
            Type::Number,
        )
    }
}
