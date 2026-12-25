//! What rests on the type of a value stored in a place of a union type
//! (O-37, O-38, O-39; I-857): `this.last = xs[0]` past a test of `xs[0]`
//! narrows `this.last` to the type TypeScript gives the read, up to the
//! next assignment. The store takes the type before the test where every
//! read of the place that its flow reaches takes it too ([`takes`]): one
//! whose own use accepts it ([`super::uses::accepts`]), as that of any
//! other read the rules hold.
//!
//! The reads are those the source writes: each name or access that
//! TypeScript matches with the place, and what takes the place's value or
//! type otherwise (a pattern's element, a type query), which is taken as
//! one that needs the narrowed type. A read in a function created within
//! the store's flow is taken as one the store reaches.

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

use rustc_hash::FxHashMap;

use super::{Rules, runs_later, uses};
use crate::ast::Ast;
use crate::flow_walks::{FlowWalks, Visit};
use crate::prelude::{
    AssignmentKind, FlowFlags, FlowState, Name, Node, SyntaxKind, TypeId,
    get_assignment_target_kind, get_source_file_of_node, skip_parentheses,
};

/// The stores whose values are stored on, one in another (`a = xs[0]; b =
/// a; c = b`), at most: past them the store needs the narrowed type.
const DEPTH: usize = 16;

/// What the walks of a program's stores pass at most, in nodes of the
/// source and of the flow: past it a store needs the narrowed type, an
/// over-refusal (I-858).
const STEPS: usize = 1 << 20;

/// The checker's flow queries the walks ask per program at most, one at each
/// test of a stored place between a read of it and the store: past them the
/// test is taken as one that leaves the store's type (I-858).
const QUERIES: usize = 4096;

/// What of a source may read a variable or a property, by its name: `None`
/// of the elements by a key of no known name.
type Reads = FxHashMap<Option<Name>, Vec<Node>>;

/// The nodes of one name in a source, by each function they are in (nil:
/// the source itself), with whether each is in a function created in that
/// one: its flow is then its own.
type Placed = FxHashMap<Node, Vec<(Node, bool)>>;

/// The stores asked about, over one program.
pub(super) struct Stores {
    reads: FxHashMap<Node, Rc<Reads>>,
    /// By source and name: its nodes, by the functions they are in.
    placed: FxHashMap<(Node, Option<Name>), Rc<Placed>>,
    /// Whether each store takes a type; none while it is asked about, for
    /// which it is no.
    known: FxHashMap<(Node, TypeId), bool>,
    /// The walks from the reads of a store's place to it, those from
    /// within a function created in its flow apart.
    walks: FlowWalks<(Node, bool)>,
    depth: usize,
    steps: usize,
}

impl Stores {
    pub(super) fn new() -> Self {
        Stores {
            reads: FxHashMap::default(),
            placed: FxHashMap::default(),
            known: FxHashMap::default(),
            walks: FlowWalks::new(QUERIES),
            depth: 0,
            steps: STEPS,
        }
    }

    /// Whether `steps` more are left, taking them.
    fn take(&mut self, steps: usize) -> bool {
        let left = self.steps.checked_sub(steps);
        self.steps = left.unwrap_or(0);
        left.is_some()
    }
}

/// Whether every read that the store at `place` reaches takes the type
/// `ty`, the place's own: `place` is the target of an assignment or the
/// declaration of a variable, as the flow graph names it.
pub(super) fn takes(rules: &mut Rules<'_, '_, '_>, ast: &Ast, place: Node, ty: TypeId) -> bool {
    if let Some(&known) = rules.stores.known.get(&(place, ty)) {
        return known;
    }
    if rules.stores.depth >= DEPTH {
        return false;
    }
    // (A read that the store's own reads store in the place again.)
    rules.stores.known.insert((place, ty), false);
    rules.stores.depth = rules.stores.depth.saturating_add(1);
    let takes = reads_take(rules, ast, place, ty).unwrap_or(false);
    rules.stores.depth = rules.stores.depth.saturating_sub(1);
    // (Kept, the walks of all the stores would be as many answers as
    // places times flow nodes.)
    rules.stores.walks.forget((place, false));
    rules.stores.walks.forget((place, true));
    rules.stores.known.insert((place, ty), takes);
    takes
}

