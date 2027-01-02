//! The reading of `new this(…)` in a static member that runs on a
//! subclass, which the rules after the check (`class_rules`: rows
//! `static-this-construct`, O-160, and `abstract-this-construct`, O-167;
//! INT-078) and the lowering (`lowering`'s `calls`, I-353, I-421) share,
//! so that the lowering refuses what a rule rejects and the rule's error
//! covers that refusal.
//!
//! TypeScript types `this` in a static member as `typeof` the member's
//! class, checks `new this(…)` against that class's constructor, and
//! checks no subclass's constructor against its base's on the static
//! side: a subclass the member runs on is constructed with arguments of
//! the base's parameter types. What it owns:
//!
//! - the `new this(…)` expressions of a static member
//!   ([`this_constructs`]);
//! - how a subclass's constructor takes the arguments of one
//!   ([`takes_base_arguments`]) and, of a generic subclass, the type
//!   arguments its base's decide ([`subclass_type_arguments`]);
//! - where the rule reports a subclass that does not take them
//!   ([`rejected_at`]);
//! - two readings of the checker's types the lowering uses elsewhere too:
//!   the instance of a class an instance of a subclass is
//!   ([`instance_of_class`]), and how one signature takes a call checked
//!   at another ([`signature_takes`]).
//!
//! What it does not own: the lowering of the `new` (`lowering`'s
//! `calls`) and the rules' messages (`class_rules`).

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
use crate::prelude::{
    Checker, ModifierFlags, Node, ObjectFlags, SignatureId, SignatureKind, SymbolId, SyntaxKind,
    TypeId,
};

/// The most classes a chain of bases is followed through: the bound of
/// the walk (a cycle, the pin's TS2506, is cut by the checker's
/// resolution of bases, which gives a class of one no base). A longer
/// chain finds no instance, and the view's read is refused, never wrong.
pub(crate) const MAX_CHAIN: usize = 4096;

/// How a signature takes a call checked at another
/// ([`signature_takes`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parameters {
    /// It takes every argument a call checked at the other passes.
    Accepted,
    /// It declares fewer.
    Fewer,
    /// One of them does not take the other's argument.
    Narrower,
}

/// [`Parameters`] with the position of the first parameter that does not
/// take its argument ([`compare_positions`]).
#[derive(Clone, Copy)]
enum Compared {
    Accepted,
    Fewer,
    Narrower { position: i32 },
}

/// The type arguments of a generic subclass a `new` of `this` run on it
/// constructs ([`subclass_type_arguments`], I-421).
#[derive(Clone)]
pub(crate) enum SubclassArguments {
    /// Decided from the base's, the checker's types.
    Decided(Vec<TypeId>),
    /// Not decided: its `extends` names a type parameter inside another
    /// type (I-428).
    Undecided,
    /// No instance is of the `new`'s type (row `static-this-construct`).
    Unsound,
}

/// How a subclass's constructor takes the arguments of a `new` of `this`
/// checked against its base's ([`takes_base_arguments`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThisArguments {
    /// Each, at a parameter that takes it.
    Taken,
    /// Each it declares a parameter for, of fewer than the call passes.
    Fewer,
    /// Not (row `static-this-construct`).
    Not(NotTaken),
}

/// Why a subclass's constructor does not take the arguments of a `new` of
/// `this`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotTaken {
    /// It requires more arguments than the signature the `new` resolved
    /// to: its parameter at `position` is the first a call may leave out.
    Required { found: SignatureId, position: i32 },
    /// Its parameter at `position` does not take the argument there.
    Narrower { found: SignatureId, position: i32 },
    /// No constructor to compare: the `new` resolved to no signature (the
    /// pin's error), or the class's constructor is none the checker
    /// gives one signature of.
    Unresolved,
}

