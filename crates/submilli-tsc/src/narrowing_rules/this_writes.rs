//! Row `narrowed-this-member-write` (the operator's O-173, D-514; from
//! INT-075), STC0081: a write or a `delete` of a member of a `this` that
//! TypeScript narrowed to no subclass of its class (`"z" in this`, a
//! `this is I` guard) and that the class does not declare, where a
//! subclass declares it: a written value that the subclass's declaration
//! does not hold, a `delete` of what it declares required. TypeScript
//! types the member by its narrowing alone (`unknown` after `"z" in
//! this`), and the instance's class is then lied to. A write through any
//! other value a test narrowed so is row `narrowed-view-member-write`'s
//! (the operator's O-195, D-995): [`super::view_writes`] finds it, and
//! the finding is made here.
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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::view_writes::{Views, named_members, subclass_at_instance, view_writes};
use super::{Finding, parts};
use crate::ast::Ast;
use crate::diagnostic::Stc;
use crate::features::{Feature, Features};
use crate::member_rules::{Access, reference_kinds, written};
use crate::prelude::{
    AssignmentKind, Checker, ModifierFlags, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId, get_assignment_target_kind, is_class_like, skip_outer_expressions, skip_parentheses,
};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, port_text, text_of};
use crate::this_construct::instance_of_class;

/// The rows of `docs/divergences.md`: of a literal `this`, and of any
/// other value.
const THIS_ROW: &str = "narrowed-this-member-write";
const VIEW_ROW: &str = "narrowed-view-member-write";

/// The classes of the caller's sources, and those that extend each.
#[derive(Default)]
pub(super) struct Classes {
    /// Each class's declared type, found at the first narrowed value
    /// written.
    all: Option<Vec<TypeId>>,
    /// Of a class's declared type, those of the classes that extend it.
    extending: FxHashMap<TypeId, Rc<[TypeId]>>,
    /// What the classes that extend a value's declare of a member.
    demands: FxHashMap<Asked, Rc<[Demand]>>,
    /// The values that each of a member's demands takes
    /// ([`WriteOf::key`]).
    taken: FxHashMap<Asked, FxHashSet<TypeId>>,
    /// What the writes through other values than `this` ask of a type.
    views: Views,
}

/// A member of a value of a class, whose subclasses are asked for it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Asked {
    /// The class's instance, or a literal `this`'s declared class.
    instance: TypeId,
    /// Whether it is a literal `this`'s.
    this: bool,
    /// The member's name.
    name: String,
}

/// A subclass's declaration of a member: the first of those that take the
/// same values.
struct Demand {
    /// The subclass's declared type.
    sub: TypeId,
    /// It as an instance of the value's class may be one of it.
    at: TypeId,
}

/// What tells the values two subclasses' declarations take apart: the
/// member's type, at the subclass and at the class's own type parameters,
/// the class's instance the subclass extends, and whether it is required.
type Takes = (TypeId, TypeId, TypeId, bool);

/// The declared types of the classes of `files`.
fn all_classes(checker: &mut Checker<'_>, ast: &Ast, files: &Files<'_>) -> Vec<TypeId> {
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
    all
}

impl Classes {
    /// The declared types of the classes of `files` that extend the class
    /// of the declared type `class`.
    fn extending(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        class: TypeId,
    ) -> Rc<[TypeId]> {
        if let Some(known) = self.extending.get(&class) {
            return Rc::clone(known);
        }
        let found: Rc<[TypeId]> = self
            .all
            .get_or_insert_with(|| all_classes(checker, ast, files))
            .iter()
            .copied()
            .filter(|&other| other != class && instance_of_class(checker, other, class).is_some())
            .collect();
        self.extending.insert(class, Rc::clone(&found));
        found
    }

    /// The declarations of the member `asked` of the subclasses of the
    /// class of the declared type `class`, one of those that take the same
    /// values (a write of each value is then compared with each once).
    fn demands(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        class: TypeId,
        asked: Asked,
    ) -> Rc<[Demand]> {
        if let Some(known) = self.demands.get(&asked) {
            return Rc::clone(known);
        }
        let name = port_text(&asked.name);
        let mut found = Vec::new();
        let mut seen: FxHashSet<Takes> = FxHashSet::default();
        for &sub in self.extending(checker, ast, files, class).iter() {
            let Some(member) = own_member(checker, sub, &asked.name) else {
                continue;
            };
            let required = is_required_property(checker, member);
            let (at, takes) = if asked.this {
                let mapped = subclass_at_class_parameters(checker, sub, class);
                let through = instance_of_class(checker, sub, class).unwrap_or(TypeId::NIL);
                let at_class = checker.get_type_of_property_of_type_exported(mapped, &name);
                let own = checker.get_type_of_property_of_type_exported(sub, &name);
                (sub, (own, at_class, through, required))
            } else {
                let Some(at) =
                    subclass_at_instance(checker, &mut self.views, sub, class, asked.instance)
                else {
                    continue;
                };
                let own = checker.get_type_of_property_of_type_exported(at, &name);
                (at, (own, TypeId::NIL, TypeId::NIL, required))
            };
            if seen.insert(takes) {
                found.push(Demand { sub, at });
            }
        }
        let found: Rc<[Demand]> = found.into();
        self.demands.insert(asked, Rc::clone(&found));
        found
    }

