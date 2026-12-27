//! The detector of a cause of narrowing (`docs/divergences.md` §7):
//! `narrowing-across-own-calls` (O-132's `Proposed` part). Since PRF-034 the
//! back end checks a read of a property path past a call, a write or a
//! `delete` that may change it (`path-narrowing-across-calls`, O-136, and
//! `delete-element-narrowing`), and since PRF-026 a `??` in a condition
//! narrows nothing (`coalesce-condition-narrowing`, O-128): those rows have
//! no detector.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{
    AssignmentKind, Node, SymbolId, SyntaxKind, TypeId, get_assignment_target_kind,
};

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
    /// detector meets the `let` a closure captures; a read of a variable
    /// another function assigns is checked at run time (O-127, D-1021).
    /// The reading function is the read's control flow container (the
    /// script's top level for a read there); an assignment at the top level
    /// is no function's.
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
