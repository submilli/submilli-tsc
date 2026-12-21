//! Row `path-narrowing-across-calls` (the operator's O-136, D-278): where
//! the flow walk of a property path ends its narrowing (PRF-025, D-962).
//!
//! TypeScript narrows a property path (`o.v`, `o[K]`, `this.v`, `o.p.v`)
//! by the tests and assignments of the path that its flow walk sees, and
//! the walk follows no call and matches no write of the object through
//! another reference. Only a bare local cannot change behind a test's
//! back (upstream's stability rule); a property can, through any alias.
//! In `submilli` mode the walk of a path ends its narrowing, with the
//! property's declared type, at:
//!
//! - **a call** between the narrowing and the read: a call node of the
//!   binder (`Binder::note_call`), which a call, a `new`, a tagged
//!   template or `super(...)` makes where it runs, and a range the binder
//!   notes as one (a block that may have thrown into a `catch` or a
//!   `finally`, a `case`'s test, a method's computed name) where it runs a
//!   call or writes a property (`Checker::range_runs`);
//! - **a write of a property the path reads**, through another reference
//!   (`p.v = …` with `p` holding `o`'s object, `q.p = …` under `o.p.v`,
//!   a destructuring's, a compound assignment's, an update's, a
//!   `delete`'s), that the walk does not match to the path: the pin's
//!   assignment node, or the binder's write node of a target the pin
//!   makes no node for (`Binder::note_write`: `(p as T).v = …`,
//!   `q[k + 1] = …`, `delete q["v"]`). An array's `length` and its
//!   elements are one storage: a write of `length` ends a path that reads
//!   an element by an array index (`array_index_name`), and a write of an
//!   element by one a path that reads `length`;
//! - **a write by a key that is no literal** (`q[k] = …`, a key the
//!   checker names no property of): any property, as is a path's step by
//!   such a key (`o[k]`), which any write of a property may name.
//!
//! A `delete` of the path or of a prefix of it that the pin's binder makes
//! no flow node for (`delete o["v"]`, `delete (o.v)`) is row
//! `delete-element-narrowing`'s, `Proposed`: TypeScript's behavior.
//!
//! The walk with no such end is the pin's. A walk of a reference that the
//! checker types by its assignments (an auto type) is the pin's too: it
//! infers a declaration's type, it reads no narrowing. Where the pin's
//! initial type adds `undefined` (a property read in its constructor
//! before its assignment), the pin's `undefined` is kept
//! (`Checker::flow_walk`), so the pin's errors of a property used before
//! its assignment stay.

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

use rustc_hash::FxHashSet;
use submilli_tsc_binder::binder::written_access;

use super::call_node_antecedent;
use crate::prelude::*;

/// The steps of a path that its walk reads one by one (`hook_path_reads`,
/// `path_frontier`): past them the path reads as one by a key that names no
/// one property, which any write of a property may write, and passes no
/// `delete` of a prefix, so a walk's work on its path is bounded whatever
/// the path's length (an over-refusal of paths no program writes, D-968).
const PATH_STEPS: usize = 32;

/// The properties that the steps of a walk's property path read.
#[derive(Debug, Default)]
pub struct PathReads {
    /// The names of its steps (`getAccessedPropertyName`).
    names: FxHashSet<Name>,
    /// Whether a step reads a key that names no one property (`o[k]`,
    /// a binding): any write of a property may be of it.
    any_key: bool,
    /// Whether a step reads an element by an array index, which a write of
    /// `length` may remove.
    element: bool,
    /// Whether a step reads `length`, which a write of an element may
    /// change.
    length: bool,
    /// The name `length`.
    length_name: Name,
}

/// The runs of the binder's call nodes that a path's walk passes where
/// none of them runs a call (`Checker::past_path_writes`): each run's
/// writes indexed by the names they write, so a walk past a run goes at
/// once to its first write that may write the path, or past the run,
/// whatever its length and whichever path walks it.
#[derive(Default)]
pub(crate) struct PathRuns {
    /// Each node of a run: the run and its position in it.
    at: FxHashMap<FlowNodeId, (usize, u32)>,
    runs: Vec<PathRun>,
    /// The references that the runs' `delete`s delete, by their keys
    /// (`Checker::deleted_key`), and of each key the name it deletes
    /// (`None`: a key that names no one property).
    keys: FxHashMap<DeletedKey, u32>,
    key_names: Vec<Option<Name>>,
    /// The key of each `delete`'s target (`Checker::deleted_key`).
    written_keys: FxHashMap<Node, u32>,
    /// Of a path's reference, the keys of the path and of the prefixes
    /// whose `delete` it passes (`Checker::path_prefix_keys`).
    prefixes: FxHashMap<Node, PrefixKeys>,
}

