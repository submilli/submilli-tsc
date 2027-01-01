//! The backward walk of a read over the flow graph that the rules of the
//! layer share (O-161 of `class_rules`, O-37 and O-39 of
//! `narrowing_rules`): from the read's flow node through every antecedent,
//! as the checker's flow walk goes (`getTypeAtFlowNode`), to the first
//! node the rule looks for. The rule says of each node what the walk does
//! there ([`Visit`]); the walk itself knows only the graph.
//!
//! A reduce label (after a `finally`) is walked as the checker walks it:
//! below it, its target (the `finally`'s label) takes the reduce's
//! antecedents (the exits of the `try` and `catch` that reach the code
//! after the `finally`) in place of its own, which add the exceptions'
//! edges. Reduce labels nest (a `finally` in a `finally`): the walk keeps
//! the stack of those whose targets it has not passed, the innermost's
//! target met first; past it, an outer one's target, met below an inner
//! one, takes its own antecedents: a superset.
//!
//! Each walk records its answers for the walks of the same key after it,
//! per node and stack of reduce labels: where it finds nothing, every
//! state it visited reaches none; where it finds one, every state on the
//! path it took to it reaches it. A walk that meets a recorded state takes
//! its answer, so the walks of one key pass each flow node about once per
//! stack of reduce labels above it.
//!
//! The checker's flow queries that the rules' visits ask are counted
//! ([`FlowWalks::take_query`]): each is a flow walk of its own.
//!
//! [`left_by_the_walk`] is such a query: what the checker's own walk leaves of
//! a value of some type at a read, which the lowering (`ruled_out`) and the
//! rules of copies (`copy_rules`) ask.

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

use std::hash::Hash;

use rustc_hash::FxHashMap;

use crate::ast::Ast;
use crate::prelude::{
    Checker, FlowFlags, FlowNode, FlowNodeId, Node, SymbolId, SyntaxKind, TypeId,
};

/// What the checker's flow walk leaves of a value of `member` at the read
/// `node`, of the variable `symbol` where it is a name, as it narrows the read
/// of a variable (`checkIdentifier`): of a variable a function reads that
/// another assigns, from that function's start alone. The walk starts at the
/// node `at`: the read itself, or a place that the read's value reaches.
pub(crate) fn left_by_the_walk(
    checker: &mut Checker<'_>,
    ast: &Ast,
    (node, symbol): (Node, Option<SymbolId>),
    at: Node,
    member: TypeId,
) -> TypeId {
    let container = match symbol {
        Some(symbol) if node.kind(ast) == SyntaxKind::Identifier => {
            walk_container(checker, at, symbol)
        }
        _ => checker.get_control_flow_container(at),
    };
    left_at(
        checker,
        node,
        at.flow_node(ast),
        container,
        (member, member),
    )
}

/// What the checker's flow walk leaves of the reference `node` at the flow node
/// `flow`, from the start of the function `container`: of the type it is
/// declared with, and of the one it has at that start.
pub(crate) fn left_at(
    checker: &mut Checker<'_>,
    node: Node,
    flow: FlowNodeId,
    container: Node,
    (declared, initial): (TypeId, TypeId),
) -> TypeId {
    checker.begin_query();
    // (The check is over: a function it left out of its flow analysis
    // stays so, and no other becomes one.)
    let disabled = std::mem::replace(&mut checker.flow_analysis_disabled, false);
    let left = checker.get_flow_type_of_reference_ex(node, declared, initial, container, flow);
    let is_limited = std::mem::replace(&mut checker.flow_analysis_disabled, disabled);
    if is_limited { declared } else { left }
}

/// The function whose start the walk from the node `node` of `symbol` goes back
/// to: the declaration's, where nothing assigns it any more.
pub(crate) fn walk_container(checker: &mut Checker<'_>, node: Node, symbol: SymbolId) -> Node {
    let own = checker.get_control_flow_container(node);
    if is_settled(checker, node, symbol) {
        let declaration = checker.sym(symbol).value_declaration;
        checker.get_control_flow_container(declaration)
    } else {
        own
    }
}