/// The `new this(…)` expressions (`this` in parentheses too) of the
/// static method or accessor `member`, in its parameters' defaults and
/// body and past arrow functions, where `this` is the class the member
/// runs on: not in a function, a method or a class within (whose `this`
/// is its own), but in the computed names of a method or a class's
/// members and in a class's `extends` clause, which JavaScript evaluates
/// where they are (as `class_rules`' `reads_this_of_its_own` walks).
pub(crate) fn this_constructs(ast: &Ast, member: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut pending = Vec::new();
    member.for_each_child(ast, |child| {
        pending.push(child);
        false
    });
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::NewExpression
                if crate::ast::skip_parentheses(ast, node.expression(ast)).kind(ast)
                    == SyntaxKind::ThisKeyword =>
            {
                found.push(node);
            }
            SyntaxKind::FunctionDeclaration | SyntaxKind::FunctionExpression => continue,
            SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                push_computed_name(ast, node, &mut pending);
                continue;
            }
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression => {
                for clause in node.heritage_clauses(ast).nodes(ast).iter() {
                    pending.push(clause);
                }
                for inner in node.members(ast).iter() {
                    push_computed_name(ast, inner, &mut pending);
                }
                continue;
            }
            _ => {}
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    // In source order: the walk's stack gives them backwards.
    found.sort_by_key(|node| node.pos(ast));
    found
}

/// Pushes the computed name of the member `member` (`[e]`) on `pending`.
pub(crate) fn push_computed_name(ast: &Ast, member: Node, pending: &mut Vec<Node>) {
    let name = member.name(ast);
    if name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName {
        pending.push(name);
    }
}

/// Whether the class member `member` is a static method or accessor of a
/// body, of no `this` parameter: the static members a subclass's `this`
/// runs as `typeof` the member's class (a static field's initializer and
/// a static block run once, with `this` their own class; a `this`
/// parameter types `this` itself, and TypeScript checks each call's
/// receiver against it, TS2684).
pub(crate) fn is_static_member_run_on_subclasses(ast: &Ast, member: Node) -> bool {
    matches!(
        member.kind(ast),
        SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
    ) && member.body(ast).is_some()
        && member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
        && crate::ast::get_this_parameter(ast, member).is_nil()
}

/// The instance of the class whose declared type is `declared` that a
/// value of the type `instance` is, where `instance` is an instance of
/// that class or of a class that extends it: `instance` itself, or the
/// base of it that names the class, each base instantiated by the type
/// arguments of the class below it (and its `this` argument), as the
/// checker instantiates a reference's bases for its members
/// (`resolveObjectTypeMembers`). `None` where no base on the chain names
/// the class.
pub(crate) fn instance_of_class(
    checker: &mut Checker<'_>,
    instance: TypeId,
    declared: TypeId,
) -> Option<TypeId> {
    let mut found = None;
    walk_bases(checker, instance, &mut |target, current| {
        if target == declared {
            found = Some(current);
            false
        } else {
            true
        }
    });
    found
}

/// The instances of the classes the class whose declared type is
/// `declared` extends, nearest first, each instantiated by the type
/// arguments of the class below it, as [`instance_of_class`] walks them
/// (`field_checks`, O-163). Past [`MAX_CHAIN`] bases the chain
/// stops there: the classes above are left out (the back end takes no
/// such hierarchy, and the checker's own work bounds it long before).
pub(crate) fn instances_above(checker: &mut Checker<'_>, declared: TypeId) -> Vec<TypeId> {
    let mut above = Vec::new();
    walk_bases(checker, declared, &mut |_, current| {
        if current != declared {
            above.push(current);
        }
        true
    });
    above
}

/// The instances of the classes the instances of classes extend
/// ([`instance_of_class`]), recorded per instance for a pass over many
/// classes and the `new`s above them: each instance's chain of bases is
/// walked once, to its top, so a chain of n classes costs n walks of at
/// most n bases, not one per class and base.
#[derive(Default)]
pub(crate) struct Instances {
    /// The instances walked.
    walked: FxHashSet<TypeId>,
    /// Of an instance walked and a class's declared type its chain names,
    /// the base of it that names the class (the nearest).
    found: FxHashMap<(TypeId, TypeId), TypeId>,
    /// Of an implementation of overloads and an overload's signature (an
    /// inherited constructor's, instantiated through its classes'
    /// `extends`), the implementation's type arguments as it
    /// ([`instantiated_as`]): each built from its target's.
    arguments: FxHashMap<(SignatureId, SignatureId), Vec<TypeId>>,
    /// Of a class declaring a constructor of overloads, its
    /// implementation (`None`: none), each class's members searched once.
    implementations: FxHashMap<Node, Option<Node>>,
}

