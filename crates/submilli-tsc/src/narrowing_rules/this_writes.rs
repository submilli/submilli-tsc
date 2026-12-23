//! Row `narrowed-this-member-write` (the operator's O-173, D-514; from
//! INT-075), STC0081: a write or a `delete` of a member of a `this` that
//! TypeScript narrowed to no subclass of its class (`"z" in this`, a
//! `this is I` guard) and that the class does not declare, where a
//! subclass declares it: a written value that the subclass's declaration
//! does not hold, a `delete` of what it declares required. TypeScript
//! types the member by its narrowing alone (`unknown` after `"z" in
//! this`), and the instance's class is then lied to.
//!
//! The lowering writes and deletes such a member by the instance's class
//! (`lowering`'s `class_writes`, `deletes`) and refuses the same forms by
//! the same criterion ([`holds`]), which this rule's error covers.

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

use super::{Finding, parts};
use crate::ast::Ast;
use crate::diagnostic::Stc;
use crate::member_rules::{Access, reference_kinds, written};
use crate::prelude::{
    AssignmentKind, Checker, ModifierFlags, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId, get_assignment_target_kind, is_class_like, skip_outer_expressions, skip_parentheses,
};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, port_text, text_of};
use crate::this_construct::instance_of_class;

/// The row of `docs/divergences.md`.
const ROW: &str = "narrowed-this-member-write";

/// The classes of the caller's sources, and those that extend each.
pub(super) struct Classes {
    /// Each class's declared type.
    all: Vec<TypeId>,
    /// Of a class's declared type, those of the classes that extend it.
    extending: FxHashMap<TypeId, Vec<TypeId>>,
}

impl Classes {
    /// The classes of `files`.
    fn of(checker: &mut Checker<'_>, ast: &Ast, files: &Files<'_>) -> Self {
        let mut all = Vec::new();
        for root in files.roots() {
            let mut stack = vec![root];
            while let Some(node) = stack.pop() {
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
                if is_class_like(ast, node) {
                    let symbol = checker.get_symbol_of_declaration(node);
                    if symbol.is_some() {
                        all.push(checker.get_declared_type_of_symbol(symbol));
                    }
                }
            }
        }
        Classes {
            all,
            extending: FxHashMap::default(),
        }
    }

    /// The declared types of the classes that extend the class of the
    /// declared type `class`.
    fn extending(&mut self, checker: &mut Checker<'_>, class: TypeId) -> Vec<TypeId> {
        if let Some(known) = self.extending.get(&class) {
            return known.clone();
        }
        let found: Vec<TypeId> = self
            .all
            .iter()
            .copied()
            .filter(|&other| other != class && instance_of_class(checker, other, class).is_some())
            .collect();
        self.extending.insert(class, found.clone());
        found
    }
}

/// The findings of the source `root`; `classes` the classes of the caller's
/// sources, found at the first narrowed `this` written.
pub(super) fn findings(
    checker: &mut Checker<'_>,
    ast: &Ast,
    files: &Files<'_>,
    root: Node,
    classes: &mut Option<Classes>,
) -> Vec<Finding> {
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
    let mut found = Vec::new();
    for (target, access) in targets {
        let target = skip_outer_expressions(ast, target, reference_kinds());
        let Some((class, name)) = lacking_member(checker, ast, target) else {
            continue;
        };
        let classes = classes.get_or_insert_with(|| Classes::of(checker, ast, files));
        for sub in classes.extending(checker, class) {
            if let Some(finding) =
                finding(checker, ast, root, (target, access), (class, sub), &name)
            {
                found.push(finding);
                // (One error at a target, of the first class.)
                break;
            }
        }
    }
    found
}

