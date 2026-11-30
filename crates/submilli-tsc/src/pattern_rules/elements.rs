//! A circular read as an element's key, an assignment's or an update's
//! target's among them, and as the operand of a `delete` (INT-095, I-461):
//! the element's type at the key's type, by `checkElementAccessExpression`
//! and the errors its access node reports.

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

use crate::ast::Ast;
use crate::prelude::{
    AccessFlags, AssignmentKind, Checker, ElementFlags, IndexFlags, MappedTypeNameTypeKind, Node,
    NodeFlags, SymbolFlags, SyntaxKind, TypeData, TypeFacts, TypeFlags, TypeId,
    get_assignment_target_kind, is_numeric_literal_name,
};

use super::{Rejection, Retyped, Step, recorded, tuple_element_flags};

/// The key, of `value`, of the element read `access` (`o[s]`), by
/// TypeScript's criterion (`checkElementAccessExpression`): the element's
/// type at the key's type (`getIndexedAccessTypeOrUndefined`), where the
/// receiver has one and the access reports no error
/// ([`reports_index_error`]); a key it rejects (no applicable index
/// signature, TS7053; a symbol on a string's index signature, TS2538; a
/// tuple's index past its elements, TS2493) does not fit, nor a generic
/// key that is no key of a generic receiver
/// (`checkIndexedAccessIndexType`, TS2536). A write's target is not
/// decided here, as a property's is not.
pub(super) fn element_key_step(
    checker: &mut Checker<'_>,
    ast: &Ast,
    access: Node,
    value: TypeId,
) -> Step {
    // A write's target: an assignment's (`o[s] = v`, `o[s] += v`) or an
    // update's (`o[s]++`), whose element is of its write type; a
    // destructuring pattern's target (`[w[s]] = [4]`) is not decided here
    // (I-496).
    let target = get_assignment_target_kind(ast, access);
    let write = target != AssignmentKind::NONE;
    if write && !is_assignment_left(ast, access) && !is_update_operand(ast, access) {
        return Step::Undecided;
    }
    // An element the check typed `any` (of an `any` receiver, or its error
    // at the access: TS7053 of a key no signature takes, TS2862 of a
    // generic receiver's index signature written) is a place of `any`.
    if checker
        .typed_facts()
        .expression(access)
        .is_some_and(|facts| checker.ty(facts.ty).flags.intersects(TypeFlags::ANY))
    {
        return Step::AnyTyped;
    }
    let expression = access.expression(ast);
    let Some(recorded_object) = recorded(checker, ast, expression) else {
        return Step::Undecided;
    };
    // An optional chain's step (`checkElementAccessChain`): the receiver
    // without the `null` and `undefined` the chain stops at, and the
    // element with the chain's `undefined`.
    let chain = access.flags(ast).intersects(NodeFlags::OPTIONAL_CHAIN);
    let mut object = if chain {
        checker.get_optional_expression_type(recorded_object, expression)
    } else {
        recorded_object
    };
    let optional = chain && object != recorded_object;
    if write || checker.is_method_access_for_call(access) {
        object = checker.get_widened_type(object);
    }
    // (`checkNonNullType`: a receiver that may be `null` or `undefined` is
    // the pin's error with the read `any` too.)
    object = checker.get_non_nullable_type(object);
    let mut flags = if !write {
        AccessFlags::EXPRESSION_POSITION
    } else if checker.is_generic_object_type(object) && !checker.is_this_type_parameter(object) {
        // (The pin's flags, inert here: with no access node, the checker
        // defers a generic receiver's access before reading them.)
        AccessFlags::WRITING | AccessFlags::NO_INDEX_SIGNATURES
    } else {
        AccessFlags::WRITING
    };
    // (An update reads the element too.)
    if target == AssignmentKind::COMPOUND {
        flags |= AccessFlags::EXPRESSION_POSITION;
    }
    checker.begin_query();
    let ty = checker.get_indexed_access_type_or_undefined(object, value, flags, Node::NIL, None);
    if write && writes_read_only(checker, access, object, value, target) {
        return Step::Rejected(Rejection::ReadOnly);
    }
    if misses_tuple_element(checker, object, value) {
        return Step::Rejected(Rejection::NoElement);
    }
    if ty.is_nil() || reports_index_error(checker, object, value) {
        return Step::Decided(false);
    }
    if checker.ty(ty).flags.intersects(TypeFlags::INDEXED_ACCESS)
        && !is_key_of_generic_receiver(checker, ty)
    {
        return Step::Decided(false);
    }
    // The property a key of one literal's name reads, which the check
    // records of such an access (`AccessFlags.CacheSymbol`).
    let property = if checker.is_type_usable_as_property_name(value) {
        let name = checker.get_property_name_from_type(value);
        let apparent = checker.get_reduced_apparent_type(object);
        Some(checker.get_property_of_type_exported(apparent, &name)).filter(|p| !p.is_nil())
    } else {
        None
    };
    Step::Through(
        checker.propagate_optional_type_marker(ty, access, optional),
        property,
    )
}

