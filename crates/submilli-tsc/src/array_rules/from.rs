//! The rule of row `array-from-array-like` (O-124, D-1088; STC0128): a call
//! of `Array.from` of an array-like whose elements may be missing, at an
//! element type that has no `undefined`: `const xs: number[] =
//! Array.from({ length: 2 })` holds `undefined` twice.
//!
//! The prelude declares the source as `Iterable<T> | Iterator<T> | readonly
//! T[] | { readonly length: number }`, not as TypeScript's `ArrayLike<T>`:
//! an array-like gives `T` nothing to be inferred from, so what `T` is comes
//! from a slot, a written type argument or the callback's parameter, and
//! nothing relates it to the source. The run gives `undefined` for each
//! element. The error stands where
//!
//! - the source, or a member of its union, may be an array-like: it is
//!   assignable to the parameter by its `{ length }` alone;
//! - an element of `undefined` is seen at a type without it: at the
//!   callback's first parameter, or in the result where there may be no
//!   callback.
//!
//! `Array.from({ length: n }, (_, i) => …)`, whose first parameter is an
//! `unknown`, is the form to write and is accepted.
//!
//! A member of a union of sources that `T` was not inferred from, the
//! `number[]` of `string[] | number[]`, passes by its `length` as well, and
//! its elements are the ones seen at another type.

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

use submilli_front_end::Span;

use super::methods::{MethodCall, iterated_type};
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::pattern_rules::tuple_element_flags;
use crate::prelude::{
    Checker, ElementFlags, InferenceContextId, Node, ObjectFlags, SignatureId, SignatureKind,
    SyntaxKind, TypeData, TypeFlags, TypeId,
};
use crate::quoting::shortened;
use crate::type_parts::{recorded_type, union_members};

/// The repair of a source of no elements.
const REPAIR: &str = "build each element from its index, with no type on the callback's first parameter (`Array.from({ length: n }, (_, i) => …)`), or give the elements a type that holds `undefined`";

/// The repair of a union of sources of other elements.
const UNION_REPAIR: &str = "write an element type that holds the elements of every member of the source's union (`Array.from<string | number>(…)` for `string[] | number[]`)";

/// The repair of a source of other elements, that is no union, where the
/// call writes the element type, or its callback's parameter does.
const ARGUMENT_REPAIR: &str = "write the type of the source's elements as the type argument";
const PARAMETER_REPAIR: &str = "declare the callback's first parameter with the type of the source's elements, or leave its type out";

/// The STC0128 error of the call `call` of `Array.from`, at `span`.
pub(super) fn error(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: &MethodCall,
    span: Span,
) -> Option<Diagnostic> {
    let signature = checker.typed_facts().expression(call.call)?.signature?;
    checker.begin_query();
    let (sources, mappers) = arguments(checker, ast, call)?;
    let of_union = sources.len() > 1
        || sources
            .iter()
            .any(|&source| union_members(checker, source).len() > 1);
    let misread = misread(checker, signature, sources, &mappers)?;
    let ty = shortened(&checker.type_to_string(misread.seen_at));
    let (message, repair) = match misread.given {
        Some(given) => {
            let part = shortened(&checker.type_to_string(misread.source));
            let given = shortened(&checker.type_to_string(given));
            if of_union {
                (
                    format!(
                        "`Array.from` gives the elements of `{part}`, a member of the source's union, as `{given}`, and the element type `{ty}` does not hold them"
                    ),
                    UNION_REPAIR.to_string(),
                )
            } else {
                let repair = if call.call.type_arguments(ast).is_empty() {
                    format!("{PARAMETER_REPAIR}: `{given}`")
                } else {
                    format!("{ARGUMENT_REPAIR}: `Array.from<{given}>(…)`")
                };
                (
                    format!(
                        "`Array.from` gives the elements of `{part}` as `{given}`, and the element type `{ty}` does not hold them"
                    ),
                    repair,
                )
            }
        }
        None => (
            format!(
                "`Array.from` gives `undefined` for each element of a value that has only a `length`, and the element type `{ty}` does not hold `undefined`"
            ),
            REPAIR.to_string(),
        ),
    };
    Some(Diagnostic::stc(Stc::ArrayFromArrayLike, span, message).with_note(repair))
}

