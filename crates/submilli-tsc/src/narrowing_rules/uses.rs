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

use super::{Rules, stores};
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
    let mut narrowed = narrowed;
    // What `at` is of the value.
    let mut holder = Holder::Itself;
    for _ in 0..STEPS {
        let in_literal = holder != Holder::Itself;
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
                if is_const_type_reference(ast, parent.type_(ast)) {
                    return false;
                }
                return rules.checker.is_type_assignable_in_profile(ty, target)
                    || skip_parentheses(ast, at) == node
                        && (is_unchanged(rules, ast, read)
                            || is_read_anew(rules, ast, read, read.node));
            }
            SyntaxKind::SatisfiesExpression if !in_literal => {
                let target = rules.checker.get_type_from_type_node(parent.type_(ast));
                if !rules.checker.is_type_assignable_in_profile(ty, target) {
                    return false;
                }
                at = parent;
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
                // (A literal that holds the value, at the conditional's own
                // place.)
                if in_literal {
                    at = parent;
                    continue;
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
                match binary(rules, ast, read, parent, at, (ty, narrowed), holder) {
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
                if parent.expression(ast) != at || !is_only_read(ast, parent) {
                    return false;
                }
                let Some((member, own)) = member(rules, ast, read, parent, (ty, narrowed)) else {
                    return false;
                };
                if member == own {
                    return true;
                }
                (ty, narrowed) = (member, own);
                at = parent;
            }
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == at => {
                if !part_takes(rules.checker, ast, at, ty, holder) {
                    return false;
                }
                holder = Holder::Literal(parent);
                at = parent.parent(ast);
            }
            SyntaxKind::ArrayLiteralExpression => {
                if is_only_counted(ast, parent) {
                    return true;
                }
                if !part_takes(rules.checker, ast, at, ty, holder) {
                    return false;
                }
                holder = Holder::Literal(at);
                at = parent;
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                return parent.expression(ast) != at
                    && store_takes(rules, ast, at, ty, holder, Store::Kept);
            }
            SyntaxKind::ReturnStatement | SyntaxKind::ArrowFunction => {
                let function = if parent.kind(ast) == SyntaxKind::ArrowFunction {
                    parent
                } else {
                    get_containing_function(ast, parent)
                };
                if function.is_nil()
                    || function == parent && parent.body(ast) != at
                    || !store_takes(rules, ast, at, ty, holder, Store::Kept)
                {
                    return false;
                }
                if function.type_(ast).is_some() {
                    return true;
                }
                // (Its return type is what it returns: a value of the place
                // whose type gave the return its own.)
                if !matches!(
                    function.kind(ast),
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                ) {
                    return false;
                }
                holder = Holder::Function((holder == Holder::Itself).then_some(ty));
                at = function;
            }
            SyntaxKind::VariableDeclaration => {
                // (A pattern's variables take the value's parts, narrowed.)
                return parent.type_(ast).is_some()
                    && parent.name(ast).kind(ast) == SyntaxKind::Identifier
                    && store_takes(rules, ast, at, ty, holder, Store::Narrowed(parent));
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
/// place's type is a union), of the place that the flow graph names
/// ([`stores::takes`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Store {
    Kept,
    Narrowed(Node),
}

/// What an expression above the read is of its value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holder {
    /// The value.
    Itself,
    /// A literal that holds it in this property or element.
    Literal(Node),
    /// A function of no written return type that returns it, of this type,
    /// or a literal that holds it (none).
    Function(Option<TypeId>),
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
    holder: Holder,
) -> Flow {
    let in_literal = holder != Holder::Itself;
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
                dropped && store_takes(rules, ast, at, ty, holder, Store::Narrowed(other)),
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
    !is_unchanged(rules, ast, read) && !is_read_anew(rules, ast, read, left)
}

/// Whether the lowering takes `node`, the read of a getter or an operator
/// on it, at its type by the getter's before the test (`getter_reads`).
fn is_read_anew(rules: &mut Rules<'_, '_, '_>, ast: &Ast, read: Read, node: Node) -> bool {
    if rules.getter(read.node).is_none() {
        return false;
    }
    if let Some(known) = rules.read_anew.get(&read.node) {
        return known.contains(&node);
    }
    let taken: FxHashSet<Node> = crate::getter_reads::taken(rules.checker, ast, read.node)
        .into_iter()
        .flatten()
        .map(|taken| taken.node)
        .collect();
    let anew = taken.contains(&node);
    rules.read_anew.insert(read.node, taken);
    anew
}

/// Whether the read is of an element that no code changed since its test
/// (O-136 ends its narrowing where one may): its value is of the narrowed
/// type.
fn is_unchanged(rules: &mut Rules<'_, '_, '_>, ast: &Ast, read: Read) -> bool {
    rules.is_element(read.node)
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
            .is_none()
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

/// Whether only the `length` of the array literal `literal` is read.
fn is_only_counted(ast: &Ast, literal: Node) -> bool {
    let mut value = literal;
    while value.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        value = value.parent(ast);
    }
    let access = value.parent(ast);
    access.kind(ast) == SyntaxKind::PropertyAccessExpression
        && access.expression(ast) == value
        && access.name(ast).text(ast) == "length"
        && is_only_read(ast, access)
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

/// The type of the member that the access `access` names of a receiver of
/// the first type of `types`, and of the second, the one TypeScript narrows
/// it to: of no class's instance, whose members are its own, unless the
/// receiver is the read, whose value is one of the second type
/// ([`is_unchanged`]). `None` where the first lacks it, or a test narrows
/// the member itself.
fn member(
    rules: &mut Rules<'_, '_, '_>,
    ast: &Ast,
    read: Read,
    access: Node,
    (ty, narrowed): (TypeId, TypeId),
) -> Option<(TypeId, TypeId)> {
    if rules.checker.get_non_nullable_type(ty) != ty
        || (holds_instance(rules.checker, ty) || holds_instance(rules.checker, narrowed))
            && !(skip_parentheses(ast, access.expression(ast)) == read.node
                && (is_unchanged(rules, ast, read) || is_read_anew(rules, ast, read, read.node)))
    {
        return None;
    }
    let checker = &mut *rules.checker;
    let facts = checker.typed_facts().expression(access).copied()?;
    let name = access.name(ast);
    if name.kind(ast) != SyntaxKind::Identifier {
        return None;
    }
    let apparent = checker.get_apparent_type_exported(ty);
    let member = checker.get_type_of_property_of_type(apparent, &name.text_name(ast));
    let own = facts.declared.unwrap_or(facts.ty);
    (member.is_some() && (member == own || own == facts.ty)).then_some((member, own))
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
/// that holds the value, no union tells it apart by it; or the outermost
/// literal's place takes anything (`unknown`), which gives its parts no
/// type.
fn part_takes(checker: &mut Checker<'_>, ast: &Ast, at: Node, ty: TypeId, holder: Holder) -> bool {
    match context_of(checker, at) {
        Some(context) => context_takes(checker, ast, at, context, (ty, holder)),
        None => is_within_unknown(checker, ast, at),
    }
}

/// The type of the place the value `at` is stored at, if it has one.
fn context_of(checker: &mut Checker<'_>, at: Node) -> Option<TypeId> {
    let context = checker.get_contextual_type(at, ContextFlags::NONE);
    context.is_some().then_some(context)
}

/// Whether the literals around the part `at` of one are stored at a place
/// of the type `unknown`.
fn is_within_unknown(checker: &mut Checker<'_>, ast: &Ast, at: Node) -> bool {
    let mut at = at;
    for _ in 0..STEPS {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::PropertyAssignment
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ParenthesizedExpression => at = parent,
            _ => {
                return context_of(checker, at).is_some_and(|context| {
                    checker.ty(context).flags.intersects(TypeFlags::UNKNOWN)
                });
            }
        }
    }
    false
}

/// Whether the place the value `at` is stored at takes one of the type
/// `ty`, with no type inferred from it: the value itself, or what holds it
/// (`holder`), whose property's, element's or return's type took it
/// ([`part_takes`]) and which no union tells apart by it. A place of a
/// union type that the store narrows takes the value itself where each read
/// after it does ([`stores::takes`]).
fn store_takes(
    rules: &mut Rules<'_, '_, '_>,
    ast: &Ast,
    at: Node,
    ty: TypeId,
    holder: Holder,
    store: Store,
) -> bool {
    let Some(context) = context_of(rules.checker, at) else {
        return false;
    };
    if !context_takes(rules.checker, ast, at, context, (ty, holder)) {
        return false;
    }
    match store {
        Store::Narrowed(place)
            if holder == Holder::Itself
                && matches!(rules.checker.ty(context).data, TypeData::Union(_)) =>
        {
            stores::takes(rules, ast, place, context)
        }
        Store::Kept | Store::Narrowed(_) => true,
    }
}

/// Whether the place of the type `context`, at which the value `at` is
/// stored, takes one of the type `ty`: the value itself, or what holds it.
/// (The `any` of a variable or an array that TypeScript types by what is
/// stored in it takes any type and keeps the narrowed one.)
fn context_takes(
    checker: &mut Checker<'_>,
    ast: &Ast,
    at: Node,
    context: TypeId,
    (ty, holder): (TypeId, Holder),
) -> bool {
    if checker.ty(context).flags.intersects(TypeFlags::ANY) {
        return false;
    }
    if holder == Holder::Itself {
        return checker.is_type_assignable_in_profile(ty, context);
    }
    let present = checker.get_non_nullable_type(context);
    if !matches!(checker.ty(present).data, TypeData::Union(_)) {
        return true;
    }
    if let Holder::Function(Some(result)) = holder {
        return some_function_takes(checker, at, present, result);
    }
    // (A union that another property of the literal tells apart alone: the
    // value's own is of the member's type.)
    let Holder::Literal(part) = holder else {
        return false;
    };
    if at.kind(ast) != SyntaxKind::ObjectLiteralExpression
        || part.kind(ast) != SyntaxKind::PropertyAssignment
        || part.symbol(ast).is_nil()
    {
        return false;
    }
    let name = checker.sym(part.symbol(ast)).name.clone();
    if checker.is_discriminant_property(present, &name) {
        return false;
    }
    let member = checker.discriminate_contextual_type_by_object_members(at, present);
    member.is_some() && !matches!(checker.ty(member).data, TypeData::Union(_))
}

/// Whether a member of the union `context` is a function type that takes the
/// function expression `function` with the result `result`.
fn some_function_takes(
    checker: &mut Checker<'_>,
    function: Node,
    context: TypeId,
    result: TypeId,
) -> bool {
    let Some(own) = recorded(checker, function) else {
        return false;
    };
    super::parts(checker, context).into_iter().any(|member| {
        let signature = checker.get_single_call_signature(member);
        if signature.is_nil() {
            return false;
        }
        let stated = checker.get_return_type_of_signature(signature);
        checker.is_type_assignable_in_profile(result, stated)
            && checker.is_type_assignable_in_profile(own, member)
    })
}

/// Whether the target `target` of a pattern's element in an assignment
/// takes a value of the type `ty`. (The reads after it have the type of the
/// member, which no test of the read narrows: `getAssignedType`.)
pub(super) fn target_takes(checker: &mut Checker<'_>, ast: &Ast, target: Node, ty: TypeId) -> bool {
    let place = skip_parentheses(ast, target);
    if place.kind(ast) != SyntaxKind::Identifier && !super::is_access(ast, place) {
        return false;
    }
    recorded(checker, place)
        .is_some_and(|declared| context_takes(checker, ast, place, declared, (ty, Holder::Itself)))
}
