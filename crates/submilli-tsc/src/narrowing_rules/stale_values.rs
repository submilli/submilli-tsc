//! Row `stable-predicate-reference` (O-37) as amended (D-1976): a read that
//! a predicate's or an assertion's call narrowed is checked again at the run
//! (row `path-narrowing-across-calls`), so it is narrowed as TypeScript
//! narrows it, but where the call may have stored a value that the check
//! does not tell from one of the narrowed type. Here: whether the types
//! allow such a value.
//!
//! The check goes by how the back end holds a value, and two kinds pass it
//! or a use past it (D-1998, measured over each pair of kinds of type, as
//! the value itself and as a member, an element, an argument or a result of
//! it):
//!
//! - an instance of another class of the same layout (row
//!   `stale-class-read`), or any where the narrowed type has no value of its
//!   own (`undefined`, `never`), as the class is then the use's (`o.v ?? new
//!   C()`);
//! - a function where the narrowed type has a string, a number, a bigint or
//!   a boolean (row `stale-library-values`), or where it has no value of its
//!   own.
//!
//! Another value where the narrowed type is a literal's is told, but the
//! lowering takes a member by the type of a key, not its value (I-3746): the
//! answer says so ([`Told::ButLiterals`]), and [`super::stale_keys`] refuses
//! such a key.
//!
//! So the two types are compared place by place: the value, and each
//! property, element, type argument, parameter and result that both have. A
//! member that the other type does not declare is taken as not there, as
//! TypeScript takes it; a value of no told type (`unknown`) may be either
//! kind, and hold either.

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

use super::parts;
use super::stale_keys::LITERAL;
use crate::prelude::{
    Checker, ObjectFlags, SignatureId, SignatureKind, SymbolFlags, SymbolId, TypeFlags, TypeId,
};

/// The places one comparison looks at, at most: past them the value is not
/// told, and the read is refused.
const PLACES: usize = 1024;

/// The types whose values have methods of their own, which the back end runs
/// on a function's text.
const WITH_METHODS: TypeFlags = TypeFlags::STRING_LIKE
    .union(TypeFlags::NUMBER_LIKE)
    .union(TypeFlags::BIG_INT_LIKE)
    .union(TypeFlags::BOOLEAN_LIKE);

/// The types of a place found to be empty.
const EMPTY: TypeFlags = TypeFlags::NULLABLE
    .union(TypeFlags::VOID)
    .union(TypeFlags::NEVER);

/// The types of the values that are neither an object nor a function.
const PRIMITIVE: TypeFlags = WITH_METHODS.union(TypeFlags::ES_SYMBOL_LIKE).union(EMPTY);

/// What the check at a read takes for a value of the narrowed type: the
/// value itself, or one within it.
#[derive(Clone, Copy)]
pub(super) struct Untold {
    kind: Kind,
    is_within: bool,
}

#[derive(Clone, Copy)]
enum Kind {
    Instance,
    Function,
    /// Of a type parameter's or an overloaded function's type, or past
    /// [`PLACES`]: it is not decided.
    Other,
}

impl Untold {
    pub(super) fn text(self) -> &'static str {
        match (self.kind, self.is_within) {
            (Kind::Instance, false) => "an instance of another class",
            (Kind::Instance, true) => "a value that holds an instance of another class",
            (Kind::Function, false) => "a function",
            (Kind::Function, true) => "a value that holds a function",
            (Kind::Other, _) => "a value of another type",
        }
    }
}

/// Whether the check at a read tells each value that is none of the narrowed
/// type.
#[derive(Clone, Copy)]
pub(super) enum Told {
    All,
    /// Each, and where the type of the value read, or of one within it, is a
    /// literal's, there may be another value, or none.
    ButLiterals,
    Not(Untold),
}

/// The answers of a program, by the narrowed type and the one before it.
#[derive(Default)]
pub(super) struct StaleValues(FxHashMap<(TypeId, TypeId), Told>);

