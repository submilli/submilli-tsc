//! A circular read as a condition's test (`checkTestingKnownTruthyType` at
//! the read's resolved type, TS2774): a function the branch it guards does
//! not use (INT-095, I-461).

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

use crate::ast::Ast;
use crate::prelude::{
    Checker, Node, SignatureKind, SymbolId, SyntaxKind, TypeFacts, TypeFlags, TypeId,
};

use super::{Retyped, Step, skip_parentheses};

/// The condition, of `value`, of the conditional `conditional`, by
/// `checkTruthinessOfType` (any value but `void`, TS1345) and
/// `checkTestingKnownTruthyType` at the resolved type (TS2774: a function
/// the condition tests with no use of it in the branch it guards);
/// `retyped`, the nodes on the way, give a property's read its property.
pub(super) fn truthiness_step(
    checker: &mut Checker<'_>,
    ast: &Ast,
    conditional: Node,
    value: TypeId,
    retyped: &[Retyped],
) -> Step {
    if checker.ty(value).flags.intersects(TypeFlags::VOID) {
        return Step::Rejected(super::Rejection::Void);
    }
    if known_truthy_error(
        checker,
        ast,
        conditional.condition(ast),
        conditional.when_true(ast),
        value,
        retyped,
    ) {
        return Step::Rejected(super::Rejection::UncalledFunction);
    }
    Step::Decided(true)
}

/// Whether `checkTestingKnownTruthyType` reports an error at the condition
/// `condition`, of `value`, which guards `body` (strict null checks only;
/// `submilli` mode, where the rule runs, sets them): a function of no use
/// in `body` (TS2774). The tested name's
/// symbol is the circular read's variable or, of a property read off it,
/// the property `retyped` gives (the index signature's, where it reads
/// one, as `getSymbolAtLocation` finds it); a name in `body` the check left
/// unresolved (a member of another circular read) matches by its text.
/// (The pin's other cases are none here: an enum's member read off its
/// enum, TS2845, and a property read off a cast are read off no circular
/// read's chain, whose casts decide their place.)
fn known_truthy_error(
    checker: &mut Checker<'_>,
    ast: &Ast,
    condition: Node,
    body: Node,
    value: TypeId,
    retyped: &[Retyped],
) -> bool {
    if !checker.strict_null_checks {
        return false;
    }
    if !checker.has_type_facts(value, TypeFacts::TRUTHY) {
        return false;
    }
    // (A promise, TS2801, is none: the prelude declares no `Promise`.)
    if checker
        .get_signatures_of_type(value, SignatureKind::CALL)
        .is_empty()
    {
        return false;
    }
    let location = skip_parentheses(ast, condition);
    let tested = match location.kind(ast) {
        SyntaxKind::Identifier => {
            resolved_symbol(checker, location).map(|symbol| (location, symbol))
        }
        SyntaxKind::PropertyAccessExpression => tested_property(checker, ast, location, retyped)
            .map(|symbol| (location.name(ast), symbol)),
        _ => None,
    };
    let Some((tested, symbol)) = tested else {
        return false;
    };
    // (A binary chain's use, `isSymbolUsedInBinaryExpressionChain`, is an
    // `&&`'s: a condition's parent is no binary expression.)
    !is_used_in_body(checker, ast, location, body, tested, symbol)
}

/// The symbol of the property the read `access`, on the circular read's
/// chain, reads: `retyped`'s property, or the index signature's symbol
/// where its receiver reads one (`getApplicableIndexSymbol`).
fn tested_property(
    checker: &mut Checker<'_>,
    ast: &Ast,
    access: Node,
    retyped: &[Retyped],
) -> Option<SymbolId> {
    let of = |node: Node| retyped.iter().find(|retyped| retyped.node == node).copied();
    if let Some(property) = of(access).and_then(|retyped| retyped.symbol) {
        return Some(property);
    }
    let receiver = of(skip_parentheses(ast, access.expression(ast)))?;
    member_of(checker, ast, receiver.ty, access)
}

