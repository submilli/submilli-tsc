//! The detectors of three causes of narrowing (`docs/divergences.md` §7):
//! `narrowing-across-calls` (O-127), `narrowing-across-own-calls`
//! (`Proposed`) and `coalesce-condition-narrowing` (O-128).

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{
    AssignmentKind, FlowFlags, FlowNodeId, Node, SymbolId, SyntaxKind, TypeId,
    get_assignment_target_kind,
};

/// A `??` that is a condition.
struct Coalescing {
    node: Node,
    start: i32,
    end: i32,
    /// The flow before it: its first name's flow node.
    before: FlowNodeId,
    /// The variables it names.
    named: FxHashSet<SymbolId>,
}

/// A test that narrows what it names in the code it governs: the
/// condition of an `if`, a loop or `? :`, or the left operand of `&&`,
/// `||` or `??`.
struct Guard {
    /// The test's range.
    start: i32,
    end: i32,
    /// The ranges of the code it governs: the branches, a loop's body, the
    /// right operand.
    governed: Vec<(i32, i32)>,
    /// The variables it names.
    named: FxHashSet<SymbolId>,
    container: Node,
}

impl Scan<'_, '_> {
    /// `narrowing-across-calls` (O-127): a read the checker narrowed, of a
    /// variable that a function other than the reading one assigns. The
    /// pin's flow walk does not follow a call, so such a variable keeps
    /// its narrowing across a call that assigns it; the row's rule gives
    /// the read the declared type. The reading function is the read's
    /// control flow container (the script's top level for a read there);
    /// an assignment at the top level is no function's.
    ///
    /// `narrowing-across-own-calls` (`Proposed`): such a read of a `let` of
    /// the script's top level that only the reading function assigns,
    /// where the reading function may call itself, directly, through the
    /// script's functions or through a function value
    /// (`calls_between_functions`): its own call may assign the variable between the
    /// test and the read, which O-127's rule, "a function other than the
    /// reading one", leaves out.
    pub(super) fn narrowing_across_calls(&mut self) -> Result<(), CompilerFailure> {
        // The functions that assign each variable.
        let mut assigned_in: FxHashMap<SymbolId, FxHashSet<Node>> = FxHashMap::default();
        let identifiers = self.of_kind(SyntaxKind::Identifier);
        for &node in &identifiers {
            if get_assignment_target_kind(self.ast, node) == AssignmentKind::NONE {
                continue;
            }
            let Some(symbol) = self.recorded_symbol(node) else {
                continue;
            };
            let container = self.checker.get_control_flow_container(node);
            if container.kind(self.ast) != SyntaxKind::SourceFile {
                assigned_in.entry(symbol).or_default().insert(container);
            }
        }
        let calls = self.calls_between_functions();
        for &node in &identifiers {
            let Some((symbol, _)) = self.narrowed_read(node) else {
                continue;
            };
            let Some(functions) = assigned_in.get(&symbol) else {
                continue;
            };
            let reading = self.checker.get_control_flow_container(node);
            let name = self.text(node);
            if functions.iter().any(|&function| function != reading) {
                self.found(
                    Cause::NarrowingAcrossCalls,
                    node,
                    format!("`{name}` is narrowed here and another function assigns it"),
                )?;
            } else if self.is_top_level(symbol) && reaches_itself(&calls, reading) {
                self.found(
                    Cause::NarrowingAcrossOwnCalls,
                    node,
                    format!(
                        "`{name}` is narrowed here, and the function assigns it and calls itself"
                    ),
                )?;
            }
        }
        Ok(())
    }