/// [`takes`], of a store not asked about before; `None` where the place has
/// no name or the walks are at an end.
fn reads_take(rules: &mut Rules<'_, '_, '_>, ast: &Ast, place: Node, ty: TypeId) -> Option<bool> {
    let target = skip_parentheses(ast, place);
    let name = name_of(rules, ast, target)?;
    let placed = placed_of(rules, ast, get_source_file_of_node(ast, place), name)?;
    let container = container(rules, ast, place)?;
    for &(read, inner) in placed.get(&container).into_iter().flatten() {
        if !rules.stores.take(1) {
            return None;
        }
        if read == target
            || read.parent(ast) == place && place.name(ast) == read
            || !is_read_of(rules, ast, read, target)
        {
            continue;
        }
        let Some(facts) = rules.checker.typed_facts().expression(read).copied() else {
            return Some(false);
        };
        let Some(declared) = rules.declared(read, &facts) else {
            continue;
        };
        if declared == facts.ty || !reaches(rules, ast, (read, declared), place, inner) {
            continue;
        }
        if !uses::accepts(rules, ast, read, ty, facts.ty) {
            return Some(false);
        }
    }
    Some(true)
}

/// Whether the node `read`, of the name of the place `place`, reads it: of
/// what is no expression, whether it may.
fn is_read_of(rules: &mut Rules<'_, '_, '_>, ast: &Ast, read: Node, place: Node) -> bool {
    match read.kind(ast) {
        SyntaxKind::Identifier
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression => {
            if rules.checker.typed_facts().expression(read).is_none() {
                return is_in_type_query(ast, read);
            }
            get_assignment_target_kind(ast, read) != AssignmentKind::DEFINITE
                && rules.checker.is_matching_reference(read, place)
        }
        SyntaxKind::BindingElement => super::is_access(ast, place),
        // (A literal's, where it is a pattern of an assignment.)
        _ => {
            super::is_access(ast, place)
                && get_assignment_target_kind(ast, read.parent(ast)) != AssignmentKind::NONE
        }
    }
}

/// Whether the name `node` is one of a type query (`typeof u`), whose type
/// the flow narrows as an expression's.
fn is_in_type_query(ast: &Ast, node: Node) -> bool {
    let mut at = node.parent(ast);
    while at.is_some()
        && matches!(
            at.kind(ast),
            SyntaxKind::QualifiedName | SyntaxKind::PropertyAccessExpression
        )
    {
        at = at.parent(ast);
    }
    at.is_some() && at.kind(ast) == SyntaxKind::TypeQuery
}

/// Whether the read `read`, of a place of the type `declared`, may have the
/// type that the store at `place` gave it: the flow back from it meets the
/// store before another assignment, and before a test that gives the place
/// the same type whatever was stored. The flow of a function created within
/// the store's (`inner`) goes on where the function is created.
fn reaches(
    rules: &mut Rules<'_, '_, '_>,
    ast: &Ast,
    (read, declared): (Node, TypeId),
    place: Node,
    inner: bool,
) -> bool {
    let Rules {
        checker, stores, ..
    } = rules;
    let mut state = FlowState {
        reference: read,
        reference_kind: read.kind(ast),
        declared_type: declared,
        initial_type: declared,
        path: checker.hook_path_reads(read, declared),
        ..FlowState::default()
    };
    // (The node of a name written through an assertion is the name, O-203.)
    let written = crate::binder::past_wrappers(ast, place);
    let steps = &mut stores.steps;
    let key = Some((place, inner));
    stores
        .walks
        .reaches(ast, read.flow_node(ast), key, &mut |walks, at| {
            let Some(left) = steps.checked_sub(1) else {
                return Visit::Found;
            };
            *steps = left;
            let data = at.data;
            if inner && data.flags.intersects(FlowFlags::START) {
                return Visit::Found;
            }
            if data.node.is_nil() {
                return Visit::Past;
            }
            if data.flags.intersects(FlowFlags::CONDITION) {
                let holds = data.flags.intersects(FlowFlags::TRUE_CONDITION);
                let tested = checker.narrow_type(&mut state, declared, data.node, holds);
                let settles = tested != declared
                    && at.exact
                    && walks.take_query()
                    && checker.get_flow_type_of_reference_ex(
                        read,
                        declared,
                        declared,
                        Node::NIL,
                        at.flow,
                    ) == tested;
                return if settles { Visit::Stop } else { Visit::Past };
            }
            if !data.flags.intersects(FlowFlags::ASSIGNMENT) {
                Visit::Past
            } else if data.node == place || data.node == written {
                Visit::Found
            } else if checker.is_matching_reference(read, data.node)
                || checker.contains_matching_reference(read, data.node)
            {
                Visit::Stop
            } else {
                Visit::Past
            }
        })
}