impl Instances {
    /// [`instance_of_class`], from the record.
    pub(crate) fn of(
        &mut self,
        checker: &mut Checker<'_>,
        instance: TypeId,
        declared: TypeId,
    ) -> Option<TypeId> {
        if self.walked.insert(instance) {
            let found = &mut self.found;
            walk_bases(checker, instance, &mut |target, current| {
                found.entry((instance, target)).or_insert(current);
                true
            });
        }
        self.found.get(&(instance, declared)).copied()
    }
}

/// The walk of [`instance_of_class`]: `visit` is given each class's
/// declared type up the chain from `instance` (itself first) with the
/// instance of it, while it returns `true`.
fn walk_bases(
    checker: &mut Checker<'_>,
    instance: TypeId,
    visit: &mut dyn FnMut(TypeId, TypeId) -> bool,
) {
    let mut current = instance;
    for _ in 0..MAX_CHAIN {
        let target = checker.get_target_type(current);
        if !visit(target, current) {
            return;
        }
        // A defence: the callers give instances of classes that extend
        // the class, each a class's reference or its declared type.
        if !checker
            .ty(target)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE)
        {
            return;
        }
        // A class has one base (more is the pin's TS1174); none ends
        // the chain below the class: no instance of it.
        let Some(&base) = checker.get_base_types(target).first() else {
            return;
        };
        // (A defence: a class's or an interface's type is an
        // interface type, which the flag above tests.)
        let Some(interface) = checker.ty(target).data.as_interface_type() else {
            return;
        };
        let parameters = interface.all_type_parameters.to_vec();
        if parameters.is_empty() || target == current {
            current = base;
            continue;
        }
        // The arguments, then `current` as the `this` argument where
        // only that one is missing (`resolveTypeReferenceMembers`).
        let mut arguments = checker.type_arguments_of(current).to_vec();
        if arguments.len().saturating_add(1) == parameters.len() {
            arguments.push(current);
        }
        // (A defence: `parameters` is not empty, nor are the arguments
        // padded to it.)
        let Some(&this_argument) = arguments.last() else {
            return;
        };
        let mapper = checker.new_type_mapper(&parameters, &arguments);
        let instantiated = checker.instantiate_type(base, mapper);
        current = checker.get_type_with_this_argument(instantiated, this_argument, false);
    }
    // A chain past the bound: no instance (above).
}

/// How the signature `found` takes the arguments of a call checked at the
/// signature `expected`, position by position as TypeScript's relation of
/// signatures compares them (`compareSignaturesRelated`: up to the longer
/// list where `expected` has a rest parameter, whose arguments may reach
/// any position, and up to `expected`'s count otherwise;
/// `getTypeAtPosition` reads a rest's element past its place): each of
/// `expected`'s types assignable to `found`'s at the position; `Fewer`
/// where `found`, of no rest parameter, declares no parameter at a
/// position a call may pass; `Narrower` where one does not take its
/// argument.
pub(crate) fn signature_takes(
    checker: &mut Checker<'_>,
    found: SignatureId,
    expected: SignatureId,
) -> Parameters {
    match compare_positions(checker, found, expected) {
        Compared::Accepted => Parameters::Accepted,
        Compared::Fewer => Parameters::Fewer,
        Compared::Narrower { .. } => Parameters::Narrower,
    }
}