    /// The calls between the script's functions: for each function (or the
    /// top level), the function declarations of the script its own calls
    /// may run. A call of a name that resolves to such a declaration runs
    /// it; a call of a value of the script (a parameter, a variable) may
    /// run any function the script uses as a value; a call of the global
    /// scope may run the script's functions passed to it (a callback).
    fn calls_between_functions(&mut self) -> FxHashMap<Node, FxHashSet<Node>> {
        let in_script: FxHashSet<Node> = self.nodes.iter().copied().collect();
        let mut used_as_values: FxHashSet<Node> = FxHashSet::default();
        for node in self.of_kind(SyntaxKind::Identifier) {
            let Some(function) = self.function_named_by(node, &in_script) else {
                continue;
            };
            let parent = node.parent(self.ast);
            let callee = parent.kind(self.ast) == SyntaxKind::CallExpression
                && parent.expression(self.ast) == node;
            // (A declaration's own name records no facts, so it names none.)
            if !callee {
                used_as_values.insert(function);
            }
        }
        let mut calls: FxHashMap<Node, FxHashSet<Node>> = FxHashMap::default();
        for call in self.of_kind(SyntaxKind::CallExpression) {
            let caller = self.checker.get_control_flow_container(call);
            let callee = call.expression(self.ast);
            let declaration = self
                .recorded_symbol(callee)
                .map(|symbol| self.checker.sym(symbol).value_declaration)
                .filter(|declaration| declaration.is_some());
            let runs: Vec<Node> = match declaration {
                Some(declaration)
                    if in_script.contains(&declaration)
                        && declaration.kind(self.ast) == SyntaxKind::FunctionDeclaration =>
                {
                    vec![declaration]
                }
                Some(declaration) if in_script.contains(&declaration) => {
                    used_as_values.iter().copied().collect()
                }
                _ => {
                    // A callback: a function declaration passed by its name
                    // runs that one; a value of the script passed (a
                    // variable, a parameter) may run any function the
                    // script uses as a value.
                    let mut runs = Vec::new();
                    for argument in call.arguments(self.ast).iter() {
                        if let Some(function) = self.function_named_by(argument, &in_script) {
                            runs.push(function);
                        } else if self.names_a_value_of_the_script(argument, &in_script) {
                            runs.extend(used_as_values.iter().copied());
                        }
                    }
                    runs
                }
            };
            calls.entry(caller).or_default().extend(runs);
        }
        calls
    }

    /// Whether `node` is a name of a value the script declares (a variable
    /// or a parameter), which may hold any function the script uses as a
    /// value.
    fn names_a_value_of_the_script(&mut self, node: Node, in_script: &FxHashSet<Node>) -> bool {
        node.kind(self.ast) == SyntaxKind::Identifier
            && self.recorded_symbol(node).is_some_and(|symbol| {
                let declaration = self.checker.sym(symbol).value_declaration;
                declaration.is_some() && in_script.contains(&declaration)
            })
    }

    /// The function declaration of the script that the name `node` resolves
    /// to, when it does.
    fn function_named_by(&mut self, node: Node, in_script: &FxHashSet<Node>) -> Option<Node> {
        if node.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.recorded_symbol(node)?;
        let declaration = self.checker.sym(symbol).value_declaration;
        (declaration.is_some()
            && in_script.contains(&declaration)
            && declaration.kind(self.ast) == SyntaxKind::FunctionDeclaration)
            .then_some(declaration)
    }

    /// Whether `symbol` is declared at the script's top level.
    fn is_top_level(&mut self, symbol: SymbolId) -> bool {
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some()
            && self
                .checker
                .get_control_flow_container(declaration)
                .kind(self.ast)
                == SyntaxKind::SourceFile
    }

