//! The values the flow assigns a name before a read of it, for the
//! alias-root walk (`alias_roots`, `alias_values`, I-535, I-549): a
//! variable of a union annotation is read at the type of the value
//! assigned to it (`getAssignmentReducedType`), an evolving one at its
//! assignments' (TypeScript's auto types), an evolving array at the
//! elements its mutations give it.
//!
//! The flow is walked back from the read as the checker's walk of a name
//! goes (`checker/flow.go`): through a closure's function to the flow
//! around it, by each path of a label, and past a `finally` by the paths
//! its end's reduce label takes alone. A value is a node of the script: an
//! initializer, an assignment's right operand, a member a destructuring
//! assignment selects of it, a `for…of` head's iterated value. Each flow
//! node and pattern step read is charged to the walks' budget
//! (`charge_alias_walk`).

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::alias_values::{ElementSource, Key, literal_name};
use super::expressions::skip_parentheses;
use super::script::{Lowerer, present};
use crate::prelude::{FlowFlags, FlowNode, FlowNodeId, Node, SymbolId, SyntaxKind};

/// The stacks of reduce labels a walk of the flow goes below (the ends of
/// the `finally` blocks it is in), interned: at each index, the innermost
/// reduce label and the index of the stack around it; index 0 the empty
/// stack (its entry unused).
struct ReduceStacks {
    stacks: Vec<(FlowNodeId, usize)>,
    ids: FxHashMap<(usize, FlowNodeId), usize>,
}

impl ReduceStacks {
    fn new() -> Self {
        ReduceStacks {
            stacks: vec![(FlowNodeId::NIL, 0)],
            ids: FxHashMap::default(),
        }
    }

    /// The stack `below` with the reduce label `reduce` inside it.
    fn push(&mut self, below: usize, reduce: FlowNodeId) -> usize {
        let next = self.stacks.len();
        let index = *self.ids.entry((below, reduce)).or_insert(next);
        if index == next {
            self.stacks.push((reduce, below));
        }
        index
    }

    /// The antecedents of the label `flow` (of `data`) below the stack
    /// `below`, and the stack they are walked below: the innermost reduce
    /// label's own where `flow` is its target, whose walk is then out of
    /// that `finally`.
    fn antecedents<'f>(
        &self,
        ast: &'f crate::ast::Ast,
        flow: FlowNodeId,
        data: &'f FlowNode,
        below: usize,
    ) -> (&'f [FlowNodeId], usize) {
        self.stacks
            .get(below)
            .filter(|_| below != 0)
            .and_then(|(reduce, around)| {
                let (target, antecedents) = reduce.get_flow(ast).antecedents.split_first()?;
                (*target == flow).then_some((antecedents, *around))
            })
            .unwrap_or((&data.antecedents, below))
    }
}

impl Lowerer<'_, '_> {
    /// The values the read `read` of `declaration` (a variable, or a
    /// binding element of a declaration's pattern) is of, where TypeScript
    /// types it by the assignments that reach it (I-535): a declaration of
    /// a union annotation (`getAssignmentReducedType` narrows the declared
    /// union to an assigned value's type) or an evolving variable (its
    /// auto type is its assignments'), read in the flow container of its
    /// declaration, as `checkIdentifier` extends it through closures,
    /// literal methods and accessors for a `const` or a variable past its
    /// last assignment. The flow is walked back from the read to the
    /// assignments of the name on every path (each flow node once per
    /// `finally` it is walked in, charged; a condition's narrowing is a
    /// part of what is assigned, so its values are kept whole); `None`
    /// where a path reaches the start of the container (the declared type,
    /// or `undefined`), an assignment whose value is not written (`+=`), or
    /// past the walks' budget.
    pub(super) fn flow_values(&mut self, declaration: Node, read: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        if read.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        if symbol.is_nil() {
            return None;
        }
        let declared_in = self.checker.get_control_flow_container(declaration);
        let mut container = self.checker.get_control_flow_container(read);
        while container != declared_in
            && container.is_some()
            && (crate::ast::is_function_expression_or_arrow_function(ast, container)
                || crate::ast::is_object_literal_or_class_expression_method_or_accessor(
                    ast, container,
                ))
            && (self.checker.is_constant_variable(symbol)
                || self.checker.is_parameter_or_mutable_local_variable(symbol)
                    && self.checker.is_past_last_assignment(symbol, read))
        {
            self.charge_alias_walk(1);
            container = self.checker.get_control_flow_container(container);
        }
        if container != declared_in {
            return None;
        }
        let start = read.flow_node(ast);
        let found = self.flow_values_from(symbol, container, read, start);
        if !start.is_nil() {
            self.alias_causes.values.flows.insert(
                (symbol, start),
                found.as_ref().map(|values| values.as_slice().into()),
            );
        }
        found.filter(|values| !values.is_empty())
    }