/// [`signature_takes`], with the position of the parameter that does not
/// take its argument.
fn compare_positions(
    checker: &mut Checker<'_>,
    found: SignatureId,
    expected: SignatureId,
) -> Compared {
    let expected_count = checker.get_parameter_count(expected);
    let found_count = checker.get_parameter_count(found);
    let found_rest = checker.has_effective_rest_parameter(found);
    let upto = if checker.has_effective_rest_parameter(expected) {
        expected_count.max(found_count)
    } else {
        expected_count
    };
    let mut outcome = Compared::Accepted;
    for position in 0..upto {
        if position >= found_count && !found_rest {
            outcome = Compared::Fewer;
            break;
        }
        let source = checker.get_type_at_position(expected, position);
        let target = checker.get_type_at_position(found, position);
        if !checker.is_type_assignable_to(source, target) {
            return Compared::Narrower { position };
        }
    }
    outcome
}

/// The type arguments of the generic class `symbol` at the `new` `node`
/// of `this` in a static member of its base `base` (a class it extends,
/// through others or not), which constructs it (I-421), where
/// `constructed` is the checker's type of the `new`: TypeScript checks the
/// `new` against the base's constructor and decides none of the class's.
/// The base's, the checker's type of the `new`, are mapped through the
/// class's `extends` (the base's instance as the class's type parameters
/// write it, [`instance_of_class`]): a type parameter the base's instance
/// names as an argument alone takes the base's argument there; one it
/// names nowhere its constraint at the other arguments, else `unknown`,
/// the widest it may be (no value the base reads is of it). Undecided
/// ([`SubclassArguments::Undecided`], I-428) where an argument names a
/// type parameter inside another type (`Box<U[]>`). No instance of the
/// class is of the `new`'s type ([`SubclassArguments::Unsound`],
/// TypeScript's static side, row `static-this-construct`, O-160) where
/// two positions give one parameter two types (`Twin<U> extends Pair<U,
/// U>` at `Pair<number, string>`), a decided argument is outside its
/// parameter's constraint at the decided arguments (`G<U extends string>`
/// at `number`), or the instance so decided is not of the `new`'s type (a
/// base's argument the class's `extends` writes otherwise). The bases'
/// instances come from `instances`' record where it is given (a pass over
/// many classes), else from a walk of their own.
pub(crate) fn subclass_type_arguments(
    checker: &mut Checker<'_>,
    mut instances: Option<&mut Instances>,
    constructed: TypeId,
    symbol: SymbolId,
    base: SymbolId,
) -> SubclassArguments {
    let declared = checker.get_declared_type_of_symbol(symbol);
    let base_declared = checker.get_declared_type_of_symbol(base);
    let parameters_of = |checker: &mut Checker<'_>, declared: TypeId| {
        checker
            .ty(declared)
            .data
            .as_interface_type()
            .map(|interface| interface.type_parameters().to_vec())
    };
    let (Some(parameters), Some(base_parameters)) = (
        parameters_of(checker, declared),
        parameters_of(checker, base_declared),
    ) else {
        // A defence: a class's declared type is an interface type.
        return SubclassArguments::Undecided;
    };
    let base_count = base_parameters.len();
    let mut instance_of =
        |checker: &mut Checker<'_>, instance: TypeId, declared: TypeId| match instances
            .as_deref_mut()
        {
            Some(instances) => instances.of(checker, instance, declared),
            None => instance_of_class(checker, instance, declared),
        };
    let Some(through) = instance_of(checker, declared, base_declared) else {
        return SubclassArguments::Undecided;
    };
    let through_arguments = checker.type_arguments_of(through).to_vec();
    let base_arguments = match base_count {
        0 => Vec::new(),
        _ => match instance_of(checker, constructed, base_declared) {
            Some(instance) => checker.type_arguments_of(instance).to_vec(),
            None => return SubclassArguments::Undecided,
        },
    };
    let mut decided: Vec<Option<TypeId>> = vec![None; parameters.len()];
    for (position, argument) in through_arguments.iter().take(base_count).enumerate() {
        if let Some(index) = parameters
            .iter()
            .position(|parameter| parameter == argument)
        {
            let (Some(value), Some(slot)) = (
                base_arguments.get(position).copied(),
                decided.get_mut(index),
            ) else {
                return SubclassArguments::Undecided;
            };
            match slot {
                None => *slot = Some(value),
                Some(already) if *already == value => {}
                Some(_) => return SubclassArguments::Unsound,
            }
        } else if checker.could_contain_type_variables(*argument) {
            return SubclassArguments::Undecided;
        }
    }
    // A type parameter `extends` names nowhere: its constraint at the
    // other arguments, the widest it may be (not its default, which may
    // be narrower than a value its class's members give it); `unknown`
    // where it has none. A constraint may name a parameter declared
    // after it: the passes repeat until no argument changes, at most
    // once per type parameter and once more to see none change (a chain
    // of constraints is no longer). Constraints that refer to each other
    // change at every pass and decide no argument (I-428): undecided, not
    // a class of no instance of the type.
    let unknown = checker.get_unknown_type();
    let named: Vec<bool> = decided.iter().map(Option::is_some).collect();
    let mut arguments: Vec<TypeId> = decided
        .iter()
        .map(|argument| argument.unwrap_or(unknown))
        .collect();
    let mut settled = false;
    // The mapper of the current arguments, built again only after one
    // changes (a chain of constraints changes about one a pass).
    let mut current = None;
    for _ in 0..=parameters.len() {
        let mut changed = false;
        for (index, parameter) in parameters.iter().enumerate() {
            if named.get(index).copied().unwrap_or(true) {
                continue;
            }
            let constraint = checker.get_constraint_of_type_parameter(*parameter);
            if constraint.is_nil() {
                continue;
            }
            let mapper = match current {
                Some(mapper) => mapper,
                None => {
                    let mapper = checker.new_type_mapper(&parameters, &arguments);
                    current = Some(mapper);
                    mapper
                }
            };
            let argument = checker.instantiate_type(constraint, mapper);
            if let Some(slot) = arguments.get_mut(index)
                && *slot != argument
            {
                *slot = argument;
                changed = true;
                current = None;
            }
        }
        if !changed {
            settled = true;
            break;
        }
    }
    if !settled {
        return SubclassArguments::Undecided;
    }
    // Each argument within its parameter's constraint at the decided
    // arguments, as TypeScript checks a reference's arguments
    // (`checkTypeArgumentConstraints`).
    let mapper = checker.new_type_mapper(&parameters, &arguments);
    for (parameter, argument) in parameters.iter().zip(&arguments) {
        let constraint = checker.get_constraint_of_type_parameter(*parameter);
        if constraint.is_nil() {
            continue;
        }
        let constraint = checker.instantiate_type(constraint, mapper);
        if !checker.is_type_assignable_to_exported(*argument, constraint) {
            return SubclassArguments::Unsound;
        }
    }
    let instance = checker.create_type_reference(declared, &arguments);
    if checker.is_type_assignable_to_exported(instance, constructed) {
        SubclassArguments::Decided(arguments)
    } else {
        SubclassArguments::Unsound
    }
}