    /// Whether each demand of `asked` is known to take what `write` writes.
    fn is_taken(&self, asked: &Asked, write: &WriteOf) -> bool {
        let taken = self.taken.get(asked);
        taken
            .zip(write.key())
            .is_some_and(|(taken, key)| taken.contains(&key))
    }

    /// Notes that each demand of `asked` takes what `write` writes.
    fn note_taken(&mut self, asked: Asked, write: &WriteOf) {
        if let Some(key) = write.key() {
            self.taken.entry(asked).or_default().insert(key);
        }
    }
}

/// The findings of the source `root`, those of a `delete` only with its
/// feature among `features`; `classes` what one program's sources share.
pub(super) fn findings(
    checker: &mut Checker<'_>,
    ast: &Ast,
    files: &Files<'_>,
    root: Node,
    features: Features,
    classes: &mut Classes,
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
        // (Off, the gate rejects every `delete`: its one error.)
        if access == Access::Delete && !features.has(Feature::Delete) {
            continue;
        }
        let target = skip_outer_expressions(ast, target, reference_kinds());
        if !super::is_access(ast, target) {
            continue;
        }
        // (Each target's own: the instantiations of a program's writes sum
        // to no limit of one check.)
        checker.begin_query();
        let write = WriteOf {
            target,
            access,
            value: match access {
                Access::Write => written_type(checker, ast, target),
                Access::Delete => None,
            },
        };
        if access == Access::Delete && !is_optional_operand(checker, target) {
            continue;
        }
        found.extend(match this_of_member(checker, ast, target) {
            Some((this, class)) => {
                this_finding(checker, ast, (files, root), classes, &write, (this, class))
            }
            None => view_finding(checker, ast, (files, root), classes, &write),
        });
    }
    found
}

/// A write or a `delete` of a member.
struct WriteOf {
    /// The target of the write, the operand of the `delete`.
    target: Node,
    access: Access,
    /// The type of the written value, where TypeScript gives one.
    value: Option<TypeId>,
}

impl WriteOf {
    /// What a member that takes this write takes: every value of the
    /// type written, or a `delete` (nil); `None` of a value of no type,
    /// which none takes.
    fn key(&self) -> Option<TypeId> {
        match self.access {
            Access::Write => self.value,
            Access::Delete => Some(TypeId::NIL),
        }
    }
}

