//! The detectors of five causes of narrowing (`docs/divergences.md` §7):
//! `narrowing-across-calls` (O-127), `narrowing-across-own-calls`
//! (`Proposed`), `coalesce-condition-narrowing` (O-128),
//! `path-narrowing-across-calls` (O-136, INT-030) and
//! `delete-element-narrowing` (`Proposed`, INT-035).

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
    /// The references it names.
    named: FxHashSet<Reference>,
}

/// A reference the flow walk narrows (`isMatchingReference`): a variable,
/// then the steps read from it (`h.a`: INT-030 lowers a narrowed path).
type Reference = (SymbolId, Vec<Step>);

/// A step of a reference: a property by its name, or an element by a key
/// that is a binding (`o[k]`), which may name any property.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Step {
    Name(String),
    Binding(SymbolId),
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
    /// The references it names.
    named: FxHashSet<Reference>,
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
    /// `narrowing-across-own-calls` (`Proposed`): such a read of a `let`
    /// that outlives a call of the reading function (one of the script's
    /// top level, or, since INT-021, a local of a function around a
    /// closure that reads it) that only the reading function assigns,
    /// where the reading function may call itself, directly, through the
    /// script's functions and closures or through a function value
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
            } else if self.outlives_a_call_of(symbol, reading) && reaches_itself(&calls, reading) {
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
    /// top level), the function declarations and the closures (arrow
    /// functions and function expressions, INT-021) of the script its own
    /// calls may run. A call of a name that resolves to a declaration
    /// runs it, and a call of a closure where it is written runs that
    /// closure; a call of any other value of the script (a parameter, a
    /// variable, an element, a call's result) may run any function the
    /// script uses as a value, which every closure is; a call of the
    /// global scope may run the script's functions passed to it (a
    /// callback).
    fn calls_between_functions(&mut self) -> FxHashMap<Node, FxHashSet<Node>> {
        let in_script: FxHashSet<Node> = self.nodes.iter().copied().collect();
        let mut used_as_values: FxHashSet<Node> = self
            .of_kind(SyntaxKind::ArrowFunction)
            .into_iter()
            .chain(self.of_kind(SyntaxKind::FunctionExpression))
            .collect();
        for node in self.of_kind(SyntaxKind::Identifier) {
            let Some(function) = self.function_named_by(node, &in_script) else {
                continue;
            };
            let parent = node.parent(self.ast);
            let callee = super::is_call(parent.kind(self.ast))
                && crate::call_like::callee_of(self.ast, parent) == node;
            // (A declaration's own name records no facts, so it names none.)
            if !callee {
                used_as_values.insert(function);
            }
        }
        let mut calls: FxHashMap<Node, FxHashSet<Node>> = FxHashMap::default();
        let mut every_call = self.of_kind(SyntaxKind::CallExpression);
        every_call.extend(self.of_kind(SyntaxKind::TaggedTemplateExpression));
        for call in every_call {
            let caller = self.checker.get_control_flow_container(call);
            let callee =
                crate::ast::skip_parentheses(self.ast, crate::call_like::callee_of(self.ast, call));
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
                // A closure called where it is written.
                None if crate::ast::is_function_expression_or_arrow_function(self.ast, callee) => {
                    vec![callee]
                }
                // A value no declaration stands behind (an element, a
                // call's result, a member an index signature gives).
                None => used_as_values.iter().copied().collect(),
                // A function or a method of the global scope.
                Some(_) => {
                    // A callback: a function declaration passed by its name
                    // or a closure written as the argument runs that one;
                    // a value of the script passed (a variable, a
                    // parameter) may run any function the script uses as
                    // a value.
                    let mut runs = Vec::new();
                    for (_, argument) in crate::call_like::written_arguments(self.ast, call) {
                        let argument = crate::ast::skip_parentheses(self.ast, argument);
                        if let Some(function) = self.function_named_by(argument, &in_script) {
                            runs.push(function);
                        } else if crate::ast::is_function_expression_or_arrow_function(
                            self.ast, argument,
                        ) {
                            runs.push(argument);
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

    /// Whether the variable `symbol` outlives a call of the function
    /// `reading` that reads it: it is declared outside that function (at
    /// the script's top level, or in a function around a closure).
    fn outlives_a_call_of(&mut self, symbol: SymbolId, reading: Node) -> bool {
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some() && self.checker.get_control_flow_container(declaration) != reading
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
        let references = self.references();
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
                named: self
                    .identifiers_within(&references, start, end)
                    .into_iter()
                    .filter_map(|reference| self.reference_of(reference))
                    .collect(),
            });
        }
        if coalescings.is_empty() {
            return Ok(());
        }
        let guards = self.guards(&references);
        let mut before_types: FxHashMap<(SymbolId, TypeId, TypeId, Node, FlowNodeId), TypeId> =
            FxHashMap::default();
        for &read in &references {
            let Some((reference, facts)) = self.narrowed_reference(read) else {
                continue;
            };
            let symbol = reference.0;
            let container = self.checker.get_control_flow_container(read);
            let candidates: Vec<&Coalescing> = coalescings
                .iter()
                // (One of another function is never reached: the walk stops at
                // its function's start.)
                .filter(|coalescing| coalescing.named.contains(&reference))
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
                        && guard.named.contains(&reference)
                        && guard
                            .governed
                            .iter()
                            .any(|&(from, to)| from <= at && at < to)
                });
                if !reached || governed {
                    continue;
                }
                // (An element the walk narrowed inside its indexed access
                // keeps the record of the outer walk, which was asked with
                // the narrowed type already: no type before to compare.)
                if let (Some(walk), false, false) = (
                    self.checker.typed_facts().walk_of(read),
                    coalescing.before.is_nil(),
                    facts.narrowed_inside,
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

    /// `path-narrowing-across-calls` (`Proposed`, INT-030): a read of a
    /// property path the checker narrowed (D-243) with a call between the
    /// test that narrowed it and the read. TypeScript's flow walk does not
    /// follow a call, which may write the object through any alias; the
    /// row's rule ends a path's narrowing at a call. The test is the
    /// latest condition naming the path that the read's flow walk reaches
    /// back (a loop's back edges too, no assignment of its variable
    /// between: `Scan::flow_before`); a call is one of the read's own
    /// function (its control flow container) that starts after the test
    /// ends and ends before the read. (The binder makes no flow node for
    /// a call, so the call is found by its place: one after the read on a
    /// loop's back edge is not seen.) A write between them that may
    /// change the path and that the flow walk does not match to it is
    /// one too: of a property the path reads, through another reference,
    /// or by a key that is no literal (INT-030's review, rounds 2 and 3);
    /// a `delete` is a write of the property it removes (INT-035).
    /// The narrowing is a test's or an assignment's of the path (round 11).
    pub(super) fn path_narrowing_across_calls(&mut self) -> Result<(), CompilerFailure> {
        let references = self.references();
        let calls: Vec<Node> = self
            .nodes
            .iter()
            .copied()
            .filter(|node| {
                matches!(
                    node.kind(self.ast),
                    SyntaxKind::CallExpression
                        | SyntaxKind::NewExpression
                        | SyntaxKind::TaggedTemplateExpression
                )
            })
            .collect();
        // The writes of a property (`p.v = …`, `delete p.v`), by the
        // written reference (`None` where a key is no literal).
        let mut writes: Vec<(Node, Option<Reference>)> = self
            .nodes
            .iter()
            .copied()
            .filter(|node| {
                node.kind(self.ast) == SyntaxKind::BinaryExpression
                    && crate::prelude::is_assignment_operator(
                        node.operator_token(self.ast).kind(self.ast),
                    )
                    && matches!(
                        node.left(self.ast).kind(self.ast),
                        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    )
            })
            .map(|node| (node, self.reference_of(node.left(self.ast))))
            .collect();
        writes.extend(
            self.deletes()
                .into_iter()
                .map(|(node, written, _)| (node, written)),
        );
        if calls.is_empty() && writes.is_empty() {
            return Ok(());
        }
        for &read in &references {
            let Some((reference, _)) = self.narrowed_reference(read) else {
                continue;
            };
            if reference.1.is_empty() {
                continue;
            }
            let Some(tested) = self.latest_narrowing(read, &reference, &references) else {
                continue;
            };
            let at = read.pos(self.ast);
            let container = self.checker.get_control_flow_container(read);
            let mut between_test_and_read = |node: Node| {
                node.pos(self.ast) >= tested
                    && node.end(self.ast) <= at
                    && self.checker.get_control_flow_container(node) == container
            };
            let call = calls
                .iter()
                .copied()
                .find(|&call| between_test_and_read(call));
            // A write that may change the path and that the flow walk
            // does not match to it: of a property the path reads, through
            // another reference (an alias, `p.v = …` with `p` holding the
            // object `o.v` reads; `q.p = …` under `o.p.v`), or by a key
            // that is no literal (`q[k] = …`, any property). A write of the
            // path or of one of its prefixes (`o.p = …`) is the flow
            // walk's own (a `delete` of one that it does not match is row
            // `delete-element-narrowing`'s).
            let write = writes.iter().find(|(write, written)| {
                between_test_and_read(*write)
                    && match written {
                        None => true,
                        Some(written) => {
                            !is_prefix(written, &reference)
                                && written.1.last().is_some_and(|step| {
                                    matches!(step, Step::Binding(_)) || reference.1.contains(step)
                                })
                        }
                    }
            });
            let undoing = match (call, write) {
                (Some(call), _) => Some(format!("the call `{}`", self.text(call))),
                (None, Some((write, _))) => Some(format!("the write `{}`", self.text(*write))),
                (None, None) => None,
            };
            if let Some(undoing) = undoing {
                let name = self.text(read);
                self.found(
                    Cause::PathNarrowingAcrossCalls,
                    read,
                    format!("`{name}` keeps its narrowing across {undoing}"),
                )?;
            }
        }
        Ok(())
    }

    /// `delete-element-narrowing` (`Proposed`, INT-035): a read of a
    /// property path the checker narrowed with a `delete` of the path or
    /// of a prefix of it between the narrowing and the read, in the read's
    /// own function, that the flow walk does not match: the binder makes
    /// the flow node of a `delete` whose operand is a property access as
    /// written (`bindDeleteExpressionFlow`), none for an element access
    /// (`delete o["v"]`, `delete o[K]`) or an operand in parentheses, so
    /// the read keeps the test's narrowing though the property is gone. A
    /// `delete` after the read in a loop around it that starts after the
    /// narrowing reaches it through the loop's back edge (INT-035's
    /// review, round 1).
    pub(super) fn delete_element_narrowing(&mut self) -> Result<(), CompilerFailure> {
        let unmatched: Vec<(Node, Reference)> = self
            .deletes()
            .into_iter()
            .filter_map(|(node, written, matched)| Some((node, written.filter(|_| !matched)?)))
            .collect();
        if unmatched.is_empty() {
            return Ok(());
        }
        let references = self.references();
        for &read in &references {
            let Some((reference, _)) = self.narrowed_reference(read) else {
                continue;
            };
            if reference.1.is_empty() {
                continue;
            }
            let Some(tested) = self.latest_narrowing(read, &reference, &references) else {
                continue;
            };
            let at = read.pos(self.ast);
            let container = self.checker.get_control_flow_container(read);
            // The loops around the read that start after the narrowing: a
            // `delete` in one reaches the read through its back edge.
            let loops = self.loops_around(read, container, tested);
            let deleted = unmatched.iter().find(|(node, written)| {
                let (start, end) = (node.pos(self.ast), node.end(self.ast));
                let reaches = end <= at
                    || loops
                        .iter()
                        .any(|&(loop_start, loop_end)| start >= loop_start && end <= loop_end);
                start >= tested
                    && reaches
                    && self.checker.get_control_flow_container(*node) == container
                    && is_prefix(written, &reference)
            });
            if let Some((node, _)) = deleted {
                let (name, deleted) = (self.text(read), self.text(*node));
                self.found(
                    Cause::DeleteElementNarrowing,
                    read,
                    format!("`{name}` keeps its narrowing across `{deleted}`"),
                )?;
            }
        }
        Ok(())
    }

    /// The ranges of the loops around `node` inside its control flow
    /// container `container` that start at or after `after`. A walk up the
    /// parents.
    fn loops_around(&self, node: Node, container: Node, after: i32) -> Vec<(i32, i32)> {
        let mut loops = Vec::new();
        let mut at = node.parent(self.ast);
        while !at.is_nil() && at != container {
            if crate::ast::is_iteration_statement(self.ast, at, false) && at.pos(self.ast) >= after
            {
                loops.push((at.pos(self.ast), at.end(self.ast)));
            }
            at = at.parent(self.ast);
        }
        loops
    }

    /// The `delete`s of the script, each with the reference its operand
    /// names and whether the flow walk matches it: its operand is a
    /// property access as written (`bindDeleteExpressionFlow`).
    fn deletes(&self) -> Vec<(Node, Option<Reference>, bool)> {
        self.nodes
            .iter()
            .copied()
            .filter(|node| node.kind(self.ast) == SyntaxKind::DeleteExpression)
            .map(|node| {
                let operand = node.expression(self.ast);
                let matched = operand.kind(self.ast) == SyntaxKind::PropertyAccessExpression;
                (node, self.reference_of(operand), matched)
            })
            .collect()
    }

    /// Where the latest narrowing of the path `reference` that the read
    /// `read`'s flow walk reaches back ends: a test that names it (one of
    /// `references`), or an assignment of it (`b.v = 5`, which narrows
    /// `b.v` to the assigned value's type).
    fn latest_narrowing(
        &mut self,
        read: Node,
        reference: &Reference,
        references: &[Node],
    ) -> Option<i32> {
        self.flow_before(read, reference.0)
            .into_iter()
            .filter_map(|flow| {
                let data = flow.get_flow(self.ast);
                if data.flags.intersects(FlowFlags::ASSIGNMENT) {
                    let target = data.node;
                    if self.reference_of(target).as_ref() != Some(reference) {
                        return None;
                    }
                    let assignment = target.parent(self.ast);
                    let end = if assignment.kind(self.ast) == SyntaxKind::BinaryExpression {
                        assignment.end(self.ast)
                    } else {
                        target.end(self.ast)
                    };
                    return Some(end);
                }
                if !data.flags.intersects(FlowFlags::CONDITION) {
                    return None;
                }
                let (start, end) = (data.node.pos(self.ast), data.node.end(self.ast));
                let names = self
                    .identifiers_within(references, start, end)
                    .into_iter()
                    .any(|named| self.reference_of(named).as_ref() == Some(reference));
                names.then_some(end)
            })
            .max()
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

    /// The references of the script (`Reference`), in source order: its
    /// identifiers and its property reads by a name.
    fn references(&mut self) -> Vec<Node> {
        let mut references: Vec<Node> = self
            .nodes
            .iter()
            .copied()
            .filter(|node| {
                matches!(
                    node.kind(self.ast),
                    SyntaxKind::Identifier
                        | SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::ElementAccessExpression
                )
            })
            .collect();
        references.sort_by_key(|node| node.pos(self.ast));
        references
    }

    /// The reference `node` reads: a variable the check resolved, then the
    /// properties read from it by a name or a key (a literal, an entity
    /// name of one literal type, a binding), through parentheses and `!`.
    /// A loop down the receivers.
    fn reference_of(&self, node: Node) -> Option<Reference> {
        let mut names = Vec::new();
        let mut node = node;
        loop {
            match node.kind(self.ast) {
                SyntaxKind::Identifier => break,
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                    node = node.expression(self.ast);
                }
                SyntaxKind::PropertyAccessExpression => {
                    let name = node.name(self.ast);
                    if name.kind(self.ast) != SyntaxKind::Identifier {
                        return None;
                    }
                    names.push(Step::Name(crate::sources::text_of(name.text(self.ast))));
                    node = node.expression(self.ast);
                }
                // An element by a literal key, by the property's name (a
                // number's by its canonical name, as `t["0"]` is `t[0]`).
                SyntaxKind::ElementAccessExpression => {
                    let key = node.argument_expression(self.ast);
                    let name = match key.kind(self.ast) {
                        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                            Step::Name(crate::sources::literal_text(key.text(self.ast)))
                        }
                        SyntaxKind::NumericLiteral => {
                            let text = crate::sources::text_of(key.text(self.ast));
                            Step::Name(submilli_tsc_core::jsnum::from_string(&text).to_string())
                        }
                        // An entity name of one literal type (a constant,
                        // an enum's member: `o[K]`, `o[E.A]`) by the
                        // literal's name, as TypeScript's
                        // `getAccessedPropertyName`; another binding (a
                        // parameter, `o[k]`) by itself, a step no
                        // property name is.
                        SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => {
                            match self.literal_key_name(key) {
                                Some(name) => Step::Name(name),
                                None if key.kind(self.ast) == SyntaxKind::Identifier => {
                                    Step::Binding(self.recorded_symbol(key)?)
                                }
                                None => return None,
                            }
                        }
                        _ => return None,
                    };
                    names.push(name);
                    node = node.expression(self.ast);
                }
                _ => return None,
            }
        }
        names.reverse();
        Some((self.recorded_symbol(node)?, names))
    }

    /// The property name the key `key` names by its one literal type: a
    /// string's text, a number's canonical name.
    fn literal_key_name(&self, key: Node) -> Option<String> {
        let ty = self.facts(key)?.ty;
        match &self.checker.ty(ty).data {
            crate::prelude::TypeData::Literal(literal) => match &literal.value {
                Some(crate::prelude::LiteralValue::Number(number)) => {
                    Some(submilli_tsc_core::jsnum::Number(number.0).to_string())
                }
                Some(crate::prelude::LiteralValue::String(text)) => Some(text.to_string()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The reference and the facts of `node` when it is a read the checker
    /// narrowed: of a variable (`narrowed_read`), or of a property path
    /// whose record's type is not the one the check asked the flow walk
    /// with (D-243). A `delete`'s operand is no read: the pin checks it as
    /// one, but JavaScript removes the property without reading it, and
    /// the lowering writes no read of it (INT-035).
    fn narrowed_reference(
        &self,
        node: Node,
    ) -> Option<(Reference, crate::prelude::ExpressionFacts)> {
        let mut outer = node;
        while outer.parent(self.ast).kind(self.ast) == SyntaxKind::ParenthesizedExpression {
            outer = outer.parent(self.ast);
        }
        if outer.parent(self.ast).kind(self.ast) == SyntaxKind::DeleteExpression {
            return None;
        }
        if node.kind(self.ast) == SyntaxKind::Identifier {
            let (symbol, facts) = self.narrowed_read(node)?;
            return Some(((symbol, Vec::new()), facts));
        }
        let facts = self.facts(node)?;
        let narrowed =
            facts.narrowed_inside || facts.declared.is_some_and(|declared| declared != facts.ty);
        if !narrowed {
            return None;
        }
        Some((self.reference_of(node)?, facts))
    }

    /// Every test of the script that governs code (`Guard`), the
    /// references in it taken from `references`, the script's in source
    /// order.
    fn guards(&mut self, references: &[Node]) -> Vec<Guard> {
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
                .identifiers_within(references, start, end)
                .into_iter()
                .filter_map(|reference| self.reference_of(reference))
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

/// Whether `written` is the path `reference` or a prefix of it: the same
/// variable, then the first steps of the path.
fn is_prefix(written: &Reference, reference: &Reference) -> bool {
    written.0 == reference.0 && reference.1.starts_with(&written.1)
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
