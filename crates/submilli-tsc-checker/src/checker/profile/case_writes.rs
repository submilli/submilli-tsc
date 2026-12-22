//! Row `case-test-assignment` (the operator's O-187, D-920): a variable a
//! `case`'s test assigns has its declared type past the test's writes
//! (PRF-026, D-971).
//!
//! The binder binds a `case`'s test off the flow, from the switch's start,
//! and takes the flow back after it (`bindCaseOrDefaultClause`), so the
//! test's assignments narrow nothing anywhere: past the `switch`, in its
//! clauses and in its later tests a read keeps the narrowing of before
//! the `switch`, though a test that ran assigned the variable another
//! value. In `submilli` mode the binder keeps, by `switch`, a holder of
//! the writes of identifiers its tests make (`SUBMILLI_CASE_WRITES`,
//! `Binder::note_case_test_write`; in a test's own functions too, and the
//! holders of the `switch`es in its tests), and makes a reset node of it
//! where the tests may have run, covering the writes of those that may
//! have: at the start of each clause's statements (the tests up to its
//! own; every test for a `default` before a `case`), of the tests after
//! one that wrote (the tests before them), and past the `switch` (every
//! test). The walk of a reference that such a covered write matches (the pin's
//! `isMatchingReference`, or `containsMatchingReference` for a property of
//! it) has the declared type there, as the pin's walk has at the
//! assignment of a prefix; any other passes it.
//!
//! The holders of one tree (a `switch` and those in its tests) are indexed
//! once, by the tree's root: each holder's writes and those of the holders
//! under it are one span of the tree's order, as are its first entries,
//! and by resolved symbol the positions of its writes, sorted, so a reset
//! node asks one binary search.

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

use crate::prelude::*;

/// SUBMILLI INTERVENTION (O-187): a holder's place in its tree: the
/// tree's root holder and the span of positions of its writes and of
/// those of the holders under it; Go: checker/checker.go:Checker
#[derive(Clone, Copy, Debug)]
struct Place {
    root: FlowNodeId,
    start: usize,
    end: usize,
}

/// SUBMILLI INTERVENTION (O-187): the holders of the writes of `case`
/// tests whose trees the checker indexed: by holder, its place and the
/// position past each of its entries (a write, or a holder with those
/// under it); by root and resolved symbol, the positions of the tree's
/// writes of the symbol, in order, each with its target; empty in `pin`
/// mode; Go: checker/checker.go:Checker
#[derive(Debug, Default)]
pub(crate) struct CaseWrites {
    places: FxHashMap<FlowNodeId, Place>,
    entry_ends: FxHashMap<FlowNodeId, Vec<usize>>,
    writes: FxHashMap<(FlowNodeId, SymbolId), Vec<(usize, Node)>>,
}

