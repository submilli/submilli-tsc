//! Whether the use of a read accepts the type the rule gives it (O-37,
//! O-38, O-39): a read whose narrowing the profile does not take has the
//! type before it, and the program is TypeScript's as long as what the
//! read is used for takes that type too (`squares[a] === squares[b]`, an
//! argument of a parameter of the element's type). Only a use that needs
//! the narrowed type is rejected.
//!
//! The answer is TypeScript's for the wider type where the use's check is
//! one relation (an argument, a return, an assignment); a use whose type
//! flows on into an inferred type (an unannotated `const`, an unannotated
//! function's `return`) needs the narrowed one, as the program after it
//! was checked at that type. What TypeScript reads off the narrowed type
//! besides the use's own check decides too, and such a use is accepted
//! only where the wider type gives the same: a value narrowed by the
//! read's type (`y === xs[0]`, [`takes_equality`]), a `switch` that its
//! cases exhaust ([`exhausts`]), the other operand of a `+`, itself such a
//! read ([`is_sure_string`]), the variables of a pattern that takes the
//! value apart, and those TypeScript types by what is stored in them
//! ([`store_takes`]).
//!
//! Each relation asked is the profile's (`is_type_assignable_in_profile`):
//! the strict check ran on the narrowed type alone. And a use TypeScript
//! proves by the narrowed type is no acceptance: a cast to a type the wider
//! one is not proven of, an operator it decides ([`decided`]), one on a
//! read of `never`, a write through the narrowed receiver.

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

use super::Rules;
use crate::ast::Ast;
use crate::prelude::{
    AssignmentKind, Checker, ContextFlags, Node, SymbolFlags, SyntaxKind, TypeData, TypeFacts,
    TypeFlags, TypeId, get_assignment_target_kind, get_containing_function,
    get_source_file_of_node, is_const_type_reference, is_optional_chain, skip_parentheses,
};

/// How far a value flows up through the expressions that hold it
/// ([`accepts`]): past it the use needs the narrowed type (an over-refusal
/// of nestings no program writes).
const STEPS: usize = 64;

