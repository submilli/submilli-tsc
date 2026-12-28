//! What a call of `Object.assign` writes onto its target (row
//! `object-assign-member-type`, O-174): each own property of a source, where
//! TypeScript leaves the target its type. A property whose type the target's
//! member of its name does not take leaves a value there that the target's
//! type denies. The sources are written in turn, so each is compared with
//! the target as the ones before it leave it.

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

use crate::ast::{Ast, skip_parentheses};
use crate::prelude::{Checker, Node, SignatureId, SymbolFlags, SyntaxKind, TypeFlags, TypeId};
use crate::quoting::shortened;
use crate::sources::text_of;
use crate::type_parts::{recorded_type, union_members};

/// A property of a source that the target's member does not take.
pub(super) struct Misfit {
    /// The argument that has it.
    pub(super) at: Node,
    /// The argument that gave the target the member: the target, or a source
    /// written before.
    pub(super) onto: Node,
    /// The property, as a message names it.
    pub(super) property: String,
    /// Its type, and the target's member's.
    pub(super) written: String,
    pub(super) member: String,
    /// Whether the target is of a union, one member of which has it.
    pub(super) is_union: bool,
    /// Whether a spread of the two gives a value of both, which the repair
    /// names: neither is a class's instance, an array or another value of
    /// more than its properties.
    pub(super) can_spread: bool,
}

/// The argument that gives the parameter at `position` of the call `call`:
/// past a spread, the spread.
pub(super) fn argument_at(ast: &Ast, call: Node, position: usize) -> Option<Node> {
    let arguments: Vec<Node> = call.arguments(ast).iter().collect();
    let spread = arguments
        .iter()
        .position(|argument| argument.kind(ast) == SyntaxKind::SpreadElement);
    let index = spread.map_or(position, |spread| position.min(spread));
    arguments.get(index).copied()
}

/// The first misfit of each source of the call `call` of `Object.assign`,
/// resolved to `signature`: of what a source writes with what each argument
/// before it has at its name, where TypeScript goes on typing both.
pub(super) fn misfits(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: Node,
    signature: SignatureId,
) -> Vec<Misfit> {
    let mut sources = sources(checker, ast, call, signature).into_iter();
    let Some((first, target)) = sources.next() else {
        return Vec::new();
    };
    // (`this` is read at its class: a source is typed by the class's name.)
    let target = if checker.is_this_type_parameter(target) {
        checker.get_constraint_of_type_parameter(target)
    } else {
        target
    };
    let mut written_before = vec![(first, target)];
    let mut found = Vec::new();
    for (at, source) in sources {
        checker.begin_query();
        let misfit = written_before.iter().find_map(|&(onto, before)| {
            misfit(checker, ast, None, source, before)?;
            // A literal's properties are widened where nothing gives them a
            // type, and what they hold is what is written.
            let source = if at.kind(ast) == SyntaxKind::SpreadElement {
                source
            } else {
                checker.type_in_context(at, before)
            };
            let (property, written, member) = misfit(checker, ast, Some(at), source, before)?;
            let can_spread = [before, source]
                .into_iter()
                .all(|ty| can_spread(checker, ty));
            Some(Misfit {
                at,
                onto,
                is_union: union_members(checker, before).len() > 1,
                can_spread,
                property,
                written: shortened(&checker.type_to_string(written)),
                member: shortened(&checker.type_to_string(member)),
            })
        });
        match misfit {
            Some(misfit) => found.push(misfit),
            None => {
                let own = own_parts(checker, source);
                written_before.push((at, checker.get_union_type_exported(&own)));
            }
        }
    }
    found
}

/// Whether a spread of a value of the type `ty` is of its members: of no
/// class's `this`, instance, array or interface of a method.
fn can_spread(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    union_members(checker, ty).into_iter().all(|part| {
        !checker.is_more_than_its_properties(part)
            && checker.get_properties_of_type(part).iter().all(|&member| {
                !checker
                    .sym(member)
                    .flags
                    .intersects(SymbolFlags::METHOD | SymbolFlags::ACCESSOR)
            })
    })
}

/// The target and the sources of the call `call`, each the argument that
/// gives it and its type: a parameter's of `signature`, or, where that has a
/// rest parameter of `any`, the argument's own, of a spread one for each
/// element of its tuple or one for an array's.
fn sources(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: Node,
    signature: SignatureId,
) -> Vec<(Node, TypeId)> {
    let mut found = Vec::new();
    if !checker.signature_has_rest_parameter(signature) {
        for position in 0..checker.get_parameter_count(signature) {
            let at = usize::try_from(position)
                .ok()
                .and_then(|position| argument_at(ast, call, position));
            let Some(at) = at else {
                break;
            };
            found.push((at, checker.get_type_at_position(signature, position)));
        }
        return found;
    }
    for at in call.arguments(ast).iter() {
        if at.kind(ast) != SyntaxKind::SpreadElement {
            found.extend(recorded_type(checker, at).map(|ty| (at, ty)));
            continue;
        }
        let Some(ty) = recorded_type(checker, at.expression(ast)) else {
            continue;
        };
        checker.begin_query();
        if checker.is_tuple_type(ty) {
            let elements = checker.get_type_arguments(ty);
            found.extend(elements.iter().map(|&element| (at, element)));
        } else {
            let number = checker.number_type;
            let element = checker.get_index_type_of_type(ty, number);
            if element.is_some() {
                found.push((at, element));
            }
        }
    }
    found
}