impl Checker<'_> {
    /// SUBMILLI INTERVENTION (O-187): whether the reset node `data` of the
    /// binder (`SUBMILLI_CASE_WRITES` with `ASSIGNMENT`) gives `reference`
    /// its declared type: a write of the tests it covers (the first
    /// entries of the `switch`'s holder, with the `switch`es in those
    /// tests) matches it, or a prefix of it, as the pin matches an
    /// assignment (row `case-test-assignment`); never in `pin` mode, whose
    /// binder makes none; Go: checker/flow.go:getTypeAtFlowNode
    pub(crate) fn case_test_writes(&mut self, reference: Node, data: &FlowNode) -> bool {
        if self.compiler_options.submilli_scope().is_none() || is_synthetic_node(reference) {
            return false;
        }
        let Some((holder, covered)) = CaseWritesCovered::of_reset(data) else {
            return false;
        };
        let Some(name) = written_name(self.ast, reference, true) else {
            return false;
        };
        let symbol = self.get_resolved_symbol(name);
        if symbol.is_nil() || symbol == self.unknown_symbol {
            return false;
        }
        let place = self.case_writes_place(holder);
        // (The span of the entries it covers.)
        let end = match covered {
            CaseWritesCovered::All => place.end,
            CaseWritesCovered::First(count) => match count.checked_sub(1) {
                None => place.start,
                Some(last) => usize::try_from(last)
                    .ok()
                    .and_then(|last| self.case_writes.entry_ends.get(&holder)?.get(last))
                    .copied()
                    .unwrap_or(place.end),
            },
        };
        let target = {
            let Some(writes) = self.case_writes.writes.get(&(place.root, symbol)) else {
                return false;
            };
            let first = writes.partition_point(|&(position, _)| position < place.start);
            match writes.get(first) {
                Some(&(position, target)) if position < end => target,
                _ => return false,
            }
        };
        self.is_matching_reference(reference, target)
            || self.contains_matching_reference(reference, target)
    }

    /// SUBMILLI INTERVENTION (O-187): the place of `holder` in its tree,
    /// whose root's tree is indexed the first time one of its holders is
    /// asked (a holder that holds no write is in no tree: its span is
    /// empty); Go: checker/flow.go:getTypeAtFlowNode
    fn case_writes_place(&mut self, holder: FlowNodeId) -> Place {
        if let Some(&place) = self.case_writes.places.get(&holder) {
            return place;
        }
        let ast = self.ast;
        // (The root: a holder's antecedent is the holder of the `switch`
        // whose test holds it, made before it; a holder of an indexed tree
        // gives its root.)
        let mut at = holder;
        let root = loop {
            if let Some(place) = self.case_writes.places.get(&at) {
                break place.root;
            }
            let parent = at.get_flow(ast).antecedent;
            if parent.is_nil() {
                self.index_case_writes(at);
                break at;
            }
            at = parent;
        };
        *self.case_writes.places.entry(holder).or_insert(Place {
            root,
            start: 0,
            end: 0,
        })
    }

    /// SUBMILLI INTERVENTION (O-187): indexes the tree of holders under
    /// `root` (an explicit stack: a source nests as deep as the parser
    /// allows), each write once; Go: checker/flow.go:getTypeAtFlowNode
    fn index_case_writes(&mut self, root: FlowNodeId) {
        let ast = self.ast;
        let mut position = 0usize;
        // (Each holder, the next of its entries, its span's start and the
        // ends of its entries so far.)
        let mut stack: Vec<(FlowNodeId, usize, usize, Vec<usize>)> = vec![(root, 0, 0, Vec::new())];
        while let Some(top) = stack.last_mut() {
            let (holder, next, start) = (top.0, top.1, top.2);
            let entry = holder.get_flow(ast).antecedents.get(next).copied();
            top.1 = next.saturating_add(1);
            let Some(entry) = entry else {
                let Some((_, _, _, ends)) = stack.pop() else {
                    break;
                };
                self.case_writes.places.insert(
                    holder,
                    Place {
                        root,
                        start,
                        end: position,
                    },
                );
                self.case_writes.entry_ends.insert(holder, ends);
                // (The entry of its own holder ends with it.)
                if let Some(parent) = stack.last_mut() {
                    parent.3.push(position);
                }
                continue;
            };
            let data = entry.get_flow(ast);
            if !data.flags.intersects(FlowFlags::ASSIGNMENT) {
                stack.push((entry, 0, position, Vec::new()));
                continue;
            }
            let target = data.node;
            if let Some(name) = written_name(ast, target, false) {
                let symbol = self.get_resolved_symbol(name);
                if symbol.is_some() && symbol != self.unknown_symbol {
                    self.case_writes
                        .writes
                        .entry((root, symbol))
                        .or_default()
                        .push((position, target));
                }
            }
            position = position.saturating_add(1);
            if let Some(top) = stack.last_mut() {
                top.3.push(position);
            }
        }
    }
}

/// The identifier a reference names or is a property of (`property`), or
/// that a write's target is: past parentheses and `!`, and for a
/// reference past property and element accesses; `None` for any other
/// (`this`, `super`, a call).
fn written_name(ast: &Ast, mut node: Node, property: bool) -> Option<Node> {
    loop {
        match node.kind(ast) {
            SyntaxKind::Identifier => return Some(node),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {}
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if property => {}
            _ => return None,
        }
        node = node.expression(ast);
    }
}
