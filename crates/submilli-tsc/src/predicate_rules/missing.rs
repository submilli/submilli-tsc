//! Whether a value that a guard's body reads by an index may be missing (I-2246,
//! PRF-213): `undefined`, though its type says not, so that what is read of it
//! throws (`const row = xs[3]; row.length`). A name is followed to the values it
//! may have where it is read, by the flow: each that is given to it on a way
//! there, but one that a test on the way tells to be there (`row !== undefined`,
//! `Array.isArray(row)`, `row.length`).
//!
//! Whether an index is within what it reads is asked in `bounds`, of the indices and
//! lengths that `least` follows; whether what is there was given a missing value, in
//! `stored`.
//!
//! What it does not own: what else throws (`throws`), and what a missing value is
//! at run time (row `missing-value`).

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

mod bounds;
mod least;
mod parts;
mod stored;
mod unseen;

pub(super) use bounds::{Held, Shorteners};
pub(super) use least::Answers;
pub(super) use stored::Stores;

use rustc_hash::{FxHashMap, FxHashSet};

use bounds::{Part, Row};

use super::Rules;
use super::members::{past_casts, past_marks, past_negations, turned_over, uses_of, write_of};
use super::throws::Within;
use crate::ast::{
    Ast, for_each_return_statement, get_containing_function, get_function_flags,
    get_immediately_invoked_function_expression, is_access_expression, is_assignment_target,
    is_block, is_optional_chain, skip_parentheses,
};
use crate::prelude::{
    FlowFlags, FlowNodeId, FunctionFlags, Name, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId, call_node_antecedent, get_flow_node_of_node,
};
use least::loop_of;

/// The names, each given what the one before it is, of which it is asked whether
/// the value may be missing.
const NAMES: usize = 4;

/// What a walk back meets that may tell of a name.
#[derive(Clone, Copy)]
enum Passed {
    /// A test, with its outcome.
    Test(Node, bool),
    /// A declaration or an expression that is given a value.
    Given(Node),
    /// A call that is run, or an expression whose calls are.
    Called(Node),
    /// A call of `push` or `unshift`, or an assignment to an element.
    Grown(Node),
}

/// What is asked to be there: the value of a name, or a member or an element that is
/// read.
#[derive(Clone, Copy)]
enum What<'r> {
    Name(SymbolId),
    Read(&'r Row, Part),
}

/// The flow around `function`, where it is written as a value.
fn around(ast: &Ast, function: Node) -> Option<FlowNodeId> {
    let is_value = function.is_some()
        && matches!(
            function.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        );
    is_value
        .then(|| get_flow_node_of_node(ast, function))
        .filter(|flow| flow.is_some())
}

/// The function whose flow the node `node` is in: not one that is called where it is
/// written, whose flow is that of the function around it (as the binder has it).
fn function_around(ast: &Ast, node: Node) -> Node {
    let mut function = get_containing_function(ast, node);
    while function.is_some()
        && get_immediately_invoked_function_expression(ast, function).is_some()
        && get_function_flags(ast, function) == FunctionFlags::NORMAL
    {
        function = get_containing_function(ast, function);
    }
    function
}

/// Whether `node` is written `undefined` or `null`, and whether it is `null`.
fn nullish(ast: &Ast, node: Node) -> Option<bool> {
    let node = skip_parentheses(ast, node);
    match node.kind(ast) {
        SyntaxKind::NullKeyword => Some(true),
        SyntaxKind::Identifier if node.text(ast) == "undefined" => Some(false),
        _ => None,
    }
}

/// The whole number that `node` is written as.
fn whole(ast: &Ast, node: Node) -> Option<usize> {
    let node = skip_parentheses(ast, node);
    (node.kind(ast) == SyntaxKind::NumericLiteral)
        .then(|| node.text(ast).parse().ok())
        .flatten()
}

/// The sides of the comparison `node`, each as if it were the left one, with the
/// comparison that it is then.
fn sides(ast: &Ast, node: Node) -> [(Node, SyntaxKind, Node); 2] {
    let operator = node.operator_token(ast).kind(ast);
    let (left, right) = (node.left(ast), node.right(ast));
    [
        (left, operator, right),
        (right, turned_over(operator), left),
    ]
}

