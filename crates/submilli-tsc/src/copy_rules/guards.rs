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
//! there ([`Way`]); and what the walk does not tell, each test by itself
//! ([`super::each_test`]). TypeScript trusts more than a copy may, so a test
//! tells only
//! - of a name that nothing assigns after it is read or in a function within,
//!   and of a field that its class's constructor alone writes
//!   ([`super::fields`]): a call may write another field, an element or a
//!   captured variable after the test, so that of these a test tells only with
//!   no call and no write before the read; and a getter gives another value;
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
use super::each_test::{EachTest, Tested};
use super::fields::{Fields, field_of_this, name_accessed};
use crate::asserted::{names_written_past_their_test, outermost_around};
use crate::ast::{
    Ast, is_access_expression, is_function_like, is_this_parameter, skip_outer_expressions,
    skip_parentheses,
};
use crate::flow_walks::left_by_the_walk;
use crate::prelude::{
    Checker, MapperId, ModifierFlags, Name, Node, ObjectFlags, OuterExpressionKinds, SignatureKind,
    SymbolId, SyntaxKind, TypeFlags, TypeId, TypePredicateId, TypePredicateKind,
    is_narrowable_reference,
};
use crate::type_parts::union_members;

/// The flow walks that the copies of a program ask for at most, each about as
/// long as the function it is in. Past it the errors stand.
const MAX_WALKS: usize = 1 << 14;

/// The reads and the names within one another by which a value is a part of a
/// parameter's, at most.
const MAX_STEPS: usize = 64;

/// The steps from a parameter to a part of it that a way keeps at most: a
/// function that calls itself with a part of what it takes has no end of them.
const MAX_PATH: usize = 8;

/// The elements of an array that a step tells from one another: those after
/// them are one.
const MAX_ELEMENTS_TOLD: usize = 16;

/// A step from a value to a part of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Step {
    /// The member of the name.
    Member(Name),
    /// An element of an array: any, where the text does not tell which.
    Element(Option<usize>),
    /// What it returns, called with no argument.
    Returned,
}

impl Step {
    /// To the element at `position`.
    pub(super) fn element(position: usize) -> Self {
        Self::Element(Some(position.min(MAX_ELEMENTS_TOLD)))
    }

    /// Whether both may be to one part.
    fn may_be(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Element(one), Self::Element(other)) => {
                one.is_none() || other.is_none() || one == other
            }
            _ => self == other,
        }
    }
}

/// Whether the steps of `one` and of `other`, from one value, may be to one part.
pub(super) fn may_be_one_part(one: &[Step], other: &[Step]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.may_be(other))
}

/// What a value is, or is a part of, where the function that has it begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Root {
    Parameter(ReadParameter),
    /// The field of `this`.
    Field(SymbolId),
}

/// A part of a value, or all of it, by no step.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct PartOf<W> {
    pub(super) whole: W,
    pub(super) path: Rc<[Step]>,
}

impl PartOf<Node> {
    /// All of the value of `value`.
    pub(super) fn all(value: Node) -> Self {
        Self {
            whole: value,
            path: Rc::default(),
        }
    }
}

/// The names and the paths that one value is read by on its way to the copy: the
/// copy's own first, where it is one, and the others in one order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Way {
    reads: Vec<Node>,
    /// The last of them, where nothing but it gives the value.
    last: Option<Node>,
    /// What the value is, or is a part of, in the function that reads the last.
    from: Option<PartOf<Root>>,
}

/// The parameter whose value a read has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ReadParameter {
    pub(super) function: Node,
    pub(super) position: usize,
}

impl ReadParameter {
    /// The one that `declaration` declares by a name, with no default.
    pub(super) fn declared(ast: &Ast, declaration: Node) -> Option<Self> {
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
        Some(Self { function, position })
    }

    /// The argument that the call `call` of `function` gives it, where that is
    /// its function and no spread is before it.
    pub(super) fn argument(&self, ast: &Ast, (call, function): (Node, Node)) -> Option<Node> {
        (call.is_some() && self.function == function)
            .then(|| argument_of(ast, call, self.position))
            .flatten()
    }
}

impl Way {
    /// The reads on it.
    pub(super) fn reads(&self) -> &[Node] {
        &self.reads
    }

    /// What the value is, or is a part of, if that is known.
    pub(super) fn from(&self) -> Option<&PartOf<Root>> {
        self.from.as_ref()
    }