/// The finding at a write or a `delete` of a member of `this`, a literal
/// one of a member of the class of the declared type `class`.
fn this_finding(
    checker: &mut Checker<'_>,
    ast: &Ast,
    (files, root): (&Files<'_>, Node),
    classes: &mut Classes,
    write: &WriteOf,
    (this, class): (Node, TypeId),
) -> Option<Finding> {
    for name in lacking_members(checker, ast, write.target, this, class) {
        let asked = Asked {
            instance: class,
            this: true,
            name: name.clone(),
        };
        if classes.is_taken(&asked, write) {
            continue;
        }
        let demands = classes.demands(checker, ast, files, class, asked.clone());
        for demand in demands.iter() {
            let otherwise = Otherwise {
                sub: demand.sub,
                at: demand.at,
                class: Some(class),
                receiver: None,
                row: THIS_ROW,
            };
            let found = finding(checker, ast, root, write, &otherwise, &name);
            // (One error at a target, of the first class.)
            if found.is_some() {
                return found;
            }
        }
        classes.note_taken(asked, write);
    }
    None
}

/// The finding at a write or a `delete` of a member of any other value
/// that a test narrowed ([`super::view_writes`]).
fn view_finding(
    checker: &mut Checker<'_>,
    ast: &Ast,
    (files, root): (&Files<'_>, Node),
    classes: &mut Classes,
    write: &WriteOf,
) -> Option<Finding> {
    for view in view_writes(checker, ast, files, &mut classes.views, write.target) {
        for instance in view.instances {
            let class = checker.get_target_type(instance);
            let asked = Asked {
                instance,
                this: false,
                name: view.name.clone(),
            };
            if classes.is_taken(&asked, write) {
                continue;
            }
            let demands = classes.demands(checker, ast, files, class, asked.clone());
            for demand in demands.iter() {
                let otherwise = Otherwise {
                    sub: demand.sub,
                    at: demand.at,
                    class: None,
                    receiver: Some(write.target.expression(ast)),
                    row: VIEW_ROW,
                };
                let found = finding(checker, ast, root, write, &otherwise, &view.name);
                if found.is_some() {
                    return found;
                }
            }
            classes.note_taken(asked, write);
        }
    }
    None
}

/// The literal `this` that the receiver of the access `target` is, in a
/// member that runs on an instance of a class, and that class's declared
/// type.
fn this_of_member(checker: &mut Checker<'_>, ast: &Ast, target: Node) -> Option<(Node, TypeId)> {
    let this = this_through_commas(ast, target.expression(ast))?;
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
    Some((this, checker.get_declared_type_of_symbol(symbol)))
}

/// The names of the members that the write target or `delete` operand
/// `target` may name of `this`, narrowed to no subclass of its class, whose
/// declared type is `class` and which lacks them.
fn lacking_members(
    checker: &mut Checker<'_>,
    ast: &Ast,
    target: Node,
    this: Node,
    class: TypeId,
) -> Vec<String> {
    let facts = checker.typed_facts();
    let Some(narrowed) = facts.expression(this).map(|facts| facts.ty) else {
        return Vec::new();
    };
    if !narrowed_to_no_subclass(checker, narrowed, class) {
        return Vec::new();
    }
    let apparent = checker.get_apparent_type_exported(class);
    let mut names = named_members(checker, ast, target);
    names.retain(|name| {
        checker
            .get_property_of_type_exported(apparent, &port_text(name))
            .is_nil()
    });
    names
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

/// A class that declares a written member otherwise than the narrowing
/// gives it.
struct Otherwise {
    /// Its declared type.
    sub: TypeId,
    /// That type at the instance the value is of: `sub` itself where
    /// [`holds`] maps it by `class`.
    at: TypeId,
    /// The class of the declared type whose members a literal `this` is
    /// in, by whose type parameters [`holds`] reads the written value.
    class: Option<TypeId>,
    /// The narrowed value; `None` for a literal `this`.
    receiver: Option<Node>,
    /// The row that holds the write.
    row: &'static str,
}

/// The property `name` that the class of the declared type `sub` itself
/// declares.
fn own_member(checker: &mut Checker<'_>, sub: TypeId, name: &str) -> Option<SymbolId> {
    let member = checker.get_property_of_type_exported(sub, &port_text(name));
    let owner = checker.ty(sub).symbol;
    (!member.is_nil() && checker.sym(member).parent == owner).then_some(member)
}

/// The finding at the target of `write` (the operand, as TypeScript's
/// errors of a `delete`), of the member `name` that the value's class
/// lacks, where the class of `otherwise` declares the member otherwise.
fn finding(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    write: &WriteOf,
    otherwise: &Otherwise,
    name: &str,
) -> Option<Finding> {
    let Otherwise {
        sub,
        at,
        class,
        receiver,
        row,
    } = otherwise;
    let WriteOf {
        target,
        access,
        value,
    } = *write;
    let member = own_member(checker, *sub, name)?;
    let kept = match access {
        Access::Write => value.is_some_and(|value| holds(checker, value, *at, name, *class)),
        Access::Delete => !is_required_property(checker, member),
    };
    if kept {
        return None;
    }
    let owner = checker.ty(*sub).symbol;
    let text = crate::quoting::quoted_source(ast, root, target);
    let class_name = checker.symbol_to_string(owner);
    let receiver = match receiver {
        Some(receiver) => crate::quoting::quoted_source(ast, root, *receiver),
        None => "this".to_string(),
    };
    match access {
        Access::Write => {
            let declared = checker.get_type_of_property_of_type_exported(*at, &port_text(name));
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
                row,
                message: format!(
                    "'{text}' writes {value} to a member of a narrowed '{receiver}' that the class '{class_name}', which '{receiver}' may be an instance of, declares as '{declared}'."
                ),
                repair: format!(
                    "write through the class's own instance after `{receiver} instanceof {class_name}`, or write a value of the declared type (`{declared}`)"
                ),
            })
        }
        Access::Delete => Some(Finding {
            start: get_token_pos_of_node(ast, target, root, false),
            end: target.end(ast),
            code: Stc::NarrowedThisWrite,
            row,
            message: format!(
                "'delete {text}' removes a member of a narrowed '{receiver}' that the class '{class_name}', which '{receiver}' may be an instance of, declares required."
            ),
            repair: format!(
                "declare the member optional in `{class_name}` (`{name}?: T`), or delete it through the instance of a class that declares it optional, after `{receiver} instanceof`"
            ),
        }),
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
/// narrowed value; any other is row `delete`'s error.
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
