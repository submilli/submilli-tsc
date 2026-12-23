//! What a range of the source runs that may undo a property path's
//! narrowing (row `path-narrowing-across-calls`, O-136; I-838, D-991).
//!
//! Some code runs where the flow walk has no node of its own for what it
//! does: a `case`'s test, a computed name, a static field's initializer, a
//! block that may have thrown, an expression whose flow the binder takes
//! back or merges. The binder notes one call node of its range there
//! (`Binder::note_call`), and the walk of a path asks whether the range
//! runs a call, or a write of a property that the path may read: another
//! property's write ends nothing.
//!
//! The calls and the property writes of a source file are found by one
//! walk of it, each under its **runner**, the function whose run runs it
//! (a function-like node or a field that is not static; a computed name, a
//! class's heritage, a static block or field runs where the class does),
//! sorted by position: a range holds those of its runner between its ends,
//! found by binary search. A write's name is asked of the checker the
//! first time a range that holds it is asked, once. A write is one of an
//! access, or inside a namespace of a bare name, which may be a mutable
//! export's (`g = null` under `N.g`).
//!
//! A block that may have thrown runs writes of the path itself too, which
//! are nodes of the pin's own flow to its `catch` or `finally`: only those
//! the pin makes a node for (`has_a_node`) with no other `try` or class
//! between (`Write::block`), so any other ends the path as a foreign one.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use std::ops::Range;

use super::paths::{WrittenKey, array_index_name};
use super::stability::{is_deleted, is_written};
use crate::prelude::*;
use submilli_tsc_binder::binder::is_narrowable_reference;

/// The writes of the path itself, or of a prefix, that a question about a
/// range passes before it takes the range as one that ends the path: a
/// block that writes the path more often than any program does.
const OWN_WRITES: usize = 64;

/// The indexed source files (the module documentation).
#[derive(Default)]
pub(crate) struct PathRanges {
    files: FxHashSet<Node>,
    /// Of each runner that runs a call or a write itself, what it runs.
    runners: FxHashMap<Node, Runner>,
    /// The runner of each block and `catch` clause, which nest as deep as
    /// the source.
    blocks: FxHashMap<Node, Node>,
}

/// The calls and the property writes of a runner, in the source's order.
#[derive(Default)]
struct Runner {
    /// The start of each call.
    calls: Vec<i32>,
    writes: Vec<Write>,
    /// The writes whose names are not asked yet.
    unnamed: Unnamed,
    /// Those being asked, which may write any path until they are named
    /// (naming one may resolve an import, whose module's own question may
    /// walk here).
    naming: Vec<usize>,
    named: WrittenBy,
}

/// A written access, or a written name in a namespace.
#[derive(Clone, Copy)]
struct Write {
    start: i32,
    node: Node,
    /// The `try` block or `catch` clause to whose exceptions the pin's flow
    /// takes the write, nil where there is none.
    block: Node,
}

/// The writes whose names are known, by what they write.
#[derive(Default)]
struct WrittenBy {
    /// Every one that writes a property.
    all: Indices,
    names: FxHashMap<Name, Indices>,
    /// By an array index.
    indices: Indices,
    /// By a key of a `number` that names no one property.
    numbers: Indices,
    /// By a key that names no one property.
    any: Indices,
}

/// A set of indices that finds the first of a range, by binary search in
/// each of its sorted lists, whose lengths at least halve from one to the
/// next.
#[derive(Default)]
struct Indices {
    lists: Vec<Vec<usize>>,
}

impl Indices {
    fn insert(&mut self, index: usize) {
        let mut list = vec![index];
        while let Some(shorter) = self.lists.pop_if(|last| last.len() <= list.len()) {
            list.extend(shorter);
            // (Of two sorted lists: a merge.)
            list.sort();
        }
        self.lists.push(list);
    }

    fn first(&self, range: &Range<usize>) -> Option<usize> {
        self.lists
            .iter()
            .filter_map(|list| list.get(list.partition_point(|&index| index < range.start)))
            .min()
            .copied()
            .filter(|&index| index < range.end)
    }
}