impl StaleValues {
    /// Whether the check tells a value of the type `held` from one of the
    /// type `narrowed`.
    pub(super) fn told(
        &mut self,
        checker: &mut Checker<'_>,
        narrowed: TypeId,
        held: TypeId,
    ) -> Told {
        if let Some(&known) = self.0.get(&(narrowed, held)) {
            return known;
        }
        let told = Places::default().search(checker, narrowed, held);
        self.0.insert((narrowed, held), told);
        told
    }
}

/// The pairs of types of one place: the type it is read at, and the type of
/// what it may hold; and whether it is within the value read.
#[derive(Default)]
struct Places {
    pending: Vec<(TypeId, TypeId, bool)>,
    seen: FxHashSet<(TypeId, TypeId)>,
    reached: usize,
    /// Whether a place of a literal's type may hold another value.
    has_literals: bool,
    /// The types looked into for one.
    scanned: FxHashSet<TypeId>,
}

impl Places {
    fn search(mut self, checker: &mut Checker<'_>, narrowed: TypeId, held: TypeId) -> Told {
        // (The limit on instantiations is a question's, not the program's.)
        checker.begin_query();
        self.pending.push((narrowed, held, false));
        while let Some((read, held, is_within)) = self.pending.pop() {
            // (Any value is an `any`'s: it is as good as an `unknown`.)
            let held = if checker.ty(held).flags.intersects(TypeFlags::ANY) {
                checker.unknown_type
            } else {
                held
            };
            if !self.seen.insert((read, held)) || checker.is_type_assignable_in_profile(held, read)
            {
                continue;
            }
            let kind = self.compare(checker, (read, held), is_within);
            let past = (self.reached > PLACES).then_some(Kind::Other);
            if let Some(kind) = kind.or(past) {
                return Told::Not(Untold { kind, is_within });
            }
        }
        if self.has_literals {
            Told::ButLiterals
        } else {
            Told::All
        }
    }