/// `isSymbolUsedInConditionBody`: whether a name in `body` is of
/// `symbol`, the symbol of `tested` (the condition `location` itself, or
/// its property's name), on the same receiver's chain. Symbols are those
/// TypeScript finds at the resolved type (`getSymbolAtLocation`): the
/// check's, where it resolved them, and, of a member it did not (its
/// receiver another circular read, typed `any` there), the member its
/// receiver's resolved type has ([`member_symbol`]), with no lookup that
/// would check a node again. An explicit stack: a body nests as deep as
/// the parser allows.
fn is_used_in_body(
    checker: &mut Checker<'_>,
    ast: &Ast,
    location: Node,
    body: Node,
    tested: Node,
    symbol: SymbolId,
) -> bool {
    // (Each member's type at the resolved type found once for the walk: a
    // chain left unresolved is resolved once, not once per name in it.)
    let mut types = Types::default();
    // (A node's children pushed so that they pop in source order, as
    // `ForEachChild` visits them: the first use ends the walk before a
    // later sibling's subtree is entered.)
    let push_children = |node: Node, stack: &mut Vec<Node>| {
        let start = stack.len();
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if let Some(children) = stack.get_mut(start..) {
            children.reverse();
        }
    };
    // (The body's children, not the body itself: `body.ForEachChild`.)
    let mut stack = Vec::new();
    push_children(body, &mut stack);
    while let Some(node) = stack.pop() {
        if node.kind(ast) == SyntaxKind::Identifier
            && name_symbol(checker, ast, node, &mut types) == Some(symbol)
        {
            if location.kind(ast) == SyntaxKind::Identifier {
                return true;
            }
            if same_chain(
                checker,
                ast,
                tested.parent(ast),
                node.parent(ast),
                &mut types,
            ) {
                return true;
            }
        }
        push_children(node, &mut stack);
    }
    false
}

/// The symbol of the name `node` at the resolved type: a member's name the
/// member's ([`member_symbol`]); a shorthand property's name the property's
/// (`getSymbolAtLocation`), which no tested name is; another name the
/// check's.
fn name_symbol(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    types: &mut Types,
) -> Option<SymbolId> {
    let parent = node.parent(ast);
    if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment && parent.name(ast) == node {
        return None;
    }
    if parent.kind(ast) == SyntaxKind::PropertyAccessExpression && parent.name(ast) == node {
        return member_symbol(checker, ast, parent, types);
    }
    resolved_symbol(checker, node)
}

/// `isSymbolUsedInConditionBody`'s walk down the tested chain `tested` and
/// a use's chain `used` together: the same members to the same variable.
/// (The pin's `this` arm is none here: the tested chain's root is the
/// circular read's name.)
fn same_chain(
    checker: &mut Checker<'_>,
    ast: &Ast,
    mut tested: Node,
    mut used: Node,
    types: &mut Types,
) -> bool {
    // (Bounded by the chains' nesting.)
    loop {
        match (tested.kind(ast), used.kind(ast)) {
            (SyntaxKind::Identifier, SyntaxKind::Identifier) => {
                let tested_symbol = resolved_symbol(checker, tested);
                return tested_symbol.is_some() && tested_symbol == resolved_symbol(checker, used);
            }
            (SyntaxKind::PropertyAccessExpression, SyntaxKind::PropertyAccessExpression) => {
                let tested_symbol = member_symbol(checker, ast, tested, types);
                if tested_symbol.is_none()
                    || tested_symbol != member_symbol(checker, ast, used, types)
                {
                    return false;
                }
                tested = tested.expression(ast);
                used = used.expression(ast);
            }
            // (The pin's arm, never met: a tested chain through a call is
            // a callee's place, which no criterion decides.)
            (SyntaxKind::CallExpression, SyntaxKind::CallExpression) => {
                tested = tested.expression(ast);
                used = used.expression(ast);
            }
            _ => return false,
        }
    }
}