/// The indices not taken yet of those below a length: of each, the next
/// one that may not be, itself where it is not.
#[derive(Default)]
struct Unnamed {
    next: Vec<usize>,
}

impl Unnamed {
    fn below(length: usize) -> Unnamed {
        Unnamed {
            next: (0..length).collect(),
        }
    }

    /// Takes the first index of `range` not taken yet.
    fn take_first(&mut self, range: &Range<usize>) -> Option<usize> {
        let mut at = range.start;
        // (Each step halves the way of the next question's.)
        while let Some(&next) = self.next.get(at)
            && next != at
        {
            let after = self.next.get(next).copied().unwrap_or(next);
            if let Some(slot) = self.next.get_mut(at) {
                *slot = after;
            }
            at = after;
        }
        if at >= range.end {
            return None;
        }
        *self.next.get_mut(at)? = at.saturating_add(1);
        Some(at)
    }
}

/// Whether what `node`'s children run runs where the class or the object
/// literal around them is evaluated, not when `node` is called: false for
/// a function and a field that is not static.
fn is_runner(ast: &Ast, node: Node) -> bool {
    let kind = node.kind(ast);
    is_function_like_kind(kind)
        || kind == SyntaxKind::PropertyDeclaration && !has_static_modifier(ast, node)
}

/// The runner that runs `node` (a source file, where no function does).
fn runner_of(ast: &Ast, node: Node, blocks: &FxHashMap<Node, Node>) -> Node {
    let mut child = node;
    let mut at = node.parent(ast);
    while at.is_some() {
        if is_runner(ast, at) && at.name(ast) != child {
            return at;
        }
        if let Some(&runner) = blocks.get(&at) {
            return runner;
        }
        child = at;
        at = at.parent(ast);
    }
    child
}

/// Whether the pin makes a flow node for the write of the access `written`
/// (`bindAssignmentTargetFlow`, `bindDeleteExpressionFlow`): its target is
/// a narrowable reference as written, through no assertion.
fn has_a_node(ast: &Ast, written: Node) -> bool {
    let mut target = written;
    let mut parent = written.parent(ast);
    while matches!(
        parent.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        target = parent;
        parent = parent.parent(ast);
    }
    match parent.kind(ast) {
        SyntaxKind::AsExpression
        | SyntaxKind::SatisfiesExpression
        | SyntaxKind::TypeAssertionExpression => false,
        SyntaxKind::DeleteExpression
            if target.kind(ast) != SyntaxKind::PropertyAccessExpression =>
        {
            false
        }
        _ => is_narrowable_reference(ast, target),
    }
}

/// Where the walk of a source file is (`Checker::index_ranges`).
#[derive(Clone, Copy)]
struct Place {
    node: Node,
    runner: Node,
    /// `Write::block` of a write there.
    block: Node,
    in_namespace: bool,
}

impl Place {
    /// The place of the child `child` of the node here.
    fn of_child(self, ast: &Ast, child: Node) -> Place {
        let node = self.node;
        let kind = node.kind(ast);
        let runner = if is_runner(ast, node) && child != node.name(ast) {
            node
        } else {
            self.runner
        };
        let block = match kind {
            SyntaxKind::TryStatement if child == node.finally_block(ast) => Node::NIL,
            SyntaxKind::TryStatement => child,
            _ if is_class_like(ast, node) || is_function_like_kind(kind) => Node::NIL,
            _ => self.block,
        };
        Place {
            node: child,
            runner,
            block,
            in_namespace: self.in_namespace || kind == SyntaxKind::ModuleBlock,
        }
    }
}