    /// [`Self::from`], which the way has no more.
    pub(super) fn take_from(&mut self) -> Option<PartOf<Root>> {
        self.from.take()
    }

    /// Gives the way what its value is a part of.
    pub(super) fn set_from(&mut self, from: Option<PartOf<Root>>) {
        self.from = from;
    }

    /// The way by the value `given`, of which the value of this one is all, and
    /// which `from` is or is a part of.
    pub(super) fn by(&self, ast: &Ast, given: Option<Node>, from: Option<PartOf<Root>>) -> Self {
        let read = given.and_then(|given| read_of(ast, given));
        let mut reads = self.reads.clone();
        if let Some(read) = read
            && !reads.contains(&read)
        {
            reads.push(read);
            // (In one order, so that calls within calls give each set once.)
            if let Some(others) = reads.get_mut(1..) {
                others.sort_unstable();
            }
        }
        Self {
            reads,
            last: read,
            from,
        }
    }
}

/// The name or the path that `value` reads, past what leaves the value as it
/// is.
pub(super) fn read_of(ast: &Ast, value: Node) -> Option<Node> {
    let read = skip_outer_expressions(ast, value, OuterExpressionKinds::OEK_ALL);
    (read.kind(ast) == SyntaxKind::Identifier
        || is_access_expression(ast, read) && is_narrowable_reference(ast, read))
    .then_some(read)
}

/// The argument of the call `call` at `position`, where no spread is before it.
pub(super) fn argument_of(ast: &Ast, call: Node, position: usize) -> Option<Node> {
    let given = given_at(ast, call, position)?;
    given.path.is_empty().then_some(given.whole)
}

/// What the call `call` gives at `position`: the argument there, or an element
/// of the last one, a spread (`f(...ws)`).
pub(super) fn given_at(ast: &Ast, call: Node, position: usize) -> Option<PartOf<Node>> {
    let mut arguments = call.arguments(ast).iter();
    for before in 0..position.saturating_add(1) {
        let argument = arguments.next()?;
        if argument.kind(ast) == SyntaxKind::SpreadElement {
            let element = position.checked_sub(before)?;
            return arguments.next().is_none().then(|| PartOf {
                whole: argument.expression(ast),
                path: [Step::element(element)].into(),
            });
        }
        if before == position {
            return Some(PartOf::all(argument));
        }
    }
    None
}

/// The step that the access `access` takes.
fn step_of(ast: &Ast, access: Node) -> Step {
    if let Some(name) = name_accessed(ast, access) {
        return Step::Member(name);
    }
    let key = access.argument_expression(ast);
    let position = (key.kind(ast) == SyntaxKind::NumericLiteral)
        .then(|| ast.names.text(&key.text_name(ast)).parse().ok())
        .flatten();
    position.map_or(Step::Element(None), Step::element)
}

/// What has the value of a read where it is read.
#[derive(Clone, Default)]
struct Holders {
    /// The names and the paths, its own first.
    reads: Rc<[Tested]>,
    /// The parameter that the last of them always has the value of.
    parameter: Option<ReadParameter>,
}

/// What has the value of `read` where it is read: its own name, where no
/// assignment is after it or in a function within, and, of a `const` that
/// another name initializes, that one, where nothing assigns it at all; and a
/// path, where it goes through no getter, of which the last gives another value
/// at another time.
fn holders_of(
    checker: &mut Checker<'_>,
    (ast, roots): (&Ast, &[Node]),
    fields: &mut Fields,
    read: Node,
) -> Holders {
    let mut reads: Vec<Tested> = Vec::new();
    let mut parameter = None;
    let mut seen = FxHashSet::default();
    let mut next = Some(read);
    while let Some(at) = next.take() {
        parameter = None;
        if at.kind(ast) != SyntaxKind::Identifier {
            parameter = fields.parameter_of(checker, (ast, roots), at);
            let is_lasting = parameter.is_some();
            // (What was tested of a path before the `const` read it was of
            // another value.)
            let is_told = is_lasting
                || at == read
                    && !is_through_getter(checker, ast, at)
                    && fields.shows_all(checker, (ast, roots), at);
            if is_told {
                reads.push(Tested {
                    read: at,
                    symbol: None,
                    is_lasting,
                });
            }
            break;
        }
        let symbol = checker.get_resolved_symbol(at);
        if symbol.is_nil() || !seen.insert(symbol) {
            break;
        }
        let is_fixed = is_fixed(checker, symbol);
        if !is_fixed && !(at == read && checker.is_past_last_assignment(symbol, read)) {
            break;
        }
        reads.push(Tested {
            read: at,
            symbol: Some(symbol),
            is_lasting: true,
        });
        if is_fixed {
            let declaration = checker.sym(symbol).value_declaration;
            parameter = ReadParameter::declared(ast, declaration);
        }
        next = const_value(checker, ast, at).and_then(|(_, value)| read_of(ast, value));
    }
    Holders {
        reads: reads.into(),
        parameter,
    }
}

