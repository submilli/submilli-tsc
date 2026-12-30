//! What the tests before a copy keep from it (I-2398, D-1595): of a value that
//! a call gives a type parameter, `if (Array.isArray(t)) return …;` leaves no
//! array for the `Object.assign` below it, so the rows
//! `object-assign-held-instance` (O-582), `object-assign-parameter-built-in`
//! (O-637) and `object-assign-of-built-in-interface` (O-670) are no errors for
//! one.
//!
//! The checker's own flow walk says it: TypeScript narrows no `T` by such a
//! test, but a read whose type is `number[]` is `never` past it. So each type
//! given is asked at the read that is copied and at each argument on its way
//! there ([`Way`]). TypeScript trusts more than a copy may, so a test tells
//! only
//! - of a name that nothing assigns after it is read or in a function within: a
//!   call may write a field, an element or a captured variable after the test,
//!   and a getter gives another value;
//! - of a value that the type names by its class ([`is_nominal`]): of an
//!   interface or a mapped type, each class of the program that has such an
//!   instance is asked instead ([`super::given`]);
//! - by a type predicate, of a value whose class extends the one it claims, and
//!   whose elements' do ([`Guards::is_taken_by_shape`]).
//!
//! Elsewhere the error stands.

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

use indexmap::IndexSet;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use super::built_ins::mapped_from;
use super::const_value;
use crate::ast::{Ast, is_function_like, is_this_parameter, skip_outer_expressions};
use crate::flow_walks::left_by_the_walk;
use crate::prelude::{
    Checker, Node, ObjectFlags, OuterExpressionKinds, SignatureKind, SymbolId, SyntaxKind,
    TypeFlags, TypeId,
};
use crate::type_parts::union_members;

/// The flow walks that the copies of a program ask for at most, each about as
/// long as the function it is in. Past it the errors stand.
const MAX_WALKS: usize = 1 << 14;

/// The names that one value is read by on its way to the copy: the copy's own
/// first, where it is one, and the others in one order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Way {
    reads: Vec<Node>,
    /// The last of them, where nothing but it gives the value.
    last: Option<Node>,
}

/// The parameter whose value a read has.
pub(super) struct ReadParameter {
    function: Node,
    position: usize,
}

impl Way {
    /// The way of the value of the expression `copied` to its copy.
    pub(super) fn to(ast: &Ast, copied: Node) -> Self {
        let read = read_of(ast, copied);
        Self {
            reads: read.into_iter().collect(),
            last: read,
        }
    }

    /// The reads on it.
    pub(super) fn reads(&self) -> &[Node] {
        &self.reads
    }

    /// The name that alone gives the value, if one does.
    pub(super) fn last(&self) -> Option<Node> {
        self.last
    }

    /// The way by the call `call` of `function`, before which the value was
    /// that of `parameter`.
    pub(super) fn through(
        &self,
        ast: &Ast,
        parameter: Option<&ReadParameter>,
        (call, function): (Node, Node),
    ) -> Self {
        let argument = parameter
            .filter(|parameter| call.is_some() && parameter.function == function)
            .and_then(|parameter| argument_of(ast, call, parameter.position))
            .and_then(|argument| read_of(ast, argument));
        let mut reads = self.reads.clone();
        if let Some(argument) = argument
            && !reads.contains(&argument)
        {
            reads.push(argument);
            // (In one order, so that calls within calls give each set once.)
            if let Some(others) = reads.get_mut(1..) {
                others.sort_unstable();
            }
        }
        Self {
            reads,
            last: argument,
        }
    }
}

/// The name that `value` reads, past what leaves the value as it is.
fn read_of(ast: &Ast, value: Node) -> Option<Node> {
    let read = skip_outer_expressions(ast, value, OuterExpressionKinds::OEK_ALL);
    (read.kind(ast) == SyntaxKind::Identifier).then_some(read)
}