    /// Notes whether `read`, a place that may hold the value `held` of
    /// another type, no union, has a literal's type, itself or anywhere
    /// within: the other value may have another there, or none. (A read on
    /// from a value that is missing throws.)
    fn note_literals(&mut self, checker: &mut Checker<'_>, read: TypeId, held: TypeId) {
        if self.has_literals {
            return;
        }
        let is_missing = checker.ty(held).flags.intersects(EMPTY);
        let mut pending = vec![read];
        while let Some(ty) = pending.pop() {
            let flags = checker.ty(ty).flags;
            if flags.intersects(LITERAL) {
                self.has_literals = true;
                return;
            }
            if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(parts(checker, ty));
                continue;
            }
            if is_missing || is_primitive(checker, ty) || !self.scanned.insert(ty) {
                continue;
            }
            if self.scanned.len() > PLACES {
                self.has_literals = true;
                return;
            }
            if flags.intersects(TypeFlags::INSTANTIABLE) {
                let bound = checker.get_base_constraint_or_type(ty);
                // (Of no bound, its caller's type may be a literal's.)
                if bound == ty || checker.ty(bound).flags.intersects(TypeFlags::UNKNOWN) {
                    self.has_literals = true;
                    return;
                }
                pending.push(bound);
                continue;
            }
            pending.extend(within(checker, ty));
        }
    }

    /// Adds a place; none for a `held` that is a primitive, which is always
    /// told.
    fn push(&mut self, checker: &mut Checker<'_>, read: TypeId, held: TypeId, is_within: bool) {
        if is_primitive(checker, held) {
            if !self.has_literals && !checker.is_type_assignable_in_profile(held, read) {
                self.note_literals(checker, read, held);
            }
            return;
        }
        self.reached = self.reached.saturating_add(1);
        if self.reached <= PLACES {
            self.pending.push((read, held, is_within));
        }
    }

    /// A place within a value, which a write through the one type gives a
    /// value that is read through the other.
    fn push_part(&mut self, checker: &mut Checker<'_>, one: TypeId, other: TypeId) {
        self.push(checker, one, other, true);
        self.push(checker, other, one, true);
    }

    /// What of the type `held`, which does not relate to `read`, is taken for
    /// a `read`; adds the places within both.
    fn compare(
        &mut self,
        checker: &mut Checker<'_>,
        (read, held): (TypeId, TypeId),
        is_within: bool,
    ) -> Option<Kind> {
        if checker.ty(held).flags.intersects(TypeFlags::UNION) {
            for part in parts(checker, held) {
                self.push(checker, read, part, is_within);
            }
            return None;
        }
        self.note_literals(checker, read, held);
        if is_primitive(checker, held) {
            return None;
        }
        if checker
            .ty(read)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            // (A type that is empty in part has values of its own.)
            let parts = parts(checker, read);
            let has_values = parts
                .iter()
                .any(|&part| !checker.ty(part).flags.intersects(EMPTY));
            for part in parts {
                if !has_values || !checker.ty(part).flags.intersects(EMPTY) {
                    self.push(checker, part, held, is_within);
                }
            }
            return None;
        }
        if checker.ty(held).flags.intersects(TypeFlags::INSTANTIABLE) {
            let bound = checker.get_base_constraint_or_type(held);
            let bound = if bound == held {
                checker.unknown_type
            } else {
                bound
            };
            self.push(checker, read, bound, is_within);
            return None;
        }
        if checker.ty(read).flags.intersects(TypeFlags::INSTANTIABLE) {
            return Some(Kind::Other);
        }
        let is_open = is_open(checker, held);
        if checker.ty(read).flags.intersects(EMPTY) {
            return self.find_untold(checker, read, held, is_open);
        }
        if checker.ty(read).flags.intersects(WITH_METHODS) {
            return (is_open || is_callable(checker, held)).then_some(Kind::Function);
        }
        if is_primitive(checker, read) {
            return None;
        }
        if is_told_by_kind(checker, read) {
            if is_open || is_told_by_kind(checker, held) {
                self.compare_arguments(checker, read, held, is_open);
            } else {
                // (A class that extends one, or is iterated as one.)
                self.compare_members(checker, read, held, false);
            }
            return None;
        }
        if checker.is_class_instance(read) {
            return self.compare_instances(checker, read, held, is_open);
        }
        self.compare_signatures(checker, read, held, is_open)
            .or_else(|| {
                self.compare_members(checker, read, held, is_open);
                None
            })
    }

    /// A function or an object that may be a class's instance in `held`,
    /// where a place found to be empty is read: its type arguments and its
    /// values by a key are places of the empty type `read`.
    fn find_untold(
        &mut self,
        checker: &mut Checker<'_>,
        read: TypeId,
        held: TypeId,
        is_open: bool,
    ) -> Option<Kind> {
        if is_open || is_callable(checker, held) {
            return Some(Kind::Function);
        }
        let mut within = Vec::new();
        if is_told_by_kind(checker, held) {
            within = arguments_of(checker, held);
        } else {
            for info in checker.get_index_infos_of_type_exported(held) {
                within.push(checker.index_info(info).value_type);
            }
            // (An instance relates to no index signature.)
            if within.is_empty() {
                return Some(Kind::Instance);
            }
            for property in checker.get_properties_of_type_exported(held) {
                within.push(checker.get_type_of_symbol(property));
            }
        }
        for of_held in within {
            self.push(checker, read, of_held, true);
        }
        None
    }

    /// The type arguments of `read`, an array's, a tuple's or a built-in's,
    /// beside those of `held`, one of them too: each by its position where
    /// the two are of one generic type, and each beside each where they are
    /// not (`Map` and `ReadonlyMap`, `Set` and an array that is iterated).
    fn compare_arguments(
        &mut self,
        checker: &mut Checker<'_>,
        read: TypeId,
        held: TypeId,
        is_open: bool,
    ) {
        let read_arguments = arguments_of(checker, read);
        if is_open {
            let unknown = checker.unknown_type;
            for argument in read_arguments {
                self.push_part(checker, argument, unknown);
            }
            return;
        }
        let held_arguments = arguments_of(checker, held);
        let is_of_arrays =
            checker.is_array_or_tuple_type(read) || checker.is_array_or_tuple_type(held);
        let by_position = !is_of_arrays && checker.ty(read).symbol == checker.ty(held).symbol
            || [(read, read_arguments.len()), (held, held_arguments.len())]
                .into_iter()
                .all(|(ty, count)| {
                    checker.is_tuple_type(ty)
                        && usize::try_from(checker.target_tuple_type(ty).fixed_length)
                            .is_ok_and(|fixed| fixed == count)
                });
        if by_position {
            for (one, other) in read_arguments.into_iter().zip(held_arguments) {
                self.push_part(checker, one, other);
            }
            return;
        }
        // (Each type once: a tuple may have many elements of one.)
        let [read_arguments, held_arguments] = [read_arguments, held_arguments].map(|mut types| {
            let mut seen = FxHashSet::default();
            types.retain(|&ty| seen.insert(ty));
            types
        });
        for one in read_arguments {
            for &other in &held_arguments {
                self.push_part(checker, one, other);
                if self.reached > PLACES {
                    return;
                }
            }
        }
    }

    /// `held` beside the class instance's type `read`.
    fn compare_instances(
        &mut self,
        checker: &mut Checker<'_>,
        read: TypeId,
        held: TypeId,
        is_open: bool,
    ) -> Option<Kind> {
        if is_open {
            return Some(Kind::Instance);
        }
        if is_told_by_kind(checker, held) || is_callable(checker, held) {
            return None;
        }
        let arguments = arguments_of(checker, read);
        if checker.ty(read).symbol == checker.ty(held).symbol && !arguments.is_empty() {
            let others = arguments_of(checker, held);
            for (one, other) in arguments.into_iter().zip(others) {
                self.push_part(checker, one, other);
            }
            return None;
        }
        // (An object's type does not say its class.)
        Some(Kind::Instance)
    }

    /// The parameters and the results of two functions' types. A call of what
    /// is no function throws.
    fn compare_signatures(
        &mut self,
        checker: &mut Checker<'_>,
        read: TypeId,
        held: TypeId,
        is_open: bool,
    ) -> Option<Kind> {
        for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
            let of_read = checker.get_signatures_of_type_exported(read, kind);
            if of_read.is_empty() {
                continue;
            }
            if is_open {
                return Some(Kind::Other);
            }
            let of_held = checker.get_signatures_of_type_exported(held, kind);
            match (of_read.as_slice(), of_held.as_slice()) {
                (_, []) => {}
                (&[one], &[other]) if is_plain(checker, one) && is_plain(checker, other) => {
                    self.compare_calls(checker, one, other);
                }
                _ => return Some(Kind::Other),
            }
        }
        None
    }

    fn compare_calls(&mut self, checker: &mut Checker<'_>, one: SignatureId, other: SignatureId) {
        let results = [one, other].map(|of| checker.get_return_type_of_signature(of));
        let [first, second] = results;
        self.push_part(checker, first, second);
        let count = [one, other]
            .map(|of| checker.sig(of).parameters.len())
            .into_iter()
            .min()
            .unwrap_or(0);
        for (position, _) in (0i32..).zip(0..count) {
            let [first, second] = [one, other].map(|of| checker.get_type_at_position(of, position));
            self.push_part(checker, first, second);
        }
    }

    /// The members of the object type `read` beside those of `held`.
    fn compare_members(
        &mut self,
        checker: &mut Checker<'_>,
        read: TypeId,
        held: TypeId,
        is_open: bool,
    ) {
        let unknown = checker.unknown_type;
        let held_values: Vec<TypeId> = checker
            .get_index_infos_of_type_exported(held)
            .into_iter()
            .map(|info| checker.index_info(info).value_type)
            .collect();
        for property in checker.get_properties_of_type_exported(read) {
            if self.reached > PLACES {
                return;
            }
            let of_read = checker.get_type_of_symbol(property);
            if is_open {
                self.push_part(checker, of_read, unknown);
                continue;
            }
            let name = checker.sym(property).name;
            let of_held = checker.get_type_of_property_of_type(held, &name);
            if of_held.is_some() {
                self.push_part(checker, of_read, of_held);
            } else {
                for &value in &held_values {
                    self.push_part(checker, of_read, value);
                }
            }
        }
        for info in checker.get_index_infos_of_type_exported(read) {
            let of_read = checker.index_info(info).value_type;
            if is_open {
                self.push_part(checker, of_read, unknown);
                continue;
            }
            for &value in &held_values {
                self.push_part(checker, of_read, value);
            }
            // (A method read by a key is told.)
            if is_told_by_kind(checker, held) {
                continue;
            }
            for property in checker.get_properties_of_type_exported(held) {
                if self.reached > PLACES {
                    return;
                }
                if !is_method(checker, property) {
                    let of_held = checker.get_type_of_symbol(property);
                    self.push_part(checker, of_read, of_held);
                }
            }
        }
    }
}

