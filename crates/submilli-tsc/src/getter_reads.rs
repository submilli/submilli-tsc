//! Reads through a getter (row `getter-narrowing`, O-38): each runs the
//! getter, whose value may differ, so a value past a test may be of the
//! type before it.
//!
//! The rule of the row (`narrowing_rules`) accepts such a read where its
//! use takes the type before the test, and the lowering reads it at that
//! type where the narrowed one would decide what runs: the left operand of
//! an `&&`, `||` or `??`, which TypeScript's narrowed type may leave the
//! right operand out of (`c.g ?? "d"`); the operand of a cast to a
//! primitive's type, which is then checked (`c.g as string`); the receiver
//! of a field the types before the test share, by its name, a literal key or
//! a pattern (`c.s.k`, `c.s["k"]`, `const { k } = c.s`); and what each of
//! these takes of the value past a `!`, a `satisfies`, a comma or such an
//! operator (`(c.s ?? d).k`, I-857). Both ask [`taken`], so that what the one
//! accepts the other lowers.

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

use crate::ast::Ast;
use crate::narrowing_rules::{is_access, is_path_step, parts};
use crate::prelude::{
    AssignmentKind, Checker, ModifierFlags, Name, Node, ObjectFlags, SymbolFlags, SymbolId,
    SyntaxKind, TypeFacts, TypeFlags, TypeId, UnionReduction, get_assignment_target_kind,
    get_source_file_of_node, is_const_type_reference, is_external_module, is_optional_chain,
    is_string_literal_like, skip_parentheses,
};
use crate::sources::Files;

/// The getters that the accesses of a program read.
#[derive(Default)]
pub(crate) struct Getters {
    /// Of an access, the getter its path goes through, if any.
    paths: FxHashMap<Node, Option<SymbolId>>,
    /// Whether a member read on a receiver's type is a getter's.
    accessors: FxHashMap<(TypeId, SymbolId), bool>,
}

/// The type an expression is lowered at in place of the recorded one, and
/// the member an access then names.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taken {
    pub(crate) node: Node,
    pub(crate) ty: TypeId,
    pub(crate) member: Option<SymbolId>,
}

impl Getters {
    /// The getter that the path of the access `node` goes through, the
    /// nearest to the read; each access asked once.
    pub(crate) fn of_path(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        node: Node,
    ) -> Option<SymbolId> {
        let mut asked = Vec::new();
        let mut at = node;
        let below = loop {
            if is_access(ast, at) {
                if let Some(&known) = self.paths.get(&at) {
                    break known;
                }
                asked.push(at);
            } else if !is_path_step(ast, at) {
                break None;
            }
            at = at.expression(ast);
        };
        let mut found = below;
        for access in asked.into_iter().rev() {
            if let Some(own) = self.own(checker, ast, files, access) {
                found = Some(own);
            }
            self.paths.insert(access, found);
        }
        found
    }

    /// The getter the access `node` itself reads.
    fn own(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        node: Node,
    ) -> Option<SymbolId> {
        let facts = checker.typed_facts();
        let member = facts.expression(node).and_then(|facts| facts.symbol)?;
        let receiver = facts
            .expression(skip_parentheses(ast, node.expression(ast)))
            .map(|facts| facts.ty);
        self.is_getter(checker, ast, files, receiver, member)
            .then_some(member)
    }

    /// Whether the member `member`, read on a value of the type `receiver`,
    /// is a getter's: of an accessor's declaration (a `get`, an
    /// auto-accessor) in a class, an interface or a type, or in an object
    /// literal where the receiver is that literal's object (a spread of it
    /// copies the value). One of the global scope (`Map.size`) runs no code
    /// of the program and gives the same value until a call, past which the
    /// back end checks a path's read (O-136): it is a property's.
    pub(crate) fn is_getter(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        receiver: Option<TypeId>,
        member: SymbolId,
    ) -> bool {
        let key = (receiver.unwrap_or(TypeId::NIL), member);
        if let Some(&known) = self.accessors.get(&key) {
            return known;
        }
        let holders: Vec<Node> = checker
            .sym(member)
            .declarations
            .iter()
            .filter(|declaration| {
                (declaration.kind(ast) == SyntaxKind::GetAccessor
                    || declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                        && declaration
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::ACCESSOR))
                    && !is_of_global_scope(ast, files, **declaration)
            })
            .map(|declaration| declaration.parent(ast))
            .collect();
        let getter = !holders.is_empty()
            && receiver.is_none_or(|receiver| holds_accessor(checker, receiver, &holders));
        self.accessors.insert(key, getter);
        getter
    }
}