/// Whether the use of the read `node` accepts the type `ty` in place of
/// `narrowed`, the one the check recorded.
pub(super) fn accepts(
    rules: &mut Rules<'_, '_, '_>,
    ast: &Ast,
    node: Node,
    ty: TypeId,
    narrowed: TypeId,
) -> bool {
    // (An `any`, the type of a variable TypeScript types by its
    // assignments, is assignable to anything: no answer.)
    if rules.checker.ty(ty).flags.intersects(TypeFlags::ANY) {
        return false;
    }
    let read = Read { node, declared: ty };
    let mut at = node;
    let mut ty = ty;
    // Whether `at` is a literal that holds the value.
    let mut in_literal = false;
    for _ in 0..STEPS {
        let recorded = recorded(rules.checker, at);
        if !in_literal && recorded == Some(ty) {
            return true;
        }
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression => at = parent,
            SyntaxKind::NonNullExpression if !in_literal => {
                ty = rules.checker.get_non_nullable_type(ty);
                at = parent;
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression if !in_literal => {
                // (Any other cast is checked, or not, by the narrowed type.)
                let Some(target) = self::recorded(rules.checker, parent) else {
                    return false;
                };
                return !is_const_type_reference(ast, parent.type_(ast))
                    && rules.checker.is_type_assignable_in_profile(ty, target);
            }
            SyntaxKind::ExpressionStatement
            | SyntaxKind::VoidExpression
            | SyntaxKind::DeleteExpression => return true,
            SyntaxKind::TypeOfExpression => {
                // (A `switch` over it is exhausted by the narrowed type's.)
                let switch = parent.parent(ast);
                return switch.kind(ast) != SyntaxKind::SwitchStatement
                    || switch.expression(ast) != parent
                    || has_default(ast, switch);
            }
            SyntaxKind::TemplateSpan => {
                // (A template of a template literal type holds the type.)
                return is_joined_to_strings(rules.checker, ty)
                    && self::recorded(rules.checker, parent.parent(ast)).is_some_and(|ty| {
                        rules.checker.ty(ty).flags.intersects(TypeFlags::STRING)
                    });
            }
            SyntaxKind::PrefixUnaryExpression
                if parent.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                // (Of a value no longer always truthy, a `boolean`.)
                let tested = is_tested(rules, ast, read, parent);
                if in_literal || tested {
                    return tested;
                }
                ty = rules.checker.boolean_type;
                at = parent;
            }
            SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                return parent.expression(ast) == at;
            }
            SyntaxKind::ForStatement => return parent.condition(ast) == at,
            SyntaxKind::ConditionalExpression => {
                if parent.condition(ast) == at {
                    return true;
                }
                if in_literal {
                    return false;
                }
                let Some(joined) = joined(rules.checker, parent, ty) else {
                    return false;
                };
                ty = joined;
                at = parent;
            }
            // (Of one kind of number: the operator's type is the kind's.)
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                return !in_literal && is_one_primitive(rules.checker, ty, narrowed);
            }
            SyntaxKind::BinaryExpression => {
                match binary(rules, ast, read, parent, at, (ty, narrowed), in_literal) {
                    Flow::Accepts(accepts) => return accepts,
                    Flow::On(next) => {
                        ty = next;
                        at = parent;
                    }
                }
            }
            SyntaxKind::SwitchStatement => {
                return parent.expression(ast) == at && !exhausts(rules.checker, ast, parent);
            }
            SyntaxKind::CaseClause if !in_literal => {
                let switch = parent.parent(ast).parent(ast);
                return !exhausts(rules.checker, ast, switch)
                    && takes_equality(rules, ast, switch.expression(ast), narrowed);
            }
            SyntaxKind::PropertyAccessExpression if !in_literal => {
                return parent.expression(ast) == at
                    && is_only_read(ast, parent)
                    && same_member(rules.checker, ast, parent, (ty, narrowed));
            }
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == at => {
                if !part_takes(rules.checker, at, ty, in_literal) {
                    return false;
                }
                in_literal = true;
                at = parent.parent(ast);
            }
            SyntaxKind::ArrayLiteralExpression => {
                if !part_takes(rules.checker, at, ty, in_literal) {
                    return false;
                }
                in_literal = true;
                at = parent;
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                return parent.expression(ast) != at
                    && store_takes(rules.checker, at, ty, in_literal, Store::Kept);
            }
            SyntaxKind::ReturnStatement => {
                let function = get_containing_function(ast, parent);
                return function.is_some()
                    && function.type_(ast).is_some()
                    && store_takes(rules.checker, at, ty, in_literal, Store::Kept);
            }
            SyntaxKind::ArrowFunction => {
                return parent.body(ast) == at
                    && parent.type_(ast).is_some()
                    && store_takes(rules.checker, at, ty, in_literal, Store::Kept);
            }
            SyntaxKind::VariableDeclaration => {
                // (A pattern's variables take the value's parts, narrowed.)
                return parent.type_(ast).is_some()
                    && parent.name(ast).kind(ast) == SyntaxKind::Identifier
                    && store_takes(rules.checker, at, ty, in_literal, Store::Narrowed);
            }
            _ => return false,
        }
    }
    false
}

/// The read asked about, and the type the rule holds it at.
#[derive(Clone, Copy)]
struct Read {
    node: Node,
    declared: TypeId,
}

/// Whether a value stored at a place narrows the reads after it there (an
/// assignment and an initializer do, by the value's type, where the
/// place's type is a union).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Store {
    Kept,
    Narrowed,
}

/// Where a value of an operator goes.
enum Flow {
    /// The operator's own check decides.
    Accepts(bool),
    /// It is the operator's result, or a part of it, of the type.
    On(TypeId),
}

/// The type the check recorded for the expression `node`.
fn recorded(checker: &Checker<'_>, node: Node) -> Option<TypeId> {
    checker.typed_facts().expression(node).map(|facts| facts.ty)
}

/// The type of the operator or the conditional `node` where one of its
/// values is `ty`: a wider one than TypeScript's, never a narrower one.
fn joined(checker: &mut Checker<'_>, node: Node, ty: TypeId) -> Option<TypeId> {
    let own = recorded(checker, node)?;
    Some(checker.get_union_type(&[own, ty]))
}

