//! What each call of a function tells of what it is given (PRF-277, D-1676): where nothing is
//! done with the function but to call it, and none calls it from outside, what is so at every
//! call, of the arguments, is so of its parameters where it starts (`at(xs, i)` past `i <
//! xs.length`, of `function at(q, j) { return q[j]; }`).
//!
//! What it does not own: what is told from there on in the function, and before each call
//! (`least`).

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

use std::rc::Rc;

use super::bounds::{Part, Row, outermost_of};
use super::least::{
    Added, Asked, Demand, Holder, Read, is_plain_parameter, number, stepped, steps_within,
};
use super::{function_around, whole};
use crate::ast::{
    Ast, get_combined_modifier_flags, get_function_flags, get_source_file_of_node,
    is_external_module, is_function_like, is_node_descendant_of, is_optional_chain, is_var_const,
    skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::uses_of;
use crate::prelude::{FunctionFlags, ModifierFlags, Node, SymbolId, SyntaxKind};

/// What a name is to a function that is called.
enum Named {
    /// Its parameter at this place, which is given one argument and no default.
    Parameter(usize),
    /// Another that it declares, which each run of it gives a value.
    Within,
    /// One that is declared around it.
    Around,
}

/// The declaration that names `function`: its own, or that of a `const` it is given.
fn declaration_of(ast: &Ast, function: Node) -> Option<Node> {
    match function.kind(ast) {
        SyntaxKind::FunctionDeclaration => Some(function),
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
            // (One that names itself may be called by that too.)
            let is_named = function.kind(ast) == SyntaxKind::FunctionExpression
                && function.name(ast).is_some();
            let mut held = function.parent(ast);
            while held.kind(ast) == SyntaxKind::ParenthesizedExpression {
                held = held.parent(ast);
            }
            (!is_named
                && held.kind(ast) == SyntaxKind::VariableDeclaration
                && is_var_const(ast, held))
            .then_some(held)
        }
        _ => None,
    }
    .filter(|declaration| {
        let name = declaration.name(ast);
        name.is_some() && name.kind(ast) == SyntaxKind::Identifier
    })
}

/// Whether each argument of `call` is evaluated with nothing run, and with no name given a value
/// but by a step that is the whole of one (`at(xs, i++)`), whose name no other reads.
fn are_arguments_plain(ast: &Ast, call: Node) -> bool {
    let arguments: Vec<Node> = call.arguments(ast).iter().collect();
    arguments.iter().all(|&argument| {
        let whole = skip_parentheses(ast, argument);
        if let Some((name, ..)) = stepped(ast, whole) {
            return name.kind(ast) == SyntaxKind::Identifier
                && arguments
                    .iter()
                    .filter(|&&other| other != argument)
                    .all(|&other| uses_of(ast, other, name.text(ast)).is_empty());
        }
        argument.kind(ast) != SyntaxKind::SpreadElement
            && !steps_within(ast, argument)
            && !runs_something(ast, argument)
    })
}