    /// `coalesce-condition-narrowing` (O-128): a read the checker narrowed,
    /// of a variable a `??` that is a condition names, that the flow walk
    /// of the read reaches through a flow
    /// condition of the `??` (back from the read, a loop's back edges too,
    /// with no assignment of the variable between: `Scan::flow_before`),
    /// whose type is not the one its variable had before the `??`, and
    /// which no later test of that variable governs, outside the `??`
    /// itself (its right operand's reads are narrowed by `??` as a value
    /// too). The pin's binder takes
    /// `??` in a condition as `||` and narrows its left operand by
    /// optionality and the variables its right operand tests; the row's
    /// rule narrows nothing by it, so a read keeps the type it had before
    /// the condition (asked of the flow walk at the `??`'s first name, as
    /// the read's own walk asks it). A later test of the variable whose
    /// branch holds the read narrows it there whatever the `??` did, so
    /// such a read is left out. A `??` is a condition where the binder
    /// binds it as one (`bindCondition`): the condition of an `if`, a loop
    /// or `? :`, the left operand of `&&`, `||` or `??`, and the operand of
    /// `!` or the right operand of `&&`, `||` or `??` that is itself a
    /// condition. Each read is reported once, at the first `??` that
    /// reaches it; the work is one walk of the flow graph a read and one
    /// flow walk for each `??` and way of asking (the types before are
    /// kept).
    pub(super) fn coalesce_condition_narrowing(&mut self) -> Result<(), CompilerFailure> {
        let identifiers = self.of_kind(SyntaxKind::Identifier);
        let mut coalescings = Vec::new();
        for node in self.of_kind(SyntaxKind::BinaryExpression) {
            if node.operator_token(self.ast).kind(self.ast) != SyntaxKind::QuestionQuestionToken
                || !self.in_condition(node)
            {
                continue;
            }
            let (start, end) = (node.pos(self.ast), node.end(self.ast));
            let inside = self.identifiers_within(&identifiers, start, end);
            coalescings.push(Coalescing {
                node,
                start,
                end,
                // The flow before the `??`: its first name's flow node.
                before: inside
                    .first()
                    .map_or(FlowNodeId::NIL, |name| name.flow_node(self.ast)),
                named: inside
                    .iter()
                    .filter_map(|&name| self.recorded_symbol(name))
                    .collect(),
            });
        }
        if coalescings.is_empty() {
            return Ok(());
        }
        let guards = self.guards(&identifiers);
        let mut before_types: FxHashMap<(SymbolId, TypeId, TypeId, Node, FlowNodeId), TypeId> =
            FxHashMap::default();
        for &read in &identifiers {
            let Some((symbol, facts)) = self.narrowed_read(read) else {
                continue;
            };
            let container = self.checker.get_control_flow_container(read);
            let candidates: Vec<&Coalescing> = coalescings
                .iter()
                // (One of another function is never reached: the walk stops at
                // its function's start.)
                .filter(|coalescing| coalescing.named.contains(&symbol))
                .collect();
            if candidates.is_empty() {
                continue;
            }
            // The conditions the read's walk reaches, by their ranges.
            let conditions: Vec<(i32, i32)> = self
                .flow_before(read, symbol)
                .into_iter()
                .filter_map(|flow| {
                    let data = flow.get_flow(self.ast);
                    data.flags
                        .intersects(FlowFlags::CONDITION)
                        .then(|| (data.node.pos(self.ast), data.node.end(self.ast)))
                })
                .collect();
            let at = read.pos(self.ast);
            for coalescing in candidates {
                // A read inside the `??` (its right operand) is narrowed by
                // the binder's `??` itself, whether or not it is a condition.
                let inside = coalescing.start <= at && at < coalescing.end;
                let reached = !inside
                    && conditions
                        .iter()
                        .any(|&(from, to)| coalescing.start <= from && to <= coalescing.end);
                let governed = guards.iter().any(|guard| {
                    guard.container == container
                        && guard.start >= coalescing.end
                        && guard.end <= at
                        && guard.named.contains(&symbol)
                        && guard
                            .governed
                            .iter()
                            .any(|&(from, to)| from <= at && at < to)
                });
                if !reached || governed {
                    continue;
                }
                if let (Some(walk), false) = (
                    self.checker.typed_facts().walk_of(read),
                    coalescing.before.is_nil(),
                ) {
                    // The type before the `??` is the variable's, asked as
                    // the read's walk asks it: one walk for each `??` and
                    // way of asking, not one for each read.
                    let key = (
                        symbol,
                        walk.declared,
                        walk.initial,
                        walk.container,
                        coalescing.before,
                    );
                    let before = match before_types.get(&key) {
                        Some(&before) => before,
                        None => {
                            let before = self.walk_from(read, walk, coalescing.before);
                            before_types.insert(key, before);
                            before
                        }
                    };
                    if before == facts.ty {
                        continue;
                    }
                }
                let (name, condition) = (self.text(read), self.text(coalescing.node));
                self.found(
                    Cause::CoalesceConditionNarrowing,
                    read,
                    format!("`{name}` is narrowed through the condition `{condition}`"),
                )?;
                break;
            }
        }
        Ok(())
    }