/// Whether the `switch` statement `node` may end the flow after it by its
/// cases, as TypeScript reads the type of its value
/// (`isExhaustiveSwitchStatement`): one of no `default`, over a `typeof`,
/// a value of single values' types (or of no value), or one whose
/// constraint may be of such.
fn exhausts(checker: &Checker<'_>, ast: &Ast, node: Node) -> bool {
    if has_default(ast, node) {
        return false;
    }
    let subject = node.expression(ast);
    if subject.kind(ast) == SyntaxKind::TypeOfExpression {
        return true;
    }
    let Some(ty) = recorded(checker, subject) else {
        return true;
    };
    let members = if checker.ty(ty).flags.intersects(TypeFlags::UNION) {
        super::parts(checker, ty)
    } else {
        vec![ty]
    };
    members.into_iter().all(|member| {
        checker.is_unit_type(member)
            || checker
                .ty(member)
                .flags
                .intersects(TypeFlags::NEVER | TypeFlags::INSTANTIABLE | TypeFlags::INTERSECTION)
    })
}

/// Whether the `switch` statement `node` has a `default`.
fn has_default(ast: &Ast, node: Node) -> bool {
    node.case_block(ast)
        .clauses(ast)
        .nodes(ast)
        .iter()
        .any(|clause| clause.kind(ast) == SyntaxKind::DefaultClause)
}

/// Whether an equality of the read with `other` narrows nothing by the
/// narrowed type `narrowed` that the wider one does not narrow: `other` is
/// no reference; or each of its values is one of the narrowed type already
/// and that type is no single value's, which TypeScript takes away where
/// the equality fails; or it is a read the rules hold too, whose receiver
/// is no union that it may tell apart.
fn takes_equality(rules: &mut Rules<'_, '_, '_>, ast: &Ast, other: Node, narrowed: TypeId) -> bool {
    if !is_narrowed_by_equality(rules.checker, ast, other) {
        return true;
    }
    let reference = skip_parentheses(ast, other);
    if super::is_access(ast, reference)
        && !is_optional_chain(ast, reference)
        && (rules.is_element(reference) || rules.getter(reference).is_some())
        && !is_of_union(rules.checker, ast, reference)
    {
        return true;
    }
    let Some(ty) = recorded(rules.checker, other) else {
        return false;
    };
    !rules.checker.is_unit_type(narrowed)
        && rules.checker.is_type_assignable_in_profile(ty, narrowed)
}

/// Whether the receiver of the access `access` may be of a union, before
/// its narrowing or after it, which an equality of the member tells apart.
fn is_of_union(checker: &mut Checker<'_>, ast: &Ast, access: Node) -> bool {
    let receiver = skip_parentheses(ast, access.expression(ast));
    let Some(facts) = checker.typed_facts().expression(receiver).copied() else {
        return true;
    };
    [Some(facts.ty), facts.declared]
        .into_iter()
        .flatten()
        .any(|ty| {
            let apparent = checker.get_apparent_type_exported(ty);
            matches!(checker.ty(ty).data, TypeData::Union(_))
                || matches!(checker.ty(apparent).data, TypeData::Union(_))
        })
}

/// Whether TypeScript may narrow a value by an equality with the
/// expression `node`: a reference, an optional chain, or an assignment or a
/// comma that ends in one.
fn is_narrowed_by_equality(checker: &Checker<'_>, ast: &Ast, node: Node) -> bool {
    let node = skip_parentheses(ast, node);
    match node.kind(ast) {
        SyntaxKind::StringLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::TrueKeyword
        | SyntaxKind::FalseKeyword
        | SyntaxKind::NullKeyword
        | SyntaxKind::TemplateExpression
        | SyntaxKind::TypeOfExpression => false,
        SyntaxKind::CallExpression => is_optional_chain(ast, node),
        // (The value `undefined`, which no declaration may shadow.)
        SyntaxKind::Identifier => {
            ast.names.text(&node.text_name(ast)) != "undefined"
                || !recorded(checker, node)
                    .is_some_and(|ty| checker.ty(ty).flags.intersects(TypeFlags::UNDEFINED))
        }
        _ => true,
    }
}

