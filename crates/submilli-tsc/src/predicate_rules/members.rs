//! What a body's tests of the members of a value show of the value
//! (D-1012): `typeof v === "object" && v !== null && "name" in v && typeof
//! v.name === "string"` narrows `v` to `object & Record<"name", unknown>`
//! and `v.name` to `string`, so `v` is a `{ name: string }`, though
//! TypeScript narrows no object by a test of a member that is no
//! discriminant. The rules ask it where the value's own type shows nothing:
//!
//! - **where the guard returns `true`** ([`Rules::shown`]): on each way the
//!   returned condition is true, the value is an object and each member of
//!   the predicate's type is of its type there;
//! - **where it returns `false`** ([`Rules::excluded`]): each way there
//!   passes a test that no value of the predicate's type fails.
//!
//! An array's elements are shown by `every` and a guard of an element, by
//! which TypeScript narrows the array (`this is S[]`): so long as nothing
//! writes the array, and a test, no cast, shows it to be one
//! ([`Rules::note_unfounded`]).
//!
//! A read of the value is its name, a `const` of it or of a member (`const o
//! = v as Record<string, unknown>`, a destructured one), and a property
//! path from one. What a cast says is no test: it is checked at run time
//! (O-40), and throws where the guard is to return `false`. The tests hold
//! where the body returns only if nothing between writes a member
//! ([`Rules::writer_in`], `writers`); of another body nothing is shown.
//! A test that some ways to the `return` pass and others need not (`if
//! (o.tags !== undefined && !isTags(o.tags)) return false;`) is asked of each
//! way ([`Rules::is_shown_by_ways`]).
//!
//! What it does not own: the value's own narrowing (`predicate_rules`), and
//! the strict assignability, by which each member is compared.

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

mod every;

use every::Everies;

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::{Rules, Subject};
use crate::ast::{
    Ast, get_containing_function, is_function_like, is_optional_chain, is_var_const,
    skip_parentheses,
};
use crate::prelude::{
    FlowFlags, FlowNodeId, LeftOutCalls, Name, Node, ObjectFlags, SignatureKind, SymbolFlags,
    SymbolId, SyntaxKind, TypeFacts, TypeFlags, TypeId, TypePredicateId, TypePredicateKind,
    get_flow_node_of_node,
};

/// The steps of the longest path of members read, and the depth of a
/// condition's operators taken apart.
const DEPTH: usize = 16;
/// The ways a condition is true or false that are asked apart: past them,
/// the ways are joined, as the flow walk joins them.
const WAYS: usize = 64;
/// The flow nodes and types one function's questions ask of at most: past
/// them nothing is shown.
const STEPS: usize = 1 << 14;

/// The names of the members from the value to a read.
type Path = Rc<[Name]>;

/// The names of the value and of its parts in a body.
#[derive(Default)]
struct Names {
    paths: FxHashMap<SymbolId, Path>,
    /// How they are written: no other identifier (a property's name, a
    /// key's) is looked up, which costs the names of the whole scope where
    /// there is none.
    spelled: FxHashSet<Name>,
}

/// What a body reads of the value its predicate names.
pub(super) struct Members {
    function: Node,
    subject: Subject,
    /// The path of each read.
    paths: FxHashMap<Node, Path>,
    /// The reads of each path, the first from each name of the value, in
    /// source order.
    reads: FxHashMap<Path, Vec<Node>>,
    /// The conditions asked apart, by the flow node made of each: the flow
    /// before it, the tested expression and its outcome.
    conditions: FxHashMap<FlowNodeId, (FlowNodeId, Node, bool)>,
    /// The names of the value whose type a cast says.
    cast: FxHashSet<SymbolId>,
    /// The paths of which an `every` is called that only a cast says is an
    /// array's: a value cast so has an `every` of its own, by which nothing
    /// is shown.
    unfounded: FxHashSet<Path>,
    /// The calls of `every` that narrow an array.
    everies: LeftOutCalls,
    /// One of them that is where nothing is read ([`Everies`]).
    enclosed: Option<Node>,
    /// The ways of one condition asked apart now: past them, its ways are
    /// joined; and whether some were.
    apart: usize,
    joined: bool,
    steps: usize,
}

/// Why nothing the body reads of the value's members shows a thing.
#[derive(Default)]
pub(super) struct Unread {
    /// What in the body may write a member, where it reads one: otherwise it
    /// has no read of the value.
    pub(super) writer: Option<Node>,
    /// The calls of `every` that narrow an array, which what is written may
    /// undo ([`Rules::is_narrowed`]).
    everies: LeftOutCalls,
    /// One of them that is where nothing is read ([`Everies`]).
    enclosed: Option<Node>,
}

/// What leaves the value not shown to be of its type.
pub(super) enum Unshown {
    /// A member of it that no test shows to be of the type `wanted`, as a
    /// message names it (`v.name`).
    Member { member: String, wanted: TypeId },
    /// What in the body may write a member past its test.
    Writer(Node),
    /// A call of `every` where what it narrows is not relied on
    /// ([`Everies`]), for which the type the value has does not count.
    Enclosed(Node),
}

/// What the value is asked to be where a function returns.
#[derive(Clone, Copy)]
struct Asked<'p> {
    flow: FlowNodeId,
    /// A place on the way to `flow` that is asked about, whose tests hold at
    /// `flow` too; none where every way is.
    past: Option<FlowNodeId>,
    path: &'p [Name],
    /// The type of the member by the types of the values that hold it.
    held: Option<TypeId>,
}

impl Asked<'_> {
    /// The places whose tests hold of the value.
    fn places(&self) -> impl Iterator<Item = FlowNodeId> + use<> {
        std::iter::once(self.flow).chain(self.past)
    }
}

impl Members {
    /// Whether the steps are spent, so that what is not shown may be so.
    pub(super) fn is_spent(&self) -> bool {
        self.steps == 0
    }

    fn take(&mut self) -> bool {
        let left = self.steps.checked_sub(1);
        self.steps = left.unwrap_or(0);
        left.is_some()
    }
}