/// The operand `operand` of a `delete`, a member read off the circular
/// read (its property `retyped`'s), by TypeScript's criterion
/// (`checkDeleteExpression`): a property that is not read-only (TS2704)
/// and optional (TS2790, under strict null checks: its type holds
/// `undefined`, or, under `exactOptionalPropertyTypes`, it is declared
/// optional). An operand of no property (an index signature's element)
/// takes it; the read itself as the operand is the pin's TS2703.
pub(super) fn delete_step(
    checker: &mut Checker<'_>,
    ast: &Ast,
    operand: Node,
    retyped: &[Retyped],
) -> Step {
    if !matches!(
        operand.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    ) {
        return Step::Undecided;
    }
    let Some(property) = retyped
        .iter()
        .find(|retyped| retyped.node == operand)
        .and_then(|retyped| retyped.symbol)
    else {
        return Step::Decided(true);
    };
    let property = checker.get_export_symbol_of_value_symbol_if_exported(property);
    if checker.is_readonly_symbol(property) {
        return Step::Rejected(Rejection::ReadOnly);
    }
    let ty = checker.get_type_of_symbol(property);
    // (`submilli` mode, where the rule runs, sets strict null checks and
    // not `exactOptionalPropertyTypes`: the pin's clauses kept as the
    // criterion reads.)
    if !checker.strict_null_checks
        || checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::ANY | TypeFlags::UNKNOWN | TypeFlags::NEVER)
    {
        return Step::Decided(true);
    }
    let optional = if checker.exact_optional_property_types {
        checker
            .sym(property)
            .flags
            .intersects(SymbolFlags::OPTIONAL)
    } else {
        checker.has_type_facts(ty, TypeFacts::IS_UNDEFINED)
    };
    if optional {
        Step::Decided(true)
    } else {
        Step::Rejected(Rejection::NotOptional)
    }
}

/// Whether `node` is the operand of `++` or `--`.
fn is_update_operand(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    matches!(
        parent.kind(ast),
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression
    ) && matches!(
        parent.operator(ast),
        SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
    )
}

/// Whether `node` is the left operand of an assignment (`=`, `+=`, …).
fn is_assignment_left(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.left(ast) == node
        && parent
            .operator_token(ast)
            .kind(ast)
            .is_assignment_operator()
}

/// Whether the write to the element `access` of `object` by a key of `key`
/// writes a read-only property the key names
/// (`isAssignmentToReadonlyEntity`, TS2540). (A read-only index signature,
/// TS2542, the pin reports of the read `any` too: every signature applies
/// to it.)
fn writes_read_only(
    checker: &mut Checker<'_>,
    access: Node,
    object: TypeId,
    key: TypeId,
    target: AssignmentKind,
) -> bool {
    if !checker.is_type_usable_as_property_name(key) {
        return false;
    }
    let apparent = checker.get_reduced_apparent_type(object);
    let name = checker.get_property_name_from_type(key);
    let property = checker.get_property_of_type_exported(apparent, &name);
    !property.is_nil() && checker.is_assignment_to_readonly_entity(access, property, target)
}