/// The argument of the call `call` at `position`, where no spread is before it.
fn argument_of(ast: &Ast, call: Node, position: usize) -> Option<Node> {
    let mut arguments = call.arguments(ast).iter();
    let before = arguments.by_ref().take(position);
    let is_told = before
        .filter(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
        .count()
        == 0;
    let argument = arguments.next()?;
    (is_told && argument.kind(ast) != SyntaxKind::SpreadElement).then_some(argument)
}

/// Names, with their variables.
type Names = Rc<[(Node, SymbolId)]>;

/// The names that have the value of the name `read` where it is read, with
/// their variables: its own, where no assignment is after it or in a function
/// within, and, of a `const` that another name initializes, that one, where
/// nothing assigns it at all.
fn names_of(checker: &mut Checker<'_>, ast: &Ast, read: Node) -> Vec<(Node, SymbolId)> {
    let mut found: Vec<(Node, SymbolId)> = Vec::new();
    let mut seen = FxHashSet::default();
    let mut next = Some(read);
    while let Some(name) = next.take() {
        let symbol = checker.get_resolved_symbol(name);
        if symbol.is_nil() || !seen.insert(symbol) {
            break;
        }
        let is_settled = is_fixed(checker, symbol)
            || name == read && checker.is_past_last_assignment(symbol, read);
        if !is_settled {
            break;
        }
        found.push((name, symbol));
        next = const_value(checker, ast, name).and_then(|(_, value)| read_of(ast, value));
    }
    found
}

/// Whether the variable `symbol` has one value.
fn is_fixed(checker: &mut Checker<'_>, symbol: SymbolId) -> bool {
    checker.is_constant_variable(symbol) || !checker.is_symbol_assigned(symbol)
}

/// The parameter, of no default, that the variable `symbol` is.
fn parameter_of(checker: &Checker<'_>, ast: &Ast, symbol: SymbolId) -> Option<ReadParameter> {
    let declaration = checker.sym(symbol).value_declaration;
    if declaration.is_nil()
        || declaration.kind(ast) != SyntaxKind::Parameter
        || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
        || declaration.dot_dot_dot_token(ast).is_some()
        || declaration.initializer(ast).is_some()
    {
        return None;
    }
    let function = declaration.parent(ast);
    let parameters = function.parameters(ast);
    // (A `this` parameter takes no argument.)
    let first = parameters.iter().next()?;
    if is_this_parameter(ast, first) {
        return None;
    }
    let position = parameters
        .iter()
        .position(|parameter| parameter == declaration)?;
    Some(ReadParameter { function, position })
}

/// What the tests of a program keep from its copies.
pub(super) struct Guards {
    /// What is left of [`MAX_WALKS`].
    walks_left: usize,
    /// The names that have the value of a read ([`names_of`]).
    names: FxHashMap<Node, Names>,
    /// Whether no value of the type reaches the read.
    known: FxHashMap<(Node, TypeId), bool>,
    /// The types that the type predicates called in a function say a value is
    /// of, by the function; none where one of its calls has no signature.
    claimed: FxHashMap<Node, Option<Rc<[TypeId]>>>,
}

impl Default for Guards {
    fn default() -> Self {
        Self {
            walks_left: MAX_WALKS,
            names: FxHashMap::default(),
            known: FxHashMap::default(),
            claimed: FxHashMap::default(),
        }
    }
}

impl Guards {
    /// The parameter that the name `read` has the value of, which nothing
    /// assigns.
    pub(super) fn parameter_read(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        read: Node,
    ) -> Option<ReadParameter> {
        let names = self.names_of(checker, ast, read);
        let &(_, symbol) = names.last()?;
        if !is_fixed(checker, symbol) {
            return None;
        }
        parameter_of(checker, ast, symbol)
    }

    /// [`names_of`], recorded.
    fn names_of(&mut self, checker: &mut Checker<'_>, ast: &Ast, read: Node) -> Names {
        if let Some(known) = self.names.get(&read) {
            return Rc::clone(known);
        }
        let found: Names = names_of(checker, ast, read).into();
        self.names.insert(read, Rc::clone(&found));
        found
    }

    /// Whether a test keeps each value of the type `ty`, no union, from one of
    /// `reads`.
    pub(super) fn keep_out(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        reads: &[Node],
        ty: TypeId,
    ) -> bool {
        if reads.is_empty() {
            return false;
        }
        // (Whose values one is of, a type parameter of the caller's leaves open.)
        if !is_nominal(checker, ty) && checker.could_contain_type_variables(ty) {
            return false;
        }
        let types = types_of_values(checker, ty);
        reads
            .iter()
            .any(|&read| types.iter().any(|&ty| self.keeps(checker, ast, read, ty)))
    }

    /// Whether a value of the type `ty` never reaches the read `read`.
    fn keeps(&mut self, checker: &mut Checker<'_>, ast: &Ast, read: Node, ty: TypeId) -> bool {
        if let Some(&known) = self.known.get(&(read, ty)) {
            return known;
        }
        let mut keeps = false;
        if self.walks_left == 0 {
            return false;
        }
        for &(name, symbol) in self.names_of(checker, ast, read).iter() {
            let Some(left) = self.walks_left.checked_sub(1) else {
                return false;
            };
            self.walks_left = left;
            let left = left_by_the_walk(checker, ast, (name, Some(symbol)), read, ty);
            keeps = checker.ty(left).flags.intersects(TypeFlags::NEVER)
                && !self.is_taken_by_shape(checker, ast, read, ty);
            if keeps {
                break;
            }
        }
        self.known.insert((read, ty), keeps);
        keeps
    }

    /// Whether a type predicate called around the node `at` may take a value of
    /// the type `ty` for one of a type that it only has the shape of.
    /// TypeScript's walk takes the value away where the predicate is `false`
    /// (`v is P`, of a `Q` whose members `P` has), though `v instanceof P` is
    /// `false` of it, and it goes on to the copy.
    fn is_taken_by_shape(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        at: Node,
        ty: TypeId,
    ) -> bool {
        let Some(claimed) = self.claimed_around(checker, ast, at) else {
            return true;
        };
        claimed.iter().any(|&claimed| {
            let mut pairs_left = MAX_PAIRS_COMPARED;
            // (The walk's own relations: the narrowed type is found by either.)
            !is_told_by_class(checker, ty, claimed, 0, &mut pairs_left)
                && (checker.is_type_subtype_of(ty, claimed)
                    || checker.is_type_assignable_to(ty, claimed))
        })
    }

    /// The types, no primitives, that the type predicates called in the
    /// outermost function around `at`, or in its file where none is, say a
    /// value is of. (Of a primitive the rule of a guard's body tells.)
    fn claimed_around(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        at: Node,
    ) -> Option<Rc<[TypeId]>> {
        let (mut function, mut last) = (None, at);
        let mut around = at.parent(ast);
        while around.is_some() {
            if is_function_like(ast, around) {
                function = Some(around);
            }
            last = around;
            around = around.parent(ast);
        }
        let outermost = function.unwrap_or(last);
        if let Some(known) = self.claimed.get(&outermost) {
            return known.clone();
        }
        let found = types_claimed_in(checker, ast, outermost);
        self.claimed.insert(outermost, found.clone());
        found
    }
}

/// The types, no primitives, that the type predicates called in `function` say
/// a value is of. None where a call has no signature to tell.
fn types_claimed_in(checker: &mut Checker<'_>, ast: &Ast, function: Node) -> Option<Rc<[TypeId]>> {
    let mut found: IndexSet<TypeId, FxBuildHasher> = IndexSet::default();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if node.kind(ast) != SyntaxKind::CallExpression {
            continue;
        }
        let facts = checker.typed_facts().expression(node);
        let signature = facts.and_then(|facts| facts.signature)?;
        let predicate = checker.get_type_predicate_of_signature_exported(signature);
        if predicate.is_nil() {
            continue;
        }
        let claimed = checker.pred(predicate).type_();
        if claimed.is_some() {
            let members = union_members(checker, claimed).into_iter();
            found.extend(members.filter(|&member| {
                let flags = checker.ty(member).flags;
                !flags.intersects(TypeFlags::PRIMITIVE)
            }));
        }
    }
    Some(found.into_iter().collect())
}

