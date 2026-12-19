//! The writes of members the layer after the check rejects (PRF-021,
//! D-935): rows `union-member-write` (the operator's O-25, STC0075) and
//! `branded-primitive-object-view`'s writes (O-28, STC0076), rules of the
//! layer (D-231), which only add their errors in `submilli` mode, each with
//! its repair.
//!
//! A write's target is a property or an element access that TypeScript's
//! assignment targets name (`checkReferenceExpression`, through
//! parentheses, `!`, `as`, `<T>` and `satisfies`): an assignment's, a
//! compound or logical assignment's, the operand of `++` and `--`, a
//! destructuring assignment's elements (their defaults aside, `[o.p = 1] =
//! xs` writes `o.p`) and a `for…in` or `for…of` loop's target; and a
//! `delete`'s operand, which removes a member (INT-035, D-310). Its
//! receiver is typed as the check recorded it (narrowed where it reads),
//! out of `null` and `undefined`, at its apparent type or its base
//! constraint (a type parameter's constraint's, a mapped type's over it):
//!
//! - a union (`A | B`, a type parameter of a union constraint): Submilli's
//!   members of a union have no one field layout, and TypeScript checks
//!   the written value against the union of the members' types, so
//!   `u.p = 1` of a `{ p: number } | { p: string }` holds a number where
//!   the second member's `p` is a string (the operator: "reject every
//!   write through a union receiver"). The repair narrows the receiver to
//!   one member first.
//! - a brand (an intersection of a primitive and an object type, `string
//!   & { __brand: "UserId" }`): its values are the primitive's, and the
//!   object type's members are phantom; TypeScript accepts `u.__brand =
//!   …`, which writes a member of a string.
//!
//! What it does not own: a write the pin reports an error at or inside (a
//! member no member declares, a readonly one, a value of the wrong type);
//! a receiver typed `any` (row `any-ban`'s); a write of a variable (no
//! receiver); a brand's relation to an object type (the strict check's
//! hooks of the row, `profile/primitive_views.rs` of the checker); a
//! `delete` the row `delete` rejects besides (STC0008, `delete_rules`),
//! whose two errors name each its row.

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

use std::collections::hash_map::Entry;

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, is_assignment_operator, skip_outer_expressions, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, Node, OuterExpressionKinds, SyntaxKind, TypeFlags, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The repair of a write through a union.
const UNION_REPAIR: &str = "narrow the value to one member of the union first (a test of its `kind`, `instanceof` or `in`: `if (v.kind === \"a\") v.p = …`), then write the member; or declare the value with one object type";

/// The repair of a write through a brand.
const BRAND_REPAIR: &str = "a brand's object members are phantom and hold no value: keep the data in an object of its own (`{ id: UserId; label: string }`) and write that";

/// What a write's receiver is that the rules reject, with the type it is
/// read as: its own, or its base constraint or apparent type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Receiver {
    /// A union (O-25).
    Union(TypeId),
    /// A brand (O-28).
    Brand(TypeId),
}

/// The kinds of expression TypeScript's `checkReferenceExpression` sees a
/// write's target through.
fn reference_kinds() -> OuterExpressionKinds {
    OuterExpressionKinds::OEK_PARENTHESES
        | OuterExpressionKinds::OEK_TYPE_ASSERTIONS
        | OuterExpressionKinds::OEK_NON_NULL_ASSERTIONS
        | OuterExpressionKinds::OEK_SATISFIES
}