/// Whether the path `path` reads a member that a class, an interface or an
/// object declares as an accessor.
fn is_through_getter(checker: &Checker<'_>, ast: &Ast, path: Node) -> bool {
    let mut step = path;
    loop {
        step = skip_parentheses(ast, step);
        if is_access_expression(ast, step) {
            let facts = checker.typed_facts().expression(step);
            let member = facts.and_then(|facts| facts.symbol);
            let is_getter = member.is_some_and(|member| {
                let declarations = &checker.sym(member).declarations;
                declarations.iter().any(|declaration| {
                    matches!(
                        declaration.kind(ast),
                        SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                    ) || declaration
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::ACCESSOR)
                })
            });
            if is_getter {
                return true;
            }
        } else if step.kind(ast) != SyntaxKind::NonNullExpression {
            return false;
        }
        step = step.expression(ast);
    }
}

/// Whether the variable `symbol` has one value.
fn is_fixed(checker: &mut Checker<'_>, symbol: SymbolId) -> bool {
    checker.is_constant_variable(symbol) || !checker.is_symbol_assigned(symbol)
}

/// The position of the argument that the type predicate `predicate`, of a
/// parameter, is of.
pub(super) fn parameter_position(
    checker: &Checker<'_>,
    predicate: TypePredicateId,
) -> Option<usize> {
    let predicate = checker.pred(predicate);
    (predicate.kind == TypePredicateKind::IDENTIFIER)
        .then(|| usize::try_from(predicate.parameter_index).ok())
        .flatten()
}

/// What the tests of a program keep from its copies.
pub(super) struct Guards {
    /// What is left of [`MAX_WALKS`].
    walks_left: usize,
    /// What has the value of a read ([`holders_of`]).
    holders: FxHashMap<Node, Holders>,
    /// The fields that a constructor alone writes.
    fields: Fields,
    /// What a value is a part of ([`Guards::part_of`]).
    roots: FxHashMap<Node, Option<PartOf<Root>>>,
    /// What each test by itself rules out.
    each: EachTest,
    /// Whether no value of the type reaches the read.
    known: FxHashMap<(Node, TypeId), bool>,
    /// The types that the type predicates called in a function say a value is
    /// of, by the function; none where one of its calls has no signature.
    claimed: FxHashMap<Node, Option<Rc<[TypeId]>>>,
    /// The names that the arguments of those calls write, by the same.
    written: FxHashMap<Node, Option<FxHashSet<SymbolId>>>,
}

impl Default for Guards {
    fn default() -> Self {
        Self {
            walks_left: MAX_WALKS,
            holders: FxHashMap::default(),
            fields: Fields::default(),
            roots: FxHashMap::default(),
            each: EachTest::default(),
            known: FxHashMap::default(),
            claimed: FxHashMap::default(),
            written: FxHashMap::default(),
        }
    }
}

impl Guards {
    /// The way of the value of the expression `copied` to its copy.
    pub(super) fn way_to(
        &mut self,
        checker: &mut Checker<'_>,
        sources: (&Ast, &[Node]),
        copied: Node,
    ) -> Way {
        let from = self.part_of(checker, sources, &PartOf::all(copied));
        Way::default().by(sources.0, Some(copied), from)
    }

    /// The parameter whose value the way `way` has always, where it begins.
    pub(super) fn parameter_of(
        &mut self,
        checker: &mut Checker<'_>,
        sources: (&Ast, &[Node]),
        way: &Way,
    ) -> Option<ReadParameter> {
        let last = way.last?;
        self.holders_of(checker, sources, last).parameter
    }