/// Whether `signature` is one of the prelude's `Array.from`, or an instance
/// of one.
pub(crate) fn is_array_from(checker: &mut Checker<'_>, ast: &Ast, signature: SignatureId) -> bool {
    let declaration = checker.sig(signature).declaration;
    if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::MethodSignature {
        return false;
    }
    let (name, owner) = (declaration.name(ast), declaration.parent(ast));
    name.kind(ast) == SyntaxKind::Identifier
        && name.text(ast) == "from"
        && owner.kind(ast) == SyntaxKind::InterfaceDeclaration
        && owner.name(ast).text(ast) == "ArrayConstructor"
        && checker.is_prelude_declaration(declaration)
}

/// Whether the value of `Array.from`, received at a function type of the
/// signature `target` as its overload `instance`, gives a caller that
/// passes `target`'s parameters what [`error`] rejects of a call.
pub(crate) fn is_misread_at(
    checker: &mut Checker<'_>,
    instance: SignatureId,
    target: SignatureId,
) -> bool {
    let passed = checker.get_parameter_count(target);
    // (A target of no parameter: `Array.from` is not assignable to it.)
    if passed == 0 {
        return false;
    }
    let source = checker.get_type_at_position_exported(target, 0);
    let mapper = (passed > 1).then(|| checker.get_type_at_position_exported(target, 1));
    let mappers: Vec<TypeId> = mapper.into_iter().collect();
    misread(checker, instance, vec![source], &mappers).is_some()
}

/// A source whose elements are seen at a type that does not hold them.
struct Misread {
    /// The source, or the member of its union.
    source: TypeId,
    /// The type of its elements; `None` where it has none, but a `length`.
    given: Option<TypeId>,
    /// The type they are seen at.
    seen_at: TypeId,
}

/// The first of `sources`, given to `Array.from` as `signature` with one of
/// the callbacks `mappers`, whose elements are seen at a type that does not
/// hold them.
fn misread(
    checker: &mut Checker<'_>,
    signature: SignatureId,
    sources: Vec<TypeId>,
    mappers: &[TypeId],
) -> Option<Misread> {
    let mut by_length = Vec::new();
    for source in sources {
        by_length.extend(passed_by_length(checker, signature, source));
    }
    if by_length.is_empty() {
        return None;
    }
    let types = seen_at(checker, signature, mappers);
    let undefined = checker.undefined_type;
    by_length.into_iter().find_map(|source| {
        let given = iterated_type(checker, source);
        let element = given.unwrap_or(undefined);
        let seen_at = types
            .iter()
            .copied()
            .find(|&ty| !checker.is_type_assignable_to_exported(element, ty))?;
        Some(Misread {
            source,
            given,
            seen_at,
        })
    })
}

/// The types the call's source may have, and its callback: the arguments',
/// and those of a spread tuple at their places; `undefined` for a callback a
/// tuple may leave out, none for a call without one. `None` where the
/// places are not known (a spread of no fixed length, the pin's TS2556).
fn arguments(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: &MethodCall,
) -> Option<(Vec<TypeId>, Vec<TypeId>)> {
    let mut sources: Vec<TypeId> = Vec::new();
    let mut mappers: Vec<TypeId> = Vec::new();
    // Whether a tuple may end before the callback, which an argument after
    // it then gives.
    let mut may_end = false;
    for argument in call.call.arguments(ast) {
        if argument.kind(ast) != SyntaxKind::SpreadElement {
            let ty = recorded_type(checker, argument)?;
            if sources.is_empty() {
                sources.push(ty);
            } else {
                mappers.push(ty);
                may_end = false;
                break;
            }
            continue;
        }
        let spread = recorded_type(checker, argument.expression(ast))?;
        let tuples = union_members(checker, spread);
        // (A tuple of no element gives no argument, I-1108.)
        if !tuples.is_empty() && tuples.iter().all(|&tuple| is_empty_tuple(checker, tuple)) {
            continue;
        }
        let holds_source = sources.is_empty();
        may_end = false;
        for tuple in tuples {
            let flags = tuple_element_flags(checker, tuple)?;
            if flags
                .iter()
                .any(|flags| flags.intersects(ElementFlags::VARIABLE))
            {
                return None;
            }
            let mut elements = checker.get_element_types(tuple).to_vec().into_iter();
            if holds_source {
                sources.push(elements.next()?);
            }
            may_end |= flags
                .iter()
                .any(|flags| flags.intersects(ElementFlags::OPTIONAL));
            match elements.next() {
                Some(mapper) => mappers.push(mapper),
                None => may_end = true,
            }
        }
        if !holds_source {
            break;
        }
    }
    if may_end {
        mappers.push(checker.undefined_type);
    }
    Some((sources, mappers))
}