/// The keys of a path's reference and of the prefixes a `delete` of which
/// it passes (`Checker::path_write_ends`: the path itself, and each
/// expression `contains_matching_reference` reaches), as far as the runs
/// have interned them (a key no `delete` has stops the search, as no longer
/// prefix has one); the search goes on from its frontier when the runs
/// intern more keys.
struct PrefixKeys {
    keys: FxHashSet<u32>,
    frontier: Frontier,
    /// The keys interned (`PathRuns::key_names`) when the search stopped.
    seen: usize,
}

/// Where the search of `PrefixKeys` stopped.
#[derive(Clone, Copy)]
enum Frontier {
    /// At the root (no key interned): its key, and the step above it.
    Root(DeletedKey, Step),
    /// At a step whose key is not interned, above the key `parent`.
    Step(u32, Step),
    Done,
}

/// A step of a path's reference: its node, its place from the reference
/// (0: the reference's own step), and how many of the reference's first
/// steps are accesses as written one below the other (the key of a step
/// at most that far from the reference is the reference's own, or of an
/// expression `contains_matching_reference` compares).
#[derive(Clone, Copy)]
struct Step {
    node: Node,
    from_top: usize,
    written: usize,
}

/// The reference that a `delete` of a run deletes, as far as
/// `Checker::is_matching_reference` tells references apart, with the
/// target's side of it (parentheses, `!`, an assignment's left, a comma's
/// right skipped): two `delete`s of one key match the same references.
/// A step by another key, or another expression, is its node alone.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum DeletedKey {
    Symbol(SymbolId),
    This,
    Super,
    Meta(SyntaxKind, Name),
    /// A step by a name, of the key of its object.
    Named(u32, Name),
    /// An element step by an identifier that names no one property.
    ByIdentifier(u32, SymbolId),
    Other(Node),
}

/// A run of call nodes of the binder, none of which runs a call and none
/// of which but its first is shared (the walk's cache of shared nodes holds
/// at a shared one).
#[derive(Default)]
struct PathRun {
    /// The node past the run: no call node, a shared one, or one that runs
    /// a call, which ends every path's narrowing.
    stop: FlowNodeId,
    /// Its nodes, from the stop's side: position 0 is the stop's referrer.
    nodes: Vec<FlowNodeId>,
    /// The writes that are no `delete`, each of which ends the narrowing
    /// of a path it may write.
    writes: WriteLists,
    /// The `delete`s, which do not end the narrowing of a path they delete
    /// or delete a prefix of (row `delete-element-narrowing`).
    deletes: WriteLists,
    /// The positions of the `delete`s of each key.
    by_key: FxHashMap<u32, Vec<u32>>,
}

/// The positions (ascending) of a run's writes of one kind, by what they
/// write.
#[derive(Default)]
struct WriteLists {
    /// By each name they write.
    named: FxHashMap<Name, Vec<u32>>,
    /// By a key that names no one property.
    unnamed: Vec<u32>,
    /// Every one.
    all: Vec<u32>,
    /// Of `length`.
    length: Vec<u32>,
    /// By an array index.
    numeric: Vec<u32>,
}

/// The greatest position of `positions` (ascending) below `below`.
fn last_below(positions: &[u32], below: u32) -> Option<u32> {
    let index = positions.partition_point(|&position| position < below);
    index
        .checked_sub(1)
        .and_then(|index| positions.get(index))
        .copied()
}