    /// [`Self::flow_values`] of the read `read` of `symbol`, from the flow
    /// node `start`, in `container`: a walk that meets a node an earlier
    /// walk began at takes its values (each charged to the walks' budget),
    /// but in a `finally`, whose end decides the paths into it.
    fn flow_values_from(
        &mut self,
        symbol: SymbolId,
        container: Node,
        read: Node,
        start: FlowNodeId,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let evolving = self.is_evolving_read(read);
        // (Each once: the paths of a label, each joined with what is before
        // the label, share values.)
        let mut values = Vec::new();
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut stacks = ReduceStacks::new();
        let mut seen: FxHashSet<(FlowNodeId, usize)> = FxHashSet::default();
        let mut pending = vec![(start, 0usize)];
        while let Some((flow, below)) = pending.pop() {
            if flow.is_nil() {
                return None;
            }
            if !seen.insert((flow, below)) {
                continue;
            }
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return None;
            }
            if below == 0
                && let Some(known) = self.alias_causes.values.flows.get(&(symbol, flow))
            {
                let known = known.clone()?;
                self.charge_alias_walk(known.len());
                values.extend(known.iter().copied().filter(|value| met.insert(*value)));
                continue;
            }
            let data = flow.get_flow(ast);
            let flags = data.flags;
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                let target = data.node;
                if target.is_some() && self.checker.is_matching_reference(read, target) {
                    let assigned = self.assigned_values(target)?;
                    values.extend(assigned.into_iter().filter(|value| met.insert(*value)));
                } else {
                    pending.push((data.antecedent, below));
                }
            } else if flags.intersects(FlowFlags::START) {
                // (Into the function around a closure, up to the
                // container, as the checker's walk of a name goes.)
                let function = data.node;
                if function.is_nil() || function == container {
                    return None;
                }
                pending.push((function.flow_node(ast), below));
            } else if flags.intersects(FlowFlags::LABEL) {
                let (antecedents, below) = stacks.antecedents(ast, flow, data, below);
                pending.extend(antecedents.iter().map(|antecedent| (*antecedent, below)));
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                pending.push((data.antecedent, stacks.push(below, flow)));
            } else if flags.intersects(FlowFlags::ARRAY_MUTATION) {
                // (An evolving array's: the elements it is given.)
                if evolving {
                    let given = self.mutation_values(read, data.node);
                    values.extend(given.into_iter().filter(|value| met.insert(*value)));
                }
                pending.push((data.antecedent, below));
            } else if flags
                .intersects(FlowFlags::CONDITION | FlowFlags::SWITCH_CLAUSE | FlowFlags::CALL)
            {
                pending.push((data.antecedent, below));
            } else if !flags.intersects(FlowFlags::UNREACHABLE) {
                return None;
            }
        }
        Some(values)
    }

    /// The elements the evolving array mutation `mutation` (`x.push(v)`,
    /// `x[i] = v`) gives the array `read` reads; none of another array's.
    fn mutation_values(&mut self, read: Node, mutation: Node) -> Vec<Node> {
        let ast = self.ast;
        let call = mutation.kind(ast) == SyntaxKind::CallExpression;
        let access = if call {
            mutation.expression(ast)
        } else {
            mutation.left(ast)
        };
        let array = self.checker.get_reference_candidate(access.expression(ast));
        if !self.checker.is_matching_reference(read, array) {
            return Vec::new();
        }
        if !call {
            return vec![mutation.right(ast)];
        }
        let arguments = mutation.arguments(ast);
        self.charge_alias_walk(arguments.len());
        arguments
            .iter()
            .map(|argument| {
                if argument.kind(ast) == SyntaxKind::SpreadElement {
                    argument.expression(ast)
                } else {
                    argument
                }
            })
            .collect()
    }

    /// The values the assignment of the flow at `target` assigns
    /// ([`Self::flow_values`]): a variable's initializer (none of an
    /// evolving array's `[]`, whose elements its mutations give), a
    /// binding element's member of its declaration's initializer, the right
    /// operand of an assignment to the name (a logical one's too: the flow
    /// past it holds the other path), a member of it a pattern selects, a
    /// `for…of` head's iterated value; `None` where it is not written.
    fn assigned_values(&mut self, target: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let values = match target.kind(ast) {
            SyntaxKind::VariableDeclaration => {
                // (A `for…of` head's variable has no initializer.)
                present(target.initializer(ast)).map(|value| vec![value])
            }
            SyntaxKind::BindingElement => self.initializer_element(target),
            SyntaxKind::Identifier | SyntaxKind::ParenthesizedExpression => {
                self.assigned_to_target(target)
            }
            _ => None,
        }?;
        let empty = |value: &Node| {
            let value = skip_parentheses(ast, *value);
            value.kind(ast) == SyntaxKind::ArrayLiteralExpression && value.elements(ast).len() == 0
        };
        Some(values.into_iter().filter(|value| !empty(value)).collect())
    }

    /// [`Self::assigned_values`] of the target `target` of an assignment
    /// expression or a `for…of` head: from the name up through the pattern
    /// it is in to what the pattern is assigned, then the member of that
    /// each step selects, with the defaults on the way (`getAssignedType`).
    pub(super) fn assigned_to_target(&mut self, target: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        // Each pattern step from the name out: the key it selects, and a
        // default there.
        let mut steps: Vec<(Option<Key>, Option<Node>)> = Vec::new();
        let mut default = None;
        let mut at = target;
        let mut source = loop {
            self.charge_alias_walk(1);
            if self.is_alias_walk_spent() {
                return None;
            }
            let parent = at.parent(ast);
            match parent.kind(ast) {
                // (`(x) = …` is an assignment of the parenthesized target,
                // and `(x satisfies T) = …` one of the name, O-203.)
                SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => {
                    at = parent;
                }
                SyntaxKind::BinaryExpression if parent.left(ast) == at => {
                    let operator = parent.operator_token(ast).kind(ast);
                    if operator == SyntaxKind::EqualsToken && self.is_element_target(parent) {
                        // (A target of a default, `[x = v] = …`.)
                        default = Some(parent.right(ast));
                        at = parent;
                        continue;
                    }
                    if !matches!(
                        operator,
                        SyntaxKind::EqualsToken
                            | SyntaxKind::AmpersandAmpersandEqualsToken
                            | SyntaxKind::BarBarEqualsToken
                            | SyntaxKind::QuestionQuestionEqualsToken
                    ) {
                        return None;
                    }
                    break ElementSource::of(parent.right(ast));
                }
                // (The iterated values are taken whole by a pattern: what
                // it selects of is each of them.)
                SyntaxKind::ForOfStatement => {
                    break ElementSource::whole(parent.expression(ast));
                }
                SyntaxKind::ArrayLiteralExpression => {
                    let elements = parent.elements(ast);
                    self.charge_alias_walk(elements.len());
                    let index = elements.iter().position(|element| element == at)?;
                    steps.push((Some(Key::Index(index)), default.take()));
                    at = parent;
                }
                SyntaxKind::PropertyAssignment => {
                    let name = literal_name(ast, parent.name(ast)).map(Key::Name);
                    steps.push((name, default.take()));
                    at = parent.parent(ast);
                }
                SyntaxKind::ShorthandPropertyAssignment => {
                    let name = literal_name(ast, parent.name(ast)).map(Key::Name);
                    steps.push((name, present(parent.object_assignment_initializer(ast))));
                    at = parent.parent(ast);
                }
                // A rest target: of the source whole.
                SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => {
                    steps.push((None, None));
                    at = parent.parent(ast);
                }
                _ => return None,
            }
        };
        for (key, default) in steps.into_iter().rev() {
            source = self.step_source(source, key.as_ref(), default);
        }
        Some(source.into_parts())
    }

    /// Whether the read `read` is of an evolving variable (TypeScript's
    /// auto type of a variable of no annotation and no initializer, or of
    /// `null` or `undefined`) or an evolving array (of `[]`), as its check
    /// recorded its declared type.
    pub(super) fn is_evolving_read(&self, read: Node) -> bool {
        self.expression_facts(read)
            .and_then(|facts| facts.declared)
            .is_some_and(|declared| {
                declared == self.checker.auto_type || declared == self.checker.auto_array_type
            })
    }

    /// Whether the assignment `assignment` is an element or a property of a
    /// destructuring assignment's pattern (its target's default), not an
    /// assignment of its own, each node read charged.
    fn is_element_target(&mut self, assignment: Node) -> bool {
        let ast = self.ast;
        if !matches!(
            assignment.parent(ast).kind(ast),
            SyntaxKind::ArrayLiteralExpression | SyntaxKind::PropertyAssignment
        ) {
            return false;
        }
        let mut steps = 0usize;
        let target = crate::ast::is_assignment_target_counted(ast, assignment, &mut steps);
        self.charge_alias_walk(steps);
        target
    }
}