    /// The parameter, or the field of `this`, that the part `given` is a part
    /// of, by names that nothing in the program writes, elements of arrays,
    /// where it writes none, and calls with no argument.
    pub(super) fn part_of(
        &mut self,
        checker: &mut Checker<'_>,
        sources: (&Ast, &[Node]),
        given: &PartOf<Node>,
    ) -> Option<PartOf<Root>> {
        let found = match self.roots.get(&given.whole) {
            Some(known) => known.clone(),
            None => {
                let found = self.root_of(checker, sources, given.whole);
                self.roots.insert(given.whole, found.clone());
                found
            }
        }?;
        if given.path.is_empty() {
            return Some(found);
        }
        let path: Rc<[Step]> = found
            .path
            .iter()
            .chain(given.path.iter())
            .cloned()
            .collect();
        (path.len() <= MAX_PATH).then_some(PartOf {
            whole: found.whole,
            path,
        })
    }

    /// [`Self::part_of`] of all of `value`.
    fn root_of(
        &mut self,
        checker: &mut Checker<'_>,
        sources: (&Ast, &[Node]),
        value: Node,
    ) -> Option<PartOf<Root>> {
        let ast = sources.0;
        let mut step = value;
        // (The last first.)
        let mut path = Vec::new();
        let whole = 'steps: {
            for _ in 0..MAX_STEPS {
                step = skip_outer_expressions(ast, step, OuterExpressionKinds::OEK_ALL);
                if let Some(parameter) = self.fields.parameter_of(checker, sources, step) {
                    break 'steps Root::Parameter(parameter);
                }
                if let Some(field) = field_of_this(checker, ast, step) {
                    break 'steps Root::Field(field);
                }
                if is_access_expression(ast, step) {
                    if self.fields.may_write(checker, sources, step) {
                        return None;
                    }
                    path.push(step_of(ast, step));
                    step = step.expression(ast);
                } else if step.kind(ast) == SyntaxKind::CallExpression {
                    // (With an argument it may return that.)
                    if step.arguments(ast).iter().next().is_some() {
                        return None;
                    }
                    path.push(Step::Returned);
                    step = step.expression(ast);
                } else if step.kind(ast) == SyntaxKind::Identifier {
                    let symbol = checker.get_resolved_symbol(step);
                    if symbol.is_nil() || !is_fixed(checker, symbol) {
                        return None;
                    }
                    let declaration = checker.sym(symbol).value_declaration;
                    if let Some(found) = ReadParameter::declared(ast, declaration) {
                        break 'steps Root::Parameter(found);
                    }
                    (_, step) = const_value(checker, ast, step)?;
                } else {
                    return None;
                }
            }
            return None;
        };
        (path.len() <= MAX_PATH).then(|| PartOf {
            whole,
            path: path.into_iter().rev().collect(),
        })
    }

    /// [`holders_of`], recorded.
    fn holders_of(
        &mut self,
        checker: &mut Checker<'_>,
        sources: (&Ast, &[Node]),
        read: Node,
    ) -> Holders {
        if let Some(known) = self.holders.get(&read) {
            return known.clone();
        }
        let found = holders_of(checker, sources, &mut self.fields, read);
        self.holders.insert(read, found.clone());
        found
    }

    /// Whether a test keeps each value of the type `ty`, no union, from one of
    /// `reads`.
    pub(super) fn keep_out(
        &mut self,
        checker: &mut Checker<'_>,
        sources: (&Ast, &[Node]),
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
        reads.iter().any(|&read| {
            types
                .iter()
                .any(|&ty| self.keeps(checker, sources, read, ty))
        })
    }

    /// Whether a value of the type `ty` never reaches the read `read`.
    fn keeps(
        &mut self,
        checker: &mut Checker<'_>,
        (ast, roots): (&Ast, &[Node]),
        read: Node,
        ty: TypeId,
    ) -> bool {
        if let Some(&known) = self.known.get(&(read, ty)) {
            return known;
        }
        if self.walks_left == 0 {
            return false;
        }
        let holders = self.holders_of(checker, (ast, roots), read);
        let keeps = holders.reads.iter().any(|&tested| {
            tested.is_lasting && self.is_narrowed_away(checker, ast, (tested, read), ty)
                || self.each.rules_out(checker, ast, tested, ty)
        });
        self.known.insert((read, ty), keeps);
        keeps
    }

    /// Whether the checker's walk leaves nothing at `read` of a value of the
    /// type `ty` that `tested`, which has the same, has.
    fn is_narrowed_away(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (tested, read): (Tested, Node),
        ty: TypeId,
    ) -> bool {
        let Some(left) = self.walks_left.checked_sub(1) else {
            return false;
        };
        self.walks_left = left;
        // (The walk takes a test for one after all the call's arguments: `assert(!(v
        // instanceof P), String(v = q))` tells nothing of the new `v`.)
        if let Some(symbol) = tested.symbol
            && self.is_written_past_its_test(checker, ast, (tested.read, symbol))
        {
            return false;
        }
        let left = left_by_the_walk(checker, ast, (tested.read, tested.symbol), read, ty);
        checker.ty(left).flags.intersects(TypeFlags::NEVER)
            && !self.is_taken_by_shape(checker, ast, read, ty)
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
            // (The walk's own relations: the narrowed type is found by either.)
            !is_told_by_class(checker, ty, claimed)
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
        let outermost = outermost_around(ast, at);
        if let Some(known) = self.claimed.get(&outermost) {
            return known.clone();
        }
        let found = types_claimed_in(checker, ast, outermost);
        self.claimed.insert(outermost, found.clone());
        found
    }

    /// Whether the call of a type predicate in the outermost function around the
    /// name `read`, of `symbol`, may both test and write it.
    fn is_written_past_its_test(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (read, symbol): (Node, SymbolId),
    ) -> bool {
        let outermost = outermost_around(ast, read);
        let written = self
            .written
            .entry(outermost)
            .or_insert_with(|| names_written_past_their_test(checker, ast, outermost));
        written
            .as_ref()
            .is_none_or(|written| written.contains(&symbol))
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
/// each value of the type `ty`, whichever class makes it: its type is the one
/// claimed, which the rule of a guard's body holds it to (O-138); or its class
/// extends the one claimed, and so do the values that its type arguments are
/// of, for a predicate of a `P[]` asks each element.
pub(super) fn is_told_by_class(checker: &mut Checker<'_>, ty: TypeId, claimed: TypeId) -> bool {
    let mut pairs_left = MAX_PAIRS_COMPARED;
    is_told_within(checker, ty, claimed, 0, &mut pairs_left)
}

/// [`is_told_by_class`] of a type that `depth` others are around.
fn is_told_within(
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
    if ty == claimed {
        return true;
    }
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
    let given = base_of(checker, ty, claimed)
        .map(|base| arguments_of(checker, base))
        .unwrap_or_default();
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
        if checker.ty(given).flags.intersects(TypeFlags::PRIMITIVE) || asked.contains(&given) {
            return true;
        }
        is_nominal(checker, given)
            && asked.iter().any(|&asked| {
                !checker.ty(asked).flags.intersects(TypeFlags::PRIMITIVE)
                    && is_told_within(checker, given, asked, depth.saturating_add(1), pairs_left)
            })
    })
}

