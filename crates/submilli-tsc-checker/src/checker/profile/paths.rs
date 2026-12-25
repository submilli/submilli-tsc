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
//!   call or a write that may write the path (`Checker::range_end`);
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
//!   such a key (`o[k]`), which any write of a property may name; but a key
//!   that is a `number` by its written type (`a[i]`) writes a numeric name
//!   alone (`WrittenKey::Number`, I-840, D-991), and a constant that the
//!   flow walk alone types (`const k = kk` where `kk` was narrowed), of the
//!   write or of the path, names the pin's property at the pin's own
//!   assignment node, where its type read no union so far of a loop whose
//!   analysis is unfinished (`Checker::named_write_ends`, I-866, I-879,
//!   D-1001, D-1008);
//! - **a write of a namespace's mutable export by its bare name** (`g =
//!   null` under `N.g`; `(g as T) = null` too, whose node is the binder's).
//!
//! A `delete` of the path or of any prefix of it that the pin's binder makes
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
use submilli_tsc_binder::binder::{past_wrappers, written_access};

use super::call_node_antecedent;
use super::stability::is_namespace_export;
use super::written_types::{
    TYPE_BUDGET, WrittenNames, is_unique_symbol_type_node, literal_name, past_const_assertions,
};
use crate::evaluator::any_to_string;
use crate::prelude::*;

/// The steps of a path that its walk reads one by one (`hook_path_reads`,
/// `path_frontier`): past them the path reads as one by a key that names no
/// one property, which any write of a property may write, and passes no
/// `delete` of a prefix, so a walk's work on its path is bounded whatever
/// the path's length (an over-refusal of paths no program writes, D-968).
const PATH_STEPS: usize = 32;

/// The constants a key's name is read through (`const b = a`,
/// `Checker::constant_name`), at most.
const CONSTANT_STEPS: usize = 32;

/// The properties that the steps of a walk's property path read.
#[derive(Debug, Default)]
pub struct PathReads {
    /// The names of its steps (`Checker::sure_name`).
    pub(super) names: FxHashSet<Name>,
    /// Whether a step reads a key that names no one property (`o[k]`,
    /// a binding): any write of a property may be of it.
    pub(super) any_key: bool,
    /// The accesses of the steps by such a key, all of them unless the path
    /// is longer than [`PATH_STEPS`] (none is then): what a flow walk may
    /// name at an assignment node of the pin's
    /// (`Checker::path_write_ends`).
    unnamed: Vec<Node>,
    /// Whether a step reads an element by an array index, which a write of
    /// `length` may remove.
    pub(super) element: bool,
    /// Whether a step reads `length`, which a write of an element may
    /// change.
    pub(super) length: bool,
    /// Whether a step reads a numeric name (`isNumericLiteralName`: `0`,
    /// `-1`, `1.5`, `NaN`), the names a key of a `number` may write.
    pub(super) numeric: bool,
    /// The name `length`.
    pub(super) length_name: Name,
}

impl PathReads {
    /// Notes that a step reads the property `name`.
    fn note(&mut self, ast: &Ast, name: Name) {
        self.length |= name == self.length_name;
        self.element |= array_index_name(ast, name);
        self.numeric |= is_numeric_literal_name(ast.names.text(&name));
        self.names.insert(name);
    }
}

/// What a write of a property writes, by its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WrittenKey {
    Named(Name),
    /// A key of a `number` that no declaration names: a numeric name.
    Number,
    /// A key that names no one property.
    Any,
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
    /// (`Checker::deleted_key`), and of each key what it deletes.
    keys: FxHashMap<DeletedKey, u32>,
    key_names: Vec<WrittenKey>,
    /// The key of each `delete`'s target (`Checker::deleted_key`).
    written_keys: FxHashMap<Node, u32>,
    /// Whether each key asked is a `number` by its written type
    /// (`Checker::is_written_number`), which every walk past a write asks.
    number_keys: FxHashMap<Node, bool>,
    /// The name of the constant each key asked names
    /// (`Checker::constant_name`).
    constant_names: FxHashMap<Node, Option<Name>>,
    /// The name the pin gives a key that no declaration names, if any
    /// (`Checker::flow_name`), of a type that read no unfinished analysis.
    flow_names: FxHashMap<Node, Option<Name>>,
    /// Of a path's reference, the keys of the path and of its prefixes,
    /// whose `delete` it passes (`Checker::path_prefix_keys`).
    prefixes: FxHashMap<Node, PrefixKeys>,
}