/// The type arguments within one another that [`is_told_by_class`] looks into.
const MAX_ARGUMENTS_WITHIN: usize = 8;

/// The pairs of types that one question of [`is_told_by_class`] compares, for
/// a class of many type parameters has many within one another. Past them the
/// answer is that nothing is told.
const MAX_PAIRS_COMPARED: usize = 256;

/// Whether a type predicate of the type `claimed`, no primitive, is `true` of
/// each value of the type `ty`, whichever class makes it: its class extends the
/// one claimed, and so do the values that its type arguments are of, for a
/// predicate of a `P[]` asks each element.
fn is_told_by_class(
    checker: &mut Checker<'_>,
    ty: TypeId,
    claimed: TypeId,
    depth: usize,
    pairs_left: &mut usize,
) -> bool {
    let Some(left) = pairs_left.checked_sub(1) else {
        return false;
    };
    *pairs_left = left;
    if checker
        .ty(claimed)
        .flags
        .intersects(TypeFlags::NON_PRIMITIVE)
    {
        // (A function is an `object` to TypeScript, and none by `typeof`.)
        return !is_callable(checker, ty);
    }
    if depth >= MAX_ARGUMENTS_WITHIN || !checker.is_type_derived_from(ty, claimed) {
        return false;
    }
    if checker.is_array_or_tuple_type(claimed) {
        let number = checker.number_type;
        let given = checker.get_index_type_of_type(ty, number);
        let asked = checker.get_index_type_of_type(claimed, number);
        return given.is_some()
            && asked.is_some()
            && is_element_told(checker, given, asked, depth, pairs_left);
    }
    let asked = arguments_of(checker, claimed);
    if asked.is_empty() {
        return true;
    }
    let given = if checker.get_target_type(ty) == checker.get_target_type(claimed) {
        arguments_of(checker, ty)
    } else {
        Vec::new()
    };
    asked.into_iter().enumerate().all(|(at, asked)| {
        is_any_value(checker, asked)
            || given
                .get(at)
                .is_some_and(|&given| is_element_told(checker, given, asked, depth, pairs_left))
    })
}