    /// The identifiers of `identifiers` (in source order) within
    /// `start..end`.
    fn identifiers_within(&self, identifiers: &[Node], start: i32, end: i32) -> Vec<Node> {
        let first = identifiers.partition_point(|node| node.pos(self.ast) < start);
        identifiers
            .iter()
            .skip(first)
            .take_while(|node| node.pos(self.ast) < end)
            .copied()
            .filter(|node| node.end(self.ast) <= end)
            .collect()
    }

    /// Every test of the script that governs code (`Guard`), the names in
    /// it taken from `identifiers`, the script's in source order.
    fn guards(&mut self, identifiers: &[Node]) -> Vec<Guard> {
        let mut guards = Vec::new();
        for node in self.nodes.clone() {
            let (test, governed) = match node.kind(self.ast) {
                SyntaxKind::IfStatement => (
                    node.expression(self.ast),
                    vec![node.then_statement(self.ast), node.else_statement(self.ast)],
                ),
                SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                    (node.expression(self.ast), vec![node.statement(self.ast)])
                }
                SyntaxKind::ForStatement => {
                    (node.condition(self.ast), vec![node.statement(self.ast)])
                }
                SyntaxKind::ConditionalExpression => (
                    node.condition(self.ast),
                    vec![node.when_true(self.ast), node.when_false(self.ast)],
                ),
                SyntaxKind::BinaryExpression
                    if matches!(
                        node.operator_token(self.ast).kind(self.ast),
                        SyntaxKind::AmpersandAmpersandToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::QuestionQuestionToken
                    ) =>
                {
                    (node.left(self.ast), vec![node.right(self.ast)])
                }
                _ => continue,
            };
            if test.is_nil() {
                continue;
            }
            let (start, end) = (test.pos(self.ast), test.end(self.ast));
            let named = self
                .identifiers_within(identifiers, start, end)
                .into_iter()
                .filter_map(|identifier| self.recorded_symbol(identifier))
                .collect();
            let governed = governed
                .into_iter()
                .filter(|code| code.is_some())
                .map(|code| (code.pos(self.ast), code.end(self.ast)))
                .collect();
            let container = self.checker.get_control_flow_container(node);
            guards.push(Guard {
                start,
                end,
                governed,
                named,
                container,
            });
        }
        guards
    }

    /// Whether the binder binds `node` as a condition (`bindCondition`).
    pub(super) fn in_condition(&self, node: Node) -> bool {
        let mut node = node;
        while let Some((parent, child)) = self.up(node) {
            match parent.kind(self.ast) {
                SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                    return parent.expression(self.ast) == child;
                }
                SyntaxKind::ForStatement | SyntaxKind::ConditionalExpression => {
                    return parent.condition(self.ast) == child;
                }
                SyntaxKind::PrefixUnaryExpression
                    if parent.operator(self.ast) == SyntaxKind::ExclamationToken =>
                {
                    node = parent;
                }
                SyntaxKind::BinaryExpression
                    if matches!(
                        parent.operator_token(self.ast).kind(self.ast),
                        SyntaxKind::AmpersandAmpersandToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::QuestionQuestionToken
                    ) =>
                {
                    if parent.left(self.ast) == child {
                        return true;
                    }
                    node = parent;
                }
                _ => return false,
            }
        }
        false
    }
}

/// Whether `function` calls itself through `calls`: a work list over the
/// functions it reaches, each once.
fn reaches_itself(calls: &FxHashMap<Node, FxHashSet<Node>>, function: Node) -> bool {
    let mut seen: FxHashSet<Node> = FxHashSet::default();
    let mut pending: Vec<Node> = calls
        .get(&function)
        .map(|callees| callees.iter().copied().collect())
        .unwrap_or_default();
    while let Some(callee) = pending.pop() {
        if callee == function {
            return true;
        }
        if seen.insert(callee)
            && let Some(next) = calls.get(&callee)
        {
            pending.extend(next.iter().copied());
        }
    }
    false
}