/// The class (its declared type) and the member's name of the write target
/// or `delete` operand `target`, where its receiver is a `this` of an
/// instance's member narrowed to no subclass of the class, which lacks the
/// member.
fn lacking_member(checker: &mut Checker<'_>, ast: &Ast, target: Node) -> Option<(TypeId, String)> {
    if !super::is_access(ast, target) {
        return None;
    }
    let this = this_through_commas(ast, target.expression(ast))?;
    let facts = checker.typed_facts();
    let member = facts.expression(target).and_then(|facts| facts.symbol)?;
    let narrowed = facts.expression(this).map(|facts| facts.ty)?;
    let container = checker.get_this_container(this, false, false);
    if container.is_nil()
        || container
            .modifier_flags(ast)
            .intersects(ModifierFlags::STATIC)
    {
        return None;
    }
    let class = container.parent(ast);
    if class.is_nil() || !is_class_like(ast, class) {
        return None;
    }
    let symbol = checker.get_symbol_of_declaration(class);
    if symbol.is_nil() {
        return None;
    }
    let declared = checker.get_declared_type_of_symbol(symbol);
    if !narrowed_to_no_subclass(checker, narrowed, declared) {
        return None;
    }
    let name = text_of(ast.names.text(&checker.sym(member).name));
    let apparent = checker.get_apparent_type_exported(declared);
    checker
        .get_property_of_type_exported(apparent, &port_text(&name))
        .is_nil()
        .then_some((declared, name))
}

/// Whether the type `narrowed` of a `this` of the class of the declared
/// type `class` is narrowed to what is no subclass's instance: an
/// intersection of the class's `this` with parts of which none is an
/// instance of a class that extends it, nor of an unrelated one (a branch
/// no value reaches), or a union with such a member.
fn narrowed_to_no_subclass(checker: &mut Checker<'_>, narrowed: TypeId, class: TypeId) -> bool {
    let union = checker
        .ty(narrowed)
        .flags
        .intersects(TypeFlags::UNION)
        .then(|| parts(checker, narrowed));
    let members = union.unwrap_or_else(|| vec![narrowed]);
    let mut found = false;
    for member in members {
        let mut of_subclass = false;
        for part in parts(checker, member) {
            let symbol = checker.ty(part).symbol;
            if symbol.is_nil()
                || !checker.sym(symbol).flags.intersects(SymbolFlags::CLASS)
                || checker.ty(part).flags.intersects(TypeFlags::TYPE_PARAMETER)
            {
                continue;
            }
            if instance_of_class(checker, part, class).is_some() {
                of_subclass = true;
                continue;
            }
            let other = checker.get_declared_type_of_symbol(symbol);
            if instance_of_class(checker, class, other).is_none() {
                return false;
            }
        }
        found |= !of_subclass;
    }
    found
}

/// The finding at the target `target` of the write or the `delete`
/// `access` (the operand, as TypeScript's errors of a `delete`), of the member `name` that the class `class` lacks, where the
/// class `sub` that extends it declares the member otherwise.
fn finding(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    (target, access): (Node, Access),
    (class, sub): (TypeId, TypeId),
    name: &str,
) -> Option<Finding> {
    let member = checker.get_property_of_type_exported(sub, &port_text(name));
    let owner = checker.ty(sub).symbol;
    if member.is_nil() || checker.sym(member).parent != owner {
        return None;
    }
    let text = crate::quoting::quoted_source(ast, root, target);
    let class_name = checker.symbol_to_string(owner);
    match access {
        Access::Write => {
            let value = written_type(checker, ast, target);
            if value.is_some_and(|value| holds(checker, value, sub, name, Some(class))) {
                return None;
            }
            let declared = checker.get_type_of_symbol(member);
            let declared = crate::quoting::shortened(&checker.type_to_string(declared));
            let value = match value {
                Some(value) => format!(
                    "a value of the type '{}'",
                    crate::quoting::shortened(&checker.type_to_string(value))
                ),
                None => "a value".to_string(),
            };
            Some(Finding {
                start: get_token_pos_of_node(ast, target, root, false),
                end: target.end(ast),
                code: Stc::NarrowedThisWrite,
                row: ROW,
                message: format!(
                    "'{text}' writes {value} to a member of a narrowed 'this' that the class '{class_name}', which 'this' may be an instance of, declares as '{declared}'."
                ),
                repair: format!(
                    "write through the class's own instance after `this instanceof {class_name}`, or write a value of the declared type (`{declared}`)"
                ),
            })
        }
        Access::Delete => {
            if !is_required_property(checker, member) || !is_optional_operand(checker, target) {
                return None;
            }
            Some(Finding {
                start: get_token_pos_of_node(ast, target, root, false),
                end: target.end(ast),
                code: Stc::NarrowedThisWrite,
                row: ROW,
                message: format!(
                    "'delete {text}' removes a member of a narrowed 'this' that the class '{class_name}', which 'this' may be an instance of, declares required."
                ),
                repair: format!(
                    "declare the member optional in `{class_name}` (`{name}?: T`), or delete it through the instance of a class that declares it optional, after `this instanceof`"
                ),
            })
        }
    }
}