/// Whether what a predicate asks of an element, that it is of the type `asked`,
/// is so of each value of the type `given`, which is assignable to it.
fn is_element_told(
    checker: &mut Checker<'_>,
    given: TypeId,
    asked: TypeId,
    depth: usize,
    pairs_left: &mut usize,
) -> bool {
    if is_any_value(checker, asked) {
        return true;
    }
    let asked = union_members(checker, asked);
    union_members(checker, given).into_iter().all(|given| {
        if checker.ty(given).flags.intersects(TypeFlags::PRIMITIVE) {
            return true;
        }
        is_nominal(checker, given)
            && asked.iter().any(|&asked| {
                !checker.ty(asked).flags.intersects(TypeFlags::PRIMITIVE)
                    && is_told_by_class(checker, given, asked, depth.saturating_add(1), pairs_left)
            })
    })
}

/// Whether the type `ty` is of each value.
fn is_any_value(checker: &Checker<'_>, ty: TypeId) -> bool {
    let flags = checker.ty(ty).flags;
    flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
}

/// The type arguments of the reference `ty`, none of another type.
fn arguments_of(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    if checker
        .ty(ty)
        .object_flags
        .intersects(ObjectFlags::REFERENCE)
    {
        checker.get_type_arguments(ty).to_vec()
    } else {
        Vec::new()
    }
}

/// Whether `ty` has a call or a construct signature.
fn is_callable(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    [SignatureKind::CALL, SignatureKind::CONSTRUCT]
        .into_iter()
        .any(|kind| !checker.get_signatures_of_type(ty, kind).is_empty())
}

/// Whether the type `ty`, no union, tells what makes each value of it: a
/// primitive, a function, an array or an instance of a class, or a type
/// parameter bounded by one. An interface, a mapped type and an object type
/// take the instance of any class of their members.
pub(super) fn is_nominal(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let parts = if checker.ty(ty).flags.intersects(TypeFlags::INTERSECTION) {
        checker.ty(ty).types().to_vec()
    } else {
        vec![ty]
    };
    parts.into_iter().any(|part| {
        let part = if checker.ty(part).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            checker.get_base_constraint_or_type(part)
        } else {
            part
        };
        checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE)
            || checker.is_class_instance(part)
            || checker.is_array_or_tuple_type(part)
            || is_callable(checker, part)
    })
}

/// The types that each value of `ty`, no union, is of, by which a test may
/// tell it: its own, of a `readonly` array the array's that may be written, for
/// `Array.isArray` finds both, and what a mapped type that keeps each member is
/// made from.
fn types_of_values(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    let mut found = vec![ty];
    if checker.is_array_or_tuple_type(ty) {
        if !checker.is_mutable_array_or_tuple(ty) {
            let number = checker.number_type;
            let element = checker.get_index_type_of_type(ty, number);
            if element.is_some() {
                found.push(checker.create_array_type(element));
            }
        }
    } else if checker.ty(ty).object_flags.intersects(ObjectFlags::MAPPED)
        && let [source] = mapped_from(checker, ty).as_slice()
        && checker.is_type_assignable_to(ty, *source)
    {
        found.push(*source);
    }
    found
}