/// The operand `at`, of the first type for the rule and the second as
/// TypeScript narrows the read, of the binary expression `node`.
fn binary(
    rules: &mut Rules<'_, '_, '_>,
    ast: &Ast,
    read: Read,
    node: Node,
    at: Node,
    (ty, narrowed): (TypeId, TypeId),
    in_literal: bool,
) -> Flow {
    let left = node.left(ast) == at;
    let operator = node.operator_token(ast).kind(ast);
    let other = if left {
        node.right(ast)
    } else {
        node.left(ast)
    };
    match operator {
        SyntaxKind::EqualsEqualsToken
        | SyntaxKind::EqualsEqualsEqualsToken
        | SyntaxKind::ExclamationEqualsToken
        | SyntaxKind::ExclamationEqualsEqualsToken => {
            Flow::Accepts(in_literal || takes_equality(rules, ast, other, narrowed))
        }
        SyntaxKind::InstanceOfKeyword => Flow::Accepts(left),
        SyntaxKind::CommaToken if left => Flow::Accepts(true),
        SyntaxKind::CommaToken if !in_literal => Flow::On(ty),
        // An operator on one kind of number, or of strings.
        SyntaxKind::PlusToken
        | SyntaxKind::MinusToken
        | SyntaxKind::AsteriskToken
        | SyntaxKind::AsteriskAsteriskToken
        | SyntaxKind::SlashToken
        | SyntaxKind::PercentToken
        | SyntaxKind::LessThanToken
        | SyntaxKind::LessThanEqualsToken
        | SyntaxKind::GreaterThanToken
        | SyntaxKind::GreaterThanEqualsToken
        | SyntaxKind::PlusEqualsToken
        | SyntaxKind::MinusEqualsToken
        | SyntaxKind::AsteriskEqualsToken
        | SyntaxKind::SlashEqualsToken
            if !in_literal && is_one_primitive(rules.checker, ty, narrowed) =>
        {
            Flow::Accepts(true)
        }
        // A string joined to any value.
        SyntaxKind::PlusToken => Flow::Accepts(
            !in_literal
                && is_joined_to_strings(rules.checker, ty)
                && is_sure_string(rules, ast, other),
        ),
        SyntaxKind::PlusEqualsToken if !left => Flow::Accepts(
            !in_literal
                && is_joined_to_strings(rules.checker, ty)
                && is_sure_string(rules, ast, other),
        ),
        SyntaxKind::AmpersandAmpersandToken
        | SyntaxKind::BarBarToken
        | SyntaxKind::QuestionQuestionToken
            if !in_literal =>
        {
            if left && decided(rules, ast, read, node) {
                return Flow::Accepts(false);
            }
            if is_tested(rules, ast, read, node) {
                return Flow::Accepts(true);
            }
            let mut ty = ty;
            if left {
                // (Its value where it is no `null` or `undefined`, but of
                // `&&`, whose is what is falsy; and the right operand's,
                // which the narrowed type may have ruled out.)
                let Some(right) = recorded(rules.checker, other) else {
                    return Flow::Accepts(false);
                };
                if operator != SyntaxKind::AmpersandAmpersandToken {
                    ty = rules.checker.get_non_nullable_type(ty);
                }
                ty = rules.checker.get_union_type(&[ty, right]);
            }
            match joined(rules.checker, node, ty) {
                Some(joined) => Flow::On(joined),
                None => Flow::Accepts(false),
            }
        }
        SyntaxKind::EqualsToken if !left => {
            // (The assignment's own value is the right operand's type, and a
            // pattern's targets take the value's parts, narrowed.)
            let dropped = node.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement
                && !matches!(
                    skip_parentheses(ast, other).kind(ast),
                    SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
                );
            Flow::Accepts(
                dropped && store_takes(rules.checker, at, ty, in_literal, Store::Narrowed),
            )
        }
        _ => Flow::Accepts(false),
    }
}

