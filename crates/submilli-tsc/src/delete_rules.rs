//! Row `delete` (the operator's O-77; PRF-013, D-856): a rule of the layer
//! after the check (D-231), which only adds its errors (STC0008) in
//! `submilli` mode, each with the repair.
//!
//! Submilli's `delete` removes an optional property and nothing else: the
//! removal of an element makes a hole, which Submilli does not have
//! (O-01), and the removal of a property a type declares required breaks
//! that type. TypeScript reports a required property whose type holds no
//! `undefined` itself (TS2790, `checkDeleteExpressionMustBeOptional`); the
//! rule rejects what it accepts besides: a required property whose type
//! holds `undefined` or is `any` or `unknown`, a key read through an index
//! signature, an element of an array or a tuple (an optional tuple element
//! too, and one an object type beside the array in a union or an
//! intersection declares optional), and a key of no one literal type whose
//! names are not each an optional property. At the `delete`, with the
//! repair.
//!
//! The decision is the lowering's ([`removed`], which `lowering/deletes.rs`
//! calls to build the contract's `DeleteField`): what it removes is what the
//! rule accepts, and the rule's error at the `delete` covers the lowering's
//! refusal of it (INT-026). Each reads the checker's records of the operand
//! ([`OperandFacts`]): the rule as recorded, the lowering as its walk reads
//! them (a narrowed `this` of a branch no value reaches, a sound circular
//! read: `Lowerer::expression_facts`), which differ where the pin reports
//! an error inside the operand, whose `delete` the rule leaves to that
//! error, and at a receiver TypeScript types `any` (a pattern's circular
//! read, whose slot the lowering reads, I-461), which the rule leaves to
//! the lowering.
//!
//! It runs where the feature `delete` is on (PRF-366, the operator's
//! D-1869): off, as in the product, the gate rejects every `delete`
//! (STC0599, `gate`), whose one error that is.
//!
//! What it does not own: an operand that is no property or element access
//! (the pin's TS2703), one the pin reports an error at or inside (TS2790,
//! TS2704, TS18011, an unknown key), one of a receiver typed `any` (the
//! lowering's: a circular read's slot, or row `any-ban`), and a member of a
//! `this` narrowed to no subclass that a subclass declares required (row
//! `narrowed-this-member-write`, `narrowing_rules`' `this_writes`).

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
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::element_keys::{array_index, is_literal_key};
use crate::prelude::{
    Checker, Node, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The checker's records of a `delete`'s operand (a property or an
/// element access) that decide what it removes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OperandFacts {
    /// The property the access resolved to (none through an index
    /// signature, of an array's element, or of a key of no one literal
    /// type).
    pub(crate) member: Option<SymbolId>,
    /// The type of the access's receiver, out of its parentheses.
    pub(crate) receiver: Option<TypeId>,
    /// Of an element access, the type of its key, out of its parentheses.
    pub(crate) key: Option<TypeId>,
}

impl OperandFacts {
    /// The checker's records of `operand` as the check left them.
    pub(crate) fn recorded(checker: &Checker<'_>, ast: &Ast, operand: Node) -> Self {
        let facts = checker.typed_facts();
        let ty_of = |node: Node| {
            facts
                .expression(skip_parentheses(ast, node))
                .map(|facts| facts.ty)
        };
        Self {
            member: facts.expression(operand).and_then(|facts| facts.symbol),
            receiver: ty_of(operand.expression(ast)),
            key: (operand.kind(ast) == SyntaxKind::ElementAccessExpression)
                .then(|| ty_of(operand.argument_expression(ast)))
                .flatten(),
        }
    }
}

/// The optional property a `delete`'s operand names ([`named`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Named {
    /// The property, declared optional.
    pub(crate) member: SymbolId,
    /// The node that names it: the access's name, or the element access's
    /// key (in its parentheses where it is a literal).
    pub(crate) at: Node,
    /// The element access's key where it must run (a key that is no literal
    /// but of one literal type, `o[k]`).
    pub(crate) key: Option<Node>,
}

/// What a `delete` removes ([`removed`]).
#[derive(Clone, Debug)]
pub(crate) enum Removed {
    /// The optional property its operand names.
    Property(Named),
    /// Of a key of a type parameter or of a union of literals, the optional
    /// properties of its names (two at least, in the key's order; one is a
    /// [`Removed::Name`]).
    Names(Vec<String>, Node),
    /// Of such a key of one name, the optional property of that name, the
    /// key's node (out of its parentheses), which must run.
    Name(String, Node),
}