/// The greatest position of `positions` (ascending) below `below` that
/// none of `excluded` (each ascending, each a part of `positions`) holds:
/// a search by the count of those not excluded, from a position to
/// `below`, which falls as the position rises.
fn last_below_outside(positions: &[u32], below: u32, excluded: &[&[u32]]) -> Option<u32> {
    if excluded.is_empty() {
        return last_below(positions, below);
    }
    let end = positions.partition_point(|&position| position < below);
    let ends: Vec<usize> = excluded
        .iter()
        .map(|part| part.partition_point(|&position| position < below))
        .collect();
    // (Whether a position not excluded is at `index` or past it, below
    // `below`.)
    let free_from = |index: usize| {
        let Some(&from) = positions.get(index) else {
            return false;
        };
        let held = end.saturating_sub(index);
        let excluded_held = excluded
            .iter()
            .zip(&ends)
            .map(|(part, &part_end)| {
                part_end.saturating_sub(part.partition_point(|&position| position < from))
            })
            .fold(0usize, usize::saturating_add);
        held > excluded_held
    };
    if !free_from(0) {
        return None;
    }
    // (`free_from(low)` holds, and `free_from(high)` does not or `high` is
    // `end`.)
    let (mut low, mut high) = (0usize, end);
    while high.saturating_sub(low) > 1 {
        let middle = low.saturating_add(high.saturating_sub(low) / 2);
        if free_from(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    positions.get(low).copied()
}

impl WriteLists {
    /// Add the write at `position` of the property `name` names (`None`:
    /// by a key that names no one property).
    fn add(&mut self, position: u32, name: Option<Name>, length_name: Name, ast: &Ast) {
        self.all.push(position);
        match name {
            None => self.unnamed.push(position),
            Some(name) => {
                if name == length_name {
                    self.length.push(position);
                }
                if array_index_name(ast, name) {
                    self.numeric.push(position);
                }
                self.named.entry(name).or_default().push(position);
            }
        }
    }

    /// The nearest position below `below` of a write that may write a path
    /// that reads `reads` (`Checker::path_write_ends`' criterion, the
    /// exception of a `delete` aside), not one of `excluded`'s.
    fn candidate(&self, reads: &PathReads, below: u32, excluded: &Excluded<'_>) -> Option<u32> {
        let mut best = last_below_outside(&self.unnamed, below, &excluded.unnamed);
        let mut take = |found: Option<u32>| {
            if found > best {
                best = found;
            }
        };
        if reads.any_key {
            take(last_below_outside(&self.all, below, &excluded.all));
        }
        for name in &reads.names {
            if let Some(positions) = self.named.get(name) {
                let parts = excluded.named.get(name).map_or(&[][..], Vec::as_slice);
                take(last_below_outside(positions, below, parts));
            }
        }
        if reads.element {
            take(last_below_outside(&self.length, below, &excluded.length));
        }
        if reads.length {
            take(last_below_outside(&self.numeric, below, &excluded.numeric));
        }
        best
    }
}

/// Where the walk of a property path ended its narrowing: the node of
/// the call node (a call, or an expression whose calls ran there) or of
/// the write, and whether it is a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathEnd {
    pub at: Node,
    pub write: bool,
}

/// The positions of the `delete`s of the keys a walk passes, by each list
/// of `WriteLists` that holds them, made once per lookup.
#[derive(Default)]
struct Excluded<'r> {
    named: FxHashMap<Name, Vec<&'r [u32]>>,
    unnamed: Vec<&'r [u32]>,
    all: Vec<&'r [u32]>,
    length: Vec<&'r [u32]>,
    numeric: Vec<&'r [u32]>,
}

impl<'r> Excluded<'r> {
    /// The positions in `run` of the `delete`s of `keys` (with the name of
    /// each, `key_names`).
    fn of(
        run: &'r PathRun,
        keys: &[u32],
        key_names: &[Option<Name>],
        length_name: Name,
        ast: &Ast,
    ) -> Excluded<'r> {
        let mut excluded = Excluded::default();
        for key in keys {
            let Some(positions) = run.by_key.get(key) else {
                continue;
            };
            let positions = positions.as_slice();
            excluded.all.push(positions);
            match usize::try_from(*key)
                .ok()
                .and_then(|index| key_names.get(index))
                .copied()
                .flatten()
            {
                None => excluded.unnamed.push(positions),
                Some(name) => {
                    if name == length_name {
                        excluded.length.push(positions);
                    }
                    if array_index_name(ast, name) {
                        excluded.numeric.push(positions);
                    }
                    excluded.named.entry(name).or_default().push(positions);
                }
            }
        }
        excluded
    }
}

