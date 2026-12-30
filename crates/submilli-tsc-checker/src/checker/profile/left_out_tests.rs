//! What a body's tests show past its writes (INT-160, D-1020; PRF-110,
//! D-1269), in `submilli` mode, for the layer's rule of a written type
//! predicate (O-43): TypeScript keeps what a guard, a discriminant or an
//! `in` tells of a value's members past a write of one, so the rule asks a
//! flow walk what the other tests show. While it asks
//! ([`Checker::swap_left_out_tests`]), after the check, a walk:
//!
//! - leaves out what the calls it is told narrow ([`LeftOutTests::calls`]);
//! - or what every discriminant and `in` narrows ([`LeftOutTests::members`]);
//! - reads no condition through a name whose value was tested before a write
//!   ([`LeftOutTests::names`]);
//! - and, of the reference the rule asks of alone, ends where a write is,
//!   with the type the rule says the value has there
//!   ([`LeftOutTests::ends`]).
//!
//! At any other time none is left out, and the walk is the pin's.
//!
//! A loop's type found so is its own (the tests' key is a part of the
//! loop's, `get_flow_reference_key`), and so is an expression's kept for its
//! flow (`Checker::flow_type_cache`, swapped with the tests).
//!
//! The lowering's walk of what an error covers asks it too: what a
//! reference is on the ways to a read that no predicate of an error's type
//! guards, with an end at each test that is such a guard
//! ([`LeftOutTests::end_at`]; INT-117, D-1596).
//!
//! What it does not own: which tests are left out, and why (the layer's
//! `predicate_rules`), and where the lowering's walks end (its `covering`).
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

use super::{FlowDependency, WalkKind};
use crate::prelude::*;

/// What a flow walk leaves out, with the types of the expressions it asked,
/// which are of such walks alone.
#[derive(Default)]
pub struct LeftOutTests {
    /// Calls of guards and assertions, whose predicates narrow nothing.
    calls: FxHashSet<Node>,
    /// Whether a test of a member (a discriminant's, an `in`) narrows
    /// nothing.
    members: bool,
    /// Declarations of names that stand for no condition nor member.
    names: FxHashSet<Node>,
    /// The type of the reference asked of at the flow nodes where its walk
    /// ends.
    ends: FxHashMap<FlowNodeId, TypeId>,
    /// What tells the loops' types found so from any other's; none where
    /// nothing is left out.
    key: Option<CacheHashKey>,
    flow_types: FxHashMap<Node, (TypeId, Option<FlowDependency>)>,
}

impl LeftOutTests {
    /// The tests to leave out: `calls`, those of members where `members`,
    /// those named by the declarations `names`, and those before `ends`,
    /// each in any order.
    #[must_use]
    pub fn new(
        ast: &Ast,
        calls: &FxHashSet<Node>,
        members: bool,
        names: &FxHashSet<Node>,
        ends: FxHashMap<FlowNodeId, TypeId>,
    ) -> Self {
        let mut key = KeyBuilder::default();
        for (mark, nodes) in [(b'c', calls), (b'n', names)] {
            let mut nodes: Vec<Node> = nodes.iter().copied().collect();
            nodes.sort_unstable();
            key.write_byte(mark);
            for node in nodes {
                key.write_node(ast, node);
            }
        }
        key.write_byte(if members { b'm' } else { b'-' });
        let mut sorted: Vec<(FlowNodeId, TypeId)> =
            ends.iter().map(|(&flow, &ty)| (flow, ty)).collect();
        sorted.sort_unstable();
        for (flow, ty) in sorted {
            key.write_uint64(flow.0);
            key.write_type(ty);
        }
        let is_empty = calls.is_empty() && !members && names.is_empty() && ends.is_empty();
        Self {
            calls: calls.clone(),
            members,
            names: names.clone(),
            ends,
            key: (!is_empty).then(|| key.hash()),
            flow_types: FxHashMap::default(),
        }
    }

    /// Ends the walks from here at `flow` too, with the type `ty`. The walks
    /// before it did not end there: the key of the loops' types is extended by
    /// it, and the types kept for the flow are dropped.
    pub fn end_at(&mut self, flow: FlowNodeId, ty: TypeId) {
        self.ends.insert(flow, ty);
        let mut key = KeyBuilder::default();
        if let Some(before) = self.key {
            key.write_uint64(before.hi);
            key.write_uint64(before.lo);
        }
        key.write_uint64(flow.0);
        key.write_type(ty);
        self.key = Some(key.hash());
        self.flow_types.clear();
    }

    /// Whether the predicate of `call` narrows nothing.
    pub(crate) fn has(&self, call: Node) -> bool {
        !self.calls.is_empty() && self.calls.contains(&call)
    }

    /// Whether a test of a member narrows nothing.
    pub(crate) const fn has_members(&self) -> bool {
        self.members
    }

    /// Whether the name `declaration` declares stands for no condition nor
    /// member.
    pub(crate) fn has_name(&self, declaration: Node) -> bool {
        !self.names.is_empty() && self.names.contains(&declaration)
    }

    /// The key of what is left out, where anything is.
    pub(crate) const fn key(&self) -> Option<CacheHashKey> {
        self.key
    }
}

impl<'a> Checker<'a> {
    /// Leaves out of the walks from here the tests `other` holds, and gives
    /// those left out before in their place: a caller swaps twice, around
    /// what it asks.
    pub fn swap_left_out_tests(&mut self, other: &mut LeftOutTests) {
        // (The types kept for the flow go with the tests they were asked
        // without.)
        let asked = std::mem::take(&mut self.flow_type_cache);
        std::mem::swap(&mut self.left_out_tests, other);
        self.flow_type_cache = std::mem::take(&mut self.left_out_tests.flow_types);
        other.flow_types = asked;
    }

    /// Whether `call` is `Boolean(value)`, of the prelude's function, in a walk
    /// of a predicate's member (`Checker::proves_members`).
    pub(crate) fn is_boolean_call(&mut self, call: Node) -> bool {
        let ast = self.ast;
        if !self.proves_members {
            return false;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::Identifier || callee.text(ast) != "Boolean" {
            return false;
        }
        let arguments = call.arguments(ast);
        if arguments.len() != 1 || arguments.get(0).kind(ast) == SyntaxKind::SpreadElement {
            return false;
        }
        let symbol = self.get_resolved_symbol(callee);
        let declarations = self.sym(symbol).declarations.clone();
        !declarations.is_empty()
            && declarations
                .iter()
                .all(|&declaration| self.is_prelude_declaration(declaration))
    }

    /// Whether the walk `f` may end at a write ([`LeftOutTests::ends`]): it
    /// is the rule's own, none of a question asked within it.
    pub(crate) fn ends_at_writes(&self, f: &FlowState<'a>) -> bool {
        matches!(f.walk, WalkKind::Predicate | WalkKind::PredicateMember)
            && !self.left_out_tests.ends.is_empty()
    }

    /// The type of the reference of the walk `f` at `flow`, where a write
    /// ends the walk there.
    pub(crate) fn type_at_write(&self, f: &FlowState<'a>, flow: FlowNodeId) -> Option<FlowType> {
        if !self.ends_at_writes(f) {
            return None;
        }
        let t = self.left_out_tests.ends.get(&flow).copied()?;
        Some(FlowType {
            t,
            incomplete: false,
        })
    }
}