/// Whether the member `member` is a property (no accessor, whose `delete`
/// removes no own property) that its class declares required.
fn is_required_property(checker: &Checker<'_>, member: SymbolId) -> bool {
    let flags = checker.sym(member).flags;
    flags.intersects(SymbolFlags::PROPERTY)
        && !flags.intersects(
            SymbolFlags::GET_ACCESSOR | SymbolFlags::SET_ACCESSOR | SymbolFlags::OPTIONAL,
        )
}

/// Whether the `delete`'s operand `target` names an optional member of the
/// narrowed `this`; any other is row `delete`'s error.
fn is_optional_operand(checker: &Checker<'_>, target: Node) -> bool {
    checker
        .typed_facts()
        .expression(target)
        .and_then(|facts| facts.symbol)
        .is_some_and(|member| checker.sym(member).flags.intersects(SymbolFlags::OPTIONAL))
}

/// The type of the value that the write whose target is `target` writes, as
/// the lowering reads it (`static_copies`' `written_value_type`): the right
/// operand of an `=` or a logical assignment, the result of a compound one
/// or of an update; of a destructuring's or a loop head's target, the type
/// TypeScript assigns it (`getAssignedType`).
fn written_type(checker: &mut Checker<'_>, ast: &Ast, target: Node) -> Option<TypeId> {
    let mut at = target;
    while matches!(
        at.parent(ast).kind(ast),
        SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
    ) {
        at = at.parent(ast);
    }
    let write = at.parent(ast);
    let value = match write.kind(ast) {
        SyntaxKind::BinaryExpression
            if write.left(ast) == at
                // (Not an element of a pattern with its default.)
                && get_assignment_target_kind(ast, write) == AssignmentKind::NONE =>
        {
            match write.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => {
                    skip_parentheses(ast, write.right(ast))
                }
                _ => write,
            }
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => write,
        _ => {
            let assigned = checker.get_assigned_type(at);
            return (!checker.is_error_type(assigned)).then_some(assigned);
        }
    };
    checker
        .typed_facts()
        .expression(value)
        .map(|facts| facts.ty)
}

/// The `this` the receiver `left` is, in parentheses, under `satisfies` or
/// `!` (I-450) or as the right operand of commas (`(log += "x", this).z`,
/// I-380), whose left operands the held receiver evaluates first, as
/// JavaScript does; `None` for any other receiver. Down the source, one
/// step per parenthesis, `satisfies`, `!` or comma.
pub(crate) fn this_through_commas(ast: &Ast, left: Node) -> Option<Node> {
    let mut at = left;
    loop {
        match at.kind(ast) {
            SyntaxKind::ThisKeyword => return Some(at),
            // (A `satisfies` is its operand, `expressions`'
            // `transparent_operand`, I-450.)
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => {
                at = at.expression(ast);
            }
            SyntaxKind::BinaryExpression
                if at.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
            {
                at = at.right(ast);
            }
            _ => return None,
        }
    }
}

