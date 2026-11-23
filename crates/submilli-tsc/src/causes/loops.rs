//! The detector of `loop-incomplete-narrowing` (O-130, `docs/divergences.md`
//! §7): a read in or after a loop whose type the pin's flow walk took from
//! an analysis it had not finished.
//!
//! The row knows three ways. In ways (a) and (c) the walk cached a loop
//! junction's type as finished while it was not: the type at the junction
//! then misses a type that a path into it brings. In way (b) the walk
//! handed a read a type it had marked incomplete. Each is told after the
//! check, by asking the flow walk again with the parameters of the read's
//! own walk (the checker's walk record, `TypedFacts::walk_of`, D-238):
//!
//! - every loop junction the read's walk can reach (back from the read,
//!   up to an assignment of the variable or the function's start) holds a
//!   fixed point: the type the walk gives at each path into the junction,
//!   the one from before the loop and each one back to it, is part of the
//!   type it gives at the junction, which the check cached (way (a) is a
//!   junction cached before the assignment before it was finished, so
//!   the path from before the loop brings more);
//! - the read walked again, now that every analysis is finished, has no
//!   type beyond its recorded one: every narrowed read, also one with an
//!   assignment between it and the loop, as the type the assignment took
//!   from its right side may be of the unfinished analysis
//!   (`w = x! || id("b")` in a loop, `x!` read as a `string`); a walk with
//!   no unfinished analysis gives the recorded type again.
//!
//! "Part of" is the subtype relation: the walk's own subset test
//! (`isTypeSubsetOf`) is identity or membership of a union, which would
//! tell `0` from `number` and a fresh literal from its regular one. A
//! junction that fails the first, or a read that fails the second, is a
//! type of an unfinished analysis; only a narrowed read is looked at, as a
//! read of the declared type holds every value.

use rustc_hash::FxHashSet;
use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{
    FlowFlags, FlowNodeId, FlowWalk, Node, SYNTHETIC_FLOW_FILE, SymbolId, SyntaxKind, TypeId,
};

impl Scan<'_, '_> {
    pub(super) fn loop_incomplete_narrowing(&mut self) -> Result<(), CompilerFailure> {
        for node in self.of_kind(SyntaxKind::Identifier) {
            let Some((symbol, facts)) = self.narrowed_read(node) else {
                continue;
            };
            let Some(walk) = self.checker.typed_facts().walk_of(node) else {
                continue;
            };
            let junctions = self.loop_junctions(node, symbol);
            let name = self.text(node);
            let again = self.walk_from(node, walk, FlowNodeId::NIL);
            if !self.is_part_of(again, facts.ty) {
                let (recorded, again) = (
                    self.checker.type_to_string(facts.ty),
                    self.checker.type_to_string(again),
                );
                self.found(
                    Cause::LoopIncompleteNarrowing,
                    node,
                    format!("`{name}` is read as `{recorded}`; walked again, `{again}`"),
                )?;
                continue;
            }
            if let Some(note) = self.junction_not_fixed(node, walk, &junctions) {
                self.found(
                    Cause::LoopIncompleteNarrowing,
                    node,
                    format!("`{name}`: {note}"),
                )?;
            }
        }
        Ok(())
    }

    /// Whether the type `part` is part of `whole`: the subtype relation
    /// (see the module documentation), for both tests.
    fn is_part_of(&mut self, part: TypeId, whole: TypeId) -> bool {
        self.checker.is_type_subtype_of(part, whole)
    }

    /// The first junction of `junctions` whose type for the read `read`
    /// is not a fixed point: what a path into it brings beside it.
    fn junction_not_fixed(
        &mut self,
        read: Node,
        walk: FlowWalk,
        junctions: &[FlowNodeId],
    ) -> Option<String> {
        for &junction in junctions {
            let at_junction = self.walk_from(read, walk, junction);
            let paths: Vec<FlowNodeId> = junction.get_flow(self.ast).antecedents.clone();
            for path in paths {
                let brought = self.walk_from(read, walk, path);
                if !self.is_part_of(brought, at_junction) {
                    let (cached, brought) = (
                        self.checker.type_to_string(at_junction),
                        self.checker.type_to_string(brought),
                    );
                    return Some(format!(
                        "a loop's type is cached as `{cached}`, and a path into it brings `{brought}`"
                    ));
                }
            }
        }
        None
    }

    /// The loop junctions of two or more antecedents that the flow walk of
    /// `read` can reach (`Scan::flow_before`).
    fn loop_junctions(&mut self, read: Node, symbol: SymbolId) -> Vec<FlowNodeId> {
        let mut junctions: Vec<FlowNodeId> = self
            .flow_before(read, symbol)
            .into_iter()
            .filter(|flow| {
                let data = flow.get_flow(self.ast);
                data.flags.intersects(FlowFlags::LOOP_LABEL) && data.antecedents.len() >= 2
            })
            .collect();
        junctions.sort_unstable();
        junctions
    }

    /// The flow nodes the flow walk of `read` can reach: back from its flow
    /// node, through every antecedent (a loop's back edges too), up to an
    /// assignment of `symbol` (where the walk takes the assigned type) or
    /// the start of the function, neither of which it passes. A work list
    /// over the flow graph, each node once.
    pub(super) fn flow_before(&mut self, read: Node, symbol: SymbolId) -> Vec<FlowNodeId> {
        let mut reached = Vec::new();
        let mut seen: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut pending = vec![read.flow_node(self.ast)];
        while let Some(flow) = pending.pop() {
            if flow.is_nil() || flow.file_index() == SYNTHETIC_FLOW_FILE || !seen.insert(flow) {
                continue;
            }
            let data = flow.get_flow(self.ast);
            let (flags, node) = (data.flags, data.node);
            // A `switch` clause's flow node keeps its clause range in its
            // antecedent words (`as_flow_switch_clause_data`): its one flow
            // before is its `antecedent` (INT-055).
            let mut next: Vec<FlowNodeId> = if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                Vec::new()
            } else {
                data.antecedents.clone()
            };
            next.push(data.antecedent);
            if flags.intersects(FlowFlags::START)
                || flags.intersects(FlowFlags::ASSIGNMENT) && self.assigns(node, symbol)
            {
                continue;
            }
            reached.push(flow);
            pending.extend(next);
        }
        reached
    }

    /// Whether the target `node` of an assignment's flow node is `symbol`:
    /// an identifier that resolves to it, or the declaration of it.
    fn assigns(&mut self, node: Node, symbol: SymbolId) -> bool {
        let target = match node.kind(self.ast) {
            SyntaxKind::Identifier => match self.recorded_symbol(node) {
                Some(symbol) => symbol,
                None => return false,
            },
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter => {
                let name = node.name(self.ast);
                if name.kind(self.ast) != SyntaxKind::Identifier {
                    return false;
                }
                self.checker.get_symbol_at_location(name, true)
            }
            _ => return false,
        };
        target == symbol
    }
}