impl Checker<'_> {
    /// SUBMILLI INTERVENTION (O-136): the properties that the walk of
    /// `reference` reads, a property path (a property or element access,
    /// or a type query's qualified name, through parentheses, `!` and
    /// `satisfies`), in `submilli` mode, at whose calls and writes it ends
    /// its narrowing; `None` in `pin` mode, for another reference, and for
    /// a walk that types a declaration by its assignments (`declared`, an
    /// auto type); past `PATH_STEPS` steps a key that names no one
    /// property; Go: checker/flow.go:getFlowTypeOfReference
    pub fn hook_path_reads(&mut self, reference: Node, declared: TypeId) -> Option<Rc<PathReads>> {
        self.compiler_options.submilli_scope()?;
        if declared == self.auto_type || declared == self.auto_array_type {
            return None;
        }
        let ast = self.ast;
        let length_name = ast.names.intern("length");
        let mut reads = PathReads {
            length_name,
            ..PathReads::default()
        };
        let mut steps = 0usize;
        let mut at = reference;
        loop {
            if steps >= PATH_STEPS
                && matches!(
                    at.kind(ast),
                    SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::ElementAccessExpression
                        | SyntaxKind::QualifiedName
                )
            {
                reads.any_key = true;
                break;
            }
            let name = match at.kind(ast) {
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    let (name, ok) = self.get_accessed_property_name(at);
                    at = at.expression(ast);
                    ok.then_some(name)
                }
                SyntaxKind::QualifiedName => {
                    let name = at.right(ast).text_name(ast);
                    at = at.left(ast);
                    Some(name)
                }
                SyntaxKind::NonNullExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::SatisfiesExpression => {
                    at = at.expression(ast);
                    continue;
                }
                _ => break,
            };
            steps = steps.saturating_add(1);
            match name {
                None => reads.any_key = true,
                Some(name) => {
                    reads.length |= name == length_name;
                    reads.element |= array_index_name(ast, name);
                    reads.names.insert(name);
                }
            }
        }
        (steps > 0).then(|| Rc::new(reads))
    }

    /// SUBMILLI INTERVENTION (O-136): whether a write of `target` that the
    /// walk of the path `reference` (which reads `reads`) does not match
    /// ends its narrowing: a write of a property (through assertions and
    /// parentheses) that the path reads, of `length` where it reads an
    /// element, of an element where it reads `length`, or by a key that
    /// names no one property; not a `delete` of the path or of a prefix
    /// (row `delete-element-narrowing`, `Proposed`); Go:
    /// checker/flow.go:getTypeAtFlowAssignment
    fn path_write_ends(&mut self, reference: Node, reads: &PathReads, target: Node) -> bool {
        let ast = self.ast;
        let Some(written) = written_access(ast, target) else {
            return false;
        };
        if target.parent(ast).kind(ast) == SyntaxKind::DeleteExpression
            && self.deletes_a_prefix(reference, written)
        {
            return false;
        }
        let (name, ok) = self.get_accessed_property_name(written);
        if !ok || reads.any_key {
            return true;
        }
        reads.names.contains(&name)
            || reads.element && name == reads.length_name
            || reads.length && array_index_name(ast, name)
    }

    /// SUBMILLI INTERVENTION (O-136): whether the flow node `data`, which
    /// the walk of the path `reference` (which reads `reads`) does not
    /// match (no assignment of the path or of a prefix), ends its
    /// narrowing: a call node of the binder whose node runs a call or
    /// writes a property (`range_runs`), or a write node
    /// (`SUBMILLI_WRITE`) or an assignment that may write the path
    /// (`path_write_ends`). The flow walk's criterion, and the one of the
    /// layer's walks that step past the flow nodes as it does; Go:
    /// checker/flow.go:getTypeAtFlowNode
    pub fn path_narrowing_ends_at(
        &mut self,
        reference: Node,
        reads: &PathReads,
        data: &FlowNode,
    ) -> bool {
        if call_node_antecedent(data).is_some() {
            return if data.flags.intersects(FlowFlags::SUBMILLI_WRITE) {
                self.path_write_ends(reference, reads, data.node)
            } else {
                self.range_runs(data.node)
            };
        }
        data.flags.intersects(FlowFlags::ASSIGNMENT)
            && self.path_write_ends(reference, reads, data.node)
    }

    /// SUBMILLI INTERVENTION (O-136): whether the node of a call node of
    /// the binder runs a call or writes a property where the node runs: a
    /// call, a `new` or a tagged template is one; a block or a `catch`
    /// clause that may have thrown is a call node where the binder noted a
    /// call node in it (`Binder::bind_try_statement`), and is taken as one
    /// that runs a call, also where that call node is a range that runs
    /// none (an over-refusal, I-838); any other (a
    /// `case`'s test, a member's computed name or a static field's
    /// initializer, which the binder notes whatever they hold, or an
    /// expression whose calls ran) by a search of its syntax for a call or
    /// a write of a property (an assignment, a destructuring, an update or
    /// a `delete`, of any property: the pin binds a `case`'s test off the
    /// flow, so its writes are no nodes the walk can match). The search
    /// goes into what runs where the node runs: of a function (an arrow,
    /// a method, an accessor, a constructor) only its computed name, and
    /// of a class's field only its computed name, unless it is static; a
    /// class's heritage, static blocks and static fields' initializers are
    /// searched. Decided once per node (`Checker::path_ranges`); Go:
    /// checker/flow.go:getTypeAtFlowNode
    fn range_runs(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if matches!(
            node.kind(ast),
            SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression
                | SyntaxKind::Block
                | SyntaxKind::CatchClause
        ) {
            return true;
        }
        if let Some(&runs) = self.path_ranges.get(&node) {
            return runs;
        }
        // (An explicit stack: a source nests as deep as the parser allows.)
        let mut stack = vec![node];
        let mut runs = false;
        while let Some(at) = stack.pop() {
            let kind = at.kind(ast);
            if is_function_like_kind(kind)
                || kind == SyntaxKind::PropertyDeclaration && !has_static_modifier(ast, at)
            {
                let name = at.name(ast);
                if name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName {
                    stack.push(name);
                }
                continue;
            }
            if runs_or_writes(ast, at) {
                runs = true;
                break;
            }
            at.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        self.path_ranges.insert(node, runs);
        runs
    }
}