/// Whether the member `name` of the subclass whose declared type is `sub`
/// holds the written value of the type `value`, of the members of the class
/// whose declared type is `narrowed` (`None`: a class of no such mapping):
/// at the subclass's instance as the class's own type parameters map it
/// ([`subclass_at_class_parameters`]: `E<V> extends C<V>` is `E<T>` in
/// `C<T>`'s members, D-500), or where `this` is the subclass's instance,
/// the value as the subclass's `extends` gives the class's type parameters
/// ([`value_at_subclass`], I-435), the value or, of a type parameter (a
/// method's `W extends T`), its constraint, which every value of it is.
pub(crate) fn holds(
    checker: &mut Checker<'_>,
    value: TypeId,
    sub: TypeId,
    name: &str,
    narrowed: Option<TypeId>,
) -> bool {
    let name = port_text(name);
    let Some(narrowed) = narrowed else {
        let member = checker.get_type_of_property_of_type_exported(sub, &name);
        return !member.is_nil() && checker.is_type_assignable_to_exported(value, member);
    };
    let mapped = subclass_at_class_parameters(checker, sub, narrowed);
    let at_class = checker.get_type_of_property_of_type_exported(mapped, &name);
    if !at_class.is_nil() && checker.is_type_assignable_to_exported(value, at_class) {
        return true;
    }
    let member = checker.get_type_of_property_of_type_exported(sub, &name);
    if member.is_nil() {
        return false;
    }
    let mut values = vec![value];
    if checker
        .ty(value)
        .flags
        .intersects(TypeFlags::TYPE_PARAMETER)
    {
        let constraint = checker.get_constraint_of_type_parameter_exported(value);
        if !constraint.is_nil() && constraint != value {
            values.push(constraint);
        }
    }
    values.into_iter().any(|value| {
        let at_subclass = value_at_subclass(checker, value, sub, narrowed);
        checker.is_type_assignable_to_exported(at_subclass, member)
    })
}

/// The declared type `sub` of a subclass of the class whose declared
/// type is `class`, with each type parameter its `extends` names alone
/// as an argument of the class (`instance_of_class`) the class's own
/// type parameter there: the subclass's instance the class's `this`
/// is, as far as the class's type parameters decide it (`E<V> extends
/// C<V>` is `E<T>` in `C<T>`'s members); its other type parameters its
/// own. `sub` where none is named so.
pub(crate) fn subclass_at_class_parameters(
    checker: &mut Checker<'_>,
    sub: TypeId,
    class: TypeId,
) -> TypeId {
    let parameters = |checker: &Checker<'_>, declared: TypeId| {
        checker
            .ty(declared)
            .data
            .as_interface_type()
            .map(|interface| interface.type_parameters().to_vec())
            .unwrap_or_default()
    };
    let own = parameters(checker, sub);
    let class_parameters = parameters(checker, class);
    let Some(through) = instance_of_class(checker, sub, class) else {
        return sub;
    };
    let arguments = checker.type_arguments_of(through).to_vec();
    let mut sources = Vec::new();
    let mut targets = Vec::new();
    for (argument, parameter) in arguments.iter().zip(&class_parameters) {
        if own.contains(argument) && !sources.contains(argument) {
            sources.push(*argument);
            targets.push(*parameter);
        }
    }
    if sources.is_empty() {
        return sub;
    }
    let mapper = checker.new_type_mapper(&sources, &targets);
    checker.instantiate_type(sub, mapper)
}

/// The type `value`, of the members of the class whose declared type is
/// `class`, as it is in a member run on an instance of the subclass
/// whose declared type is `sub`: each type parameter of the class
/// instantiated as the argument the subclass's `extends` chain gives it
/// there (`instance_of_class`), in the subclass's own type parameters.
/// `value` where the chain gives none.
fn value_at_subclass(
    checker: &mut Checker<'_>,
    value: TypeId,
    sub: TypeId,
    class: TypeId,
) -> TypeId {
    let Some(through) = instance_of_class(checker, sub, class) else {
        return value;
    };
    let Some(parameters) = checker
        .ty(class)
        .data
        .as_interface_type()
        .map(|interface| interface.type_parameters().to_vec())
    else {
        return value;
    };
    let arguments = checker.type_arguments_of(through).to_vec();
    // (A class of no type parameters has nothing to map; an instance of
    // the chain has an argument for each, a defence.)
    if parameters.is_empty() || parameters.len() > arguments.len() {
        return value;
    }
    let arguments = arguments
        .get(..parameters.len())
        .unwrap_or_default()
        .to_vec();
    let mapper = checker.new_type_mapper(&parameters, &arguments);
    checker.instantiate_type(value, mapper)
}