/// What the `delete` of `operand` (a property or an element access)
/// removes, by its records `facts`: the optional property it names
/// ([`named`]), else the optional properties of a key of a type parameter
/// or of a union of literals ([`key_names`]); `None` where it removes no
/// optional property, which row `delete` rejects.
pub(crate) fn removed(
    checker: &mut Checker<'_>,
    ast: &Ast,
    operand: Node,
    facts: &OperandFacts,
) -> Option<Removed> {
    if let Some(named) = named(checker, ast, operand, facts) {
        return Some(Removed::Property(named));
    }
    let (mut names, key) = key_names(checker, ast, operand, facts)?;
    if names.len() == 1 {
        return names.pop().map(|name| Removed::Name(name, key));
    }
    Some(Removed::Names(names, key))
}

/// The optional property that the operand `operand` of a `delete` (a
/// property or an element access) names, at its name or its key, with the
/// key where it must run (an element's key that is no literal); `None`
/// where it names none: the property the checker resolved is not declared
/// optional (the symbol's `Optional` flag, TypeScript's test under
/// `exactOptionalPropertyTypes`), or is an element (a numeric name of a
/// receiver that may hold elements), or the checker resolved none (an
/// index signature's key, an element of an array), or the key is of no one
/// literal type.
pub(crate) fn named(
    checker: &mut Checker<'_>,
    ast: &Ast,
    operand: Node,
    facts: &OperandFacts,
) -> Option<Named> {
    let member = facts
        .member
        .filter(|member| checker.sym(*member).flags.intersects(SymbolFlags::OPTIONAL))?;
    let named = if operand.kind(ast) == SyntaxKind::PropertyAccessExpression {
        let name = operand.name(ast);
        // A private name is a class's (TS18011 at it).
        if name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        Named {
            member,
            at: name,
            key: None,
        }
    } else {
        let key = operand.argument_expression(ast);
        if is_literal_key(ast, key) {
            Named {
                member,
                at: key,
                key: None,
            }
        } else if facts.key.is_some_and(|key| is_one_literal(checker, key)) {
            Named {
                member,
                at: skip_parentheses(ast, key),
                key: Some(key),
            }
        } else {
            return None;
        }
    };
    let name = crate::sources::literal_text(ast.names.text(&checker.sym(member).name));
    if array_index(&name).is_some() && may_hold_elements(checker, facts.receiver) {
        return None;
    }
    Some(named)
}

/// The names of the properties the key of the element access `operand`
/// may name, where the key is of a type parameter (its base constraint's)
/// or of a union, each a string or a number literal that names a property
/// of the receiver's apparent type declared optional, none of them an
/// element of a receiver that may hold elements, in the key's order
/// (I-365), with the key's node out of its parentheses; `None` for any
/// other key. TypeScript resolves no property for such a key, so checks
/// none of them (`checkDeleteExpressionMustBeOptional`); O-77 allows the
/// optional ones only.
pub(crate) fn key_names(
    checker: &mut Checker<'_>,
    ast: &Ast,
    operand: Node,
    facts: &OperandFacts,
) -> Option<(Vec<String>, Node)> {
    if operand.kind(ast) != SyntaxKind::ElementAccessExpression || facts.member.is_some() {
        return None;
    }
    let (receiver_ty, key_ty) = (facts.receiver?, facts.key?);
    let key_ty = if checker.is_generic_index_type(key_ty) {
        checker.get_base_constraint_of_type(key_ty)
    } else {
        key_ty
    };
    // (A circular bound, the pin's TS2313, has none.)
    if key_ty.is_nil() {
        return None;
    }
    let parts = match &checker.ty(key_ty).data {
        TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
        _ => vec![key_ty],
    };
    let apparent = checker.get_apparent_type_exported(receiver_ty);
    let mut names = Vec::with_capacity(parts.len());
    // Linear in the key's names, each looked up once.
    let mut seen = FxHashSet::default();
    for part in parts {
        if !is_one_literal(checker, part) {
            return None;
        }
        let name =
            crate::sources::literal_text(&checker.get_property_name_from_type_exported(part));
        let property =
            checker.get_property_of_type_exported(apparent, &crate::sources::port_text(&name));
        if property.is_nil()
            || !checker
                .sym(property)
                .flags
                .intersects(SymbolFlags::OPTIONAL)
        {
            return None;
        }
        if seen.insert(name.clone()) {
            names.push(name);
        }
    }
    if names.is_empty()
        || (names.iter().any(|name| array_index(name).is_some())
            && may_hold_elements(checker, facts.receiver))
    {
        return None;
    }
    Some((
        names,
        skip_parentheses(ast, operand.argument_expression(ast)),
    ))
}