impl Checker<'_> {
    /// SUBMILLI INTERVENTION (O-136): from the call node `at` of the binder,
    /// which does not end the narrowing of the path `reference` (which
    /// reads `reads`), the next node its walk asks: the nearest write of the
    /// run of call nodes `at` is in that may write the path, or the node
    /// past the run (no call node, a shared one, or one that runs a call).
    /// The run is indexed once (`PathRuns`), so a walk past it is a lookup
    /// by each name the path reads where the pin has no node, the
    /// `delete`s of the path and of its prefixes (by their keys,
    /// `path_prefix_keys`), which do not end it, excluded; Go:
    /// checker/flow.go:getTypeAtFlowNode
    pub(crate) fn past_path_writes(
        &mut self,
        reference: Node,
        reads: &PathReads,
        at: FlowNodeId,
        fallback: FlowNodeId,
    ) -> FlowNodeId {
        let ast = self.ast;
        let length_name = ast.names.intern("length");
        let (run, below) = self.path_run_of(at);
        // (The prefixes' keys only past a run of `delete`s: a path walked
        // past none keeps no entry.)
        if self
            .path_runs
            .runs
            .get(run)
            .is_some_and(|run| !run.by_key.is_empty())
        {
            self.path_prefix_keys(reference);
        }
        let runs = &self.path_runs;
        let Some(run_data) = runs.runs.get(run) else {
            return fallback;
        };
        // (At most `PATH_STEPS` and one keys; those the run has no `delete`
        // of are skipped by `Excluded::of`.)
        let passed: Vec<u32> = runs
            .prefixes
            .get(&reference)
            .map(|found| found.keys.iter().copied().collect())
            .unwrap_or_default();
        let write = run_data
            .writes
            .candidate(reads, below, &Excluded::default());
        let excluded = Excluded::of(run_data, &passed, &runs.key_names, length_name, ast);
        let delete = run_data.deletes.candidate(reads, below, &excluded);
        write
            .max(delete)
            .and_then(|position| usize::try_from(position).ok())
            .and_then(|index| run_data.nodes.get(index))
            .copied()
            .unwrap_or(run_data.stop)
    }

    /// SUBMILLI INTERVENTION (O-136): whether the `delete` of `written` (an
    /// access) is of the path `reference` or of a prefix of it that
    /// `contains_matching_reference` reaches: its key (`deleted_key`) one of
    /// the path's (`path_prefix_keys`), which tell references apart as
    /// `is_matching_reference` does; Go: checker/flow.go:isMatchingReference
    fn deletes_a_prefix(&mut self, reference: Node, written: Node) -> bool {
        let key = self.deleted_key(written);
        self.path_prefix_keys(reference);
        self.path_runs
            .prefixes
            .get(&reference)
            .is_some_and(|found| found.keys.contains(&key))
    }

    /// SUBMILLI INTERVENTION (O-136): the keys (`DeletedKey`) of the path
    /// `reference` and of each prefix whose `delete` `path_write_ends`
    /// passes, as `is_matching_reference` reads a reference (parentheses,
    /// `!`, `satisfies` and a comma's left skipped; a `this` of a type
    /// query; a qualified name's steps) and as far as
    /// `contains_matching_reference` goes (its accesses as written), those
    /// the runs interned (`PrefixKeys`); found once per reference, the
    /// search going on from where it stopped when the runs intern more;
    /// Go: checker/flow.go:isMatchingReference
    fn path_prefix_keys(&mut self, reference: Node) {
        let interned = self.path_runs.key_names.len();
        let frontier = match self.path_runs.prefixes.get(&reference) {
            Some(found) if found.seen == interned => None,
            Some(found) => Some(found.frontier),
            None => Some(self.path_frontier(reference)),
        };
        if let Some(frontier) = frontier {
            let mut keys = self
                .path_runs
                .prefixes
                .remove(&reference)
                .map(|found| found.keys)
                .unwrap_or_default();
            let frontier = self.extend_prefix_keys(reference, frontier, &mut keys);
            self.path_runs.prefixes.insert(
                reference,
                PrefixKeys {
                    keys,
                    frontier,
                    seen: interned,
                },
            );
        }
    }

    /// The search's start for `reference` (`PrefixKeys`): its root and its
    /// lowest step, by one walk down the reference; none for a path of more
    /// than `PATH_STEPS` steps, which passes no `delete` of a prefix.
    fn path_frontier(&mut self, reference: Node) -> Frontier {
        let ast = self.ast;
        // (The steps, from the reference down; how many of the first are
        // accesses as written one below the other, from the reference:
        // the expression below each is one `contains_matching_reference`
        // compares.)
        let mut steps = 0usize;
        let mut lowest = Node::NIL;
        let mut written = 0usize;
        let mut as_written = true;
        let mut at = reference;
        let root = loop {
            match at.kind(ast) {
                SyntaxKind::NonNullExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::SatisfiesExpression => {
                    as_written = false;
                    at = at.expression(ast);
                }
                SyntaxKind::BinaryExpression
                    if at.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
                {
                    as_written = false;
                    at = at.right(ast);
                }
                SyntaxKind::MetaProperty => {
                    break Some(DeletedKey::Meta(
                        at.keyword_token(ast),
                        at.name(ast).text_name(ast),
                    ));
                }
                SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier => {
                    break Some(if is_this_in_type_query(ast, at) {
                        DeletedKey::This
                    } else {
                        DeletedKey::Symbol(self.get_resolved_symbol(at))
                    });
                }
                SyntaxKind::ThisKeyword => break Some(DeletedKey::This),
                SyntaxKind::SuperKeyword => break Some(DeletedKey::Super),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    if steps >= PATH_STEPS =>
                {
                    break None;
                }
                SyntaxKind::QualifiedName if steps >= PATH_STEPS => break None,
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    if as_written {
                        written = written.saturating_add(1);
                    }
                    steps = steps.saturating_add(1);
                    lowest = at;
                    at = at.expression(ast);
                }
                SyntaxKind::QualifiedName => {
                    as_written = false;
                    steps = steps.saturating_add(1);
                    lowest = at;
                    at = at.left(ast);
                }
                _ => break None,
            }
        };
        match root {
            Some(root) if steps > 0 => Frontier::Root(
                root,
                Step {
                    node: lowest,
                    from_top: steps.saturating_sub(1),
                    written,
                },
            ),
            _ => Frontier::Done,
        }
    }

    /// The keys of the steps from `frontier` up that the runs interned,
    /// into `keys`, and where the search stops.
    fn extend_prefix_keys(
        &mut self,
        reference: Node,
        mut frontier: Frontier,
        keys: &mut FxHashSet<u32>,
    ) -> Frontier {
        let ast = self.ast;
        loop {
            let (parent, step) = match frontier {
                Frontier::Done => return Frontier::Done,
                Frontier::Root(root, step) => match self.path_runs.keys.get(&root) {
                    Some(&id) => (id, step),
                    None => return frontier,
                },
                Frontier::Step(parent, step) => (parent, step),
            };
            let node = step.node;
            let step_key = if node.kind(ast) == SyntaxKind::QualifiedName {
                DeletedKey::Named(parent, node.right(ast).text_name(ast))
            } else {
                let (name, ok) = self.get_accessed_property_name(node);
                let argument = (node.kind(ast) == SyntaxKind::ElementAccessExpression)
                    .then(|| node.argument_expression(ast))
                    .filter(|&argument| argument.kind(ast) == SyntaxKind::Identifier);
                if ok {
                    DeletedKey::Named(parent, name)
                } else if let Some(argument) = argument {
                    // (`is_matching_reference` matches such a key only of a
                    // constant, or of a parameter or local never assigned.)
                    let symbol = self.get_resolved_symbol(argument);
                    if !(self.is_constant_variable(symbol)
                        || self.is_parameter_or_mutable_local_variable(symbol)
                            && !self.is_symbol_assigned(symbol))
                    {
                        return Frontier::Done;
                    }
                    DeletedKey::ByIdentifier(parent, symbol)
                } else {
                    return Frontier::Done;
                }
            };
            let Some(&id) = self.path_runs.keys.get(&step_key) else {
                return Frontier::Step(parent, step);
            };
            if step.from_top <= step.written {
                keys.insert(id);
            }
            if step.from_top == 0 {
                return Frontier::Done;
            }
            let Some(above) = step_above(ast, node, reference) else {
                return Frontier::Done;
            };
            frontier = Frontier::Step(
                id,
                Step {
                    node: above,
                    from_top: step.from_top.saturating_sub(1),
                    written: step.written,
                },
            );
        }
    }

    /// SUBMILLI INTERVENTION (O-136): the run of call nodes that holds the
    /// call node `at`, which runs no call, and its position, the run made
    /// (or extended at its first node, the only one a node outside it
    /// refers to) as far as the walk from `at` goes; Go:
    /// checker/flow.go:getTypeAtFlowNode
    fn path_run_of(&mut self, at: FlowNodeId) -> (usize, u32) {
        if let Some(&known) = self.path_runs.at.get(&at) {
            return known;
        }
        let ast = self.ast;
        // (The nodes from `at`, to the stop or the first node of a run.)
        let mut chain: Vec<FlowNodeId> = Vec::new();
        let mut node = at;
        let (stop, joined) = loop {
            let data = node.get_flow(ast);
            let Some(next) = call_node_antecedent(data) else {
                break (node, None);
            };
            if node != at {
                if data.flags.intersects(FlowFlags::SHARED) {
                    break (node, None);
                }
                if let Some(&(run, position)) = self.path_runs.at.get(&node) {
                    let first = self
                        .path_runs
                        .runs
                        .get(run)
                        .and_then(|run| run.nodes.len().checked_sub(1));
                    if usize::try_from(position).ok() == first {
                        break (node, Some(run));
                    }
                    break (node, None);
                }
            }
            let write = data.flags.intersects(FlowFlags::SUBMILLI_WRITE);
            if node != at && !write && self.range_runs(data.node) {
                break (node, None);
            }
            chain.push(node);
            node = next;
        };
        let run = match joined {
            Some(run) => run,
            None => {
                self.path_runs.runs.push(PathRun {
                    stop,
                    ..PathRun::default()
                });
                self.path_runs.runs.len().saturating_sub(1)
            }
        };
        let length_name = ast.names.intern("length");
        for &node in chain.iter().rev() {
            let data = node.get_flow(ast);
            let target = data.node;
            let written = data
                .flags
                .intersects(FlowFlags::SUBMILLI_WRITE)
                .then(|| written_access(ast, target))
                .flatten();
            let write = written.map(|written| {
                let (name, ok) = self.get_accessed_property_name(written);
                let deleted = (target.parent(ast).kind(ast) == SyntaxKind::DeleteExpression)
                    .then(|| self.deleted_key(written));
                (ok.then_some(name), deleted)
            });
            let Some(run_data) = self.path_runs.runs.get_mut(run) else {
                break;
            };
            let position = u32::try_from(run_data.nodes.len()).unwrap_or(u32::MAX);
            run_data.nodes.push(node);
            self.path_runs.at.insert(node, (run, position));
            match write {
                None => {}
                Some((name, None)) => run_data.writes.add(position, name, length_name, ast),
                Some((name, Some(key))) => {
                    run_data.deletes.add(position, name, length_name, ast);
                    run_data.by_key.entry(key).or_default().push(position);
                }
            }
        }
        self.path_runs.at.get(&at).copied().unwrap_or((run, 0))
    }

    /// SUBMILLI INTERVENTION (O-136): the key of the reference `written`
    /// (a `delete`'s operand, a property or element access), interned
    /// (`DeletedKey`): its steps from the root up, each by the name
    /// `getAccessedPropertyName` gives it, or by the identifier that is its
    /// key, as `is_matching_reference` compares them; Go:
    /// checker/flow.go:isMatchingReference
    fn deleted_key(&mut self, written: Node) -> u32 {
        if let Some(&key) = self.path_runs.written_keys.get(&written) {
            return key;
        }
        let ast = self.ast;
        // (The access steps, from `written` down; an explicit list: a
        // source nests as deep as the parser allows.)
        let mut steps: Vec<Node> = Vec::new();
        let mut at = written;
        let root = loop {
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                    at = at.expression(ast);
                }
                SyntaxKind::BinaryExpression if is_assignment_expression(ast, at, false) => {
                    at = at.left(ast);
                }
                SyntaxKind::BinaryExpression
                    if at.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
                {
                    at = at.right(ast);
                }
                SyntaxKind::Identifier => break DeletedKey::Symbol(self.get_resolved_symbol(at)),
                SyntaxKind::ThisKeyword => break DeletedKey::This,
                SyntaxKind::SuperKeyword => break DeletedKey::Super,
                SyntaxKind::MetaProperty => {
                    break DeletedKey::Meta(at.keyword_token(ast), at.name(ast).text_name(ast));
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    steps.push(at);
                    at = at.expression(ast);
                }
                _ => break DeletedKey::Other(at),
            }
        };
        let mut key = self.intern_deleted_key(root, None);
        for &step in steps.iter().rev() {
            let (name, ok) = self.get_accessed_property_name(step);
            let argument = (step.kind(ast) == SyntaxKind::ElementAccessExpression)
                .then(|| step.argument_expression(ast))
                .filter(|&argument| argument.kind(ast) == SyntaxKind::Identifier);
            key = if ok {
                self.intern_deleted_key(DeletedKey::Named(key, name), Some(name))
            } else if let Some(argument) = argument {
                let symbol = self.get_resolved_symbol(argument);
                self.intern_deleted_key(DeletedKey::ByIdentifier(key, symbol), None)
            } else {
                self.intern_deleted_key(DeletedKey::Other(step), None)
            };
        }
        self.path_runs.written_keys.insert(written, key);
        key
    }

    /// The id of `key` (`PathRuns::keys`), which deletes `name`.
    fn intern_deleted_key(&mut self, key: DeletedKey, name: Option<Name>) -> u32 {
        let runs = &mut self.path_runs;
        if let Some(&id) = runs.keys.get(&key) {
            return id;
        }
        let id = u32::try_from(runs.key_names.len()).unwrap_or(u32::MAX);
        runs.key_names.push(name);
        runs.keys.insert(key, id);
        id
    }
}