/// Whether nothing assigns the variable `symbol` from the node `node` on, a
/// function that it is captured by neither.
pub(crate) fn is_settled(checker: &mut Checker<'_>, node: Node, symbol: SymbolId) -> bool {
    checker.sym(symbol).value_declaration.is_some()
        && (checker.is_constant_variable(symbol)
            || checker.is_parameter_or_mutable_local_variable(symbol)
                && checker.is_past_last_assignment(symbol, node))
}

/// What a walk does at a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Visit {
    /// The node is what the walk looks for.
    Found,
    /// Nothing before the node reaches the read.
    Stop,
    /// The walk goes on to the node's antecedents.
    Past,
}

/// A node of a walk, as its rule sees it.
#[derive(Clone, Copy)]
pub(crate) struct At<'f> {
    /// The node.
    pub(crate) flow: FlowNodeId,
    /// Its data.
    pub(crate) data: &'f FlowNode,
    /// Whether it is the walk's first node, the read's own.
    pub(crate) first: bool,
    /// Whether the walk is below no reduce label whose target it has not
    /// passed: the checker's query of a join there walks the antecedents
    /// the read's own does. Below one it walks through the target's own
    /// antecedents, a wider type than the checker's under the reduce.
    pub(crate) exact: bool,
}

/// A state of a walk: a flow node, and the stack of reduce labels it is
/// walked below (its index in [`FlowWalks::stacks`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct State {
    flow: FlowNodeId,
    below: usize,
}

/// The walks of one rule over one program, which share their answers by
/// the key `K` of what they look for.
pub(crate) struct FlowWalks<K> {
    /// Whether what the key's walks look for reaches the state.
    answers: FxHashMap<K, FxHashMap<State, bool>>,
    /// The stacks of reduce labels the walks go below, interned so a
    /// walk's state is a number: at each index, the stack's innermost
    /// reduce label and the index of the stack around it; index 0 the
    /// empty stack (its entry unused).
    stacks: Vec<(FlowNodeId, usize)>,
    /// The index in `stacks` of each stack, by its innermost reduce label
    /// and the index of the stack around it.
    stack_ids: FxHashMap<(usize, FlowNodeId), usize>,
    /// The checker's flow queries the visits may still ask.
    queries: usize,
}

/// Whether the node of `data` joins paths of the program (a label or a
/// reduce label, but no call node of the binder, `submilli` mode's label of
/// one antecedent).
pub(crate) fn is_join(data: &FlowNode) -> bool {
    data.flags
        .intersects(FlowFlags::LABEL | FlowFlags::REDUCE_LABEL)
        && crate::prelude::call_node_antecedent(data).is_none()
}

impl<K: Copy + Eq + Hash> FlowWalks<K> {
    /// The walks of a rule whose visits may ask the checker `queries` flow
    /// queries.
    pub(crate) fn new(queries: usize) -> Self {
        FlowWalks {
            answers: FxHashMap::default(),
            stacks: vec![(FlowNodeId::NIL, 0)],
            stack_ids: FxHashMap::default(),
            queries,
        }
    }

    /// Whether a visit may ask the checker one more flow query, counting
    /// it; past the budget the rule takes its fail-safe.
    pub(crate) fn take_query(&mut self) -> bool {
        match self.queries.checked_sub(1) {
            Some(left) => {
                self.queries = left;
                true
            }
            None => false,
        }
    }

    /// Lets go of the answers of the walks of `key`, of which no other is to
    /// come (one that does walks again).
    pub(crate) fn forget(&mut self, key: K) {
        self.answers.remove(&key);
    }