/// Whether `ty` is one string or number literal type.
fn is_one_literal(checker: &Checker<'_>, ty: TypeId) -> bool {
    checker
        .ty(ty)
        .flags
        .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
}

/// Whether a value of the receiver's type `receiver` may have elements,
/// which a numeric name reads: a member of its apparent type, through
/// unions, intersections and the bounds of type parameters, is a tuple
/// type or has a number index signature (an array, a read-only array, a
/// string's `String`, a typed array). Each type is looked at once.
pub(crate) fn may_hold_elements(checker: &mut Checker<'_>, receiver: Option<TypeId>) -> bool {
    let Some(ty) = receiver else {
        return false;
    };
    let mut pending = vec![ty];
    let mut seen = FxHashSet::<TypeId>::default();
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let apparent = checker.get_apparent_type_exported(ty);
        if checker.is_tuple_type_exported(apparent)
            || !checker
                .get_index_info_of_type_exported(apparent, checker.number_type)
                .is_nil()
        {
            return true;
        }
        match &checker.ty(apparent).data {
            TypeData::Union(union) => {
                pending.extend(union.union_or_intersection.types.iter().copied());
            }
            TypeData::Intersection(intersection) => {
                pending.extend(intersection.union_or_intersection.types.iter().copied());
            }
            _ => {}
        }
    }
    false
}

/// The error of a `delete` that removes no optional property.
const DELETE: &str =
    "'delete' of anything but an optional property is excluded from this language profile.";

/// The STC0008 errors of the caller's sources, in the caller's order and
/// by position in each: a `delete` of a property or an element access the
/// pin reports no error at or inside that removes no optional property
/// ([`removed`]).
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
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Node, bool)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if node.kind(ast) != SyntaxKind::DeleteExpression {
                continue;
            }
            let operand = skip_parentheses(ast, node.expression(ast));
            if !matches!(
                operand.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
                continue;
            }
            let start = get_token_pos_of_node(ast, node, root, false);
            if pin_errors.any_within(files.span(root, start, node.end(ast))?) {
                continue;
            }
            let facts = OperandFacts::recorded(checker, ast, operand);
            // (A receiver TypeScript types `any` has no property resolved:
            // a pattern's circular read, whose slot the lowering reads
            // instead, or row `any-ban`'s value, the lowering's to decide.)
            let any_receiver = facts
                .receiver
                .is_some_and(|receiver| checker.ty(receiver).flags.intersects(TypeFlags::ANY));
            if !any_receiver && removed(checker, ast, operand, &facts).is_none() {
                let by_key = is_key_of_no_one_literal(checker, ast, operand, &facts);
                found.push((start, node.end(ast), operand, by_key));
            }
        }
        found.sort_unstable_by_key(|(start, end, _, _)| (*start, *end));
        for (start, end, operand, by_key) in found {
            let text = crate::quoting::quoted_source(ast, root, operand);
            let (why, repair) = if by_key {
                (
                    format!(
                        "`delete` removes only an optional property (`p?: T`), which its key \
                         names: the key of `{text}` may name a property that is not optional, \
                         an element or none"
                    ),
                    "delete each property by a literal key, or keep the keys in a `Map` and \
                     call `map.delete(key)`",
                )
            } else {
                (
                    format!(
                        "`delete` removes only an optional property (`p?: T`), and `{text}` is \
                         a required property, an index signature's key or an element"
                    ),
                    "declare the property optional, or keep the keys in a `Map` and call \
                     `map.delete(key)`",
                )
            };
            diagnostics.push(
                Diagnostic::stc(Stc::Delete, files.span(root, start, end)?, DELETE)
                    .with_note(why)
                    .with_note(repair),
            );
        }
    }
    Ok(diagnostics)
}

/// Whether `operand` is an element access whose key is neither a literal
/// nor of one literal type by its records `facts` (`o[k]`, `k: "a" |
/// "b"`): it names no one property.
pub(crate) fn is_key_of_no_one_literal(
    checker: &Checker<'_>,
    ast: &Ast,
    operand: Node,
    facts: &OperandFacts,
) -> bool {
    operand.kind(ast) == SyntaxKind::ElementAccessExpression
        && !is_literal_key(ast, operand.argument_expression(ast))
        && !facts.key.is_some_and(|key| is_one_literal(checker, key))
}
