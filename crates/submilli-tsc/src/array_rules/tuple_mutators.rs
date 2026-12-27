//! The rule of row `tuple-mutators` (O-123, D-176; STC0092): a call that
//! changes the length of a tuple, whose type TypeScript keeps: `const p:
//! [number, string] = [1, "a"]; p.pop();` checks, and a later `p[1]` is a
//! `string` where the tuple holds none.
//!
//! The call is of `push`, `pop`, `shift`, `unshift` or `splice` of the
//! prelude's `Array` (`super::methods`; a readonly tuple has none, the
//! pin's TS2339), and its receiver may be a tuple: by its type, a union's
//! or an intersection's member, a type parameter's bound, or an interface
//! that extends one. A tuple of a rest element (feature `tuple-rest`) has
//! no fixed length and is none of the row's (`tuple-rest-mutators`,
//! `Proposed`).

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

use rustc_hash::FxHashSet;
use submilli_front_end::Span;

use super::methods::MethodCall;
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, ElementFlags, Node, ObjectFlags, TypeFlags, TypeId};
use crate::quoting::{quoted_source, shortened};
use crate::type_parts::recorded_type;

/// The rule's help, the repair.
const REPAIR: &str = "write an element by its index, build a new tuple of the elements, or type the value as an array";

/// The STC0092 error of the call `call`, at `span`, where its receiver may
/// be a tuple whose type it breaks.
pub(super) fn error(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    call: &MethodCall,
    span: Span,
) -> Option<Diagnostic> {
    let receiver = recorded_type(checker, call.receiver)?;
    let tuple = fixed_tuple(checker, receiver)?;
    let name = call.method.name();
    let text = quoted_source(ast, root, call.receiver);
    let ty = shortened(&checker.type_to_string(tuple));
    Some(
        Diagnostic::stc(
            Stc::TupleMutators,
            span,
            format!(
                "`{name}` changes the length of the tuple `{text}`, whose type `{ty}` says which element is at each index"
            ),
        )
        .with_note(REPAIR),
    )
}

/// The first mutable tuple type of a fixed length that a value of `ty` may
/// be: over a union's and an intersection's members, a type variable's base
/// constraint and an interface's bases (of a generic one, as it declares
/// them), each visited once.
fn fixed_tuple(checker: &mut Checker<'_>, ty: TypeId) -> Option<TypeId> {
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut pending = vec![ty];
    while let Some(at) = pending.pop() {
        if !seen.insert(at) {
            continue;
        }
        if checker.is_tuple_type(at) {
            if checker.is_mutable_tuple_type(at) && is_fixed(checker, at) {
                return Some(at);
            }
            continue;
        }
        let flags = checker.ty(at).flags;
        if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            pending.extend(checker.ty(at).types().iter().rev());
        } else if flags.intersects(TypeFlags::INSTANTIABLE) {
            checker.begin_query();
            let constraint = checker.get_base_constraint_of_type_exported(at);
            if !constraint.is_nil() {
                pending.push(constraint);
            }
        } else if let Some(declared) = declared_interface(checker, at) {
            checker.begin_query();
            pending.extend(checker.get_base_types(declared));
        }
    }
    None
}

/// Whether the tuple type `tuple` has no rest element.
fn is_fixed(checker: &Checker<'_>, tuple: TypeId) -> bool {
    crate::pattern_rules::tuple_element_flags(checker, tuple).is_some_and(|flags| {
        flags
            .iter()
            .all(|flags| !flags.intersects(ElementFlags::VARIABLE))
    })
}

/// The interface or class that `t` is, or is an instance of.
fn declared_interface(checker: &Checker<'_>, t: TypeId) -> Option<TypeId> {
    let ty = checker.ty(t);
    let declared = if ty.object_flags.intersects(ObjectFlags::REFERENCE) {
        ty.target()
    } else {
        t
    };
    (!declared.is_nil()
        && checker
            .ty(declared)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE))
    .then_some(declared)
}