/// The types of what a value of the type `ty`, no union, gives: its members,
/// its elements, and the results and the parameters of its calls.
fn within(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    if is_told_by_kind(checker, ty) {
        return arguments_of(checker, ty);
    }
    let mut types = Vec::new();
    for property in checker.get_properties_of_type_exported(ty) {
        types.push(checker.get_type_of_symbol(property));
    }
    for info in checker.get_index_infos_of_type_exported(ty) {
        types.push(checker.index_info(info).value_type);
    }
    for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
        for signature in checker.get_signatures_of_type_exported(ty, kind) {
            types.push(checker.get_return_type_of_signature(signature));
            for parameter in checker.sig(signature).parameters.clone() {
                types.push(checker.get_type_of_symbol(parameter));
            }
        }
    }
    types
}

/// The type arguments of `ty`: none where it is no reference to a generic
/// type (`RegExp`), and the first alone of an `Iterable`, as the others are
/// no values of it.
fn arguments_of(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    if checker
        .ty(ty)
        .object_flags
        .intersects(ObjectFlags::REFERENCE)
    {
        let mut arguments = checker.get_type_arguments_exported(ty);
        let symbol = checker.ty(ty).symbol;
        if !symbol.is_nil()
            && checker.symbol_to_string(symbol) == "Iterable"
            && checker.is_built_in_value(ty)
        {
            arguments.truncate(1);
        }
        arguments
    } else {
        Vec::new()
    }
}