/// The STC0075 and STC0076 errors of the caller's sources, in the caller's
/// order and by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    // Each receiver's type decided once, and printed once (its type's
    // text and its repair) however many writes go through it.
    let mut decided: FxHashMap<TypeId, Option<Receiver>> = FxHashMap::default();
    let mut printed: FxHashMap<TypeId, Printed> = FxHashMap::default();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut targets = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            written(ast, node, &mut targets);
        }
        let mut found: Vec<(i32, i32, Node, Receiver, TypeId)> = Vec::new();
        for target in targets {
            let target = skip_outer_expressions(ast, target, reference_kinds());
            if !matches!(
                target.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
                continue;
            }
            let start = get_token_pos_of_node(ast, target, root, false);
            if pin_errors.any_within(files.span(root, start, target.end(ast))?) {
                continue;
            }
            let receiver = skip_parentheses(ast, target.expression(ast));
            let Some(ty) = checker
                .typed_facts()
                .expression(receiver)
                .map(|facts| facts.ty)
            else {
                continue;
            };
            let kind = match decided.get(&ty) {
                Some(&kind) => kind,
                None => {
                    let kind = receiver_kind(checker, ty);
                    decided.insert(ty, kind);
                    kind
                }
            };
            if let Some(kind) = kind {
                found.push((start, target.end(ast), target, kind, ty));
            }
        }
        found.sort_unstable_by_key(|(start, end, ..)| (*start, *end));
        // (A target reached twice, a defence: each is one error.)
        found.dedup_by_key(|(start, end, ..)| (*start, *end));
        for (start, end, target, kind, ty) in found {
            let text = crate::quoting::quoted_source(ast, root, target);
            let Printed { typed, repair } = match printed.entry(ty) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(print_receiver(checker, ty, kind)),
            };
            let (code, message) = match kind {
                Receiver::Union(_) => (
                    Stc::UnionMemberWrite,
                    format!(
                        "'{text}' writes a member of a value of {typed}; a write through a union is excluded from this language profile."
                    ),
                ),
                Receiver::Brand(_) => (
                    Stc::BrandedMemberWrite,
                    format!(
                        "'{text}' writes a member of a value of {typed}, whose values are primitives with no such member; a write through a brand is excluded from this language profile."
                    ),
                ),
            };
            diagnostics.push(
                Diagnostic::stc(code, files.span(root, start, end)?, message)
                    .with_note(repair.clone()),
            );
        }
    }
    Ok(diagnostics)
}

/// A receiver type's texts in its errors.
struct Printed {
    /// The type as written, and the union or brand it is read as where
    /// that is another (a type parameter's constraint).
    typed: String,
    /// The error's repair.
    repair: String,
}

/// The texts of the errors of writes through `ty`, a receiver of `kind`.
fn print_receiver(checker: &mut Checker<'_>, ty: TypeId, kind: Receiver) -> Printed {
    let (Receiver::Union(viewed) | Receiver::Brand(viewed)) = kind;
    let kind_name = match kind {
        Receiver::Union(_) => "union",
        Receiver::Brand(_) => "branded",
    };
    let written = checker.type_to_string_exported(ty);
    let typed = if viewed == ty {
        format!("the {kind_name} type '{written}'")
    } else {
        let viewed = checker.type_to_string_exported(viewed);
        format!("the type '{written}', read as the {kind_name} type '{viewed}'")
    };
    let repair = match kind {
        Receiver::Union(viewed) => match one_member_type(checker, viewed) {
            // No test tells such members apart.
            Some(member) => format!(
                "every member of the union is the type '{}': declare the value with that one type, then write its member",
                checker.type_to_string_exported(member)
            ),
            None => UNION_REPAIR.to_string(),
        },
        Receiver::Brand(_) => BRAND_REPAIR.to_string(),
    };
    Printed { typed, repair }
}

/// What the receiver of the type `ty` is that the rules reject: out of
/// `null` and `undefined`, a union at its base constraint (a type
/// parameter's constraint), at its apparent type (a mapped type over an
/// array's or a tuple's), or at the constraint of a homomorphic mapped
/// type's type variable (`Partial<T>` of a `T extends A | B`), but one of
/// a single primitive's members (`boolean`); a brand at its base
/// constraint (the apparent type views a brand's primitive as its object
/// type, `String`); none of an `any`.
fn receiver_kind(checker: &mut Checker<'_>, ty: TypeId) -> Option<Receiver> {
    if checker.ty(ty).flags.intersects(TypeFlags::ANY) {
        return None;
    }
    let present = checker.get_non_nullable_type(ty);
    let base = checker.get_base_constraint_or_type(present);
    let flags = checker.ty(base).flags;
    let apparent = checker.get_apparent_type(present);
    // Named as written where that is the union or brand itself.
    let named = |viewed: TypeId| if viewed == present { ty } else { viewed };
    if flags.intersects(TypeFlags::UNION) && !of_one_primitive(checker, base) {
        return Some(Receiver::Union(named(base)));
    }
    if checker.ty(apparent).flags.intersects(TypeFlags::UNION)
        && !of_one_primitive(checker, apparent)
    {
        return Some(Receiver::Union(named(apparent)));
    }
    // A homomorphic mapped type over a type parameter (`Partial<T>` of a
    // `T extends A | B`), whose values are each the mapped value of one of
    // the constraint's members: the union of its type variable's
    // constraint (the apparent type resolves only an array's or a tuple's).
    if checker.is_generic_mapped_type(present) {
        let variable = checker.get_homomorphic_type_variable(present);
        if !variable.is_nil() {
            let constraint = checker.get_base_constraint_or_type(variable);
            if checker.ty(constraint).flags.intersects(TypeFlags::UNION)
                && !of_one_primitive(checker, constraint)
            {
                return Some(Receiver::Union(constraint));
            }
        }
    }
    if flags.intersects(TypeFlags::INTERSECTION) && checker.is_brand(base) {
        return Some(Receiver::Brand(named(base)));
    }
    None
}