/// Whether a value of `receiver` has the accessor that one of
/// `holders` declares, and no copy of its value: a part of the type is
/// no object literal's, or is the literal that declares it.
fn holds_accessor(checker: &Checker<'_>, receiver: TypeId, holders: &[Node]) -> bool {
    let mut pending = vec![receiver];
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let inner = parts(checker, ty);
        if !inner.is_empty() {
            pending.extend(inner);
            continue;
        }
        let data = checker.ty(ty);
        let symbol = data.symbol;
        // (A variable's literal is widened, which keeps its symbol
        // alone.)
        let literal = data
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL | ObjectFlags::OBJECT_REST_TYPE)
            || symbol.is_some()
                && checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::OBJECT_LITERAL);
        if !literal {
            return true;
        }
        if symbol.is_some()
            && checker
                .sym(symbol)
                .declarations
                .iter()
                .any(|declaration| holders.contains(declaration))
        {
            return true;
        }
    }
    false
}

/// Whether the runtime's global scope declares `declaration`: a file that is
/// neither the caller's nor a package's module.
pub(crate) fn is_of_global_scope(ast: &Ast, files: &Files<'_>, declaration: Node) -> bool {
    let file = get_source_file_of_node(ast, declaration);
    file.is_some() && !files.is_source(file) && !is_external_module(ast, file)
}