/// Whether the signature `signature` has no type parameter and no rest
/// parameter.
fn is_plain(checker: &Checker<'_>, signature: SignatureId) -> bool {
    let signature = checker.sig(signature);
    signature.type_parameters.is_empty() && !signature.has_rest_parameter()
}

pub(super) fn is_method(checker: &Checker<'_>, property: SymbolId) -> bool {
    checker
        .sym(property)
        .flags
        .intersects(SymbolFlags::METHOD | SymbolFlags::ACCESSOR)
}

/// Whether each value of `ty`, no union, is a primitive: one of a brand too
/// (`string & { … }`).
fn is_primitive(checker: &Checker<'_>, ty: TypeId) -> bool {
    checker.ty(ty).flags.intersects(PRIMITIVE)
        || checker.ty(ty).flags.intersects(TypeFlags::INTERSECTION)
            && parts(checker, ty)
                .into_iter()
                .any(|part| checker.ty(part).flags.intersects(PRIMITIVE))
}

/// Whether `ty` has a call or a construct signature.
pub(super) fn is_callable(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    [SignatureKind::CALL, SignatureKind::CONSTRUCT]
        .into_iter()
        .any(|kind| !checker.get_signatures_of_type_exported(ty, kind).is_empty())
}

/// Whether the type `ty` says nothing of what its values are: `unknown`,
/// `object`, `{}`.
fn is_open(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    if checker
        .ty(ty)
        .flags
        .intersects(TypeFlags::UNKNOWN | TypeFlags::NON_PRIMITIVE)
    {
        return true;
    }
    !checker.is_class_instance(ty)
        && !is_callable(checker, ty)
        && checker.get_properties_of_type_exported(ty).is_empty()
        && checker.get_index_infos_of_type_exported(ty).is_empty()
}

/// Whether the back end holds the values of `ty` as no other type's: an
/// array's, a tuple's, and those of the prelude's own types (`Map`,
/// `RegExp`) but an `Error`'s, which has the layout of a class of its
/// fields.
fn is_told_by_kind(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    if checker.is_array_or_tuple_type(ty) {
        return true;
    }
    if !checker.is_built_in_value(ty) {
        return false;
    }
    let error = checker.get_global_type("Error", 0, false);
    error.is_nil() || !checker.is_type_assignable_in_profile(ty, error)
}