    /// Whether the walk back from `start` finds a node that `visit` says is
    /// [`Visit::Found`], sharing the answers of the walks of `key` (`None`:
    /// a walk that shares none).
    pub(crate) fn reaches(
        &mut self,
        ast: &Ast,
        start: FlowNodeId,
        key: Option<K>,
        visit: &mut dyn FnMut(&mut Self, At<'_>) -> Visit,
    ) -> bool {
        if start.is_nil() {
            return false;
        }
        let first = State {
            flow: start,
            below: 0,
        };
        if let Some(key) = key
            && let Some(&known) = self.answers.get(&key).and_then(|of| of.get(&first))
        {
            return known;
        }
        // Each visited state, with the state the walk reached it from.
        let mut from: FxHashMap<State, Option<State>> = FxHashMap::default();
        from.insert(first, None);
        let mut pending = vec![first];
        let mut found = None;
        while let Some(state) = pending.pop() {
            let State { flow, below } = state;
            if state != first
                && let Some(key) = key
                && let Some(&known) = self.answers.get(&key).and_then(|of| of.get(&state))
            {
                if known {
                    found = Some(state);
                    break;
                }
                continue;
            }
            let data = flow.get_flow(ast);
            let at = At {
                flow,
                data,
                first: state == first,
                exact: below == 0,
            };
            match visit(self, at) {
                Visit::Found => {
                    found = Some(state);
                    break;
                }
                Visit::Stop => continue,
                Visit::Past => {}
            }
            let (antecedents, next_below) = self.antecedents(ast, flow, data, below);
            for &antecedent in antecedents {
                let next = State {
                    flow: antecedent,
                    below: next_below,
                };
                if antecedent.is_some() && !from.contains_key(&next) {
                    from.insert(next, Some(state));
                    pending.push(next);
                }
            }
        }
        let Some(key) = key else {
            return found.is_some();
        };
        let answers = self.answers.entry(key).or_default();
        match found {
            Some(at) => {
                // The path back to the read: each of its states reaches it.
                let mut at = Some(at);
                while let Some(state) = at {
                    answers.insert(state, true);
                    at = from.get(&state).copied().flatten();
                }
                true
            }
            None => {
                for &visited in from.keys() {
                    answers.insert(visited, false);
                }
                false
            }
        }
    }

    /// The antecedents of the node `flow` (of `data`) below the stack
    /// `below`, and the stack they are walked below.
    fn antecedents<'f>(
        &mut self,
        ast: &'f Ast,
        flow: FlowNodeId,
        data: &'f FlowNode,
        below: usize,
    ) -> (&'f [FlowNodeId], usize) {
        let flags = data.flags;
        if flags.intersects(FlowFlags::ASSIGNMENT) {
            return (std::slice::from_ref(&data.antecedent), below);
        }
        if flags.intersects(FlowFlags::START | FlowFlags::UNREACHABLE) {
            return (&[], below);
        }
        if flags.intersects(FlowFlags::REDUCE_LABEL) {
            let inside = self.push_reduce(below, flow);
            return (std::slice::from_ref(&data.antecedent), inside);
        }
        if !flags.intersects(FlowFlags::LABEL) {
            // A condition, a `switch` clause, a call, an array's mutation.
            return (std::slice::from_ref(&data.antecedent), below);
        }
        // The innermost reduce label's target takes its antecedents, and
        // the walk past it is below the stack around it.
        let innermost = self.stacks.get(below).copied().filter(|_| below != 0);
        let replaced = innermost.and_then(|(reduce, around)| {
            reduce
                .get_flow(ast)
                .antecedents
                .split_first()
                .filter(|(target, _)| **target == flow)
                .map(|(_, replaced)| (replaced, around))
        });
        match replaced {
            Some((replaced, around)) => (replaced, around),
            None => (&data.antecedents, below),
        }
    }

    /// The index in `stacks` of the stack `below` with the reduce label
    /// `reduce` inside it, interned.
    fn push_reduce(&mut self, below: usize, reduce: FlowNodeId) -> usize {
        if let Some(&known) = self.stack_ids.get(&(below, reduce)) {
            return known;
        }
        let index = self.stacks.len();
        self.stacks.push((reduce, below));
        self.stack_ids.insert((below, reduce), index);
        index
    }
}