/// Whether `name` is an array index (a canonical numeric string of an
/// integer below 2^32 - 1: `0`, `1`, `42`, not `01`, `-1`, `1.5`, `NaN`,
/// `Infinity` or `1e+21`), the properties a write of an array's `length`
/// may remove and whose write may change it (ECMAScript's array exotic
/// object).
fn array_index_name(ast: &Ast, name: Name) -> bool {
    let text = ast.names.text(&name);
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let canonical = text == "0" || !text.starts_with('0');
    digits
        && canonical
        && text
            .parse::<u64>()
            .is_ok_and(|index| index < u64::from(u32::MAX))
}

/// The step of the path `reference` above its step `step`
/// (`Checker::path_frontier`'s walk down, upward: through parentheses,
/// `!`, `satisfies` and a comma's right, to the access or qualified name
/// whose object it is); `None` past the reference, or where the tree's
/// parents do not lead there (a destructuring's synthetic access).
fn step_above(ast: &Ast, step: Node, reference: Node) -> Option<Node> {
    let mut at = step;
    loop {
        if at == reference {
            return None;
        }
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
                if parent.expression(ast) == at =>
            {
                at = parent;
            }
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                    && parent.right(ast) == at =>
            {
                at = parent;
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if parent.expression(ast) == at =>
            {
                return Some(parent);
            }
            SyntaxKind::QualifiedName if parent.left(ast) == at => return Some(parent),
            _ => return None,
        }
    }
}

/// Whether `node` itself is a call or a write of a property
/// (`Checker::range_runs`): a write's target is an access
/// (`written_access`) or a destructuring.
fn runs_or_writes(ast: &Ast, node: Node) -> bool {
    let is_write = |target: Node| {
        written_access(ast, target).is_some()
            || matches!(
                skip_outer_expressions(ast, target, OuterExpressionKinds::OEK_ALL).kind(ast),
                SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
            )
    };
    match node.kind(ast) {
        SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression
        | SyntaxKind::DeleteExpression => true,
        SyntaxKind::BinaryExpression => {
            is_assignment_operator(node.operator_token(ast).kind(ast)) && is_write(node.left(ast))
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            matches!(
                node.operator(ast),
                SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
            ) && is_write(node.operand(ast))
        }
        _ => false,
    }
}
