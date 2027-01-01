//! What a call of `Object.assign` writes onto its target (row
//! `object-assign-member-type`, O-174): each own property of a source, where
//! TypeScript leaves the target its type. A property whose type the target's
//! member of its name does not take leaves a value there that the target's
//! type denies. The sources are written in turn, so each is compared with
//! the target as the ones before it leave it. A source's index signature
//! writes any member that its key may name, and is an error where none of
//! them takes its values (row `object-assign-index-source`, O-581). A
//! property that a call or a function gives is typed without its place, and
//! is an error only where it may be `undefined` or `null` there too (row
//! `object-assign-inferred-source`, O-594).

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

use crate::ast::{
    Ast, for_each_return_statement, is_block, skip_outer_expressions, skip_parentheses,
};
use crate::prelude::{
    AccessFlags, Checker, Name, Node, OuterExpressionKinds, SignatureId, SymbolFlags, SymbolId,
    SyntaxKind, TypeFlags, TypeId, is_numeric_literal_name,
};
use crate::quoting::shortened;
use crate::sources::text_of;
use crate::type_parts::{recorded_type, union_members};

/// What a source writes that a target's member does not take.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A property onto the member of its name, or an index signature onto
    /// one.
    Property,
    /// An index signature onto the members that its key may name.
    IndexSignature,
    /// A property that a call gives, which may be `undefined` or `null`.
    Inferred,
}