impl Checker<'_> {
    /// SUBMILLI INTERVENTION (O-136): the end of the narrowing of the path
    /// `reference` (which reads `reads`) at a call node of the binder whose
    /// node is `node`: a call, a `new` or a tagged template; or a range
    /// (the module documentation) that runs a call, or the first of its
    /// writes that may write the path (`WrittenBy::first`), `None` where it
    /// has neither. The writes of the path itself and of its prefixes that
    /// the pin's flow takes to the exceptions of the block or the `catch`
    /// clause `node` (`Write::block`) are nodes the walk matches on the way
    /// from each, so they do not end it here; Go:
    /// checker/flow.go:getTypeAtFlowNode
    pub(super) fn range_end(
        &mut self,
        reference: Node,
        reads: &PathReads,
        node: Node,
    ) -> Option<PathEnd> {
        let ast = self.ast;
        let kind = node.kind(ast);
        let call = Some(PathEnd {
            at: node,
            write: false,
        });
        if matches!(
            kind,
            SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression
        ) {
            return call;
        }
        let (runner, calls, writes) = self.range_of(node);
        if !calls.is_empty() {
            return call;
        }
        if writes.is_empty() {
            return None;
        }
        self.name_writes(runner, &writes);
        let mut next = writes.start;
        for _ in 0..OWN_WRITES {
            let (index, written) = {
                let known = self.path_ranges.runners.get(&runner)?;
                let range = next..writes.end;
                let naming = known.naming.iter().copied();
                let index = naming
                    .filter(|index| range.contains(index))
                    .chain(known.named.first(reads, range.clone()))
                    .min()?;
                (index, *known.writes.get(index)?)
            };
            if written.block != node || !self.is_path_or_prefix(reference, written.node) {
                return Some(PathEnd {
                    at: written.node,
                    write: true,
                });
            }
            next = index.saturating_add(1);
        }
        call
    }

    /// Whether the range `node` runs a call or a write of a property.
    pub(super) fn range_holds_any(&mut self, node: Node) -> bool {
        matches!(
            node.kind(self.ast),
            SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression
        ) || {
            let (_, calls, writes) = self.range_of(node);
            !calls.is_empty() || !writes.is_empty()
        }
    }

    /// The runner of the range `node`, and the indices of the calls and of
    /// the writes of it that the range holds.
    fn range_of(&mut self, node: Node) -> (Node, Range<usize>, Range<usize>) {
        let ast = self.ast;
        self.index_ranges(get_source_file_of_node(ast, node));
        let ranges = &self.path_ranges;
        let runner = match ranges.blocks.get(&node) {
            Some(&runner) => runner,
            None => runner_of(ast, node, &ranges.blocks),
        };
        let Some(known) = ranges.runners.get(&runner) else {
            return (runner, 0..0, 0..0);
        };
        let (start, end) = (node.pos(ast), node.end(ast));
        let calls = known.calls.partition_point(|&at| at < start)
            ..known.calls.partition_point(|&at| at < end);
        let writes = known.writes.partition_point(|write| write.start < start)
            ..known.writes.partition_point(|write| write.start < end);
        (runner, calls, writes)
    }

    /// Finds the calls and the writes of the source file `file`, once.
    fn index_ranges(&mut self, file: Node) {
        if !self.path_ranges.files.insert(file) {
            return;
        }
        let ast = self.ast;
        let mut runners: FxHashMap<Node, Runner> = FxHashMap::default();
        // (An explicit stack: a source nests as deep as the parser allows.)
        let mut stack = vec![Place {
            node: file,
            runner: file,
            block: Node::NIL,
            in_namespace: false,
        }];
        while let Some(place) = stack.pop() {
            let Place { node, runner, .. } = place;
            node.for_each_child(ast, |child| {
                stack.push(place.of_child(ast, child));
                false
            });
            match node.kind(ast) {
                SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression => {
                    runners.entry(runner).or_default().calls.push(node.pos(ast));
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    if is_deleted(ast, node) || is_written(ast, node) =>
                {
                    let block = if place.block.is_some() && has_a_node(ast, node) {
                        place.block
                    } else {
                        Node::NIL
                    };
                    runners.entry(runner).or_default().writes.push(Write {
                        start: node.pos(ast),
                        node,
                        block,
                    });
                }
                SyntaxKind::Identifier if place.in_namespace && is_written(ast, node) => {
                    runners.entry(runner).or_default().writes.push(Write {
                        start: node.pos(ast),
                        node,
                        block: Node::NIL,
                    });
                }
                SyntaxKind::Block | SyntaxKind::CatchClause => {
                    self.path_ranges.blocks.insert(node, runner);
                }
                _ => {}
            }
        }
        for (runner, mut found) in runners {
            found.calls.sort_unstable();
            found.writes.sort_by_key(|write| write.start);
            found.unnamed = Unnamed::below(found.writes.len());
            self.path_ranges.runners.insert(runner, found);
        }
    }

    /// Asks the names of the writes `writes` of `runner` not asked before.
    fn name_writes(&mut self, runner: Node, writes: &Range<usize>) {
        let ast = self.ast;
        loop {
            let Some(known) = self.path_ranges.runners.get_mut(&runner) else {
                return;
            };
            let Some(index) = known.unnamed.take_first(writes) else {
                return;
            };
            let Some(written) = known.writes.get(index).map(|write| write.node) else {
                return;
            };
            known.naming.push(index);
            let key = if written.kind(ast) != SyntaxKind::Identifier {
                Some(self.written_key(written))
            } else if self.is_a_namespaces_export(written) {
                Some(WrittenKey::Named(written.text_name(ast)))
            } else {
                None
            };
            if let Some(known) = self.path_ranges.runners.get_mut(&runner) {
                known.naming.pop();
                if let Some(key) = key {
                    known.named.add(ast, index, key);
                }
            }
        }
    }
}