/// The member the read `access` reads at the resolved type: the check's,
/// where it resolved it; otherwise the one its receiver's type there has
/// ([`resolved_type`]), or the index signature's symbol where it reads one
/// (`getSymbolAtLocation`'s `getApplicableIndexSymbol`).
fn member_symbol(
    checker: &mut Checker<'_>,
    ast: &Ast,
    access: Node,
    types: &mut Types,
) -> Option<SymbolId> {
    if let Some(symbol) = resolved_symbol(checker, access) {
        return Some(symbol);
    }
    let receiver = resolved_type(checker, ast, access.expression(ast), types)?;
    member_of(checker, ast, receiver, access)
}

/// The member of a value of `receiver` the read `access` names: its
/// property, or the symbol of the index signature that reads the name.
fn member_of(
    checker: &mut Checker<'_>,
    ast: &Ast,
    receiver: TypeId,
    access: Node,
) -> Option<SymbolId> {
    let apparent = checker.get_apparent_type_exported(receiver);
    let name = crate::sources::text_of(access.name(ast).text(ast));
    let property = checker.get_property_of_type_exported(apparent, &name);
    if !property.is_nil() {
        return Some(property);
    }
    let key = checker.get_literal_type_from_property_name(access.name(ast));
    Some(checker.get_applicable_index_symbol(apparent, key)).filter(|symbol| !symbol.is_nil())
}

/// The types at the resolved type of the expressions a walk asked of
/// ([`resolved_type`]), by node.
type Types = FxHashMap<Node, Option<TypeId>>;

/// The type of the expression `node` at the resolved type: through its
/// parentheses, a circular read's variable's resolved type, a member's of
/// the member its receiver's has (one chain, walked from its root or from
/// the deepest node `types` knows, each node's type kept there), or what the
/// check recorded.
fn resolved_type(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    types: &mut Types,
) -> Option<TypeId> {
    let mut chain = Vec::new();
    let mut at = skip_parentheses(ast, node);
    let mut known = None;
    while at.kind(ast) == SyntaxKind::PropertyAccessExpression
        && checker
            .typed_facts()
            .expression(at)
            .is_none_or(|facts| checker.ty(facts.ty).flags.intersects(TypeFlags::ANY))
    {
        if let Some(ty) = types.get(&at) {
            known = Some(*ty);
            break;
        }
        chain.push(at);
        at = skip_parentheses(ast, at.expression(ast));
    }
    let mut ty = match known {
        Some(ty) => ty,
        None => root_type(checker, at),
    };
    for access in chain.into_iter().rev() {
        ty = ty.and_then(|receiver| member_type(checker, ast, receiver, access));
        types.insert(access, ty);
    }
    ty
}

/// The type at the resolved type of the root `node` of a member chain: a
/// circular read's variable's resolved type (recorded `any` with no
/// declared type), or what the check recorded.
fn root_type(checker: &mut Checker<'_>, node: Node) -> Option<TypeId> {
    let facts = checker.typed_facts().expression(node).copied()?;
    Some(match (facts.declared, facts.symbol) {
        (None, Some(symbol)) if checker.ty(facts.ty).flags.intersects(TypeFlags::ANY) => {
            checker.get_type_of_symbol(symbol)
        }
        _ => facts.ty,
    })
}

/// The type of the member the read `access` names of a value of
/// `receiver`: its property's, or the index signature's that reads the
/// name.
fn member_type(
    checker: &mut Checker<'_>,
    ast: &Ast,
    receiver: TypeId,
    access: Node,
) -> Option<TypeId> {
    let apparent = checker.get_apparent_type_exported(receiver);
    let name = crate::sources::text_of(access.name(ast).text(ast));
    let property = checker.get_property_of_type_exported(apparent, &name);
    if !property.is_nil() {
        return Some(checker.get_type_of_symbol(property));
    }
    let info = checker.get_applicable_index_info_for_name(apparent, &name);
    (!info.is_nil()).then(|| checker.index_info(info).value_type)
}

/// The symbol the check resolved the name or the member read `node` to, as
/// its facts record it (no lookup).
fn resolved_symbol(checker: &Checker<'_>, node: Node) -> Option<SymbolId> {
    checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.symbol)
        .filter(|symbol| !symbol.is_nil())
}