/// How the constructor of the class `symbol` takes the arguments of the
/// `new` `node` of `this`, which the checker checked against the
/// signature `expected` the `new` resolved to (`None`: none, the pin's
/// error): each of that signature's parameter types assignable to the
/// constructor's at its position ([`signature_takes`], past either's rest
/// too), and no more required than it requires (contravariant); fewer
/// parameters than the call passes (or a spread may pass), where it has
/// no rest parameter. A generic class's at its `decided` type arguments
/// (I-421). Of a class whose constructor has overloads, the
/// implementation's, which JavaScript runs.
pub(crate) fn takes_base_arguments(
    checker: &mut Checker<'_>,
    ast: &Ast,
    instances: Option<&mut Instances>,
    node: Node,
    expected: Option<SignatureId>,
    symbol: SymbolId,
    decided: Option<&[TypeId]>,
) -> ThisArguments {
    let Some(expected) = expected else {
        return ThisArguments::Not(NotTaken::Unresolved);
    };
    // (A generic class's at its decided type arguments, I-421.)
    let run = checker.sig(expected).declaration;
    let Some(found) = constructor_signature(checker, ast, instances, symbol, run, decided) else {
        return ThisArguments::Not(NotTaken::Unresolved);
    };
    let required = checker.get_min_argument_count(expected);
    if checker.get_min_argument_count(found) > required {
        return ThisArguments::Not(NotTaken::Required {
            found,
            position: required,
        });
    }
    let found_count = checker.get_parameter_count(found);
    match compare_positions(checker, found, expected) {
        Compared::Narrower { position } => {
            ThisArguments::Not(NotTaken::Narrower { found, position })
        }
        Compared::Fewer => ThisArguments::Fewer,
        // A constructor of a rest parameter takes every argument; one of
        // none, more than it declares (a spread's, whatever it holds)
        // where the call may pass them.
        Compared::Accepted => {
            if checker.has_effective_rest_parameter(found) {
                return ThisArguments::Taken;
            }
            let arguments = node.arguments(ast);
            let spread = arguments
                .iter()
                .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement);
            if spread || i32::try_from(arguments.len()).is_ok_and(|written| written > found_count) {
                ThisArguments::Fewer
            } else {
                ThisArguments::Taken
            }
        }
    }
}