/// Whether `getPropertyTypeForIndexType` reports an error at an element
/// access of `object` by a key of `key`, that a question with no access
/// node does not ask (each member of a union key): a numeric key past a
/// tuple's elements, or negative, of tuples of no variable element
/// (TS2493, TS2514), and a key of no string or number type read by a
/// string's index signature (TS2538).
fn reports_index_error(checker: &mut Checker<'_>, object: TypeId, key: TypeId) -> bool {
    let keys = match &checker.ty(key).data {
        TypeData::Union(union) if !checker.ty(key).flags.intersects(TypeFlags::BOOLEAN) => {
            union.union_or_intersection.types.to_vec()
        }
        _ => vec![key],
    };
    let object = checker.get_reduced_apparent_type(object);
    keys.into_iter().any(|key| {
        let usable = checker.is_type_usable_as_property_name(key);
        let name = usable.then(|| checker.get_property_name_from_type(key));
        if let Some(name) = &name
            && !checker.get_property_of_type_exported(object, name).is_nil()
        {
            return false;
        }
        if checker.ty(key).flags.intersects(TypeFlags::NULLABLE)
            || !checker.is_type_assignable_to_kind(
                key,
                TypeFlags::STRING_LIKE | TypeFlags::NUMBER_LIKE | TypeFlags::ES_SYMBOL_LIKE,
            )
        {
            return false;
        }
        let mut info = checker.get_applicable_index_info(object, key);
        if info.is_nil() {
            let string = checker.string_type;
            info = checker.get_index_info_of_type(object, string);
        }
        !info.is_nil()
            && checker.index_info(info).key_type == checker.string_type
            && !checker.is_type_assignable_to_kind(key, TypeFlags::STRING | TypeFlags::NUMBER)
    })
}

/// Whether a key of `key` (a member of it) is a numeric name no element of
/// the tuples `object` has (TS2493, TS2514 of a negative one), tuples of no
/// variable element, which the access node reports and a question with no
/// access node does not ask.
fn misses_tuple_element(checker: &mut Checker<'_>, object: TypeId, key: TypeId) -> bool {
    let keys = match &checker.ty(key).data {
        TypeData::Union(union) if !checker.ty(key).flags.intersects(TypeFlags::BOOLEAN) => {
            union.union_or_intersection.types.to_vec()
        }
        _ => vec![key],
    };
    let object = checker.get_reduced_apparent_type(object);
    if !checker.every_type(object, &mut |checker, t| checker.is_tuple_type(t)) {
        return false;
    }
    keys.into_iter().any(|key| {
        if !checker.is_type_usable_as_property_name(key) {
            return false;
        }
        let name = checker.get_property_name_from_type(key);
        is_numeric_literal_name(&name)
            && checker
                .get_property_of_type_exported(object, &name)
                .is_nil()
            && checker.every_type(object, &mut |checker, t| {
                tuple_element_flags(checker, t).is_some_and(|flags| {
                    !flags
                        .iter()
                        .any(|flags| flags.intersects(ElementFlags::VARIABLE))
                })
            })
    })
}

/// `checkIndexedAccessIndexType` of the generic element type `ty` (`T[K]`):
/// every member of its key a key of its receiver (`keyof T`, or a number
/// where the receiver has a numeric index signature).
fn is_key_of_generic_receiver(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let TypeData::IndexedAccess(access) = &checker.ty(ty).data else {
        return false;
    };
    let (object, index) = (access.object_type, access.index_type);
    let keys = if checker.is_generic_mapped_type(object)
        && checker.get_mapped_type_name_type_kind(object) == MappedTypeNameTypeKind::REMAPPING
    {
        checker.get_index_type_for_mapped_type(object, IndexFlags::NONE)
    } else {
        checker.get_index_type_ex(object, IndexFlags::NONE)
    };
    let number = checker.number_type;
    let numeric = !checker.get_index_info_of_type(object, number).is_nil();
    checker.begin_query();
    checker.every_type(index, &mut |checker, key| {
        checker.is_type_assignable_to(key, keys)
            || (numeric && checker.is_applicable_index_type(key, number))
    })
}
