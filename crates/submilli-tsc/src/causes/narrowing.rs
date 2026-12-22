//! The detectors of two causes of narrowing (`docs/divergences.md` §7):
//! `narrowing-across-own-calls` (O-132's `Proposed` part) and
//! `delete-element-narrowing` (`Proposed`, INT-035). Since PRF-025 the
//! checker ends a property path's narrowing at a call and at a write that
//! may write it (`path-narrowing-across-calls`, O-136), and since PRF-026
//! a `??` in a condition narrows nothing (`coalesce-condition-narrowing`,
//! O-128): those rows have no detector.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{
    AssignmentKind, FlowFlags, FlowNodeId, Node, SYNTHETIC_FLOW_FILE, SymbolId, SyntaxKind, TypeId,
    get_assignment_target_kind,
};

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

impl Scan<'_, '_> {
    /// `narrowing-across-own-calls` (O-132's `Proposed` part): a read the
    /// checker narrowed of a `let` that outlives a call of the reading
    /// function (one of the script's top level, or, since INT-021, a local
    /// of a function around a closure that reads it) that only the
    /// reading function assigns, where the reading function may call
    /// itself, directly, through the script's functions and closures or
    /// through a function value (`calls_between_functions`): its own call
    /// may assign the variable between the test and the read. Since
    /// PRF-005 (D-955) the checker ends the narrowing of a `let` of the
    /// top level at such a call, so the read is narrowed no more and the
    /// detector meets the `let` a closure captures; a variable another
    /// function assigns holds no narrowing (O-127, D-954). The reading
    /// function is the read's control flow container (the script's top
    /// level for a read there); an assignment at the top level is no
    /// function's.
    pub(super) fn narrowing_across_own_calls(&mut self) -> Result<(), CompilerFailure> {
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
            if functions.iter().all(|&function| function == reading)
                && self.outlives_a_call_of(symbol, reading)
                && reaches_itself(&calls, reading)
            {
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
            // Only a label's antecedents are flows: a `switch` clause's flow
            // node keeps its clause range in its antecedent words
            // (`as_flow_switch_clause_data`, INT-055), and `submilli`
            // mode's reset node of a `switch`'s tests its holder (PRF-026,
            // O-187); their one flow before is their `antecedent`.
            let mut next: Vec<FlowNodeId> =
                if flags.intersects(FlowFlags::LABEL | FlowFlags::REDUCE_LABEL) {
                    data.antecedents.clone()
                } else {
                    Vec::new()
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