/// Whether `ty` is the tuple of no element, which the checker holds as the
/// tuple's own target, no reference to one.
fn is_empty_tuple(checker: &Checker<'_>, ty: TypeId) -> bool {
    matches!(&checker.ty(ty).data, TypeData::Tuple(tuple) if tuple.element_infos.is_empty())
        || tuple_element_flags(checker, ty).is_some_and(|flags| flags.is_empty())
}

/// The members of the union `source` (or it alone) that are a source of
/// `signature` by their `length` alone.
fn passed_by_length(
    checker: &mut Checker<'_>,
    signature: SignatureId,
    source: TypeId,
) -> Vec<TypeId> {
    let parameter = checker.get_type_at_position_exported(signature, 0);
    // The parameter's array-like is its one member with no declaration of
    // a name: the rest are references to `Iterable`, `Iterator` and
    // `ReadonlyArray`.
    let listed: Vec<TypeId> = union_members(checker, parameter)
        .into_iter()
        .filter(|&member| {
            !checker
                .ty(member)
                .object_flags
                .intersects(ObjectFlags::ANONYMOUS)
        })
        .collect();
    union_members(checker, source)
        .into_iter()
        .filter(|&part| {
            !listed
                .iter()
                .any(|&member| checker.is_type_assignable_to_exported(part, member))
        })
        .collect()
}

/// The types an element is seen at: the first parameter's of each callback
/// type of `mappers`, and, where there may be no callback, the element type
/// `signature` was resolved with.
fn seen_at(checker: &mut Checker<'_>, signature: SignatureId, mappers: &[TypeId]) -> Vec<TypeId> {
    let element = checker
        .resolved_type_arguments(signature)
        .and_then(|arguments| arguments.first().copied());
    let mut seen_at: Vec<TypeId> = Vec::new();
    let mut unmapped = mappers.is_empty();
    let mut parts: Vec<TypeId> = Vec::new();
    for &mapper in mappers {
        parts.extend(union_members(checker, mapper));
    }
    for part in parts {
        if checker.ty(part).flags.intersects(TypeFlags::UNDEFINED) {
            unmapped = true;
        }
        let callbacks = checker.get_signatures_of_type(part, SignatureKind::CALL);
        for &callback in callbacks.iter() {
            let callback = in_call(checker, signature, callback);
            seen_at.push(checker.get_type_at_position_exported(callback, 0));
        }
    }
    if unmapped {
        seen_at.extend(element);
    }
    seen_at
}

/// The callback `callback` as the call of `signature` instantiates it: a
/// generic one in the context of the callback parameter's signature, as the
/// checker's relation of the two does (`compareSignaturesRelated`), so that
/// the `T` of `<T>(x: T, i: number) => number` is the call's element type.
fn in_call(
    checker: &mut Checker<'_>,
    signature: SignatureId,
    callback: SignatureId,
) -> SignatureId {
    if checker.sig(callback).type_parameters.is_empty() {
        return callback;
    }
    let parameter = checker.get_type_at_position_exported(signature, 1);
    let context = union_members(checker, parameter)
        .into_iter()
        .find_map(|member| {
            let signatures = checker.get_signatures_of_type(member, SignatureKind::CALL);
            signatures.iter().next().copied()
        });
    // (A defence: the prelude declares the parameter as a function.)
    let Some(context) = context else {
        return callback;
    };
    let compare = checker.compare_types_assignable.clone();
    checker.instantiate_signature_in_context_of(
        callback,
        context,
        InferenceContextId::NIL,
        Some(compare),
    )
}