impl WrittenBy {
    /// The first of the writes `range` that may write a path that reads
    /// `reads`: `write_may_write`'s criterion.
    fn first(&self, reads: &PathReads, range: Range<usize>) -> Option<usize> {
        if range.is_empty() {
            return None;
        }
        if reads.any_key {
            return self.all.first(&range);
        }
        let length = reads.element.then_some(&reads.length_name);
        let named = reads
            .names
            .iter()
            .chain(length)
            .filter_map(|name| self.names.get(name));
        let indices = reads.length.then_some(&self.indices);
        let numbers = (reads.length || reads.numeric).then_some(&self.numbers);
        named
            .chain(indices)
            .chain(numbers)
            .chain([&self.any])
            .filter_map(|writes| writes.first(&range))
            .min()
    }

    /// Adds the write at `index` by the key `key`.
    fn add(&mut self, ast: &Ast, index: usize, key: WrittenKey) {
        self.all.insert(index);
        match key {
            WrittenKey::Any => {
                self.any.insert(index);
            }
            WrittenKey::Number => {
                self.numbers.insert(index);
            }
            WrittenKey::Named(name) => {
                if array_index_name(ast, name) {
                    self.indices.insert(index);
                }
                self.names.entry(name).or_default().insert(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Indices, Unnamed};

    #[test]
    fn indices_find_the_first_of_a_range_in_any_order_of_insertion() {
        let mut set = Indices::default();
        assert_eq!(set.first(&(0..9)), None);
        for index in [7, 3, 40, 12, 5, 39, 1] {
            set.insert(index);
        }
        assert!(set.lists.len() <= 3);
        assert_eq!(set.first(&(0..50)), Some(1));
        assert_eq!(set.first(&(3..4)), Some(3));
        assert_eq!(set.first(&(8..12)), None);
        assert_eq!(set.first(&(8..13)), Some(12));
        assert_eq!(set.first(&(41..50)), None);
    }

    #[test]
    fn unnamed_gives_each_index_of_a_range_once() {
        let mut unnamed = Unnamed::below(6);
        assert_eq!(unnamed.take_first(&(2..4)), Some(2));
        assert_eq!(unnamed.take_first(&(2..4)), Some(3));
        assert_eq!(unnamed.take_first(&(2..4)), None);
        assert_eq!(unnamed.take_first(&(0..6)), Some(0));
        assert_eq!(unnamed.take_first(&(0..6)), Some(1));
        assert_eq!(unnamed.take_first(&(0..6)), Some(4));
        assert_eq!(unnamed.take_first(&(0..6)), Some(5));
        assert_eq!(unnamed.take_first(&(0..9)), None);
        assert_eq!(Unnamed::below(0).take_first(&(0..1)), None);
    }
}