/// A property of a source that the target's member does not take.
pub(super) struct Misfit {
    pub(super) kind: Kind,
    /// The argument that has it.
    pub(super) at: Node,
    /// The argument that gave the target the member: the target, or a source
    /// written before.
    pub(super) onto: Node,
    /// The property, as a message names it, and the member it is written to.
    pub(super) property: String,
    pub(super) onto_property: String,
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
        // A literal's properties are widened where nothing gives them a type,
        // and what they hold is what is written.
        let in_context = |checker: &mut Checker<'_>, before| {
            if at.kind(ast) == SyntaxKind::SpreadElement {
                source
            } else {
                checker.type_in_context(at, before)
            }
        };
        let mut misfit = written_before.iter().find_map(|&(onto, before)| {
            misfit(checker, ast, None, source, before)?;
            let source = in_context(checker, before);
            let found = misfit(checker, ast, Some(at), source, before)?;
            Some((onto, before, source, found))
        });
        if misfit.is_none() {
            let targets: Vec<TypeId> = written_before.iter().map(|&(_, before)| before).collect();
            misfit =
                named_misfit(checker, ast, Some(at), source, &targets).and_then(|(first, _)| {
                    let &(_, before) = written_before.get(first)?;
                    let source = in_context(checker, before);
                    let (first, found) = named_misfit(checker, ast, Some(at), source, &targets)?;
                    let &(onto, before) = written_before.get(first)?;
                    Some((onto, before, source, found))
                });
        }
        let misfit = misfit.map(|(onto, before, source, found)| Misfit {
            at,
            onto,
            is_union: union_members(checker, before).len() > 1,
            can_spread: [before, source]
                .into_iter()
                .all(|ty| can_spread(checker, ty)),
            kind: found.kind,
            property: found.property,
            onto_property: found.onto_property,
            written: shortened(&checker.type_to_string(found.written)),
            member: shortened(&checker.type_to_string(found.member)),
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

/// A method of the target's that a source of a call of `Object.assign`
/// replaces (row `method-write-by-call`, O-595).
#[derive(Clone, Copy)]
pub(crate) struct Replaced {
    /// The argument that is the target.
    pub(crate) onto: Node,
    /// The source whose property it is.
    pub(crate) at: Node,
    pub(crate) method: SymbolId,
}

/// The first method of the target's type that each source of the call `call`
/// of `Object.assign`, resolved to `signature`, has a property of the name
/// of, by `replaced`, which [`replaced_method`] answers. None where the
/// target is an object literal written there, cast or not: no other value
/// holds it at a type of its own, and what a source writes is held to its
/// members (row `object-assign-member-type`).
pub(crate) fn replaced_methods(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: Node,
    signature: SignatureId,
    mut replaced: impl FnMut(&mut Checker<'_>, TypeId, TypeId) -> Option<SymbolId>,
) -> Vec<Replaced> {
    let mut sources = sources(checker, ast, call, signature).into_iter();
    let Some((onto, target)) = sources.next() else {
        return Vec::new();
    };
    let made = skip_outer_expressions(ast, onto, OuterExpressionKinds::OEK_ALL);
    if made.kind(ast) == SyntaxKind::ObjectLiteralExpression {
        return Vec::new();
    }
    sources
        .filter_map(|(at, source)| {
            let method = replaced(checker, target, source)?;
            Some(Replaced { onto, at, method })
        })
        .collect()
}

/// The first method of a value of the type `target` (of a member of its
/// union, of its base constraint) that an own property of one of `source`
/// has the name of.
pub(crate) fn replaced_method(
    checker: &mut Checker<'_>,
    ast: &Ast,
    target: TypeId,
    source: TypeId,
) -> Option<SymbolId> {
    checker.begin_query();
    let target = checker.get_base_constraint_or_type(target);
    let targets = union_members(checker, target);
    for source in own_parts(checker, source) {
        for property in checker.get_properties_of_type(source).iter().copied() {
            let name = checker.sym(property).name;
            for &target in &targets {
                let member = checker.get_property_of_type(target, &name);
                if member.is_some() && crate::member_rules::is_method(checker, ast, member) {
                    return Some(member);
                }
            }
        }
    }
    None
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

/// What [`misfit`] finds: as [`Misfit`] has it, with the two types.
struct Found {
    kind: Kind,
    property: String,
    onto_property: String,
    written: TypeId,
    member: TypeId,
}

impl Found {
    /// A misfit of the property or the index signature `property`, written
    /// onto the target's of its name.
    fn of_property(kind: Kind, property: String, written: TypeId, member: TypeId) -> Self {
        Self {
            kind,
            onto_property: property.clone(),
            property,
            written,
            member,
        }
    }
}

/// The first property of a source of the type `source`, the argument `at`,
/// that a value of the type `target` does not take. A source that is itself
/// a value of `target` leaves one there, whichever member of a union it is.
fn misfit(
    checker: &mut Checker<'_>,
    ast: &Ast,
    at: Option<Node>,
    source: TypeId,
    target: TypeId,
) -> Option<Found> {
    let targets = union_members(checker, target);
    let mut again = None;
    let sources: Vec<TypeId> = union_members(checker, source)
        .into_iter()
        .filter(|&part| !checker.is_type_assignable_in_profile(part, target))
        .collect();
    for part in sources {
        for own in own_parts(checker, part) {
            let place = Place {
                at,
                whole: target,
                again: &mut again,
            };
            let found = property_misfit(checker, ast, place, own, &targets)
                .or_else(|| signature_misfit(checker, own, &targets));
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

/// Where a source is written.
struct Place<'p> {
    /// The argument that gives it.
    at: Option<Node>,
    /// The type of the target.
    whole: TypeId,
    /// The argument's type with its calls inferred again at that type, once
    /// asked for (O-594).
    again: &'p mut Option<TypeId>,
}

/// The first property of `source`, written at `place`, that a member of its
/// target's union, `targets`, does not take.
fn property_misfit(
    checker: &mut Checker<'_>,
    ast: &Ast,
    place: Place<'_>,
    source: TypeId,
    targets: &[TypeId],
) -> Option<Found> {
    let Place { at, whole, again } = place;
    for property in checker.get_properties_of_type(source).iter().copied() {
        let name = checker.sym(property).name;
        let written = written_type(checker, property);
        for &target in targets {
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
            let mut kind = Kind::Property;
            if let Some(at) = at
                && is_typed_by_context(checker, ast, at, &text)
                && (checker.is_type_comparable_to(member, written)
                    || checker.is_type_comparable_to(written, member))
            {
                // (A call that tells nothing of its value is of `unknown`, and
                // may be a `T | undefined` of its place's `T`.)
                let may_be_missing = checker.ty(written).flags.intersects(TypeFlags::UNKNOWN)
                    || is_missing_untaken(checker, member, written);
                if !may_be_missing {
                    continue;
                }
                let again = *again.get_or_insert_with(|| {
                    let given = given_within(checker, ast, vec![skip_parentheses(ast, at)]);
                    checker.type_inferred_again(at, &given.inferred, whole)
                });
                if !is_missing_in(checker, again, &name, member) {
                    continue;
                }
                kind = Kind::Inferred;
            }
            let property = format!("`{}`", shortened(&text));
            return Some(Found::of_property(kind, property, written, member));
        }
    }
    None
}

/// The type of what a source's `property` writes: of an optional one,
/// without the `undefined` of a value that lacks it.
fn written_type(checker: &mut Checker<'_>, property: SymbolId) -> TypeId {
    let written = checker.get_type_of_symbol(property);
    if checker
        .sym(property)
        .flags
        .intersects(SymbolFlags::OPTIONAL)
    {
        checker.remove_missing_or_undefined_type(written)
    } else {
        written
    }
}

/// The first index signature of `source` that the one of a member of
/// `targets` for its keys does not take.
fn signature_misfit(
    checker: &mut Checker<'_>,
    source: TypeId,
    targets: &[TypeId],
) -> Option<Found> {
    for info in checker.get_index_infos_of_type(source).iter().copied() {
        let (key, written) = {
            let info = checker.index_info(info);
            (info.key_type, info.value_type)
        };
        for &target in targets {
            let member = checker.get_applicable_index_info(target, key);
            if member.is_nil() {
                continue;
            }
            let member = checker.index_info(member).value_type;
            if !takes(checker, member, written) {
                let property = signature_text(checker, key);
                return Some(Found::of_property(
                    Kind::Property,
                    property,
                    written,
                    member,
                ));
            }
        }
    }
    None
}

/// An index signature of keys of the type `key`, as a message names it.
fn signature_text(checker: &mut Checker<'_>, key: TypeId) -> String {
    format!("`[key: {}]`", checker.type_to_string(key))
}

/// O-581: the first member of one of `targets`, the types of the arguments
/// before the source, that an index signature of a source of the type `source`
/// may name, where no member of theirs that it may name takes its value; with
/// that argument's index. Of an array's or a tuple's elements too.
fn named_misfit(
    checker: &mut Checker<'_>,
    ast: &Ast,
    at: Option<Node>,
    source: TypeId,
    targets: &[TypeId],
) -> Option<(usize, Found)> {
    for part in union_members(checker, source) {
        for own in own_parts(checker, part) {
            if checker.get_index_infos_of_type(own).is_empty() {
                continue;
            }
            let mut untaken = None;
            let mut is_taken = false;
            for (index, &target) in targets.iter().enumerate() {
                match named_by(checker, ast, at, (part, own), target) {
                    NamedMembers::None => {}
                    NamedMembers::Take => is_taken = true,
                    NamedMembers::Untaken(found) => {
                        untaken.get_or_insert((index, found));
                    }
                }
            }
            if !is_taken && untaken.is_some() {
                return untaken;
            }
        }
    }
    None
}

/// What the members of a target that a source's index signature may name do
/// with its value.
enum NamedMembers {
    /// It names none.
    None,
    /// One takes it, of each member of a union.
    Take,
    /// None takes it: the first of them.
    Untaken(Found),
}

/// [`NamedMembers`] of the argument type `target`, a union's by its members.
fn named_by(
    checker: &mut Checker<'_>,
    ast: &Ast,
    at: Option<Node>,
    (part, own): (TypeId, TypeId),
    target: TypeId,
) -> NamedMembers {
    let mut is_taken = false;
    let mut names_none = false;
    for member in union_members(checker, target) {
        match named_by_part(checker, ast, at, (part, own), member) {
            NamedMembers::None => names_none = true,
            NamedMembers::Take => is_taken = true,
            NamedMembers::Untaken(found) => {
                // (A source that is a value of the target leaves one there.)
                return if checker.is_type_assignable_in_profile(part, target) {
                    NamedMembers::None
                } else {
                    NamedMembers::Untaken(found)
                };
            }
        }
    }
    if is_taken && !names_none {
        NamedMembers::Take
    } else {
        NamedMembers::None
    }
}

/// [`NamedMembers`] of the type `target`, no union. The source is of the type
/// `part`, whose own properties are `own`'s; those that it names itself it
/// writes itself. An element that the target's signature of
/// numbers gives is a member that a `string` may name, and what the prelude
/// declares of an array is none: a `length` that is no length throws where it
/// is written, and no key is meant for a method.
fn named_by_part(
    checker: &mut Checker<'_>,
    ast: &Ast,
    at: Option<Node>,
    (part, own): (TypeId, TypeId),
    target: TypeId,
) -> NamedMembers {
    let mut untaken = None;
    let is_list = checker.is_array_or_tuple_type(target);
    for member in checker.get_properties_of_type(target).iter().copied() {
        if checker.is_known_symbol(member)
            || checker.is_private_identifier_symbol(member)
            || is_list && checker.is_declared_by_prelude(member)
        {
            continue;
        }
        let name = checker.sym(member).name;
        if checker.get_property_of_type(own, &name).is_some() {
            continue;
        }
        let text = ast.names.text(&name);
        let info = checker.get_applicable_index_info_for_name(own, text);
        if info.is_nil() {
            continue;
        }
        let (key, value) = {
            let info = checker.index_info(info);
            (info.key_type, info.value_type)
        };
        let Some(written) = past_the_named(checker, part, value) else {
            return NamedMembers::None;
        };
        let member = checker.get_write_type_of_symbol(member);
        if takes(checker, member, written) {
            return NamedMembers::Take;
        }
        untaken.get_or_insert_with(|| {
            let name = shortened(&text_of(ast.names.text(&name)));
            (format!("`{name}`"), key, written, member)
        });
    }
    if let Some((written, member)) = elements_of_keys(checker, own, target) {
        if takes(checker, member, written) {
            return NamedMembers::Take;
        }
        untaken.get_or_insert_with(|| {
            let element = signature_text(checker, checker.number_type);
            (element, checker.string_type, written, member)
        });
    }
    let Some((onto_property, key, written, member)) = untaken else {
        return NamedMembers::None;
    };
    if at.is_some_and(|at| keys_fit(checker, ast, at, target)) {
        return NamedMembers::None;
    }
    NamedMembers::Untaken(Found {
        kind: Kind::IndexSignature,
        property: signature_text(checker, key),
        onto_property,
        written,
        member,
    })
}

/// The type of the values that a source of the type `own` has at any
/// `string`, and that of the elements of `target`, where it has a signature
/// of numbers and none of strings, which `signature_misfit` asks.
fn elements_of_keys(
    checker: &mut Checker<'_>,
    own: TypeId,
    target: TypeId,
) -> Option<(TypeId, TypeId)> {
    let [string, number] = [checker.string_type, checker.number_type];
    let written = checker.get_index_info_of_type(own, string);
    let element = checker.get_index_info_of_type(target, number);
    if written.is_nil()
        || element.is_nil()
        || checker.get_index_info_of_type(target, string).is_some()
    {
        return None;
    }
    let written = checker.index_info(written).value_type;
    Some((written, checker.index_info(element).value_type))
}

/// The type of the elements of the source type `part` that none of its
/// properties names, where its index signature has the values `value`: of a
/// tuple those past its first ones, which one of a fixed length has not.
fn past_the_named(checker: &mut Checker<'_>, part: TypeId, value: TypeId) -> Option<TypeId> {
    let tuple = checker.get_base_constraint_or_type(part);
    if !checker.is_tuple_type(tuple) {
        return Some(value);
    }
    let named = checker.target_tuple_type(tuple).fixed_length;
    let rest = checker.get_element_type_of_slice_of_tuple_type(tuple, named, 0, false, false);
    rest.is_some().then_some(rest)
}

/// Whether the index signature of the argument `argument` is of an object
/// literal's computed keys alone, each of a type that says which members of
/// `target` it names, and each value one that they take, where it names any:
/// `{ [k]: v }` of a `k: K` and a `v: S[K]`, or of a `k: "a" | "b"` that names
/// none, whose key TypeScript types as any `string`.
fn keys_fit(checker: &mut Checker<'_>, ast: &Ast, argument: Node, target: TypeId) -> bool {
    let literal = skip_parentheses(ast, argument);
    literal.kind(ast) == SyntaxKind::ObjectLiteralExpression
        && literal.properties(ast).iter().all(|property| {
            let name = property.name(ast);
            if name.is_nil() {
                // (A spread: its value's signature is no key's.)
                return recorded_type(checker, property.expression(ast)).is_some_and(|spread| {
                    union_members(checker, spread)
                        .into_iter()
                        .all(|part| checker.get_index_infos_of_type(part).is_empty())
                });
            }
            if name.kind(ast) != SyntaxKind::ComputedPropertyName {
                return true;
            }
            let key = checker.get_literal_type_from_property_name(name);
            let flags = checker.ty(key).flags;
            if flags.intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE) {
                return true;
            }
            if property.kind(ast) != SyntaxKind::PropertyAssignment
                || flags.intersects(TypeFlags::ANY | TypeFlags::STRING | TypeFlags::NUMBER)
            {
                return false;
            }
            let Some(value) = recorded_type(checker, property.initializer(ast)) else {
                return false;
            };
            let member = checker.get_indexed_access_type_or_undefined(
                target,
                key,
                AccessFlags::WRITING,
                Node::NIL,
                None,
            );
            member.is_some() && checker.is_type_assignable_in_profile(value, member)
                || key_fits(checker, ast, key, target, value)
        })
}

/// Whether the key type `key` says which names it may be, and of the members
/// of `target` so named one takes `value`, or there is none.
fn key_fits(
    checker: &mut Checker<'_>,
    ast: &Ast,
    key: TypeId,
    target: TypeId,
    value: TypeId,
) -> bool {
    let bound = checker.get_base_constraint_or_type(key);
    let mut literals = FxHashSet::default();
    let mut patterns = Vec::new();
    for part in union_members(checker, bound) {
        let flags = checker.ty(part).flags;
        if flags.intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE) {
            literals.insert(checker.get_property_name_from_type_as_name(part));
        } else if flags.intersects(TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING) {
            patterns.push(part);
        } else {
            return false;
        }
    }
    let mut may_name = |checker: &mut Checker<'_>, name: &Name| {
        literals.contains(name)
            || !patterns.is_empty() && {
                let name = checker.get_string_literal_type(&ast.names.text(name));
                patterns
                    .iter()
                    .any(|&pattern| checker.is_type_assignable_to(name, pattern))
            }
    };
    let mut is_named = false;
    for member in checker.get_properties_of_type(target).iter().copied() {
        let name = checker.sym(member).name;
        if may_name(checker, &name) {
            let member = checker.get_write_type_of_symbol(member);
            if takes(checker, member, value) {
                return true;
            }
            is_named = true;
        }
    }
    let element = checker.get_index_info_of_type(target, checker.number_type);
    let names_an_element = element.is_some()
        && (literals
            .iter()
            .any(|name| is_numeric_literal_name(ast.names.text(name)))
            || may_name(checker, &ast.names.intern("0")));
    if names_an_element {
        let element = checker.index_info(element).value_type;
        return takes(checker, element, value);
    }
    !is_named
}

/// Whether a value of `written` may be `undefined` or `null` where the
/// member of the type `member` may not.
fn is_missing_untaken(checker: &mut Checker<'_>, member: TypeId, written: TypeId) -> bool {
    [
        (TypeFlags::UNDEFINED, checker.undefined_type),
        (TypeFlags::NULL, checker.null_type),
    ]
    .into_iter()
    .any(|(kind, missing)| {
        checker.maybe_type_of_kind(written, kind) && !takes(checker, member, missing)
    })
}

/// Whether the property `name` of the type `source`, inferred for the place it
/// goes to, may be `undefined` or `null`, where the member of the type `member`
/// may not: what is `unknown` there too may be either.
fn is_missing_in(checker: &mut Checker<'_>, source: TypeId, name: &Name, member: TypeId) -> bool {
    union_members(checker, source).into_iter().any(|part| {
        let property = checker.get_property_of_type(part, name);
        property.is_some() && {
            let written = written_type(checker, property);
            checker.ty(written).flags.intersects(TypeFlags::UNKNOWN)
                || is_missing_untaken(checker, member, written)
        }
    })
}

/// Whether the type of the property `name` of the argument `argument` is one
/// that the place it goes to would have given it and that checking the
/// argument again does not: the value has a call whose type arguments
/// TypeScript inferred (`new Map()`, `ids.map((id) => ({ id }))`),
/// which keeps those it resolved first, or a function, which keeps its return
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
    let given = given_within(checker, ast, pending);
    given.has_function || given.has_call
}

/// What gives a value that the place it goes to has a part in the type of
/// ([`given_within`]).
#[derive(Default)]
struct Given {
    /// Whether a function is the value, or a part of it.
    has_function: bool,
    /// Whether a call whose type arguments TypeScript inferred is.
    has_call: bool,
    /// Such calls, with those that give their arguments (`id(made())`); the
    /// functions with no return type written among the arguments, and what
    /// each returns (`run(() => made())`): what is inferred again with the
    /// place's type.
    inferred: Vec<Node>,
}

/// The type of the expression `value` as if it were written where a value of
/// `place` goes: its literals are typed by it, and its calls infer their type
/// arguments with it.
pub(crate) fn type_as_given_to(
    checker: &mut Checker<'_>,
    ast: &Ast,
    value: Node,
    place: TypeId,
) -> TypeId {
    let given = given_within(checker, ast, vec![skip_parentheses(ast, value)]);
    checker.type_inferred_again(value, &given.inferred, place)
}

/// What gives the values of `pending`, expressions and the properties of
/// object literals.
fn given_within(checker: &mut Checker<'_>, ast: &Ast, values: Vec<Node>) -> Given {
    let mut given = Given::default();
    // (Each with whether it is of a call's argument.)
    let mut pending: Vec<(Node, bool)> = values.into_iter().map(|value| (value, false)).collect();
    // An explicit stack: a literal nests as deep as the parser allows.
    while let Some((node, is_argument)) = pending.pop() {
        let mut parts = Vec::new();
        let mut are_arguments = is_argument;
        match node.kind(ast) {
            SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration
                if is_argument =>
            {
                if node.type_(ast).is_nil() {
                    parts = returned_by(ast, node);
                    given.inferred.push(node);
                    given.inferred.extend(&parts);
                }
            }
            SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor => given.has_function = true,
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                if is_inferred(checker, node) {
                    given.has_call = true;
                    given.inferred.push(node);
                    parts = node.arguments(ast).to_vec();
                    are_arguments = true;
                }
            }
            SyntaxKind::PropertyAssignment => parts.push(node.initializer(ast)),
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AwaitExpression => parts.push(node.expression(ast)),
            SyntaxKind::ObjectLiteralExpression => parts = node.properties(ast).to_vec(),
            SyntaxKind::ArrayLiteralExpression => parts = node.elements(ast).to_vec(),
            SyntaxKind::ConditionalExpression => {
                parts = vec![node.when_true(ast), node.when_false(ast)];
            }
            SyntaxKind::BinaryExpression => parts = vec![node.left(ast), node.right(ast)],
            _ => {}
        }
        pending.extend(parts.into_iter().map(|part| (part, are_arguments)));
    }
    given
}

/// The expressions that the function `function` returns: its body, or those
/// of its `return` statements.
fn returned_by(ast: &Ast, function: Node) -> Vec<Node> {
    let body = function.body(ast);
    if body.is_nil() {
        return Vec::new();
    }
    if !is_block(ast, body) {
        return vec![body];
    }
    let mut found = Vec::new();
    for_each_return_statement(ast, body, |statement| {
        let returned = statement.expression(ast);
        if returned.is_some() {
            found.push(returned);
        }
        false
    });
    found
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

/// Whether the value of `Object.assign`, received at a function type of the
/// signature `target` as its overload `instance`, is no function of that
/// type by the rows of its calls: what a caller that passes `target`'s
/// parameters gets is not of `target`'s result (O-215 to O-217), a source
/// writes what a member of an argument before it does not take
/// ([`misfits`]) or a method of the target's ([`replaced_methods`]), a
/// parameter's type is not known ([`is_open`]), the result
/// has a method of an interface's source
/// (O-169), or the target is the `console` (O-151).
pub(crate) fn is_mistyped_at(
    checker: &mut Checker<'_>,
    ast: &Ast,
    instance: SignatureId,
    target: SignatureId,
) -> bool {
    let passed: Vec<TypeId> = (0..checker.get_parameter_count(target))
        .map(|position| checker.get_type_at_position(target, position))
        .collect();
    // (Row `builtin-namespace-write`, O-151: the other namespaces are no
    // values.)
    let console = crate::namespace_rules::global_value(checker, "console")
        .map(|console| checker.get_type_of_symbol(console));
    if console.is_some() && passed.first().copied() == console {
        return true;
    }
    // Of a parameter whose type is an enclosing function's type parameter,
    // or built from one, no rule reads what an instance passes (a string,
    // a class's instance).
    if passed.iter().any(|&argument| is_open(checker, argument)) {
        return true;
    }
    if let Some((&onto, sources)) = passed.split_first()
        && sources
            .iter()
            .any(|&source| replaced_method(checker, ast, onto, source).is_some())
    {
        return true;
    }
    let mut before: Vec<TypeId> = Vec::with_capacity(passed.len());
    for &argument in &passed {
        if before
            .iter()
            .any(|&held| misfit(checker, ast, None, argument, held).is_some())
            || named_misfit(checker, ast, None, argument, &before).is_some()
        {
            return true;
        }
        let own = if before.is_empty() {
            argument
        } else {
            let own = own_parts(checker, argument);
            checker.get_union_type_exported(&own)
        };
        before.push(own);
    }
    let result = checker.get_return_type_of_signature(target);
    // (Of the rest signature the result is an `any`, as its calls' is.)
    if checker.ty(result).flags.intersects(TypeFlags::VOID)
        || checker.signature_has_rest_parameter(instance)
    {
        return false;
    }
    let parts = checker.assigned_parts(instance);
    let value = checker.get_intersection_type(&parts);
    if !checker.is_type_assignable_in_profile(value, result) {
        return true;
    }
    let Some((&onto, sources)) = passed.split_first() else {
        return false;
    };
    sources.iter().any(|&source| {
        let bound = checker.get_base_constraint_or_type(source);
        union_members(checker, bound)
            .into_iter()
            .any(|part| adds_an_interfaces_method(checker, part, onto))
    })
}

/// Whether a member of the type `t` is a type parameter, or a type whose
/// members one decides (`U`, `U & { a: number }`, `U["a"]`).
fn is_open(checker: &mut Checker<'_>, t: TypeId) -> bool {
    union_members(checker, t).into_iter().any(|member| {
        checker.ty(member).flags.intersects(TypeFlags::INSTANTIABLE)
            || checker.is_generic_object_type(member)
    })
}

/// Whether `source` is an interface that declares a method or an accessor
/// that a value of `target` has not: the class of a value held at it may
/// declare it, whose own properties alone are copied.
fn adds_an_interfaces_method(checker: &mut Checker<'_>, source: TypeId, target: TypeId) -> bool {
    let symbol = checker.ty(source).symbol;
    let is_interface =
        symbol.is_some() && checker.sym(symbol).flags.intersects(SymbolFlags::INTERFACE);
    is_interface
        && checker
            .get_properties_of_type(source)
            .iter()
            .any(|&member| {
                let (name, flags) = {
                    let symbol = checker.sym(member);
                    (symbol.name, symbol.flags)
                };
                flags.intersects(SymbolFlags::METHOD | SymbolFlags::ACCESSOR)
                    && checker.get_property_of_type(target, &name).is_nil()
            })
}