/// Whether the type of the left operand of the `&&`, `||` or `??` `node`
/// alone decides that its right operand is never taken: the lowering leaves
/// it out then, as TypeScript's type of the operator does
/// (`sole_left_operand`). But of an operand that may be missing, or of the
/// type `never`, it keeps both; and an element that no code changed since
/// its test (O-136 ends its narrowing where one may) is of the type.
fn decided(rules: &mut Rules<'_, '_, '_>, ast: &Ast, read: Read, node: Node) -> bool {
    let takes_right = match node.operator_token(ast).kind(ast) {
        SyntaxKind::AmpersandAmpersandToken => TypeFacts::TRUTHY,
        SyntaxKind::BarBarToken => TypeFacts::FALSY,
        _ => TypeFacts::EQ_UNDEFINED_OR_NULL,
    };
    let left = skip_parentheses(ast, node.left(ast));
    let Some(facts) = rules.checker.typed_facts().expression(left).copied() else {
        return true;
    };
    let may_miss =
        takes_right != TypeFacts::TRUTHY && super::is_access(ast, left) && facts.symbol.is_none();
    if may_miss
        || rules
            .checker
            .ty(facts.ty)
            .flags
            .intersects(TypeFlags::NEVER)
        || rules.checker.has_type_facts(facts.ty, takes_right)
    {
        return false;
    }
    let unchanged = rules.is_element(read.node)
        && rules.getter(read.node).is_none()
        && rules
            .predicates
            .without(
                rules.checker,
                ast,
                get_source_file_of_node(ast, read.node),
                read.node,
                read.declared,
            )
            .is_none();
    !unchanged
}

/// Whether the value of the operator `node` is only tested: a condition,
/// or an operand of a logical operator that is and that the types leave to
/// decide ([`decided`]).
fn is_tested(rules: &mut Rules<'_, '_, '_>, ast: &Ast, read: Read, node: Node) -> bool {
    let mut at = node;
    for _ in 0..STEPS {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression => {}
            SyntaxKind::BinaryExpression
                if matches!(
                    parent.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken
                ) =>
            {
                if parent.left(ast) == at && decided(rules, ast, read, parent) {
                    return false;
                }
            }
            // (Its value is `true` or `false` by the operand's type.)
            SyntaxKind::PrefixUnaryExpression
                if parent.operator(ast) == SyntaxKind::ExclamationToken => {}
            SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                return parent.expression(ast) == at;
            }
            SyntaxKind::ForStatement | SyntaxKind::ConditionalExpression => {
                return parent.condition(ast) == at;
            }
            _ => return false,
        }
        at = parent;
    }
    false
}

/// Whether the types `ty` and `narrowed` are of one primitive kind (a
/// number, a string or a bigint), whose operators' results are the kind's.
/// (`never` is of every kind, and `never + 1` a number.)
fn is_one_primitive(checker: &mut Checker<'_>, ty: TypeId, narrowed: TypeId) -> bool {
    if checker.ty(narrowed).flags.intersects(TypeFlags::NEVER) {
        return false;
    }
    [
        TypeFlags::NUMBER_LIKE,
        TypeFlags::STRING_LIKE,
        TypeFlags::BIG_INT_LIKE,
    ]
    .into_iter()
    .any(|kind| {
        checker.is_type_assignable_to_kind(ty, kind)
            && checker.is_type_assignable_to_kind(narrowed, kind)
    })
}

/// Whether a value of the type `ty` joined to a string is a string: any but
/// a symbol, which throws.
fn is_joined_to_strings(checker: &Checker<'_>, ty: TypeId) -> bool {
    !checker.maybe_type_of_kind(ty, TypeFlags::ES_SYMBOL_LIKE | TypeFlags::UNKNOWN)
}