/// Whether the comparison of the outcome `outcome` by `operator` is one of equals
/// (`true`) or of others, and whether it is strict; none of an order.
fn equality(operator: SyntaxKind, outcome: bool) -> Option<(bool, bool)> {
    match operator {
        SyntaxKind::EqualsEqualsEqualsToken => Some((outcome, true)),
        SyntaxKind::ExclamationEqualsEqualsToken => Some((!outcome, true)),
        SyntaxKind::EqualsEqualsToken => Some((outcome, false)),
        SyntaxKind::ExclamationEqualsToken => Some((!outcome, false)),
        _ => None,
    }
}

impl Rules<'_, '_, '_> {
    /// Whether the value of `node` may be `undefined` though its type says not:
    /// what an index reads that an array, a string or an index signature does not
    /// have, by a name given it too, through at most [`NAMES`] of them, or by the
    /// parameter of a function that is called with it.
    pub(super) fn may_be_missing(&mut self, node: Node, within: &Within) -> bool {
        self.may_be_missing_by(node, NAMES, within)
    }

    fn may_be_missing_by(&mut self, node: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            let node = past_casts(ast, node);
            match node.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    stack.extend([node.when_true(ast), node.when_false(ast)]);
                }
                SyntaxKind::BinaryExpression => {
                    // (Of the left, only what is there is the value.)
                    let is_right = matches!(
                        node.operator_token(ast).kind(ast),
                        SyntaxKind::QuestionQuestionToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::CommaToken
                            | SyntaxKind::EqualsToken
                    );
                    stack.push(node.right(ast));
                    stack.extend(Some(node.left(ast)).filter(|_| !is_right));
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    let is_there = self.is_of_declared_member(node) || self.is_within_bounds(node);
                    if (!is_there || self.may_hold_missing(node, within))
                        && !self.is_read_told(node, names, within)
                    {
                        return true;
                    }
                }
                SyntaxKind::Identifier => {
                    if self.may_name_missing(node, names, within) {
                        return true;
                    }
                }
                SyntaxKind::CallExpression => {
                    let callee = skip_parentheses(ast, node.expression(ast));
                    let may = if self.is_builtin_member(callee) {
                        self.may_reduce_to_missing(node, callee, names, within)
                    } else {
                        !self.is_global(callee)
                            && !self.is_function_of_caller(callee, within)
                            && self.may_return_missing(node, callee, names, within)
                    };
                    if may {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Whether what the call `call` of `callee`, a function of the program, gives
    /// may be missing.
    fn may_return_missing(
        &mut self,
        call: Node,
        callee: Node,
        names: usize,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let functions = self.functions_called(callee);
        let (Some(&[function]), Some(names)) = (functions.as_deref(), names.checked_sub(1)) else {
            return true;
        };
        let is_given = call
            .arguments(ast)
            .iter()
            .all(|argument| !self.may_be_missing_by(argument, names, within));
        let mut within = within.clone();
        within.push((function, is_given));
        let lacking = within.iter().filter(|&&(_, is_given)| !is_given).count();
        let run = (function, is_given, lacking);
        // (What a call of itself gives is missing only where another `return` is.)
        if self.writers.asked_returns.contains(&run) {
            self.writers.is_assumed = true;
            return false;
        }
        let asked = (function, names, within);
        if let Some(&known) = self.writers.missing.get(&asked) {
            return known;
        }
        self.writers.asked_returns.push(run);
        let may = !self.pay_walk(function) || self.may_give_back_missing(function, names, &asked.2);
        self.writers.asked_returns.pop();
        if may && self.writers.is_assumed {
            self.forget_what_is_there();
        }
        self.writers.is_assumed &= !self.writers.asked_returns.is_empty();
        self.writers.missing.insert(asked, may);
        may
    }

    /// Forgets each value that is told to be there: by what is so no more.
    fn forget_what_is_there(&mut self) {
        self.writers.missing.retain(|_, &mut may| may);
        self.writers.told.retain(|_, &mut is_told| !is_told);
    }

    /// Whether the call `call` of `callee`, a method of the prelude's, may give back what it
    /// was given to start from (`reduce`), and that may be missing. (Not what its callback
    /// gives: I-2526.)
    fn may_reduce_to_missing(
        &mut self,
        call: Node,
        callee: Node,
        names: usize,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let is_one = callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && matches!(callee.name(ast).text(ast), "reduce" | "reduceRight");
        let first = call.arguments(ast).iter().nth(1).filter(|_| is_one);
        first.is_some_and(|first| {
            names
                .checked_sub(1)
                .is_none_or(|names| self.may_be_missing_by(first, names, within))
        })
    }

    /// Whether `callee` is a function that the caller of the guard gave, itself or as a
    /// member of an object: it gives what its type says.
    fn is_function_of_caller(&mut self, callee: Node, within: &Within) -> bool {
        let ast = self.ast;
        let mut at = callee;
        while at.kind(ast) == SyntaxKind::PropertyAccessExpression && self.is_of_declared_member(at)
        {
            at = skip_parentheses(ast, at.expression(ast));
        }
        if !self.is_given_by_caller(at, within) {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(at);
        if self.checker.is_symbol_assigned(symbol) || self.is_parameter_given_by_itself(at, within)
        {
            return false;
        }
        at == callee
            || !self.may_put_into(callee.expression(ast), within)
                && !self.is_method_of_program(callee)
    }

    /// Whether a `return` of `function` may give what is missing.
    fn may_give_back_missing(&mut self, function: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let body = function.body(ast);
        let mut returned = Vec::new();
        if is_block(ast, body) {
            for_each_return_statement(ast, body, |statement| {
                returned.push(statement.expression(ast));
                false
            });
        } else {
            returned.push(body);
        }
        returned
            .into_iter()
            .any(|value| value.is_nil() || self.may_be_missing_by(value, names, within))
    }

    /// Whether the access `node` is of a member that its object's type names, not
    /// of one that an index reads.
    pub(super) fn is_of_declared_member(&self, node: Node) -> bool {
        let facts = self.checker.typed_facts().expression(node);
        facts
            .and_then(|facts| facts.symbol)
            .is_some_and(|member| member != SymbolId::NIL)
    }

    /// [`Self::may_be_missing`] of the name `name`, through at most `names`: asked
    /// once, as each value given to it asks of the names before it.
    fn may_name_missing(&mut self, name: Node, names: usize, within: &Within) -> bool {
        let asked = (name, names, within.clone());
        if let Some(&known) = self.writers.missing.get(&asked) {
            return known;
        }
        let may = self.may_name_missing_now(name, names, within);
        self.writers.missing.insert(asked, may);
        may
    }

    fn may_name_missing_now(&mut self, name: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(name);
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || !self.pay(1) {
            return true;
        }
        let is_assigned = self.checker.is_symbol_assigned(symbol);
        if !is_assigned && !self.may_declare_missing(declaration, names, within) {
            return false;
        }
        if is_assigned && self.may_a_function_give_missing(name, symbol, names, within) {
            return true;
        }
        let mut is_told = |rules: &mut Self, passed: Passed| match passed {
            Passed::Test(test, outcome) => {
                let is_told = rules.tells_there(test, outcome, What::Name(symbol));
                is_told.then_some(true)
            }
            Passed::Given(target) if target == declaration => {
                Some(!rules.may_declare_missing(declaration, names, within))
            }
            Passed::Given(target) if rules.is_name_of(target, symbol) => {
                Some(!rules.may_give_missing(target, names, within))
            }
            Passed::Given(_) | Passed::Called(_) | Passed::Grown(_) => None,
        };
        !self.is_told_before(name, !is_assigned, &mut is_told)
    }

    /// Whether what is assigned to `target`, a name, may be missing: not an element
    /// that a loop gives it, but one that was given what is missing.
    fn may_give_missing(&mut self, target: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let given = write_of(ast, target).filter(|write| {
            write.kind(ast) == SyntaxKind::BinaryExpression
                && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        });
        match given.zip(names.checked_sub(1)) {
            Some((write, names)) => self.may_be_missing_by(write.right(ast), names, within),
            None => {
                let around = target.parent(ast);
                around.kind(ast) != SyntaxKind::ForOfStatement
                    || around.initializer(ast) != target
                    || self.may_an_element_be_missing(around.expression(ast), within)
            }
        }
    }

    /// Whether another function than the one that reads `name` may give it a value
    /// that is missing, which no flow there passes.
    fn may_a_function_give_missing(
        &mut self,
        name: Node,
        symbol: SymbolId,
        names: usize,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        let mut around = function_around(ast, declaration);
        if around.is_nil() {
            around = self.root;
        }
        if !self.pay_walk(around) {
            return true;
        }
        let function = function_around(ast, name);
        uses_of(ast, around, name.text(ast))
            .into_iter()
            .any(|found| {
                is_assignment_target(ast, found)
                    && function_around(ast, found) != function
                    && self.is_name_of(found, symbol)
                    && self.may_give_missing(found, names, within)
            })
    }

    /// Whether what `declaration` gives its name may be missing.
    fn may_declare_missing(&mut self, declaration: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let is_named = declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
        match declaration.kind(ast) {
            SyntaxKind::Parameter if is_named => {
                let value = declaration.initializer(ast);
                within.contains(&(declaration.parent(ast), false))
                    || value.is_some()
                        && names
                            .checked_sub(1)
                            .is_none_or(|names| self.may_be_missing_by(value, names, within))
            }
            SyntaxKind::VariableDeclaration if is_named => {
                // (With none, its type says so.)
                if let Some(statement) = loop_of(ast, declaration) {
                    return statement.kind(ast) == SyntaxKind::ForOfStatement
                        && self.may_an_element_be_missing(statement.expression(ast), within);
                }
                let value = declaration.initializer(ast);
                value.is_some()
                    && names
                        .checked_sub(1)
                        .is_none_or(|names| self.may_be_missing_by(value, names, within))
            }
            SyntaxKind::BindingElement if is_named => {
                self.may_a_part_be_missing(declaration, within)
            }
            // (What a pattern takes apart may lack the part.)
            _ => true,
        }
    }

    /// Whether `tells` says yes of what each way to the read `read` passes last,
    /// of all that it says something of. A way from the start of a function that
    /// is written as a value goes on from there (`is_kept`: nothing assigns what is
    /// asked about).
    fn is_told_before(
        &mut self,
        read: Node,
        is_kept: bool,
        tells: &mut dyn FnMut(&mut Self, Passed) -> Option<bool>,
    ) -> bool {
        let ast = self.ast;
        let Some(from) = self.flow_of_root(read) else {
            return false;
        };
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        // Each node, with the function that it is in.
        let mut stack = vec![(from, function_around(ast, read))];
        while let Some((at, function)) = stack.pop() {
            if at.is_nil() || self.is_start(at) {
                let Some(before) = around(ast, function).filter(|_| is_kept) else {
                    return false;
                };
                stack.push((before, function_around(ast, function)));
                continue;
            }
            if !met.insert(at) {
                continue;
            }
            if met.len() % 16 == 1 && !self.pay(1) {
                return false;
            }
            if at.get_flow(ast).flags.intersects(FlowFlags::UNREACHABLE) {
                continue;
            }
            let passed = self.passed_at(at);
            match passed.and_then(|passed| tells(self, passed)) {
                Some(true) => {}
                Some(false) => return false,
                None => {
                    let before = self.flows_before(at).into_iter();
                    stack.extend(before.map(|before| (before, function)));
                }
            }
        }
        true
    }

    /// Whether the flow node `at` is the start of a function.
    fn is_start(&self, at: FlowNodeId) -> bool {
        at.get_flow(self.ast).flags.intersects(FlowFlags::START)
    }

    /// What a walk back meets at the flow node `at`, if it may tell something.
    fn passed_at(&self, at: FlowNodeId) -> Option<Passed> {
        let ast = self.ast;
        let data = at.get_flow(ast);
        let flags = data.flags;
        if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
            None
        } else if flags.intersects(FlowFlags::CONDITION) {
            let outcome = flags.intersects(FlowFlags::TRUE_CONDITION);
            Some(Passed::Test(data.node, outcome))
        } else if flags.intersects(FlowFlags::ASSIGNMENT) {
            Some(Passed::Given(past_marks(ast, data.node)))
        } else if flags.intersects(FlowFlags::ARRAY_MUTATION) {
            Some(Passed::Grown(data.node))
        } else if call_node_antecedent(data).is_some() {
            // (The pin's own node of a call that stands alone is beside this one.)
            Some(Passed::Called(data.node))
        } else {
            None
        }
    }

    /// Whether `node` is what is asked about.
    fn is_what(&mut self, node: Node, what: What<'_>) -> bool {
        match what {
            What::Name(symbol) => self.is_name_of(node, symbol),
            What::Read(row, part) => {
                let ast = self.ast;
                let node = past_casts(ast, node);
                is_access_expression(ast, node)
                    && !is_optional_chain(ast, node)
                    && self.part_read(node) == Some(part)
                    && self.is_read_of(node.expression(ast), row)
            }
        }
    }

    /// Whether what `what` says is there where `test` has the outcome `outcome`.
    fn tells_there(&mut self, test: Node, outcome: bool, what: What<'_>) -> bool {
        let ast = self.ast;
        let (test, outcome) = past_negations(ast, test, Some(outcome));
        let Some(outcome) = outcome else {
            return false;
        };
        match test.kind(ast) {
            SyntaxKind::Identifier => outcome && self.is_what(test, what),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if outcome && self.is_what(test, what) =>
            {
                true
            }
            SyntaxKind::BinaryExpression => {
                let is_logical = matches!(
                    test.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken
                );
                !is_logical
                    && sides(ast, test).into_iter().any(|(one, operator, other)| {
                        self.reads_member_of(one, what)
                            || equality(operator, outcome).is_some_and(|(is_equal, is_strict)| {
                                self.is_there_beside(one, what, (other, is_equal, is_strict))
                            })
                    })
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, test.expression(ast));
                let is_array_test = outcome
                    && callee.kind(ast) == SyntaxKind::PropertyAccessExpression
                    && callee.name(ast).text(ast) == "isArray"
                    && self.is_global(skip_parentheses(ast, callee.expression(ast)))
                    && test
                        .arguments(ast)
                        .first()
                        .is_some_and(|argument| self.is_what(argument, what));
                is_array_test || self.reads_member_of(test, what)
            }
            _ => self.reads_member_of(test, what),
        }
    }

    /// Whether what `what` says is there where `one`, that or its `typeof`, is equal to
    /// `other`, or (not `is_equal`) is not.
    fn is_there_beside(
        &mut self,
        one: Node,
        what: What<'_>,
        (other, is_equal, is_strict): (Node, bool, bool),
    ) -> bool {
        let ast = self.ast;
        let one = skip_parentheses(ast, one);
        if one.kind(ast) == SyntaxKind::TypeOfExpression {
            let kind = skip_parentheses(ast, other);
            return kind.kind(ast) == SyntaxKind::StringLiteral
                && (kind.text(ast) == "undefined") != is_equal
                && self.is_what(one.expression(ast), what);
        }
        nullish(ast, other).is_some_and(|is_null| !is_equal && !(is_null && is_strict))
            && self.is_what(one, what)
    }

    /// Whether `node`, which is evaluated, reads or calls a member of what `what` says,
    /// which throws where that is missing.
    fn reads_member_of(&mut self, node: Node, what: What<'_>) -> bool {
        let ast = self.ast;
        let mut at = past_casts(ast, node);
        let mut is_through = false;
        loop {
            if is_through && self.is_what(at, what) {
                return true;
            }
            let is_read =
                is_access_expression(ast, at) || at.kind(ast) == SyntaxKind::CallExpression;
            if !is_read && at.kind(ast) != SyntaxKind::TypeOfExpression {
                return false;
            }
            if is_read && is_optional_chain(ast, at) {
                return false;
            }
            is_through |= is_access_expression(ast, at);
            at = past_casts(ast, at.expression(ast));
        }
    }

    /// Whether every value of the expression `node` is an array, by its type.
    pub(super) fn is_array_value(&mut self, node: Node) -> bool {
        let Some(ty) = self.type_of(node) else {
            return false;
        };
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .all(|part| self.checker.is_array_or_tuple_type(part))
    }
}