/// Whether `node` runs something, or evaluates a part of it on some way alone (`c ? a : b`): not
/// what a function that it makes does.
pub(super) fn runs_something(ast: &Ast, node: Node) -> bool {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if is_function_like(ast, node) {
            continue;
        }
        if matches!(
            node.kind(ast),
            SyntaxKind::AwaitExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::ClassExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::DeleteExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression
                | SyntaxKind::YieldExpression
        ) {
            return true;
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    false
}

impl Rules<'_, '_, '_> {
    /// The calls of `function`, where its name is only called, and by nothing outside of its
    /// file; none where it may be run another way, or by none.
    pub(super) fn calls_of(&mut self, function: Node) -> Option<Rc<[Node]>> {
        if let Some(known) = self.writers.calls.get(&function) {
            return known.clone();
        }
        let found = self.calls_found(function).map(Rc::from);
        self.writers.calls.insert(function, found.clone());
        found
    }

    fn calls_found(&mut self, function: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let declaration = declaration_of(ast, function)
            .filter(|_| get_function_flags(ast, function) == FunctionFlags::NORMAL)?;
        let flags = get_combined_modifier_flags(ast, declaration);
        let outer = ModifierFlags::EXPORT | ModifierFlags::AMBIENT;
        if flags.intersects(outer) {
            return None;
        }
        let scope = match outermost_of(ast, declaration) {
            Some(scope) => scope,
            None => {
                let file = get_source_file_of_node(ast, declaration);
                // (Other files name what a file that is no module declares.)
                (self.is_script || is_external_module(ast, file)).then_some(file)?
            }
        };
        let symbol = declaration.symbol(ast);
        if symbol == SymbolId::NIL
            || self.checker.is_symbol_assigned(symbol)
            || !self.pay_walk(scope)
        {
            return None;
        }
        let mut calls = Vec::new();
        for used in uses_of(ast, scope, declaration.name(ast).text(ast)) {
            let around = used.parent(ast);
            let is_declared = matches!(
                around.kind(ast),
                SyntaxKind::FunctionDeclaration | SyntaxKind::VariableDeclaration
            ) && around.name(ast) == used;
            // (`{ first }`, `export { first }` give it away, whatever the name resolves to.)
            let is_given = matches!(
                around.kind(ast),
                SyntaxKind::ExportSpecifier | SyntaxKind::ShorthandPropertyAssignment
            );
            if is_given {
                return None;
            }
            if is_declared || !self.is_name_of(used, symbol) {
                continue;
            }
            let is_call = around.kind(ast) == SyntaxKind::CallExpression
                && around.expression(ast) == used
                && !is_optional_chain(ast, around);
            is_call.then_some(())?;
            calls.push(around);
        }
        (!calls.is_empty()).then_some(calls)
    }

    /// The names that each call of the function of `parameter` gives it the value of, with whole
    /// numbers added, where it is given nothing else but whole numbers.
    pub(super) fn names_at_calls(&mut self, parameter: Node) -> Option<Vec<Added>> {
        let ast = self.ast;
        if parameter.kind(ast) != SyntaxKind::Parameter || !is_plain_parameter(ast, parameter) {
            return None;
        }
        let function = parameter.parent(ast);
        let place = place_of(ast, function, parameter)?;
        let mut names = Vec::new();
        for &call in self.calls_of(function)?.iter() {
            let given = argument_at(ast, call, place)?;
            names.extend(self.names_added_to(given)?);
        }
        Some(names)
    }

    /// Whether `demand` is met where each call of `function` runs it: of what it is given.
    pub(super) fn is_met_at_calls(
        &mut self,
        function: Node,
        demand: Demand,
        row: &Row,
        nested: usize,
    ) -> bool {
        let is_asked = !matches!(demand.asked, Asked::Over(_))
            && demand
                .holders()
                .all(|holder| matches!(holder, Holder::Symbol(_)));
        if !is_asked || function.is_nil() {
            return false;
        }
        let Some(calls) = self.calls_of(function) else {
            return false;
        };
        calls
            .iter()
            .all(|&call| self.is_met_at_call(call, function, (demand, row), nested))
    }

    /// [`are_arguments_plain`], asked once.
    fn is_given_plainly(&mut self, call: Node) -> bool {
        if let Some(&known) = self.writers.plain_calls.get(&call) {
            return known;
        }
        let is_plain = self.pay_walk(call) && are_arguments_plain(self.ast, call);
        self.writers.plain_calls.insert(call, is_plain);
        is_plain
    }

    fn is_met_at_call(
        &mut self,
        call: Node,
        function: Node,
        (demand, row): (Demand, &Row),
        nested: usize,
    ) -> bool {
        let ast = self.ast;
        let caller = function_around(ast, call);
        if caller.is_nil() || !self.pay(1) || !self.is_given_plainly(call) {
            return false;
        }
        let Some(given) = self.row_given(call, function, row) else {
            return false;
        };
        // (One by one, a name of the call may be that of another parameter of the function.)
        if demand.names().count() > 1 && is_node_descendant_of(ast, call, function) {
            return false;
        }
        let mut asked = demand;
        for name in demand.names() {
            let argument = match self.name_in(function, name) {
                Named::Parameter(place) => place,
                // (One of the functions around, which is there what it is here.)
                Named::Around if !self.checker.is_symbol_assigned(name) => continue,
                Named::Around | Named::Within => return false,
            };
            let value = argument_at(ast, call, argument)
                .and_then(|argument| self.sum_of(argument, &given, Read::Before));
            let Some(value) = value else {
                return false;
            };
            match asked.before_given(Holder::Symbol(name), value) {
                Ok(Some(before)) => asked = before,
                Ok(None) => return true,
                Err(_) => return false,
            }
        }
        let Some(flow) = self.flow_of_root(call.expression(ast)) else {
            return false;
        };
        self.is_met(&given, (flow, caller), asked, nested)
    }

    /// What `row`, which `function` reads, is where `call` runs it.
    fn row_given(&mut self, call: Node, function: Node, row: &Row) -> Option<Row> {
        let ast = self.ast;
        let (start, mut path) = match self.name_in(function, row.array.root) {
            Named::Parameter(place) => {
                let given = argument_at(ast, call, place)?;
                let is_plain = stepped(ast, skip_parentheses(ast, given)).is_none();
                (is_plain && !self.is_stranger(given) && !self.hides_an_element(given))
                    .then_some(())?;
                self.path_read(given)?
            }
            Named::Around => (row.array.root, Vec::new()),
            Named::Within => return None,
        };
        for &part in row.array.path.iter() {
            path.push(match part {
                Part::By(key) => match self.name_in(function, key) {
                    Named::Parameter(place) => self.part_given(argument_at(ast, call, place)?)?,
                    Named::Around => part,
                    Named::Within => return None,
                },
                Part::Member(_) | Part::Place(_) => part,
            });
        }
        let mut given = self.row_by_path(call, (start, path), function_around(ast, call))?;
        self.shortened_by(&mut given)?;
        Some(given)
    }

    /// What `name` is to `function`.
    fn name_in(&self, function: Node, name: SymbolId) -> Named {
        let ast = self.ast;
        if name == SymbolId::NIL {
            return Named::Within;
        }
        let declaration = self.checker.sym(name).value_declaration;
        if declaration.is_nil() || !is_node_descendant_of(ast, declaration, function) {
            return Named::Around;
        }
        let is_plain =
            declaration.kind(ast) == SyntaxKind::Parameter && is_plain_parameter(ast, declaration);
        is_plain
            .then(|| place_of(ast, function, declaration))
            .flatten()
            .map_or(Named::Within, Named::Parameter)
    }

    /// The step that a read by the value of `given` is.
    fn part_given(&mut self, given: Node) -> Option<Part> {
        let ast = self.ast;
        let given = skip_parentheses(ast, given);
        if let Some(place) = whole(ast, given) {
            return Some(Part::Place(place));
        }
        let name = self.symbol_named(given)?;
        // (`const k = 0;` is a place, by whichever name.)
        let is_number = self
            .value_of_const(name)
            .is_some_and(|value| number(ast, value).is_some());
        (!is_number && !self.checker.is_symbol_assigned(name)).then_some(Part::By(name))
    }
}

/// The place of `parameter` among those of `function`.
pub(super) fn place_of(ast: &Ast, function: Node, parameter: Node) -> Option<usize> {
    let mut parameters = function.parameters(ast).iter();
    parameters.position(|one| one == parameter)
}

/// The argument at `place` of `call`, with none before it that is spread.
fn argument_at(ast: &Ast, call: Node, place: usize) -> Option<Node> {
    let mut given = None;
    for argument in call.arguments(ast).iter().take(place.checked_add(1)?) {
        (argument.kind(ast) != SyntaxKind::SpreadElement).then_some(())?;
        given = Some(argument);
    }
    given.filter(|_| call.arguments(ast).len() > place)
}