/// The keys of a path's reference and of its prefixes, a `delete` of which
/// it passes (`Checker::path_write_ends`), as far as the runs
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

/// A step of a path's reference: its node, and its place from the
/// reference (0: the reference's own step).
#[derive(Clone, Copy)]
struct Step {
    node: Node,
    from_top: usize,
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
    /// By a key of a `number` that names no one property.
    by_number: Vec<u32>,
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
    /// Add the write at `position` by the key `key`.
    fn add(&mut self, position: u32, key: WrittenKey, length_name: Name, ast: &Ast) {
        self.all.push(position);
        match key {
            WrittenKey::Any => self.unnamed.push(position),
            WrittenKey::Number => self.by_number.push(position),
            WrittenKey::Named(name) => {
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
        if reads.length || reads.numeric {
            take(last_below_outside(
                &self.by_number,
                below,
                &excluded.by_number,
            ));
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
    by_number: Vec<&'r [u32]>,
    all: Vec<&'r [u32]>,
    length: Vec<&'r [u32]>,
    numeric: Vec<&'r [u32]>,
}

impl<'r> Excluded<'r> {
    /// The positions in `run` of the `delete`s of `keys` (with what each
    /// deletes, `key_names`).
    fn of(
        run: &'r PathRun,
        keys: &[u32],
        key_names: &[WrittenKey],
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
                .unwrap_or(WrittenKey::Any)
            {
                WrittenKey::Any => excluded.unnamed.push(positions),
                WrittenKey::Number => excluded.by_number.push(positions),
                WrittenKey::Named(name) => {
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
                reads.unnamed = Vec::new();
                break;
            }
            let name = match at.kind(ast) {
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    let name = self.sure_name(at);
                    if name.is_none() {
                        reads.unnamed.push(at);
                    }
                    at = at.expression(ast);
                    name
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
                Some(name) => reads.note(ast, name),
            }
        }
        (steps > 0).then(|| Rc::new(reads))
    }

    /// SUBMILLI INTERVENTION (O-136): whether a write of `target` that the
    /// walk of the path `reference` (which reads `reads`) does not match
    /// ends its narrowing: a write of a property (through assertions and
    /// parentheses) that the path reads (`write_may_write`); not a `delete`
    /// of the path or of a prefix (row `delete-element-narrowing`,
    /// `Proposed`); Go: checker/flow.go:getTypeAtFlowAssignment
    /// `assigned`: at an assignment node of the pin's, where its walk asks
    /// the name of the written property too (`isMatchingReference`), as it
    /// does not at a write node of the binder's.
    fn path_write_ends(
        &mut self,
        reference: Node,
        reads: &PathReads,
        target: Node,
        assigned: bool,
    ) -> bool {
        let ast = self.ast;
        let Some(written) = written_access(ast, target) else {
            return self
                .written_export(target)
                .is_some_and(|name| write_may_write(ast, reads, WrittenKey::Named(name)));
        };
        if target.parent(ast).kind(ast) == SyntaxKind::DeleteExpression
            && self.is_path_or_prefix(reference, written)
        {
            return false;
        }
        let key = self.written_key(written);
        if !write_may_write(ast, reads, key) {
            return false;
        }
        !assigned || self.named_write_ends(reference, reads, written, key)
    }

    /// SUBMILLI INTERVENTION (O-136): whether the write of the access
    /// `written` at an assignment node of the pin's, by `key` as a
    /// declaration names it, ends the narrowing of the path `reference`
    /// (which reads `reads`) once the keys that no declaration names, its
    /// own and the path's, have the names the pin's walk gives them
    /// (`Self::flow_name`). They are asked here alone, where the pin's walk
    /// has asked them itself: the type of a key asked elsewhere may be the
    /// very one that is being resolved (`const k = g()` whose `g` returns
    /// `o[k]`), which TypeScript accepts; Go:
    /// checker/flow.go:isMatchingReference
    fn named_write_ends(
        &mut self,
        reference: Node,
        reads: &PathReads,
        written: Node,
        key: WrittenKey,
    ) -> bool {
        let ast = self.ast;
        // (The pin asks the name of the written property only of a path
        // whose own last one it has a name for.)
        if !self.names_its_step(reference) {
            return true;
        }
        let mut steps = PathReads {
            length_name: reads.length_name,
            ..PathReads::default()
        };
        if reads.any_key {
            if reads.unnamed.is_empty() {
                return true;
            }
            for &step in &reads.unnamed {
                let Some(name) = self.flow_name(step) else {
                    return true;
                };
                steps.note(ast, name);
            }
        }
        let key = match key {
            WrittenKey::Named(_) => key,
            _ => self.flow_name(written).map_or(key, WrittenKey::Named),
        };
        names_may_write(ast, reads, key) || names_may_write(ast, &steps, key)
    }

    /// SUBMILLI INTERVENTION (O-136): whether the last property of the path
    /// `reference` has a name, a declaration's or the pin's
    /// (`Self::flow_name`), by which alone the pin asks for the name of a
    /// written one to match them; Go:
    /// checker/flow.go:isMatchingReference
    fn names_its_step(&mut self, reference: Node) -> bool {
        let ast = self.ast;
        let mut at = reference;
        while matches!(
            at.kind(ast),
            SyntaxKind::NonNullExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::SatisfiesExpression
        ) {
            at = at.expression(ast);
        }
        at.kind(ast) != SyntaxKind::ElementAccessExpression
            || self.sure_name(at).is_some()
            || self.flow_name(at).is_some()
    }

    /// SUBMILLI INTERVENTION (O-136): the name the pin gives the property
    /// that the access `access` names by a constant whose value no
    /// declaration states (`Self::sure_name`): by the type of its
    /// initializer, which a flow walk may narrow (`const k = kk` after `kk
    /// === "w"`, I-866). Where the type read the union so far of a loop
    /// whose analysis is unfinished, which may leave out a name, there is
    /// none (`Self::unfinished_dependency`, I-879). Asked only by
    /// `Self::named_write_ends`, where the pin's walk asks; not of a member
    /// of an enum, which the pin names by its own name, not by its value;
    /// Go: checker/flow.go:getAccessedPropertyName
    fn flow_name(&mut self, access: Node) -> Option<Name> {
        let ast = self.ast;
        if access.kind(ast) != SyntaxKind::ElementAccessExpression {
            return None;
        }
        let key = access.argument_expression(ast);
        if !is_entity_name_expression(ast, key) {
            return None;
        }
        if let Some(&known) = self.path_runs.flow_names.get(&key) {
            return known;
        }
        let symbol = self.resolve_entity_name(key, SymbolFlags::VALUE, true, false, Node::NIL);
        let name = if symbol.is_nil() || self.sym(symbol).flags.intersects(SymbolFlags::ENUM_MEMBER)
        {
            None
        } else {
            let before = self.start_flow_question();
            let (name, ok) = self.get_accessed_property_name(access);
            let unfinished = self.unfinished_dependency().is_some();
            self.end_flow_question(before);
            if unfinished {
                return None;
            }
            ok.then_some(name)
        };
        self.path_runs.flow_names.insert(key, name);
        name
    }

    /// SUBMILLI INTERVENTION (O-136): the property of a namespace's object
    /// that the write of the name `target` writes: inside a namespace, its
    /// mutable export is written by its bare name (`g = null` under
    /// `N.g`), through parentheses, `!` and assertions too; `None` for any
    /// other target; Go: checker/flow.go:getTypeAtFlowAssignment
    fn written_export(&mut self, target: Node) -> Option<Name> {
        let ast = self.ast;
        let name = past_wrappers(ast, target);
        (name.kind(ast) == SyntaxKind::Identifier && self.is_a_namespaces_export(name))
            .then(|| name.text_name(ast))
    }

    /// Whether the identifier `name` names a variable that a namespace
    /// exports.
    pub(super) fn is_a_namespaces_export(&mut self, name: Node) -> bool {
        let ast = self.ast;
        let symbol = self.get_resolved_symbol(name);
        let symbol = self.get_export_symbol_of_value_symbol_if_exported(symbol);
        let declaration = self.sym(symbol).value_declaration;
        declaration.is_some() && is_namespace_export(ast, declaration)
    }

    /// SUBMILLI INTERVENTION (O-136): what the write of the access
    /// `written` writes: the property its key surely names
    /// (`Self::sure_name`), else a numeric name where its key is a
    /// `number` by its written type (`Checker::is_written_number`), or by
    /// the type a context gave the parameter it is, which the checker has
    /// resolved before it checks the parameter's function; Go:
    /// checker/flow.go:getAccessedPropertyName
    pub(super) fn written_key(&mut self, written: Node) -> WrittenKey {
        let ast = self.ast;
        if let Some(name) = self.sure_name(written) {
            return WrittenKey::Named(name);
        }
        let key = written.argument_expression(ast);
        let number = match self.path_runs.number_keys.get(&key) {
            Some(&number) => number,
            None => {
                let mut budget = TYPE_BUDGET;
                let number = self.ask_written(|checker, names| {
                    checker.is_written_number(key, names, &mut budget)
                });
                self.path_runs.number_keys.insert(key, number);
                number
            }
        };
        if number || self.is_contextual_number(key) {
            WrittenKey::Number
        } else {
            WrittenKey::Any
        }
    }

    /// The answer of `question`, one of the written types, with the
    /// checker's lookup of written names.
    pub(super) fn ask_written<T>(
        &mut self,
        question: impl FnOnce(&mut Self, &mut WrittenNames<'_>) -> T,
    ) -> T {
        let mut names = match self.written_names.take() {
            Some(names) => names,
            None => Box::new(self.written_names()),
        };
        let answer = question(self, &mut names);
        self.written_names = Some(names);
        answer
    }

    /// SUBMILLI INTERVENTION (O-136): the property the access `access`
    /// names: a literal's key as the pin's (`getAccessedPropertyName`), and
    /// a constant's by its value as a declaration states it
    /// (`Self::constant_name`). The pin names a constant by the type of its
    /// initializer, which a flow walk may narrow (`const k = o.v`): such a
    /// name holds only where the walk ends well (asked by a walk within a
    /// loop's analysis it may be of the union so far, and the question may
    /// be one of the very walk that asks), so a key of one names no one
    /// property here; and a member of an enum with no initializer by the
    /// member's own name, not its number; Go:
    /// checker/flow.go:getAccessedPropertyName
    fn sure_name(&mut self, access: Node) -> Option<Name> {
        let ast = self.ast;
        if access.kind(ast) == SyntaxKind::ElementAccessExpression {
            let key = access.argument_expression(ast);
            if is_entity_name_expression(ast, key) {
                if let Some(&known) = self.path_runs.constant_names.get(&key) {
                    return known;
                }
                let name = self.constant_name(key);
                self.path_runs.constant_names.insert(key, name);
                return name;
            }
        }
        // (Of another key a literal alone has one.)
        let (name, ok) = self.get_accessed_property_name(access);
        ok.then_some(name)
    }

    /// The name of the value of the constant the entity name `key` names:
    /// an enum's member's value, the literal a `const` is initialized by, or
    /// the one its written type states (`Checker::written_name`), through
    /// at most [`CONSTANT_STEPS`] other constants.
    fn constant_name(&mut self, key: Node) -> Option<Name> {
        let ast = self.ast;
        let mut usage = key;
        for _ in 0..CONSTANT_STEPS {
            let symbol =
                self.resolve_entity_name(usage, SymbolFlags::VALUE, true, false, Node::NIL);
            let declaration = if symbol.is_nil() {
                Node::NIL
            } else {
                self.sym(symbol).value_declaration
            };
            if declaration.is_some() && declaration.kind(ast) == SyntaxKind::EnumMember {
                let value = self.get_enum_member_value(declaration).value?;
                return Some(ast.names.intern(&any_to_string(&value)));
            }
            // (A symbol of its own has a name of the checker's, which its
            // annotation alone gives it.)
            if declaration.is_some()
                && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                && is_unique_symbol_type_node(ast, declaration.type_(ast))
            {
                let (name, ok) = self.try_get_name_from_entity_name_expression(usage);
                return ok.then(|| ast.names.intern(name.as_ref()));
            }
            // (`const b = a`, whose `a` another module may declare.)
            let initializer = if declaration.is_some()
                && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                && declaration.type_(ast).is_nil()
                && self.is_constant_variable(symbol)
                && self.is_block_scoped_name_declared_before_use(declaration, usage)
            {
                declaration.initializer(ast)
            } else {
                Node::NIL
            };
            if initializer.is_nil() {
                return self.ask_written(|checker, names| checker.written_name(usage, names));
            }
            let target = past_const_assertions(ast, initializer);
            if let Some(name) = literal_name(ast, target) {
                return Some(name);
            }
            if !is_entity_name_expression(ast, target) {
                return self.ask_written(|checker, names| checker.written_name(target, names));
            }
            usage = target;
        }
        None
    }

    /// Whether `key` names a parameter with no annotation whose type,
    /// resolved before (a context's), is a `number`.
    fn is_contextual_number(&mut self, key: Node) -> bool {
        let ast = self.ast;
        let key = skip_parentheses(ast, key);
        if key.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.get_resolved_symbol(key);
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::Parameter {
            return false;
        }
        self.value_symbol_links
            .try_get_without_id(symbol)
            .map(|links| links.resolved_type)
            .is_some_and(|t| t.is_some() && self.ty(t).flags.intersects(TypeFlags::NUMBER_LIKE))
    }

    /// SUBMILLI INTERVENTION (O-136): where the flow node `data`, which
    /// the walk of the path `reference` (which reads `reads`) does not
    /// match (no assignment of the path or of a prefix), ends its
    /// narrowing, if it does: a call node of the binder whose node runs a
    /// call or a write that may write the path (`range_end`), or a write
    /// node (`SUBMILLI_WRITE`) or an assignment that may write the path
    /// (`path_write_ends`). The flow walk's criterion, and the one of the
    /// layer's walks that step past the flow nodes as it does; Go:
    /// checker/flow.go:getTypeAtFlowNode
    pub fn path_narrowing_ends_at(
        &mut self,
        reference: Node,
        reads: &PathReads,
        data: &FlowNode,
    ) -> Option<PathEnd> {
        let (writes, assigned) = if call_node_antecedent(data).is_some() {
            if !data.flags.intersects(FlowFlags::SUBMILLI_WRITE) {
                return self.range_end(reference, reads, data.node);
            }
            (true, false)
        } else {
            (data.flags.intersects(FlowFlags::ASSIGNMENT), true)
        };
        let ends = writes && self.path_write_ends(reference, reads, data.node, assigned);
        ends.then_some(PathEnd {
            at: data.node,
            write: true,
        })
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

    /// SUBMILLI INTERVENTION (O-136): whether `written` (an access a
    /// `delete` or a write names) is the path `reference` or a prefix of
    /// it: its key (`deleted_key`) one of the path's (`path_prefix_keys`),
    /// which tell references apart as `is_matching_reference` does, each
    /// step through its parentheses and `!`; Go:
    /// checker/flow.go:isMatchingReference
    pub(super) fn is_path_or_prefix(&mut self, reference: Node, written: Node) -> bool {
        let key = self.deleted_key(written);
        self.path_prefix_keys(reference);
        self.path_runs
            .prefixes
            .get(&reference)
            .is_some_and(|found| found.keys.contains(&key))
    }

    /// SUBMILLI INTERVENTION (O-136): the keys (`DeletedKey`) of the path
    /// `reference` and of each prefix, whose `delete` `path_write_ends`
    /// passes, as `is_matching_reference` reads a reference (parentheses,
    /// `!`, `satisfies` and a comma's left skipped; a `this` of a type
    /// query; a qualified name's steps), those the runs interned (`PrefixKeys`); found once per reference, the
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
        // (The steps, from the reference down.)
        let mut steps = 0usize;
        let mut lowest = Node::NIL;
        let mut at = reference;
        let root = loop {
            match at.kind(ast) {
                SyntaxKind::NonNullExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::SatisfiesExpression => {
                    at = at.expression(ast);
                }
                SyntaxKind::BinaryExpression
                    if at.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
                {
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
                    steps = steps.saturating_add(1);
                    lowest = at;
                    at = at.expression(ast);
                }
                SyntaxKind::QualifiedName => {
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
                let name = self.sure_name(node);
                let argument = (node.kind(ast) == SyntaxKind::ElementAccessExpression)
                    .then(|| node.argument_expression(ast))
                    .filter(|&argument| argument.kind(ast) == SyntaxKind::Identifier);
                if let Some(name) = name {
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
            keys.insert(id);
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
            let write = data.flags.intersects(FlowFlags::SUBMILLI_WRITE);
            if node != at {
                // (A range that runs a call or a write is asked for each
                // path, `range_end`.)
                if data.flags.intersects(FlowFlags::SHARED)
                    || !write && self.range_holds_any(data.node)
                {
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
            chain.push(node);
            node = next;
        };
        // (The keys before the run: naming one may resolve an import, whose
        // module's own question may walk here.)
        let length_name = ast.names.intern("length");
        let indexed = self.path_runs.at.len();
        let mut writes = Vec::with_capacity(chain.len());
        for &node in chain.iter().rev() {
            let data = node.get_flow(ast);
            let target = data.node;
            let write = if !data.flags.intersects(FlowFlags::SUBMILLI_WRITE) {
                None
            } else if let Some(written) = written_access(ast, target) {
                let deleted = (target.parent(ast).kind(ast) == SyntaxKind::DeleteExpression)
                    .then(|| self.deleted_key(written));
                Some((self.written_key(written), deleted))
            } else {
                self.written_export(target)
                    .map(|name| (WrittenKey::Named(name), None))
            };
            writes.push((node, write));
        }
        // (Such a walk may have indexed a part of the chain, or more of the
        // run it joins: the whole chain is then a new run.)
        let joined = joined.filter(|_| self.path_runs.at.len() == indexed);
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
        for (node, write) in writes {
            let Some(run_data) = self.path_runs.runs.get_mut(run) else {
                break;
            };
            let position = u32::try_from(run_data.nodes.len()).unwrap_or(u32::MAX);
            run_data.nodes.push(node);
            self.path_runs.at.insert(node, (run, position));
            match write {
                None => {}
                Some((written, None)) => run_data.writes.add(position, written, length_name, ast),
                Some((written, Some(key))) => {
                    run_data.deletes.add(position, written, length_name, ast);
                    run_data.by_key.entry(key).or_default().push(position);
                }
            }
        }
        self.path_runs.at.get(&at).copied().unwrap_or((run, 0))
    }

    /// SUBMILLI INTERVENTION (O-136): the key of the reference `written`
    /// (a `delete`'s operand, a property or element access), interned
    /// (`DeletedKey`): its steps from the root up, each by the name
    /// `Self::sure_name` gives it, or by the identifier that is its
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
        let mut key = self.intern_deleted_key(root, WrittenKey::Any);
        for &step in steps.iter().rev() {
            let name = self.sure_name(step);
            let argument = (step.kind(ast) == SyntaxKind::ElementAccessExpression)
                .then(|| step.argument_expression(ast))
                .filter(|&argument| argument.kind(ast) == SyntaxKind::Identifier);
            key = if let Some(name) = name {
                self.intern_deleted_key(DeletedKey::Named(key, name), WrittenKey::Named(name))
            } else if let Some(argument) = argument {
                let symbol = self.get_resolved_symbol(argument);
                let written = self.written_key(step);
                self.intern_deleted_key(DeletedKey::ByIdentifier(key, symbol), written)
            } else {
                let written = self.written_key(step);
                self.intern_deleted_key(DeletedKey::Other(step), written)
            };
        }
        self.path_runs.written_keys.insert(written, key);
        key
    }

    /// The id of `key` (`PathRuns::keys`), which deletes `name`.
    fn intern_deleted_key(&mut self, key: DeletedKey, name: WrittenKey) -> u32 {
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
pub(super) fn array_index_name(ast: &Ast, name: Name) -> bool {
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

/// Whether a write by `key` may write a path that reads `reads`: a
/// property it reads, `length` where it reads an element, an element where
/// it reads `length`, or a key that names no one property (of a `number`:
/// a numeric name, or an element).
fn write_may_write(ast: &Ast, reads: &PathReads, key: WrittenKey) -> bool {
    reads.any_key || names_may_write(ast, reads, key)
}

/// [`write_may_write`], of the steps of `reads` that have a name.
fn names_may_write(ast: &Ast, reads: &PathReads, key: WrittenKey) -> bool {
    match key {
        WrittenKey::Any => true,
        WrittenKey::Number => reads.numeric || reads.length,
        WrittenKey::Named(name) => {
            reads.names.contains(&name)
                || reads.element && name == reads.length_name
                || reads.length && array_index_name(ast, name)
        }
    }
}