/// The types that a type extends which are looked through for one, at most.
const MAX_BASES: usize = 256;

/// The reference to the generic type of `asked` that the type `ty` is, or that
/// its class or interface extends.
pub(super) fn base_of(checker: &mut Checker<'_>, ty: TypeId, asked: TypeId) -> Option<TypeId> {
    let target = checker.get_target_type(asked);
    let mut seen = FxHashSet::default();
    let mut pending = vec![ty];
    while let Some(base) = pending.pop() {
        if checker.get_target_type(base) == target {
            return Some(base);
        }
        let is_class_or_interface = checker
            .ty(base)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE);
        if !is_class_or_interface || seen.len() >= MAX_BASES || !seen.insert(base) {
            continue;
        }
        // (A reference's bases are its generic type's, at its own arguments.)
        let generic = checker.get_target_type(base);
        let bases = checker.get_base_types(generic);
        match (base != generic)
            .then(|| mapper_of(checker, base))
            .flatten()
        {
            Some(mapper) => {
                for base in bases {
                    pending.push(checker.instantiate_type(base, mapper));
                }
            }
            None => pending.extend(bases),
        }
    }
    None
}

/// What the generic type of the reference `reference` has for each of its type
/// parameters there; none of a type that has none.
pub(super) fn mapper_of(checker: &mut Checker<'_>, reference: TypeId) -> Option<MapperId> {
    let generic = checker.get_target_type(reference);
    // (The last of a class's own is its `this`, which not each reference gives.)
    let (parameters, arguments): (Vec<TypeId>, Vec<TypeId>) = arguments_of(checker, generic)
        .into_iter()
        .zip(arguments_of(checker, reference))
        .unzip();
    (!parameters.is_empty()).then(|| checker.new_type_mapper(&parameters, &arguments))
}

/// Whether the type `ty` is of each value.
fn is_any_value(checker: &Checker<'_>, ty: TypeId) -> bool {
    let flags = checker.ty(ty).flags;
    flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
}

/// The type arguments of the reference `ty`, none of another type.
pub(super) fn arguments_of(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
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