/// The one type every member of the union `ty` is identical to (`{ p:
/// number } | { p: number }`, of two aliases' members), if any.
fn one_member_type(checker: &mut Checker<'_>, ty: TypeId) -> Option<TypeId> {
    let members = checker.ty(ty).types_list();
    let (&first, rest) = members.split_first()?;
    if rest.is_empty() {
        return None;
    }
    rest.iter()
        .all(|&member| checker.is_type_identical_to(member, first))
        .then_some(first)
}

/// Whether every member of the union `ty` is of one primitive (`boolean`,
/// a union of string, number or bigint literals, an enum's): one type of
/// values with no layout of fields to tell apart, which O-25 is not about.
fn of_one_primitive(checker: &Checker<'_>, ty: TypeId) -> bool {
    [
        TypeFlags::BOOLEAN_LIKE,
        TypeFlags::STRING_LIKE,
        TypeFlags::NUMBER_LIKE,
        TypeFlags::BIG_INT_LIKE,
    ]
    .into_iter()
    .any(|kind| {
        checker
            .ty(ty)
            .types_list()
            .iter()
            .all(|&member| checker.ty(member).flags.intersects(kind))
    })
}

/// Adds to `targets` what `node` writes: an assignment's target (of `=`,
/// each target of its pattern, [`pattern_targets`]), the operand of `++`,
/// `--` or `delete`, a `for…in` or `for…of` loop's target.
fn written(ast: &Ast, node: Node, targets: &mut Vec<Node>) {
    match node.kind(ast) {
        SyntaxKind::BinaryExpression => {
            let operator = node.operator_token(ast).kind(ast);
            if !is_assignment_operator(operator) {
                return;
            }
            let left = node.left(ast);
            if operator == SyntaxKind::EqualsToken {
                pattern_targets(ast, left, targets);
            } else {
                targets.push(left);
            }
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            if matches!(
                node.operator(ast),
                SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
            ) {
                targets.push(node.operand(ast));
            }
        }
        SyntaxKind::DeleteExpression => targets.push(node.expression(ast)),
        SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
            let initializer = node.initializer(ast);
            if initializer.is_some() && initializer.kind(ast) != SyntaxKind::VariableDeclarationList
            {
                pattern_targets(ast, initializer, targets);
            }
        }
        _ => {}
    }
}

/// Adds to `targets` the targets of the assignment target `target`: itself,
/// or of an array or object literal (a destructuring assignment) each of
/// its elements', but an element that is itself an assignment (`[o.p = 1]`,
/// a default), whose target the walk of that assignment adds ([`written`]):
/// each pattern is walked once.
fn pattern_targets(ast: &Ast, target: Node, targets: &mut Vec<Node>) {
    let mut stack = vec![target];
    while let Some(node) = stack.pop() {
        let node = skip_outer_expressions(ast, node, reference_kinds());
        let mut element = |element: Node, stack: &mut Vec<Node>| {
            let is_default = element.kind(ast) == SyntaxKind::BinaryExpression
                && element.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken;
            if !is_default {
                stack.push(element);
            }
        };
        match node.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                for item in node.elements(ast).iter() {
                    match item.kind(ast) {
                        SyntaxKind::OmittedExpression => {}
                        SyntaxKind::SpreadElement => element(item.expression(ast), &mut stack),
                        _ => element(item, &mut stack),
                    }
                }
            }
            SyntaxKind::ObjectLiteralExpression => {
                for property in node.properties(ast).iter() {
                    match property.kind(ast) {
                        SyntaxKind::PropertyAssignment => {
                            element(property.initializer(ast), &mut stack);
                        }
                        SyntaxKind::SpreadAssignment => {
                            element(property.expression(ast), &mut stack);
                        }
                        // (A shorthand writes a variable.)
                        _ => {}
                    }
                }
            }
            _ => targets.push(node),
        }
    }
}