/// The nodes of the name `name` in the source `root`, by the functions they
/// are in; `None` where the walks are at an end.
fn placed_of(
    rules: &mut Rules<'_, '_, '_>,
    ast: &Ast,
    root: Node,
    name: Option<Name>,
) -> Option<Rc<Placed>> {
    let key = (root, name);
    if let Some(placed) = rules.stores.placed.get(&key) {
        return Some(Rc::clone(placed));
    }
    let reads = reads_of(rules, ast, root);
    let mut placed = Placed::default();
    for &node in reads.get(&key.1).into_iter().flatten() {
        let mut at = container(rules, ast, node)?;
        let mut inner = false;
        loop {
            if !rules.stores.take(1) {
                return None;
            }
            placed.entry(at).or_default().push((node, inner));
            if at.is_nil() {
                break;
            }
            at = container(rules, ast, at)?;
            inner = true;
        }
    }
    let placed = Rc::new(placed);
    rules.stores.placed.insert(key, Rc::clone(&placed));
    Some(placed)
}

/// The innermost function around `node` that runs later than where it is
/// written, or a class's field: the flow that `node` is in; nil at the
/// source's own; `None` where the walks are at an end.
fn container(rules: &mut Rules<'_, '_, '_>, ast: &Ast, node: Node) -> Option<Node> {
    let mut at = node.parent(ast);
    while at.is_some() && !runs_later(ast, at) {
        if !rules.stores.take(1) {
            return None;
        }
        at = at.parent(ast);
    }
    Some(at)
}

/// The name of the variable or the property that `node` declares, reads or
/// writes, as [`Reads`] holds it; `None` of any other node.
fn name_of(rules: &mut Rules<'_, '_, '_>, ast: &Ast, node: Node) -> Option<Option<Name>> {
    match node.kind(ast) {
        SyntaxKind::Identifier => Some(Some(node.text_name(ast))),
        SyntaxKind::VariableDeclaration => {
            let name = node.name(ast);
            (name.kind(ast) == SyntaxKind::Identifier).then(|| Some(name.text_name(ast)))
        }
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
            let (name, named) = rules.checker.get_accessed_property_name(node);
            Some(named.then_some(name))
        }
        SyntaxKind::BindingElement
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::ShorthandPropertyAssignment => {
            let name = if node.kind(ast) == SyntaxKind::BindingElement {
                node.property_name_or_name(ast)
            } else {
                node.name(ast)
            };
            // (A hole of an array's pattern has none.)
            (name.is_some()
                && matches!(
                    name.kind(ast),
                    SyntaxKind::Identifier | SyntaxKind::StringLiteral
                ))
            .then(|| Some(name.text_name(ast)))
        }
        _ => None,
    }
}

/// What may read a variable or a property in the source `root`, by its
/// name.
fn reads_of(rules: &mut Rules<'_, '_, '_>, ast: &Ast, root: Node) -> Rc<Reads> {
    if let Some(reads) = rules.stores.reads.get(&root) {
        return Rc::clone(reads);
    }
    let mut reads: Reads = FxHashMap::default();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if !matches!(node.kind(ast), SyntaxKind::VariableDeclaration)
            && let Some(name) = name_of(rules, ast, node)
        {
            reads.entry(name).or_default().push(node);
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    let reads = Rc::new(reads);
    rules.stores.reads.insert(root, Rc::clone(&reads));
    reads
}