/// Whether the expression `node` is a string whatever the reads in it give:
/// of a literal, a template, a `typeof` or a call, of a variable or a member
/// declared so, or a `+` of one.
fn is_sure_string(rules: &mut Rules<'_, '_, '_>, ast: &Ast, node: Node) -> bool {
    let mut pending = vec![node];
    // (A long `+` is each of its reads' other operand: a part of it.)
    for _ in 0..STEPS {
        let Some(node) = pending.pop() else {
            return false;
        };
        let node = skip_parentheses(ast, node);
        let Some(facts) = rules.checker.typed_facts().expression(node).copied() else {
            continue;
        };
        let ty = match node.kind(ast) {
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::PlusToken =>
            {
                pending.push(node.left(ast));
                pending.push(node.right(ast));
                continue;
            }
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => {
                rules.declared(node, &facts).unwrap_or(facts.ty)
            }
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::CallExpression => facts.ty,
            _ => continue,
        };
        if rules
            .checker
            .is_type_assignable_to_kind(ty, TypeFlags::STRING_LIKE)
            && !rules.checker.ty(ty).flags.intersects(TypeFlags::ANY)
        {
            return true;
        }
    }
    false
}

/// Whether the member the access `access` names is only read: a write or a
/// `delete` is checked by the narrowed receiver's member.
fn is_only_read(ast: &Ast, access: Node) -> bool {
    let mut at = access;
    while matches!(
        at.parent(ast).kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        at = at.parent(ast);
    }
    get_assignment_target_kind(ast, access) == AssignmentKind::NONE
        && at.parent(ast).kind(ast) != SyntaxKind::DeleteExpression
}

/// Whether the member that the access `access` names is the same one, of
/// the same type, of a receiver of the first type of `types` as of the
/// second, the one TypeScript narrows it to: of no class's instance, whose
/// members are its own.
fn same_member(
    checker: &mut Checker<'_>,
    ast: &Ast,
    access: Node,
    types: (TypeId, TypeId),
) -> bool {
    let (ty, narrowed) = types;
    if checker.get_non_nullable_type(ty) != ty
        || holds_instance(checker, ty)
        || holds_instance(checker, narrowed)
    {
        return false;
    }
    let Some(facts) = checker.typed_facts().expression(access).copied() else {
        return false;
    };
    let name = access.name(ast);
    if name.kind(ast) != SyntaxKind::Identifier {
        return false;
    }
    let apparent = checker.get_apparent_type_exported(ty);
    let member = checker.get_type_of_property_of_type(apparent, &name.text_name(ast));
    member.is_some() && member == facts.declared.unwrap_or(facts.ty)
}

/// Whether the type `ty` holds an instance of a class the program or the
/// global scope declares.
fn holds_instance(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let mut pending = vec![checker.get_apparent_type_exported(ty)];
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let symbol = checker.ty(ty).symbol;
        if symbol.is_some() && checker.sym(symbol).flags.intersects(SymbolFlags::CLASS) {
            return true;
        }
        pending.extend(super::parts(checker, ty));
    }
    false
}

/// Whether the property or the element of a literal that the value `at` is
/// takes one of the type `ty`: its contextual type does, or, of a literal
/// that holds the value, no union tells it apart by it.
fn part_takes(checker: &mut Checker<'_>, at: Node, ty: TypeId, in_literal: bool) -> bool {
    store_takes(checker, at, ty, in_literal, Store::Kept)
}

/// Whether the place the value `at` is stored at takes one of the type
/// `ty`, with no type inferred from it: the value itself, or the literal
/// that holds it, whose property's or element's type took it
/// ([`part_takes`]) and which no union tells apart by it. (The `any` of a
/// variable or an array that TypeScript types by what is stored in it takes
/// any type and keeps the narrowed one.)
fn store_takes(
    checker: &mut Checker<'_>,
    at: Node,
    ty: TypeId,
    in_literal: bool,
    store: Store,
) -> bool {
    let context = checker.get_contextual_type(at, ContextFlags::NONE);
    if context.is_nil() || checker.ty(context).flags.intersects(TypeFlags::ANY) {
        return false;
    }
    if !in_literal && !checker.is_type_assignable_in_profile(ty, context) {
        return false;
    }
    if !in_literal && store == Store::Kept {
        return true;
    }
    let present = if in_literal {
        checker.get_non_nullable_type(context)
    } else {
        context
    };
    !matches!(checker.ty(present).data, TypeData::Union(_))
}
