//! Row `stable-predicate-reference` (O-37, D-1998): the keys that a value
//! changed by a predicate's call may reach. The lowering takes the member
//! that the type of a key names, whatever the key's value (I-3746, which
//! PRF-420 fixes), but where the receiver holds its members by name: an
//! object, a record, an array's or a string's element. So in a program with a read that
//! is narrowed though its value may be another than the literal its type
//! says ([`super::stale_values`]), a key of a literal's type is refused
//! where the syntax does not show its value. The value comes to a key by
//! any way (a variable, a field, an argument, a table's entry), which the
//! types do not follow, so each such key of the program is.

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

use rustc_hash::FxHashMap;

use super::{Finding, alternatives};
use crate::ast::Ast;
use crate::diagnostic::Stc;
use crate::element_keys::is_literal_key;
use crate::prelude::{
    AssignmentKind, Checker, Node, SymbolFlags, SyntaxKind, TypeFlags, TypeId,
    get_assignment_target_kind, skip_parentheses,
};
use crate::scanner_util::get_token_pos_of_node;

/// The types of a single string's or number's values.
pub(super) const LITERAL: TypeFlags = TypeFlags::STRING_LITERAL.union(TypeFlags::NUMBER_LITERAL);

/// The findings at the keys of the source `root`.
pub(super) fn findings(checker: &mut Checker<'_>, ast: &Ast, root: Node) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut literals: FxHashMap<TypeId, Option<TypeFlags>> = FxHashMap::default();
    let mut by_name: FxHashMap<(TypeId, TypeFlags), bool> = FxHashMap::default();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        let (key, receiver) = match node.kind(ast) {
            SyntaxKind::ElementAccessExpression => {
                (node.argument_expression(ast), Some(node.expression(ast)))
            }
            SyntaxKind::ComputedPropertyName if is_in_pattern(ast, node) => {
                (node.expression(ast), None)
            }
            _ => continue,
        };
        if key.is_nil() || is_shown(checker, ast, key) {
            continue;
        }
        let Some(ty) = recorded(checker, ast, key) else {
            continue;
        };
        let Some(literal) = *literals
            .entry(ty)
            .or_insert_with(|| literal_of(checker, ty))
        else {
            continue;
        };
        if let Some(receiver) = receiver.and_then(|receiver| recorded(checker, ast, receiver))
            && *by_name
                .entry((receiver, literal))
                .or_insert_with(|| holds_by_name(checker, receiver, literal))
        {
            continue;
        }
        let text = crate::quoting::quoted_source(ast, root, key);
        let names = crate::quoting::shortened(&checker.type_to_string(ty));
        found.push(Finding {
            start: get_token_pos_of_node(ast, key, root, false),
            end: key.end(ast),
            code: Stc::UnstableNarrowing,
            row: "stable-predicate-reference",
            message: format!(
                "'{text}' takes the member that its type '{names}' names, whatever its value, and this program reads a property of a literal's type that the call which tested it may have changed, so the value may name another member: this language profile takes none by it."
            ),
            repair: format!(
                "test the key and name the member (`if ({text} === \"name\") {{ … value.name … }}`), or keep the members in a plain object or a `Record` and read `record[key]`"
            ),
        });
    }
    found
}

fn recorded(checker: &Checker<'_>, ast: &Ast, node: Node) -> Option<TypeId> {
    checker
        .typed_facts()
        .expression(skip_parentheses(ast, node))
        .map(|facts| facts.ty)
}

/// Whether the computed name `name` is a key of a pattern.
fn is_in_pattern(ast: &Ast, name: Node) -> bool {
    let element = name.parent(ast);
    element.kind(ast) == SyntaxKind::BindingElement
        || get_assignment_target_kind(ast, element.parent(ast)) == AssignmentKind::DEFINITE
}

/// Whether the syntax shows the value of the key `key`: a literal, an
/// enum's member, a `const` of a literal, another module's too.
fn is_shown(checker: &mut Checker<'_>, ast: &Ast, key: Node) -> bool {
    if is_literal_key(ast, key) {
        return true;
    }
    let symbol = checker
        .typed_facts()
        .expression(skip_parentheses(ast, key))
        .and_then(|facts| facts.symbol);
    let Some(symbol) = symbol.filter(|symbol| !symbol.is_nil()) else {
        return false;
    };
    let symbol = checker.skip_alias_exported(symbol);
    if symbol.is_nil() {
        return false;
    }
    let symbol = checker.sym(symbol);
    symbol.flags.intersects(SymbolFlags::ENUM_MEMBER)
        || symbol.declarations.first().is_some_and(|&declaration| {
            declaration.kind(ast) == SyntaxKind::VariableDeclaration
                && crate::ast::is_var_const(ast, declaration)
                && is_literal_value(ast, declaration.initializer(ast))
        })
}

/// Whether the initializer `value` is a literal, or one `as const`.
fn is_literal_value(ast: &Ast, value: Node) -> bool {
    let mut value = value;
    while !value.is_nil()
        && matches!(
            value.kind(ast),
            SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::ParenthesizedExpression
        )
    {
        value = value.expression(ast);
    }
    !value.is_nil() && is_literal_key(ast, value)
}

/// The kinds of literals that a key of the type `ty` is, if any.
fn literal_of(checker: &mut Checker<'_>, ty: TypeId) -> Option<TypeFlags> {
    let ty = checker.get_base_constraint_or_type(ty);
    let kinds = alternatives(checker, ty)
        .into_iter()
        .map(|part| checker.ty(part).flags & LITERAL)
        .fold(TypeFlags::NONE, TypeFlags::union);
    (!kinds.is_empty()).then_some(kinds)
}

/// Whether each value of the type `receiver` holds its members by name, a
/// key of the kinds `literal` reading the one that its value names: an
/// object of no method, a record, an array's or a string's element.
fn holds_by_name(checker: &mut Checker<'_>, receiver: TypeId, literal: TypeFlags) -> bool {
    let receiver = checker.get_non_nullable_type(receiver);
    let receiver = checker.get_base_constraint_or_type(receiver);
    alternatives(checker, receiver).into_iter().all(|of| {
        if checker.is_array_or_tuple_type(of) {
            return literal == TypeFlags::NUMBER_LITERAL;
        }
        if checker.ty(of).flags.intersects(TypeFlags::STRING_LIKE) {
            return literal == TypeFlags::NUMBER_LITERAL;
        }
        checker.ty(of).flags.intersects(TypeFlags::OBJECT)
            && !checker.is_class_instance(of)
            && !super::stale_values::is_callable(checker, of)
            && !is_of_prelude(checker, of)
            && checker
                .get_properties_of_type_exported(of)
                .into_iter()
                .all(|member| !super::stale_values::is_method(checker, member))
    })
}

/// Whether the prelude declares the type `ty`, no alias's (`Record`).
fn is_of_prelude(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let symbol = checker.ty(ty).symbol;
    if symbol.is_nil()
        || checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::TYPE_LITERAL)
    {
        return false;
    }
    let declaration = checker.sym(symbol).declarations.first().copied();
    declaration.is_some_and(|declaration| checker.is_prelude_declaration(declaration))
}