/// What a source of the type `source` writes, by its type's members: the
/// own properties of an array, a function or an instance, and nothing of a
/// primitive.
fn own_parts(checker: &mut Checker<'_>, source: TypeId) -> Vec<TypeId> {
    let mut found = Vec::new();
    for part in union_members(checker, source) {
        if checker.adds_nothing(part) {
            continue;
        }
        found.push(if checker.is_more_than_its_properties(part) {
            let bound = checker.get_base_constraint_or_type(part);
            checker.own_properties(bound)
        } else {
            part
        });
    }
    found
}

/// The first property of a source of the type `source`, the argument `at`,
/// that a value of the type `target` does not take: its name for a message,
/// its type and the member's. A source that is itself a value of `target`
/// leaves one there, whichever member of a union it is.
fn misfit(
    checker: &mut Checker<'_>,
    ast: &Ast,
    at: Option<Node>,
    source: TypeId,
    target: TypeId,
) -> Option<(String, TypeId, TypeId)> {
    let targets = union_members(checker, target);
    let sources: Vec<TypeId> = union_members(checker, source)
        .into_iter()
        .filter(|&part| !checker.is_type_assignable_in_profile(part, target))
        .collect();
    let own: Vec<TypeId> = sources
        .into_iter()
        .flat_map(|part| own_parts(checker, part))
        .collect();
    for source in own {
        let properties = checker.get_properties_of_type(source);
        for property in properties.iter().copied() {
            let name = checker.sym(property).name;
            let mut written = checker.get_type_of_symbol(property);
            if checker
                .sym(property)
                .flags
                .intersects(SymbolFlags::OPTIONAL)
            {
                written = checker.remove_missing_or_undefined_type(written);
            }
            for &target in &targets {
                let member = checker.get_property_of_type(target, &name);
                let member = if member.is_some() {
                    checker.get_write_type_of_symbol(member)
                } else {
                    let key = ast.names.text(&name);
                    let info = checker.get_applicable_index_info_for_name(target, key);
                    if info.is_nil() {
                        continue;
                    }
                    checker.index_info(info).value_type
                };
                if takes(checker, member, written) {
                    continue;
                }
                let text = text_of(ast.names.text(&name));
                if at.is_some_and(|at| is_typed_by_context(checker, ast, at, &text))
                    && (checker.is_type_comparable_to(member, written)
                        || checker.is_type_comparable_to(written, member))
                {
                    continue;
                }
                return Some((format!("`{}`", shortened(&text)), written, member));
            }
        }
        for info in checker.get_index_infos_of_type(source).iter().copied() {
            let (key, written) = {
                let info = checker.index_info(info);
                (info.key_type, info.value_type)
            };
            for &target in &targets {
                let member = checker.get_applicable_index_info(target, key);
                if member.is_nil() {
                    continue;
                }
                let member = checker.index_info(member).value_type;
                if !takes(checker, member, written) {
                    let key = checker.type_to_string(key);
                    return Some((format!("`[key: {key}]`"), written, member));
                }
            }
        }
    }
    None
}

/// Whether the type of the property `name` of the argument `argument` is one
/// that the place it goes to would have given it and that checking the
/// argument again does not: the value has a call whose type arguments
/// TypeScript inferred (`new Map()`, `ids.map((id) => ({ id }))`), which
/// keeps those it resolved first, or a function, which keeps its return
/// type.
fn is_typed_by_context(checker: &mut Checker<'_>, ast: &Ast, argument: Node, name: &str) -> bool {
    let argument = skip_parentheses(ast, argument);
    let mut pending = vec![argument];
    if argument.kind(ast) == SyntaxKind::ObjectLiteralExpression {
        let named = argument.properties(ast).iter().find(|property| {
            let written = property.name(ast);
            written.is_some()
                && matches!(
                    written.kind(ast),
                    SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
                )
                && text_of(written.text(ast)) == name
        });
        if let Some(named) = named {
            pending = vec![named];
        }
    }
    // An explicit stack: a literal nests as deep as the parser allows.
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor => return true,
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                if is_inferred(checker, node) {
                    return true;
                }
            }
            SyntaxKind::PropertyAssignment => pending.push(node.initializer(ast)),
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AwaitExpression => pending.push(node.expression(ast)),
            SyntaxKind::ObjectLiteralExpression => pending.extend(node.properties(ast).iter()),
            SyntaxKind::ArrayLiteralExpression => pending.extend(node.elements(ast).iter()),
            SyntaxKind::ConditionalExpression => {
                pending.push(node.when_true(ast));
                pending.push(node.when_false(ast));
            }
            SyntaxKind::BinaryExpression => {
                pending.push(node.left(ast));
                pending.push(node.right(ast));
            }
            _ => {}
        }
    }
    false
}

/// Whether the call `call` is of a signature with type parameters.
fn is_inferred(checker: &mut Checker<'_>, call: Node) -> bool {
    checker
        .typed_facts()
        .expression(call)
        .and_then(|facts| facts.signature)
        .is_some_and(|signature| checker.sig(signature).target.is_some())
}

/// Whether a member of the type `member` (none: the target has no such
/// member) takes a value of `written`. Of one typed `never` (an empty array
/// literal's element) no value is read at a type.
fn takes(checker: &mut Checker<'_>, member: TypeId, written: TypeId) -> bool {
    member.is_nil()
        || checker.ty(member).flags.intersects(TypeFlags::NEVER)
        || checker.is_type_assignable_in_profile(written, member)
}