impl Rules<'_, '_, '_> {
    /// What the body of `function` reads of `subject`, where it has a read
    /// and may write no member between a test and a `return`.
    ///
    /// # Errors
    ///
    /// What in the body may write one, where it reads a member.
    pub(super) fn members_of(
        &mut self,
        function: Node,
        subject: &Subject,
    ) -> Result<Members, Unread> {
        let ast = self.ast;
        let reference = subject.reference.ok_or(Unread::default())?;
        let parameter = (reference.kind(ast) != SyntaxKind::ThisKeyword)
            .then(|| reference.parent(ast).symbol(ast));
        let mut names = Names::default();
        if let Some(parameter) = parameter {
            self.name(&mut names, parameter, Rc::from([]));
        }
        let mut members = Members {
            function,
            subject: subject.clone(),
            paths: FxHashMap::default(),
            reads: FxHashMap::default(),
            conditions: FxHashMap::default(),
            cast: FxHashSet::default(),
            unfounded: FxHashSet::default(),
            everies: LeftOutCalls::default(),
            enclosed: None,
            apart: WAYS,
            joined: false,
            steps: STEPS,
        };
        // (Parents before children in source order; a declaration's names
        // are read past it, and a path's expression is asked below.)
        let mut met: FxHashSet<(SymbolId, Path)> = FxHashSet::default();
        let mut stack = vec![function.body(ast)];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) || crate::ast::is_class_like(ast, node) {
                continue;
            }
            if node.kind(ast) == SyntaxKind::VariableDeclaration && is_var_const(ast, node) {
                self.name_parts(node, parameter.is_none(), &mut names, &mut members.cast);
            }
            if let Some(path) = self.path_of(node, parameter.is_none(), &names, false) {
                members.paths.insert(node, Rc::clone(&path));
                let root = self.root_of(node);
                if met.insert((root, Rc::clone(&path))) {
                    members.reads.entry(path).or_default().push(node);
                }
            }
            let at = stack.len();
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if let Some(children) = stack.get_mut(at..) {
                children.reverse();
            }
        }
        let Everies { narrowed, enclosed } = self.everies_in(function);
        let everies = LeftOutCalls::new(ast, narrowed.iter().map(|&(call, _)| call).collect());
        if members.paths.is_empty() {
            return Err(Unread {
                writer: None,
                everies,
                enclosed,
            });
        }
        let reads_member = members.reads.keys().any(|path| !path.is_empty());
        match self.writer_in(function) {
            Some(writer) => Err(Unread {
                writer: reads_member.then_some(writer),
                everies,
                enclosed,
            }),
            None => {
                members.everies = everies;
                members.enclosed = enclosed;
                self.note_unfounded(&mut members, &narrowed);
                Ok(members)
            }
        }
    }

    /// Notes which of `narrowed`, the arrays an `every` narrows, no test
    /// shows to be arrays where they are read.
    fn note_unfounded(&mut self, members: &mut Members, narrowed: &[(Node, Node)]) {
        // (With no cast, what has the prelude's `every` is an array.)
        if members.cast.is_empty() {
            return;
        }
        let mut unfounded = FxHashSet::default();
        for &(_, array) in narrowed {
            let Some(path) = members.paths.get(&array).cloned() else {
                continue;
            };
            let flow = get_flow_node_of_node(self.ast, array);
            let is_array = self
                .held_at(members, array, flow)
                .is_some_and(|held| self.is_array(held));
            if !is_array {
                unfounded.insert(path);
            }
        }
        members.unfounded = unfounded;
    }

    /// Whether every value of the type `ty` is an array.
    fn is_array(&mut self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .all(|part| self.checker.is_array_or_tuple_type(part))
    }

    /// Adds the name `symbol` of what is at `path` of the value.
    fn name(&self, names: &mut Names, symbol: SymbolId, path: Path) {
        names.spelled.insert(self.checker.sym(symbol).name);
        names.paths.insert(symbol, path);
    }

    /// Adds the names that the `const` declaration `declaration` gives the
    /// value or parts of it.
    fn name_parts(
        &mut self,
        declaration: Node,
        this: bool,
        names: &mut Names,
        cast: &mut FxHashSet<SymbolId>,
    ) {
        let ast = self.ast;
        let value = declaration.initializer(ast);
        let Some(path) = self.path_of(value, this, names, true) else {
            return;
        };
        let is_cast = self.is_cast(value, cast);
        let mut stack = vec![(declaration, path)];
        while let Some((declaration, path)) = stack.pop() {
            let name = declaration.name(ast);
            if name.kind(ast) == SyntaxKind::Identifier {
                self.name(names, declaration.symbol(ast), path);
                if is_cast {
                    cast.insert(declaration.symbol(ast));
                }
                continue;
            }
            if name.kind(ast) != SyntaxKind::ObjectBindingPattern || path.len() >= DEPTH {
                continue;
            }
            for element in name.elements(ast).iter() {
                if element.dot_dot_dot_token(ast).is_some() || element.initializer(ast).is_some() {
                    continue;
                }
                let (part, known) = self.checker.get_accessed_property_name(element);
                if known {
                    stack.push((element, path.iter().copied().chain([part]).collect()));
                }
            }
        }
    }

    /// Whether the type of the path `value` is what a cast says, of it, of
    /// what holds it, or of one of the names `cast` it starts at.
    fn is_cast(&mut self, value: Node, cast: &FxHashSet<SymbolId>) -> bool {
        let ast = self.ast;
        let mut at = value;
        loop {
            match at.kind(ast) {
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => return true,
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(at);
                    return cast.contains(&symbol);
                }
                SyntaxKind::ThisKeyword => return false,
                _ => at = at.expression(ast),
            }
        }
    }

    /// The path of the expression `node` from the value, if it is one:
    /// through the parentheses and `!` a flow walk reads a path through,
    /// and, for the value of a `const` (`through`), its casts too.
    fn path_of(&mut self, node: Node, this: bool, names: &Names, through: bool) -> Option<Path> {
        let ast = self.ast;
        let mut parts = Vec::new();
        let mut at = node;
        let root = loop {
            if at.is_nil() || parts.len() > DEPTH {
                return None;
            }
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
                    if at != node || through =>
                {
                    at = at.expression(ast);
                }
                SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
                    if through =>
                {
                    at = at.expression(ast);
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    let (name, known) = self.checker.get_accessed_property_name(at);
                    if !known {
                        return None;
                    }
                    parts.push(name);
                    at = at.expression(ast);
                }
                SyntaxKind::ThisKeyword if this => break Rc::from([]),
                SyntaxKind::Identifier => {
                    // (A property's name is written as a name may be.)
                    let parent = at.parent(ast);
                    if !names.spelled.contains(&at.text_name(ast))
                        || (parent.kind(ast) == SyntaxKind::PropertyAccessExpression
                            && parent.name(ast) == at)
                    {
                        return None;
                    }
                    let symbol = self.checker.get_resolved_symbol(at);
                    break Rc::clone(names.paths.get(&symbol)?);
                }
                _ => return None,
            }
        };
        if parts.is_empty() {
            return Some(root);
        }
        let path: Path = root
            .iter()
            .copied()
            .chain(parts.into_iter().rev())
            .collect();
        (path.len() <= DEPTH).then_some(path)
    }

    /// The symbol of the name the path `read` starts at; none of `this`.
    fn root_of(&mut self, read: Node) -> SymbolId {
        let ast = self.ast;
        let mut at = read;
        while !matches!(
            at.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword
        ) {
            at = at.expression(ast);
        }
        if at.kind(ast) == SyntaxKind::ThisKeyword {
            return SymbolId::NIL;
        }
        self.checker.get_resolved_symbol(at)
    }

    /// Whether the value is of the type `ty` on each way to `flow` past
    /// which `value` is `true` (where it is given); otherwise the first
    /// member that is not shown to be of its type, if one is to be named.
    pub(super) fn shown(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Option<Node>,
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        // (Each `||` of a chain of `&&` doubles the ways, which most types
        // need not be asked of apart: joined first.)
        members.joined = false;
        members.apart = 1;
        let joined = self.is_shown_on_each_way(members, flow, value, ty);
        members.apart = WAYS;
        if joined.is_ok() || !members.joined {
            return joined;
        }
        self.is_shown_on_each_way(members, flow, value, ty)
    }

    fn is_shown_on_each_way(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Option<Node>,
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        let ways = match value {
            Some(value) => self.ways(members, flow, value, true, 0),
            None => ways_joined(self.ast, flow),
        };
        for flow in ways {
            self.is_shown(
                members,
                Asked {
                    flow,
                    past: None,
                    path: &[],
                    held: None,
                },
                ty,
                false,
            )?;
        }
        Ok(())
    }

    /// Whether the value or member asked about is of the type `ty`, or, an
    /// `optional` member, is absent.
    fn is_shown(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        ty: TypeId,
        optional: bool,
    ) -> Result<(), Option<Unshown>> {
        let unshown = match self.is_shown_there(members, asked, ty) {
            Ok(()) => return Ok(()),
            Err(unshown) => unshown,
        };
        if optional && self.is_there(members, asked, false)
            || self.checker.ty(ty).flags.intersects(TypeFlags::UNKNOWN)
                && self.is_there(members, asked, true)
            || asked.past.is_none() && self.is_shown_by_ways(members, asked, ty, optional)
        {
            return Ok(());
        }
        Err(unshown)
    }

    /// Whether each way to the flow asked about passes a test of the value or
    /// member asked about, or of a member of it, by which it is of one of
    /// the types the union `ty` joins, or absent, with what the tests every
    /// way passes show.
    fn is_shown_by_ways(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        ty: TypeId,
        optional: bool,
    ) -> bool {
        if !optional && !self.checker.ty(ty).flags.intersects(TypeFlags::UNION) {
            return false;
        }
        self.every_way(members, asked.flow, &mut |rules, members, at, tested, _| {
            rules.reads(members, tested, asked.path)
                && rules
                    .is_shown(
                        members,
                        Asked {
                            past: Some(at),
                            ..asked
                        },
                        ty,
                        optional,
                    )
                    .is_ok()
        })
    }

    /// Whether the expression `tested` reads the member `path` of the value,
    /// or a member of it, or asks whether it is there (`"id" in v`).
    fn reads(&self, members: &mut Members, tested: Node, path: &[Name]) -> bool {
        let ast = self.ast;
        let mut stack = vec![tested];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) || !members.take() {
                continue;
            }
            if members
                .paths
                .get(&node)
                .is_some_and(|read| read.starts_with(path))
                || path
                    .split_last()
                    .is_some_and(|(name, holder)| self.asks_for(members, node, name, holder))
            {
                return true;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// The types that the value or member asked about has at the places asked
    /// about, by each read of it.
    fn held_there(&mut self, members: &mut Members, asked: Asked<'_>, ty: TypeId) -> Vec<TypeId> {
        let mut held: Vec<TypeId> = asked.held.into_iter().collect();
        let reads = members.reads.get(asked.path).cloned().unwrap_or_default();
        for flow in asked.places() {
            for &read in &reads {
                if let Some(ty) = self.held_at(members, read, flow) {
                    held.push(ty);
                }
            }
            if asked.path.is_empty()
                && let Some(reference) = members.subject.reference
            {
                let declared = members.subject.declared;
                held.extend(self.walked(members, reference, (declared, declared), flow));
            }
        }
        if !asked.path.is_empty() && self.checker.ty(ty).flags.intersects(TypeFlags::UNKNOWN) {
            // (A read of a member that is missing is `undefined`.)
            held.retain(|&held| !self.checker.has_type_facts(held, TypeFacts::EQ_UNDEFINED));
        }
        held
    }

    /// Whether what is held at the places asked about is of the type `ty`.
    fn is_shown_there(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        let ast = self.ast;
        let mut held = if members.enclosed.is_some() {
            Vec::new()
        } else {
            self.held_there(members, asked, ty)
        };
        if held.iter().any(|&held| self.is_of(held, ty)) {
            return Ok(());
        }
        if !members.everies.is_empty() {
            // (An `every` narrows a member that is of the type without it.)
            let mut everies = std::mem::take(&mut members.everies);
            let past = self.without(&mut everies, |rules| rules.held_there(members, asked, ty));
            members.everies = everies;
            if past.iter().any(|&held| self.is_of(held, ty)) {
                return Ok(());
            }
            held.extend(past);
        }
        let mut member = members.subject.name.clone();
        for part in asked.path {
            member.push('.');
            member.push_str(ast.names.text(part));
        }
        let unshown = (!asked.path.is_empty()).then_some(Unshown::Member { member, wanted: ty });
        if asked.path.len() >= DEPTH {
            return Err(unshown);
        }
        if !held.iter().any(|&held| self.is_object(held)) {
            // (`u !== null` leaves an `unknown` that may be `undefined`; an
            // `unknown` that nothing tested stays one.)
            let present = held.iter().find_map(|&held| {
                if self.checker.ty(held).flags.intersects(TypeFlags::UNKNOWN) {
                    return None;
                }
                let present = self.checker.get_non_nullable_type(held);
                self.is_object(present).then_some(present)
            });
            match present {
                Some(present) if self.is_read_through(members, asked) => held.push(present),
                _ => return Err(unshown),
            }
        }
        let targets = self.parts_of(ty, TypeFlags::UNION);
        let one = targets.len() == 1;
        let mut first = None;
        for &target in &targets {
            match self.has_parts(members, asked, &held, target, None) {
                Ok(()) => return Ok(()),
                // (Of several types, none is the one the body means.)
                Err(inner) if one => first = inner,
                Err(_) => {}
            }
        }
        if !one && self.is_shown_by_kinds(members, asked, &held, &targets) {
            return Ok(());
        }
        Err(first.or(unshown))
    }

    /// Whether each way to a place asked about passes a test that reads a
    /// member of the value asked about (`typeof u.id === "number"`), which
    /// throws where it is `null` or `undefined`: `u?.id` does not.
    fn is_read_through(&mut self, members: &mut Members, asked: Asked<'_>) -> bool {
        let ast = self.ast;
        asked.places().any(|flow| {
            self.every_way(members, flow, &mut |_, members, _, tested, _| {
                let mut stack = vec![tested];
                while let Some(node) = stack.pop() {
                    if !members.take() {
                        return false;
                    }
                    match node.kind(ast) {
                        SyntaxKind::ParenthesizedExpression | SyntaxKind::TypeOfExpression => {
                            stack.push(node.expression(ast));
                        }
                        SyntaxKind::PrefixUnaryExpression => stack.push(node.operand(ast)),
                        // (Both sides are read.)
                        SyntaxKind::BinaryExpression
                            if matches!(
                                node.operator_token(ast).kind(ast),
                                SyntaxKind::EqualsEqualsEqualsToken
                                    | SyntaxKind::ExclamationEqualsEqualsToken
                                    | SyntaxKind::EqualsEqualsToken
                                    | SyntaxKind::ExclamationEqualsToken
                            ) =>
                        {
                            stack.push(node.left(ast));
                            stack.push(node.right(ast));
                        }
                        SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::ElementAccessExpression
                            if !is_optional_chain(ast, node)
                                && members
                                    .paths
                                    .get(&node.expression(ast))
                                    .is_some_and(|of| **of == *asked.path) =>
                        {
                            return true;
                        }
                        _ => {}
                    }
                }
                false
            })
        })
    }

    /// Whether the value asked about, an object of each of the types `held`,
    /// is of each type that `target` intersects, its member `but` aside.
    fn has_parts(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        target: TypeId,
        but: Option<Name>,
    ) -> Result<(), Option<Unshown>> {
        for part in self.parts_of(target, TypeFlags::INTERSECTION) {
            if !held.iter().any(|&held| self.is_of(held, part)) {
                self.has_members(members, asked, held, part, but)?;
            }
        }
        Ok(())
    }

    /// Whether the value asked about is of one of the types `targets` by
    /// each value a member that tells them apart may have there (`case "a":
    /// case "b":` of the `kind` of two types): for each, one of the types
    /// that has it, by its other members.
    fn is_shown_by_kinds(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        targets: &[TypeId],
    ) -> bool {
        let Some(&first) = targets.first() else {
            return false;
        };
        for property in self.checker.get_properties_of_type(first).to_vec() {
            let wanted = self.checker.get_type_of_symbol(property);
            if !self.checker.ty(wanted).flags.intersects(TypeFlags::UNIT) {
                continue;
            }
            let name = self.checker.sym(property).name;
            let path: Path = asked.path.iter().copied().chain([name]).collect();
            let reads = members.reads.get(&path).cloned().unwrap_or_default();
            for (flow, read) in asked
                .places()
                .flat_map(|flow| reads.iter().map(move |&read| (flow, read)))
            {
                let Some(told) = self.held_at(members, read, flow) else {
                    continue;
                };
                let kinds = self.parts_of(told, TypeFlags::UNION);
                if kinds.len() > 1
                    && kinds.iter().all(|&kind| {
                        self.checker.ty(kind).flags.intersects(TypeFlags::UNIT)
                            && targets.iter().any(|&target| {
                                members.take()
                                    && self
                                        .member_of(target, name)
                                        .is_some_and(|of| self.is_of(kind, of))
                                    && self
                                        .has_parts(members, asked, held, target, Some(name))
                                        .is_ok()
                            })
                    })
                {
                    return true;
                }
            }
        }
        false
    }

    /// Whether each member of the object type `ty`, but one named `but`, is
    /// shown of the value asked about, an object of each of the types
    /// `held`.
    fn has_members(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        ty: TypeId,
        but: Option<Name>,
    ) -> Result<(), Option<Unshown>> {
        let Some(properties) = self.members_beside(members, held, ty) else {
            return Err(None);
        };
        for property in properties {
            if !members.take() {
                return Err(None);
            }
            let data = self.checker.sym(property);
            let (name, optional) = (data.name, data.flags.intersects(SymbolFlags::OPTIONAL));
            if but == Some(name) {
                continue;
            }
            let wanted = self.checker.get_type_of_symbol(property);
            // (Any value is an `unknown`: what is asked is that there is one.)
            if self.checker.ty(wanted).flags.intersects(TypeFlags::UNKNOWN)
                && (optional || held.iter().any(|&held| self.declares(held, name)))
            {
                continue;
            }
            let known = held
                .iter()
                .find_map(|&held| self.member_of(held, name))
                .filter(|&known| {
                    !self
                        .checker
                        .ty(known)
                        .flags
                        .intersects(TypeFlags::ANY_OR_UNKNOWN)
                });
            let path: Vec<Name> = asked.path.iter().copied().chain([name]).collect();
            let member = Asked {
                path: &path,
                held: known,
                ..asked
            };
            self.is_shown(members, member, wanted, optional)?;
        }
        Ok(())
    }

    /// The members by which an object of each of the types `held` is of the
    /// object type `ty`: every one of a type that is its members alone; of
    /// an interface that extends another type, its own and its bases', but
    /// those of a base that one of `held` already is (`interface Failed
    /// extends Error { code: string }`, of an `Error`). None where no
    /// members make a value of the type.
    fn members_beside(
        &mut self,
        members: &mut Members,
        held: &[TypeId],
        ty: TypeId,
    ) -> Option<Vec<SymbolId>> {
        let mut properties = Vec::new();
        let mut bases = vec![ty];
        while let Some(at) = bases.pop() {
            if !members.take() {
                return None;
            }
            if at != ty && held.iter().any(|&held| self.is_of(held, at)) {
                continue;
            }
            if !self.has_only_members(at) {
                return None;
            }
            let all = self.checker.get_properties_of_type(at).to_vec();
            if !self.has_apart_member(at) {
                properties.extend(all);
                continue;
            }
            let data = self.checker.ty(at);
            let symbol = data.symbol;
            if !data.object_flags.intersects(ObjectFlags::INTERFACE)
                || !self.checker.type_arguments_of(at).is_empty()
            {
                return None;
            }
            properties.extend(
                all.into_iter()
                    .filter(|&property| self.checker.sym(property).parent == symbol),
            );
            bases.extend(self.checker.get_base_types(at));
        }
        Some(properties)
    }

    /// Whether `node` asks whether the member `holder` of the value has one
    /// named `name`.
    fn asks_for(&self, members: &Members, node: Node, name: &Name, holder: &[Name]) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression
            || node.operator_token(ast).kind(ast) != SyntaxKind::InKeyword
        {
            return false;
        }
        let key = skip_parentheses(ast, node.left(ast));
        let of = skip_parentheses(ast, node.right(ast));
        matches!(
            key.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) && key.text(ast) == ast.names.text(name)
            && members.paths.get(&of).is_some_and(|of| **of == *holder)
    }

    /// Whether each way to a place asked about passes a test that what holds
    /// the member asked about has one of its name (`"name" in v`), `there`,
    /// or has none.
    fn is_there(&mut self, members: &mut Members, asked: Asked<'_>, there: bool) -> bool {
        let Some((name, holder)) = asked.path.split_last() else {
            return false;
        };
        asked.places().any(|flow| {
            self.every_way(members, flow, &mut |rules, members, _, tested, outcome| {
                let (at, outcome) = past_negations(rules.ast, tested, outcome);
                outcome == Some(there) && rules.asks_for(members, at, name, holder)
            })
        })
    }

    /// Whether each way to `flow` past which `value` has the outcome
    /// `outcome` (where they are given) passes a test that no value of the
    /// type `ty` passes so, or is one `is_empty` says no such value takes.
    pub(super) fn excluded(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Option<Node>,
        ty: TypeId,
        is_empty: &mut dyn FnMut(&mut Self, FlowNodeId) -> bool,
    ) -> bool {
        let ways = match value {
            Some(value) => self.ways(members, flow, value, false, 0),
            None => vec![flow],
        };
        let parts = self.parts_of(ty, TypeFlags::UNION);
        let (objects, rest): (Vec<TypeId>, Vec<TypeId>) = parts
            .into_iter()
            .partition(|&part| self.checker.ty(part).flags.intersects(TypeFlags::OBJECT));
        let mut asked = objects;
        if !rest.is_empty() {
            asked.push(self.checker.get_union_type(&rest));
        }
        ways.into_iter().all(|flow| {
            asked.iter().all(|&ty| {
                self.every_way(members, flow, &mut |rules, members, at, tested, outcome| {
                    rules.refutes(members, at, (tested, outcome), ty)
                })
            }) || is_empty(self, flow)
        })
    }

    /// The type of what `read`, a path of the value, is at `at`, where the
    /// value is of the type `ty`.
    fn left_at(
        &mut self,
        members: &mut Members,
        read: Node,
        at: FlowNodeId,
        ty: TypeId,
    ) -> Option<TypeId> {
        let path = members.paths.get(&read).cloned()?;
        let mut said = ty;
        for (index, &name) in path.iter().enumerate() {
            said = match self.member_of(said, name) {
                Some(member) => member,
                // (What holds it may be `null`, or of a type without it,
                // that the tests of it rule out at `at`.)
                None => {
                    let holder = path.get(..index)?;
                    said = self.left_by_reads(members, holder, said, at)?;
                    self.member_of(said, name)?
                }
            };
        }
        self.left_by_reads(members, &path, said, at)
    }

    /// What the tests of each read of `path` leave at `at` of a value of the
    /// type `said`.
    fn left_by_reads(
        &mut self,
        members: &mut Members,
        path: &[Name],
        said: TypeId,
        at: FlowNodeId,
    ) -> Option<TypeId> {
        let mut left = said;
        for read in members.reads.get(path).cloned().unwrap_or_default() {
            if self.is_never(left) {
                break;
            }
            left = self.left_by_read(members, read, left, at)?;
        }
        Some(left)
    }

    /// What the tests of `read` leave at `at` of a value of the type `said`.
    /// A walk of a union that meets the declaration of the name read takes
    /// out the members its initializer's type is not assignable to, though
    /// the value may be one (a `string` that `x as {}` holds): there each
    /// member is asked apart, which is reduced by no declaration.
    fn left_by_read(
        &mut self,
        members: &mut Members,
        read: Node,
        said: TypeId,
        at: FlowNodeId,
    ) -> Option<TypeId> {
        if !self.is_reduced_where_declared(read, said) {
            return self.walked(members, read, (said, said), at);
        }
        let mut left = Vec::new();
        for part in self.parts_of(said, TypeFlags::UNION) {
            left.push(self.walked(members, read, (part, part), at)?);
        }
        Some(self.checker.get_union_type(&left))
    }

    /// Whether the declaration of the name `read` may take a member out of
    /// the union `said`: not where it is a `const` of no written type whose
    /// value's type leaves the union as it is, nor of a parameter.
    fn is_reduced_where_declared(&mut self, read: Node, said: TypeId) -> bool {
        let ast = self.ast;
        if read.kind(ast) != SyntaxKind::Identifier
            || !self.checker.ty(said).flags.intersects(TypeFlags::UNION)
        {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(read);
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || declaration.kind(ast) == SyntaxKind::Parameter {
            return false;
        }
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
        {
            return true;
        }
        let given = self.checker.get_type_of_symbol(symbol);
        self.checker.get_assignment_reduced_type(said, given) != said
    }

    /// Whether no value of the type `ty` gives the test `tested` the outcome
    /// it has at `at`, the flow after it.
    fn refutes(
        &mut self,
        members: &mut Members,
        at: FlowNodeId,
        (tested, outcome): (Node, Option<bool>),
        ty: TypeId,
    ) -> bool {
        let ast = self.ast;
        // (A guard is `false` of no value of its type, and every object is
        // of a type that says nothing of one, `isRecord(v)`, which
        // TypeScript takes out of no interface.)
        if let Some((argument, guarded)) = self.guard_of(tested, outcome)
            && let Some(left) = self.left_at(members, argument, at, ty)
            && self.is_of(left, guarded)
        {
            return true;
        }
        let mut stack = vec![tested];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) {
                continue;
            }
            if self
                .left_at(members, node, at, ty)
                .is_some_and(|left| self.is_never(left))
            {
                return true;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// The argument and the type of the guard whose call the test `tested` of
    /// the outcome `outcome` is, where the guard is `false`.
    fn guard_of(&mut self, tested: Node, outcome: Option<bool>) -> Option<(Node, TypeId)> {
        let ast = self.ast;
        let (call, outcome) = past_negations(ast, tested, outcome);
        if outcome != Some(false) || call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let signature = self.checker.get_resolved_signature_exported(call);
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL {
            return None;
        }
        let predicate = self.checker.pred(predicate);
        if predicate.kind != TypePredicateKind::IDENTIFIER {
            return None;
        }
        let guarded = predicate.t;
        let index = usize::try_from(predicate.parameter_index).ok()?;
        let argument = call.arguments(ast).iter().nth(index)?;
        Some((skip_parentheses(ast, argument), guarded))
    }

    /// Whether each way from the function's start to `flow` passes a test
    /// `tells` says yes of: given the flow node past the test, the tested
    /// expression, and its outcome (none of a `switch`'s).
    fn every_way(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        tells: &mut dyn FnMut(&mut Self, &mut Members, FlowNodeId, Node, Option<bool>) -> bool,
    ) -> bool {
        let ast = self.ast;
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = vec![flow];
        while let Some(at) = stack.pop() {
            if !met.insert(at) {
                continue;
            }
            if at.is_nil() || !members.take() {
                return false;
            }
            if let Some(&(before, tested, outcome)) = members.conditions.get(&at) {
                if !tells(self, members, at, tested, Some(outcome)) {
                    stack.push(before);
                }
                continue;
            }
            let data = at.get_flow(ast);
            let flags = data.flags;
            if flags.intersects(FlowFlags::UNREACHABLE) {
                continue;
            }
            if flags.intersects(FlowFlags::START) {
                return false;
            }
            // (A reduced label's own antecedents are more than the walk
            // past it takes, so what each of them passes, it does.)
            if flags.intersects(FlowFlags::LABEL) {
                stack.extend(data.antecedents.iter().copied());
                if data.antecedent.is_some() {
                    stack.push(data.antecedent);
                }
                continue;
            }
            // (The way of a left operand that is falsy: its node is no test
            // that came out so.)
            let tested = if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
                if !self.checker.has_left_way(data) {
                    continue;
                }
                None
            } else if flags.intersects(FlowFlags::CONDITION) {
                Some((data.node, Some(flags.intersects(FlowFlags::TRUE_CONDITION))))
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                let switch = data.as_flow_switch_clause_data(ast).switch_statement;
                Some((switch.expression(ast), None))
            } else {
                None
            };
            let told = tested.is_some_and(|(tested, outcome)| {
                tested.is_some() && tells(self, members, at, tested, outcome)
            });
            if !told {
                stack.push(data.antecedent);
            }
        }
        true
    }

    /// The flow past `tested`, evaluated at `flow`, where it is `outcome`.
    fn condition(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        tested: Node,
        outcome: bool,
    ) -> FlowNodeId {
        let flags = if outcome {
            FlowFlags::TRUE_CONDITION
        } else {
            FlowFlags::FALSE_CONDITION
        };
        // (`every_way` reads the walk's own nodes from `conditions`, and a
        // place of no flow node, `NIL`, as the function's start.)
        let from = self.flow_or_start(flow);
        let made = self.checker.new_synthetic_flow_node(flags, tested, from);
        members.conditions.insert(made, (flow, tested, outcome));
        made
    }

    /// The ways the condition `value`, evaluated at `flow`, is `outcome`: a
    /// flow node of each, which together are every way. `a && b` is false
    /// where `a` is, and where `a` is true and `b` false; past the ways asked
    /// apart ([`WAYS`] at most) or [`DEPTH`], one flow stands for all.
    fn ways(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Node,
        outcome: bool,
        depth: usize,
    ) -> Vec<FlowNodeId> {
        let ast = self.ast;
        let value = skip_parentheses(ast, value);
        if depth >= DEPTH || !members.take() {
            return vec![self.condition(members, flow, value, outcome)];
        }
        let within = depth.saturating_add(1);
        match value.kind(ast) {
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword => {
                if (value.kind(ast) == SyntaxKind::TrueKeyword) == outcome {
                    vec![flow]
                } else {
                    Vec::new()
                }
            }
            SyntaxKind::PrefixUnaryExpression
                if value.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                self.ways(members, flow, value.operand(ast), !outcome, within)
            }
            SyntaxKind::ConditionalExpression => {
                let tested = value.condition(ast);
                let mut ways = Vec::new();
                for (taken, branch) in
                    [(true, value.when_true(ast)), (false, value.when_false(ast))]
                {
                    let mut pasts = self.ways(members, flow, tested, taken, within);
                    if pasts.len() > members.apart {
                        members.joined = true;
                        pasts = vec![self.condition(members, flow, tested, taken)];
                    }
                    let mut of_branch = Vec::new();
                    for past in pasts {
                        of_branch.extend(self.ways(members, past, branch, outcome, within));
                        if of_branch.len() > members.apart {
                            break;
                        }
                    }
                    if of_branch.len() > members.apart {
                        members.joined = true;
                        let past = self.condition(members, flow, tested, taken);
                        of_branch = vec![self.condition(members, past, branch, outcome)];
                    }
                    ways.extend(of_branch);
                }
                ways
            }
            // (Nothing writes a member between, so what the value of the
            // name tested holds where the name is.)
            SyntaxKind::Identifier => match self.tested_by(members, value) {
                Some(tested) => self.ways(members, flow, tested, outcome, within),
                None => vec![self.condition(members, flow, value, outcome)],
            },
            SyntaxKind::BinaryExpression
                if matches!(
                    value.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken
                ) =>
            {
                let operator = value.operator_token(ast).kind(ast);
                // (The outcome that every operand has where the whole has
                // it.)
                let every = operator == SyntaxKind::AmpersandAmpersandToken;
                let operands = operands_of(ast, value, operator);
                if outcome == every {
                    self.ways_of_all(members, flow, &operands, outcome, within)
                } else {
                    let mut ways = Vec::new();
                    let mut at = flow;
                    for operand in operands {
                        ways.extend(self.ways(members, at, operand, outcome, within));
                        at = self.condition(members, at, operand, !outcome);
                    }
                    ways
                }
            }
            _ => vec![self.condition(members, flow, value, outcome)],
        }
    }

    /// The condition that the name `name` holds, a `const` of no written type
    /// that the function declares (`const ok = typeof v.id === "string"`):
    /// not a name of the value or of a member of it (`const o = v as Partial<T>
    /// | null; return !!o && …`), which is tested itself.
    fn tested_by(&mut self, members: &Members, name: Node) -> Option<Node> {
        let ast = self.ast;
        if members.paths.contains_key(&name) {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        let declaration = self.checker.sym(symbol).value_declaration;
        (declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && is_var_const(ast, declaration)
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            && declaration.type_(ast).is_nil()
            && declaration.initializer(ast).is_some()
            && get_containing_function(ast, declaration) == members.function)
            .then(|| declaration.initializer(ast))
    }

    /// The ways each of `operands`, evaluated in order from `flow`, is
    /// `outcome`.
    fn ways_of_all(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        operands: &[Node],
        outcome: bool,
        depth: usize,
    ) -> Vec<FlowNodeId> {
        let mut ways = vec![flow];
        for &operand in operands {
            let mut next = Vec::new();
            for &at in &ways {
                next.extend(self.ways(members, at, operand, outcome, depth));
                if next.len() > members.apart {
                    break;
                }
            }
            if next.len() > members.apart {
                members.joined = true;
                next.clear();
                for &at in &ways {
                    next.push(self.condition(members, at, operand, outcome));
                }
            }
            ways = next;
        }
        ways
    }

    /// The type of the read `read` at `flow`: of a name of the value, its
    /// declared type once the flow passed its declaration, `unknown` where a
    /// cast says that type; of a member, its type by what holds it; each as
    /// the tests of it narrow it.
    fn held_at(&mut self, members: &mut Members, read: Node, flow: FlowNodeId) -> Option<TypeId> {
        let ast = self.ast;
        let unknown = self.checker.unknown_type;
        // (From the whole path's root on, each step's type gives the
        // next's.)
        let mut steps = Vec::new();
        let mut at = read;
        while members.paths.contains_key(&at)
            || matches!(
                at.kind(ast),
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
            )
        {
            if members.paths.contains_key(&at) {
                steps.push(at);
            }
            if matches!(
                at.kind(ast),
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword
            ) {
                break;
            }
            at = at.expression(ast);
        }
        let mut ty = None;
        for step in steps.into_iter().rev() {
            let types = match step.kind(ast) {
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword => {
                    let own = members.subject.reference.is_some_and(|reference| {
                        reference.kind(ast) == step.kind(ast)
                            && (step.kind(ast) == SyntaxKind::ThisKeyword
                                || self.checker.get_resolved_symbol(step)
                                    == reference.parent(ast).symbol(ast))
                    });
                    if own {
                        (members.subject.declared, members.subject.declared)
                    } else {
                        let symbol = self.checker.get_resolved_symbol(step);
                        let declared = if members.cast.contains(&symbol) {
                            unknown
                        } else {
                            self.checker.get_type_of_symbol(symbol)
                        };
                        (declared, unknown)
                    }
                }
                _ => {
                    let (name, _) = self.checker.get_accessed_property_name(step);
                    let member = ty
                        .and_then(|ty| self.member_of(ty, name))
                        .unwrap_or(unknown);
                    (member, member)
                }
            };
            // (A cast's name is of `unknown`, which such a call narrows.)
            let is_unfounded = members
                .paths
                .get(&step)
                .is_some_and(|path| members.unfounded.contains(path));
            ty = Some(if is_unfounded {
                types.1
            } else {
                self.walked(members, step, types, flow)?
            });
        }
        ty
    }

    /// The type a flow walk gives `read` at `flow`, of a value of the types
    /// `types` where it is written and at the function's start.
    fn walked(
        &mut self,
        members: &mut Members,
        read: Node,
        types: (TypeId, TypeId),
        flow: FlowNodeId,
    ) -> Option<TypeId> {
        if !members.take() || !self.pay_walk(members.function) {
            return None;
        }
        let flow = self.flow_or_start(flow);
        self.checker.begin_query();
        let ty = self
            .checker
            .flow_type_past_calls(read, types, members.function, flow)?;
        let ty = self.checker.get_reduced_type(ty);
        Some(self.at_known_arguments(ty, types.1))
    }

    /// The type of the member `name` that the type `ty` declares: none of
    /// an index signature, which says nothing of a member that is missing;
    /// `unknown` for `any`.
    fn member_of(&mut self, ty: TypeId, name: Name) -> Option<TypeId> {
        if self.is_never(ty) {
            return Some(ty);
        }
        let member = self.checker.get_type_of_property_of_type(ty, &name);
        if member.is_nil() {
            return None;
        }
        if self.checker.ty(member).flags.intersects(TypeFlags::ANY) {
            return Some(self.checker.unknown_type);
        }
        Some(member)
    }

    /// Whether every value of the type `ty` has a member `name`.
    fn declares(&mut self, ty: TypeId, name: Name) -> bool {
        let member = self.checker.get_property_of_type(ty, &name);
        member != SymbolId::NIL
            && !self
                .checker
                .sym(member)
                .flags
                .intersects(SymbolFlags::OPTIONAL)
    }

    /// Whether every value of the type `ty` is an object.
    fn is_object(&mut self, ty: TypeId) -> bool {
        let mut ty = ty;
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            ty = self.checker.get_base_constraint_of_type(ty);
            if ty.is_nil() {
                return false;
            }
        }
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            self.parts_of(part, TypeFlags::INTERSECTION)
                .iter()
                .any(|&member| {
                    self.checker
                        .ty(member)
                        .flags
                        .intersects(TypeFlags::NON_PRIMITIVE | TypeFlags::OBJECT)
                })
        })
    }

    /// Whether the object type `ty` says of a value its members alone, its
    /// own or a base's: it is no class's (row `nominal-classes`) nor the
    /// prelude's (a value of the runtime's own), with no signature and no
    /// index signature that says more than `unknown`.
    fn has_only_members(&mut self, ty: TypeId) -> bool {
        if !self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT)
            || self.checker.is_array_or_tuple_type(ty)
        {
            return false;
        }
        let symbol = self.checker.ty(ty).symbol;
        if symbol.is_some() && self.is_declared_apart(symbol) {
            return false;
        }
        let infos = self.checker.get_index_infos_of_type(ty);
        infos.iter().all(|&info| {
            self.checker
                .ty(self.checker.index_info(info).value_type)
                .flags
                .intersects(TypeFlags::UNKNOWN)
        }) && [SignatureKind::CALL, SignatureKind::CONSTRUCT]
            .into_iter()
            .all(|kind| self.checker.get_signatures_of_type(ty, kind).is_empty())
    }

    /// Whether a member of `ty` is one of a class or of an interface of the
    /// prelude's, which makes no value one of it.
    fn has_apart_member(&mut self, ty: TypeId) -> bool {
        self.checker
            .get_properties_of_type(ty)
            .iter()
            .copied()
            .any(|property| {
                let parent = self.checker.sym(property).parent;
                parent.is_some() && self.is_declared_apart(parent)
            })
    }

    /// Whether `symbol` is a class, or an interface the prelude declares.
    pub(super) fn is_declared_apart(&mut self, symbol: SymbolId) -> bool {
        let data = self.checker.sym(symbol);
        if data.flags.intersects(SymbolFlags::CLASS) {
            return true;
        }
        if !data.flags.intersects(SymbolFlags::INTERFACE) {
            return false;
        }
        let declarations = data.declarations.clone();
        declarations
            .iter()
            .any(|&declaration| self.checker.is_prelude_declaration(declaration))
    }
}