/// What the narrowed read `node` of a getter is lowered at where its use
/// is one that the narrowed type would decide (the module documentation):
/// itself at the type before the test, with what its value goes through (a
/// parenthesis, a `!`, a `satisfies`, a comma, the operators whose type that
/// changes) and the cast or the member at the end. `None` where the use is
/// another, or does not take that type. Bounded by the source's nesting.
pub(crate) fn taken(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> Option<Vec<Taken>> {
    if !is_access(ast, node)
        || is_optional_chain(ast, node)
        || get_assignment_target_kind(ast, node) != AssignmentKind::NONE
    {
        return None;
    }
    let facts = checker.typed_facts().expression(node).copied()?;
    // (An access by a key is narrowed as its member's type is read.)
    let before = match facts.symbol {
        Some(symbol) if facts.narrowed_inside => Some(checker.get_type_of_symbol(symbol)),
        _ => facts.declared,
    };
    let declared = before.filter(|&declared| declared != facts.ty)?;
    // (An `any` a variable's assignments type tells no value's type.)
    if checker.ty(declared).flags.intersects(TypeFlags::ANY) {
        return None;
    }
    let at = |node, ty| Taken {
        node,
        ty,
        member: None,
    };
    let recorded =
        |checker: &Checker<'_>, node| checker.typed_facts().expression(node).map(|facts| facts.ty);
    let mut taken = vec![at(node, declared)];
    let (mut value, mut ty) = (node, declared);
    // Whether an operator took the value: its own check is the use then.
    let mut operated = false;
    loop {
        let place = value.parent(ast);
        ty = match place.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => ty,
            SyntaxKind::NonNullExpression => checker.get_non_nullable_type(ty),
            SyntaxKind::BinaryExpression
                if place.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                    && place.right(ast) == value =>
            {
                ty
            }
            SyntaxKind::BinaryExpression if place.left(ast) == value => {
                let token = place.operator_token(ast).kind(ast);
                let right = recorded(checker, skip_parentheses(ast, place.right(ast)));
                let (Some(left), Some(right), Some(own)) = (
                    given_on(checker, token, ty),
                    right,
                    recorded(checker, place),
                ) else {
                    break;
                };
                operated = true;
                let joined = checker.get_union_type(&[left, right]);
                if joined == own {
                    break;
                }
                joined
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                let target = recorded(checker, place)?;
                if !is_const_type_reference(ast, place.type_(ast)) && is_primitive(checker, target)
                {
                    taken.push(at(place, target));
                    return Some(taken);
                }
                break;
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if place.expression(ast) == value =>
            {
                if let Some((member, own)) = shared_member(checker, ast, place, ty) {
                    taken.push(Taken {
                        node: place,
                        ty: own,
                        member: Some(member),
                    });
                    return Some(taken);
                }
                break;
            }
            SyntaxKind::VariableDeclaration
                if place.initializer(ast) == value
                    && shares_pattern(checker, ast, place.name(ast), (ty, facts.ty)) =>
            {
                return Some(taken);
            }
            _ => break,
        };
        taken.push(at(place, ty));
        value = place;
    }
    operated.then_some(taken)
}

/// The member that `access`, only read, names of a receiver of the type
/// `receiver`, by an identifier or a literal key, where it has the type
/// TypeScript gives the access: one that every value of the type has.
fn shared_member(
    checker: &mut Checker<'_>,
    ast: &Ast,
    access: Node,
    receiver: TypeId,
) -> Option<(SymbolId, TypeId)> {
    if get_assignment_target_kind(ast, access) != AssignmentKind::NONE
        || !is_plain_read(ast, access)
        || checker.get_non_nullable_type(receiver) != receiver
    {
        return None;
    }
    let name = member_key(ast, access)?;
    let facts = checker.typed_facts().expression(access).copied()?;
    let member = checker.get_property_of_type(receiver, &name);
    (member.is_some() && checker.get_type_of_symbol(member) == facts.ty)
        .then_some((member, facts.ty))
}

/// The name of the member that `access` reads: an identifier's, or a
/// string's that keys it.
pub(crate) fn member_key(ast: &Ast, access: Node) -> Option<Name> {
    let key = match access.kind(ast) {
        SyntaxKind::PropertyAccessExpression => {
            Some(access.name(ast)).filter(|name| name.kind(ast) == SyntaxKind::Identifier)
        }
        SyntaxKind::ElementAccessExpression => Some(access.argument_expression(ast))
            .filter(|key| key.is_some() && is_string_literal_like(ast, *key)),
        _ => None,
    }?;
    Some(key.text_name(ast))
}

/// Whether the object pattern `pattern` takes of a value of the first type of
/// `types` the members it takes of the second, the one TypeScript narrows
/// it to: each named there, of the same type, with no pattern within.
pub(crate) fn shares_pattern(
    checker: &mut Checker<'_>,
    ast: &Ast,
    pattern: Node,
    (ty, narrowed): (TypeId, TypeId),
) -> bool {
    pattern.kind(ast) == SyntaxKind::ObjectBindingPattern
        && checker.get_non_nullable_type(ty) == ty
        && pattern.elements(ast).iter().all(|element| {
            let name = element.name(ast);
            let key = if element.property_name(ast).is_some() {
                element.property_name(ast)
            } else {
                name
            };
            if element.dot_dot_dot_token(ast).is_some()
                || name.kind(ast) != SyntaxKind::Identifier
                || key.kind(ast) != SyntaxKind::Identifier && !is_string_literal_like(ast, key)
            {
                return false;
            }
            let key = key.text_name(ast);
            let member = checker.get_property_of_type(ty, &key);
            let own = checker.get_property_of_type(narrowed, &key);
            member.is_some()
                && own.is_some()
                && checker.get_type_of_symbol(member) == checker.get_type_of_symbol(own)
        })
}

/// What the `&&`, `||` or `??` `token` gives on of a left operand of the type
/// `left`, as the checker types it (a `number` whole: row `and-falsy-operand`);
/// `None` of another operator.
fn given_on(checker: &mut Checker<'_>, token: SyntaxKind, left: TypeId) -> Option<TypeId> {
    match token {
        SyntaxKind::QuestionQuestionToken => Some(checker.get_non_nullable_type(left)),
        SyntaxKind::BarBarToken => {
            let truthy = checker.remove_definitely_falsy_types(left);
            Some(checker.get_non_nullable_type(truthy))
        }
        SyntaxKind::AmpersandAmpersandToken => Some(checker.hook_and_falsy_operand(left)),
        _ => None,
    }
}

/// The type of the `&&`, `||` or `??` `token` of operands of the types `left`
/// and `right`, as the checker types it
/// (`checkBinaryLikeExpressionWorker`): the left one's alone where it leaves
/// the right one out; `None` of another operator.
pub(crate) fn operator_type(
    checker: &mut Checker<'_>,
    token: SyntaxKind,
    left: TypeId,
    right: TypeId,
) -> Option<TypeId> {
    let given = given_on(checker, token, left)?;
    let goes_on = match token {
        SyntaxKind::QuestionQuestionToken => TypeFacts::EQ_UNDEFINED_OR_NULL,
        SyntaxKind::BarBarToken => TypeFacts::FALSY,
        _ => TypeFacts::TRUTHY,
    };
    if !checker.has_type_facts(left, goes_on) {
        return Some(left);
    }
    let members = [given, right];
    Some(if token == SyntaxKind::AmpersandAmpersandToken {
        checker.get_union_type(&members)
    } else {
        checker.get_union_type_ex(&members, UnionReduction::SUBTYPE, None, TypeId::NIL)
    })
}

/// Whether every value of `ty` is a primitive, which a checked cast tells.
fn is_primitive(checker: &Checker<'_>, ty: TypeId) -> bool {
    let members = if checker.ty(ty).flags.intersects(TypeFlags::UNION) {
        parts(checker, ty)
    } else {
        vec![ty]
    };
    members.into_iter().all(|member| {
        let flags = checker.ty(member).flags;
        flags.intersects(TypeFlags::PRIMITIVE) && !flags.intersects(TypeFlags::NEVER)
    })
}

/// Whether the member access `access` is a value read: no callee, and
/// nothing a `delete` or a further step narrows.
fn is_plain_read(ast: &Ast, access: Node) -> bool {
    let mut value = access;
    let mut parent = access.parent(ast);
    while matches!(
        parent.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        value = parent;
        parent = parent.parent(ast);
    }
    match parent.kind(ast) {
        SyntaxKind::DeleteExpression => false,
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => parent.expression(ast) != value,
        SyntaxKind::TaggedTemplateExpression => parent.tag(ast) != value,
        _ => true,
    }
}