/// The construct signature of the class `symbol` that JavaScript's `new`
/// of it runs: its one (its own constructor's, or its base's); of a
/// constructor of overloads (one or more), the implementation's, the
/// constructor of a body beside them. `None` where there is none such
/// (overloads of no implementation, an ambient class's, keep their one
/// signature where there is one). A class that inherits the constructor of a
/// built-in whose value is an interface's (`RangeError`, whose interface has
/// `Error`'s signature too) has each of its signatures: the one declared at
/// `run`, which the `new` was checked against, as both run that constructor.
/// Of a generic class, at the type arguments `decided`. The overloads'
/// instantiations are recorded in `instances`, where given.
fn constructor_signature(
    checker: &mut Checker<'_>,
    ast: &Ast,
    instances: Option<&mut Instances>,
    symbol: SymbolId,
    run: Node,
    decided: Option<&[TypeId]>,
) -> Option<SignatureId> {
    let class_type = checker.get_type_of_symbol(symbol);
    let found = checker.get_signatures_of_type(class_type, SignatureKind::CONSTRUCT);
    let first = *found.first()?;
    let count = found.len();
    let declaration = checker.sig(first).declaration;
    // The overloads' class declares the implementation, a constructor of
    // a body (an overload has none), searched once per class where
    // `instances` records it.
    let mut instances = instances;
    let implementation = if declaration.is_some()
        && declaration.kind(ast) == SyntaxKind::Constructor
        && declaration.body(ast).is_nil()
    {
        let class = declaration.parent(ast);
        let search = || {
            class.members(ast).iter().find(|member| {
                member.kind(ast) == SyntaxKind::Constructor && member.body(ast).is_some()
            })
        };
        match instances.as_deref_mut() {
            Some(instances) => *instances
                .implementations
                .entry(class)
                .or_insert_with(search),
            None => search(),
        }
    } else {
        None
    };
    if let Some(implementation) = implementation {
        let declared = checker.get_signature_from_declaration(implementation);
        return instantiated_as(checker, instances, declared, first, decided);
    }
    let one = if count == 1 {
        first
    } else if run.is_some() && run.kind(ast) == SyntaxKind::ConstructSignature {
        *found
            .iter()
            .find(|&&signature| checker.sig(signature).declaration == run)?
    } else {
        return None;
    };
    Some(match decided {
        Some(decided) => checker.get_signature_instantiation(one, decided, &[], 0),
        None => one,
    })
}