/// The ways that the flow node `flow` joins, where it is a label of a branch
/// (`if (a || b) return true`): each of its antecedents, and theirs; past
/// [`WAYS`], the label for all.
fn ways_joined(ast: &Ast, flow: FlowNodeId) -> Vec<FlowNodeId> {
    let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
    let mut ways = Vec::new();
    let mut stack = vec![flow];
    while let Some(at) = stack.pop() {
        if at.is_nil() || met.len() > WAYS {
            return vec![flow];
        }
        if !met.insert(at) {
            continue;
        }
        let data = at.get_flow(ast);
        if data.flags.intersects(FlowFlags::BRANCH_LABEL) && !data.antecedents.is_empty() {
            stack.extend(data.antecedents.iter().copied());
        } else {
            ways.push(at);
        }
    }
    ways
}

/// The test `tested` past its parentheses and `!`s, with the outcome it has
/// where the whole has `outcome`.
fn past_negations(ast: &Ast, tested: Node, outcome: Option<bool>) -> (Node, Option<bool>) {
    let mut at = skip_parentheses(ast, tested);
    let mut outcome = outcome;
    while at.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && at.operator(ast) == SyntaxKind::ExclamationToken
    {
        at = skip_parentheses(ast, at.operand(ast));
        outcome = outcome.map(|outcome| !outcome);
    }
    (at, outcome)
}

/// The operands of the chain of `operator` that `value` is, in order.
fn operands_of(ast: &Ast, value: Node, operator: SyntaxKind) -> Vec<Node> {
    let mut operands = Vec::new();
    let mut at = value;
    while at.kind(ast) == SyntaxKind::BinaryExpression
        && at.operator_token(ast).kind(ast) == operator
    {
        operands.push(at.right(ast));
        at = skip_parentheses(ast, at.left(ast));
    }
    operands.push(at);
    operands.reverse();
    operands
}