/// The signature `declared` (an implementation, in its class's type
/// parameters) instantiated as the overload `overload` is, then at the
/// type arguments `decided` of the class's own type parameters (the
/// overload's): an inherited constructor of a generic class is its
/// declaration's signature instantiated through each class's `extends`
/// (`getDefaultConstructSignatures`), each instantiation's mapper recorded
/// beside its target. The implementation's type parameters (its class's,
/// the overloads' too) mapped from the declaration outward, the innermost
/// instantiation first, are the type arguments it is instantiated at (an
/// instantiation of the signature itself would give it fresh type
/// parameters); each signature's are recorded in `instances`, where given,
/// so a chain of classes costs one step each. `None` past [`MAX_CHAIN`]
/// instantiations (a defence: one per class of the chain).
fn instantiated_as(
    checker: &mut Checker<'_>,
    mut instances: Option<&mut Instances>,
    declared: SignatureId,
    overload: SignatureId,
    decided: Option<&[TypeId]>,
) -> Option<SignatureId> {
    let parameters = checker.sig(declared).type_parameters.clone();
    if parameters.is_empty() {
        return Some(declared);
    }
    // The class's own type parameters at `decided`, last.
    let own = decided.map(|decided| {
        let own = checker.sig(overload).type_parameters.clone();
        checker.new_type_mapper(&own, decided)
    });
    if checker.sig(overload).target.is_nil() && own.is_none() {
        return Some(declared);
    }
    // The signatures from `overload` toward the declaration's, up to one
    // recorded or the declaration's own.
    let mut chain = Vec::new();
    let mut current = overload;
    let mut arguments = None;
    for _ in 0..MAX_CHAIN {
        if let Some(known) = instances
            .as_deref()
            .and_then(|instances| instances.arguments.get(&(declared, current)))
        {
            arguments = Some(known.clone());
            break;
        }
        let target = checker.sig(current).target;
        if target.is_nil() {
            arguments = Some(parameters.to_vec());
            break;
        }
        chain.push(current);
        current = target;
    }
    let mut arguments = arguments?;
    for &signature in chain.iter().rev() {
        let mapper = checker.sig(signature).mapper;
        arguments = arguments
            .iter()
            .map(|&ty| checker.instantiate_type(ty, mapper))
            .collect();
        if let Some(instances) = instances.as_deref_mut() {
            instances
                .arguments
                .insert((declared, signature), arguments.clone());
        }
    }
    if let Some(own) = own {
        arguments = arguments
            .iter()
            .map(|&ty| checker.instantiate_type(ty, own))
            .collect();
    }
    Some(checker.get_signature_instantiation(declared, &arguments, &[], 0))
}

/// Where the rule of row `static-this-construct` (O-160) reports the
/// class `symbol` whose constructor does not take the arguments of a `new`
/// of `this` (`not`): its constructor's parameter at the position, the
/// declaration of the signature compared (the class's own constructor, or
/// the nearest one it inherits); `None` where the constructor declares no
/// parameter there (a defence: the comparison names a parameter it has).
pub(crate) fn rejected_at(checker: &Checker<'_>, ast: &Ast, not: NotTaken) -> Option<Node> {
    let (found, position) = match not {
        NotTaken::Required { found, position } | NotTaken::Narrower { found, position } => {
            (found, position)
        }
        NotTaken::Unresolved => return None,
    };
    let declaration = checker.sig(found).declaration;
    if declaration.is_nil() {
        return None;
    }
    // The signature's positions leave out a `this` parameter (the pin's
    // TS2681 of a constructor). A position
    // past the list is the rest parameter's, the last. (Walked to the
    // position alone, as the comparison that found it was.)
    let index = usize::try_from(position).ok()?;
    let mut last = None;
    for (at, parameter) in declaration
        .parameters(ast)
        .iter()
        .filter(|&parameter| !crate::ast::is_this_parameter(ast, parameter))
        .enumerate()
    {
        if at == index {
            return Some(parameter);
        }
        last = Some(parameter);
    }
    last
}

/// Where the rule of row `static-this-construct` reports the generic class
/// `class` (its declaration) of no instance of the type TypeScript checks
/// a `new` of `this` at ([`SubclassArguments::Unsound`]): its `extends`
/// clause's type, which decides the base's arguments.
pub(crate) fn unsound_at(ast: &Ast, class: Node) -> Option<Node> {
    let element = crate::prelude::get_class_extends_heritage_element(ast, class);
    element.is_some().then_some(element)
}
