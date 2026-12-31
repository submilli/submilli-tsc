//! Whether a value that a guard's body reads by an index may be missing (I-2246,
//! PRF-213): `undefined`, though its type says not, so that what is read of it
//! throws (`const row = xs[3]; row.length`). A name is followed to the values it
//! may have where it is read, by the flow: each that is given to it on a way
//! there, but one that a test on the way tells to be there (`row !== undefined`,
//! `Array.isArray(row)`, `row.length`).
//!
//! Whether an index is within what it reads is asked in `bounds`, of the indices and
//! lengths that `least` follows, past what runs with no call (`hidden`), what a closure
//! steps (`steps`) and where the function is called (`calls`), by the one call that the read
//! is of (`runs`), by the length of another list (`lengths`), a number of the caller's
//! (`numbers`), what a method makes of a list (`gives`) or what one pattern writes
//! (`patterns`), as far as the types may be trusted (`trusted`); whether what is
//! there was given a missing value, in `stored`, of the stores that `search` finds and the
//! objects that `origins` tells apart, and by another type, in `wider`, where one object may
//! be of `both`; what a cast says of an object on the way there, in `through`; what a pattern
//! takes apart, in `parts`; what a mark or a cast says of a value that its type lets be missing,
//! in `marks`, and of a type parameter's, in `generics`; whether a function of the caller's may have
//! the object, in `reach` and `leaks`, and what of the caller's is run that no call names, in
//! `unseen`. Each answers with what the value may be, `undefined` or `null` (`lacks`), as a
//! test for the one tells nothing of the other.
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

mod both;
mod bounds;
mod calls;
mod generics;
mod gives;
mod hidden;
mod lacks;
mod leaks;
mod least;
mod lengths;
mod marks;
mod numbers;
mod origins;
mod parts;
mod patterns;
mod reach;
mod runs;
mod search;
mod steps;
mod stored;
mod through;
mod trusted;
mod unseen;
mod wider;

pub(super) use bounds::{Apart, Held, OwnShortened, Shortened, Shorteners, root_of};
pub(super) use hidden::{Hidden, Unshown};
pub(super) use lacks::{Given, Lacks};
pub(super) use least::{Added, Answers, Ends};
pub(super) use lengths::Lengths;
pub(super) use parts::Fields;
pub(super) use reach::Reached;
pub(super) use runs::Runs;
pub(super) use search::Implicit;
pub(super) use steps::Steps;
pub(super) use stored::Stores;

use rustc_hash::{FxHashMap, FxHashSet};

use bounds::{Part, Row};

use super::Rules;
use super::members::{past_casts, past_marks, past_negations, turned_over, uses_of, write_of};
use super::throws::Within;
use crate::asserted::tests_asserted;
use crate::ast::{
    Ast, for_each_return_statement, get_containing_function, get_function_flags,
    get_immediately_invoked_function_expression, is_access_expression, is_assignment_target,
    is_block, is_node_descendant_of, is_optional_chain, skip_parentheses,
};
use crate::prelude::{
    FlowFlags, FlowNodeId, FunctionFlags, Name, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId, call_node_antecedent, get_flow_node_of_node,
};
use calls::place_of;
use lacks::Lack;
use least::loop_of;

/// The names, each given what the one before it is, of which it is asked whether
/// the value may be missing.
pub(super) const NAMES: usize = 8;

/// The functions, each asked of what the one before it gives back, that are followed: past
/// them, what one gives may be missing.
const RUNS: usize = 32;

/// `within` where `function` is run in it, by `call` if that is told: the guard, and those whose
/// parameters are read there, which are around it.
fn within_run(
    ast: &Ast,
    (function, given): (Node, Given),
    call: Option<Node>,
    within: &Within,
) -> Within {
    let guard = within.iter().take(1);
    let around = within
        .iter()
        .skip(1)
        .filter(|&&(one, _)| one != function && is_node_descendant_of(ast, function, one));
    let mut run: Vec<(Node, Given)> = guard.chain(around).copied().collect();
    run.push((function, given));
    within.running(ast, run, call)
}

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
    /// The clauses of a `switch` that it goes to.
    Case(Case),
}

/// The clauses of the `switch` `statement` from `start` up to `end`; past them all, where
/// there are none.
#[derive(Clone, Copy)]
struct Case {
    statement: Node,
    start: i32,
    end: i32,
}

impl Passed {
    /// Where it is run.
    const fn node(self) -> Node {
        match self {
            Self::Test(node, _) | Self::Given(node) | Self::Called(node) | Self::Grown(node) => {
                node
            }
            Self::Case(case) => case.statement,
        }
    }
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
    /// Whether the value of `node` may be missing though its type says not: what an index
    /// reads that an array, a string or an index signature does not have, by a name given it
    /// too, through at most [`NAMES`] of them, or by the parameter of a function that is called
    /// with it.
    pub(super) fn may_be_missing(&mut self, node: Node, within: &Within) -> bool {
        self.lacks_of(node, within).any()
    }

    /// What the value of `node` may be then: `undefined`, `null` or either.
    pub(super) fn lacks_of(&mut self, node: Node, within: &Within) -> Lacks {
        self.lacks_by(node, NAMES, within)
    }

    /// [`Self::lacks_of`], through at most `names` names.
    fn lacks_by(&mut self, node: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let mut lacks = Lacks::NONE;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if lacks == Lacks::EITHER {
                break;
            }
            if let Some(marked) = self.marked_within(node) {
                let hidden = self.lacks_marked(marked, names, within);
                lacks = lacks | hidden.without(self.lacks_by_type(node));
                continue;
            }
            let node = past_casts(ast, node);
            let said = self.lacks_by_type(node);
            let own = match node.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    stack.extend([node.when_true(ast), node.when_false(ast)]);
                    continue;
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
                    // (What is there is the value of a `??`.)
                    let left = node.left(ast);
                    let is_left = node.operator_token(ast).kind(ast)
                        == SyntaxKind::QuestionQuestionToken
                        && !self.is_nullable(left)
                        && !self.lacks_by(left, names, within).any();
                    stack.extend(Some(node.right(ast)).filter(|_| !is_left));
                    stack.extend(Some(left).filter(|_| !is_right));
                    continue;
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    self.lacks_read(node, names, within)
                }
                SyntaxKind::Identifier => self.lacks_of_name(node, names, within),
                SyntaxKind::CallExpression => self.lacks_of_call(node, names, within),
                _ => Lacks::NONE,
            };
            lacks = lacks | own.without(said);
        }
        lacks
    }

    /// Whether an optional chain that `node` is, or is of, ends before it: what a `?.` of it is
    /// written on may be missing, though its type says not (`xs[5]?.r`, a `string[]` by its type).
    fn may_chain_end(&mut self, node: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let mut links = Vec::new();
        let mut at = node;
        while is_optional_chain(ast, at) {
            links.push(at);
            at = at.expression(ast);
        }
        // (From the first: past it, what each reads is asked alone, where none before it ended.)
        links.into_iter().rev().any(|link| {
            let of = link.expression(ast);
            link.question_dot_token(ast).is_some()
                && if !is_optional_chain(ast, of) {
                    self.lacks_by(of, names, within).any()
                } else {
                    let lacks = if of.kind(ast) == SyntaxKind::CallExpression {
                        self.lacks_run(of, names, within)
                    } else {
                        self.lacks_linked(of, names, within)
                    };
                    lacks.without(self.lacks_by_type(of)).any()
                }
        })
    }

    /// What the access `node` may read that is missing, but what a test on each way there tells
    /// that it does not.
    fn lacks_read(&mut self, node: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let ended = Lacks::UNDEFINED
            .when(is_optional_chain(ast, node) && self.may_chain_end(node, names, within));
        ended | self.lacks_linked(node, names, within)
    }

    /// [`Self::lacks_read`], where no chain that it is of ends before it.
    fn lacks_linked(&mut self, node: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        // (`xs.length`.)
        if self.is_builtin_member(node) {
            return Lacks::NONE;
        }
        let is_there = self.is_of_declared_member(node) && !self.is_stranger(node.expression(ast))
            || self.is_within_bounds(node, within)
            || self.is_by_key_of_union(node, names, within);
        let lacks = Lacks::UNDEFINED.when(!is_there)
            | self.lacks_held(node, within)
            | self.lacks_moved(node, within);
        let lacks = lacks.without(self.lacks_by_type(node));
        if lacks.any() {
            self.lacks_untold(node, names, lacks, within)
        } else {
            lacks
        }
    }

    /// What the call `call` may give that is missing.
    fn lacks_of_call(&mut self, call: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let ended = Lacks::UNDEFINED
            .when(is_optional_chain(ast, call) && self.may_chain_end(call, names, within));
        ended | self.lacks_run(call, names, within)
    }

    /// [`Self::lacks_of_call`], where it is run.
    fn lacks_run(&mut self, call: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        if self.is_builtin_member(callee) {
            let is_one = bounds::method_of(ast, call)
                .is_some_and(|method| bounds::GIVES_ONE.contains(&method));
            let of = callee.expression(ast);
            return if is_one && self.is_array_value(of) {
                self.lacks_of_elements(of, within)
            } else if bounds::method_of(ast, call) == Some("get")
                && self.is_collection(past_casts(ast, of))
            {
                self.lacks_of_value(call, of, within)
            } else {
                self.lacks_reduced(call, callee, names, within)
            };
        }
        if self.is_global(callee) || self.is_function_of_caller(callee, within) {
            return Lacks::NONE;
        }
        let functions = self.functions_called(callee);
        let (Some(&[function]), Some(names)) = (functions.as_deref(), names.checked_sub(1)) else {
            return self.lacks_unknown();
        };
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let given = self.given_to(function, &arguments, names, within);
        let lacks = self.lacks_of_function((function, given), None, names, &within.of_any());
        if !lacks.any() {
            return lacks;
        }
        // (What it reads may be there by what is told before this call alone.)
        let told = self.where_told(function, call, within, |rules, call| {
            rules.lacks_of_function((function, given), Some(call), names, within)
        });
        told.map_or(lacks, |told| lacks & told)
    }

    /// What `function` is given by a call with `arguments`.
    fn given_to(
        &mut self,
        function: Node,
        arguments: &[Node],
        names: usize,
        within: &Within,
    ) -> Given {
        let ast = self.ast;
        let parameters: Vec<Node> = function.parameters(ast).iter().collect();
        let mut given = Given::THERE;
        for (place, &argument) in arguments.iter().enumerate() {
            if argument.kind(ast) == SyntaxKind::SpreadElement {
                // (Each past it is one of its elements.)
                let lacks = self.lacks_of_elements(argument.expression(ast), within);
                for place in place..parameters.len().max(place) {
                    given.add(place, lacks);
                }
                break;
            }
            let lacks = self.lacks_given(argument, parameters.get(place).copied(), names, within);
            given.add(place, lacks);
        }
        given
    }

    /// [`Self::given_to`], of a call that `within` runs.
    pub(super) fn given_by_call(
        &mut self,
        function: Node,
        arguments: &[Node],
        within: &Within,
    ) -> Given {
        self.given_to(function, arguments, NAMES, within)
    }

    /// What `argument` may be that the type of `parameter`, a parameter or another name which it is
    /// given to, does not say: one of any type says nothing (`x!` of a `x: T`), where the
    /// argument's own type may.
    fn lacks_given(
        &mut self,
        argument: Node,
        parameter: Option<Node>,
        names: usize,
        within: &Within,
    ) -> Lacks {
        let lacks = self.lacks_by(argument, names, within);
        if !self.is_nullable(argument) {
            return lacks;
        }
        let ty = parameter
            .map(|parameter| parameter.symbol(self.ast))
            .filter(|&symbol| symbol != SymbolId::NIL)
            .map(|symbol| self.checker.get_type_of_symbol(symbol));
        let Some(ty) = ty.filter(|&ty| self.is_untold_type(ty)) else {
            return lacks;
        };
        let marked = self.lacks_marked(argument, names, within);
        lacks | marked.without(self.lacks_typed(ty))
    }

    /// What `function`, which is given what `given` says, may give that is missing where `call`
    /// runs it; where any may, if none is told.
    fn lacks_of_function(
        &mut self,
        (function, given): (Node, Given),
        call: Option<Node>,
        names: usize,
        within: &Within,
    ) -> Lacks {
        let within = within_run(self.ast, (function, given), call, within);
        let lacking = within.iter().filter(|(_, given)| !given.is_there()).count();
        let run = (function, given, lacking, within.runs.clone());
        // (What a call of itself gives is missing only where another `return` is.)
        if self.writers.asked_returns.contains(&run) {
            self.writers.is_assumed = true;
            return Lacks::NONE;
        }
        if self.writers.asked_returns.len() >= RUNS {
            return Lacks::EITHER;
        }
        let asked = (function, names, within);
        if let Some(&known) = self.writers.missing.get(&asked) {
            return known;
        }
        self.writers.asked_returns.push(run);
        let lacks = if self.pay_walk(function) {
            self.lacks_given_back(function, names, &asked.2)
        } else {
            Lacks::EITHER
        };
        self.writers.asked_returns.pop();
        if lacks.any() && self.writers.is_assumed {
            self.forget_what_is_there();
        }
        self.writers.is_assumed &= !self.writers.asked_returns.is_empty();
        self.writers.missing.insert(asked, lacks);
        lacks
    }

    /// Forgets each value that is told not to be missing, or to be one of the two alone: by what
    /// is so no more.
    fn forget_what_is_there(&mut self) {
        self.writers.forget_what_is_there();
        if let Some(apart) = &mut self.writers.apart {
            apart.forget_what_is_there();
        }
    }

    /// What the call `call` of `callee`, a method of the prelude's, may give back that is missing:
    /// what it was given to start from, or what its callback gives (`reduce`); the first element of
    /// a list, where it is given none.
    fn lacks_reduced(&mut self, call: Node, callee: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let is_one = callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && matches!(callee.name(ast).text(ast), "reduce" | "reduceRight");
        if !is_one {
            return Lacks::NONE;
        }
        let Some(names) = names.checked_sub(1) else {
            return self.lacks_unknown();
        };
        let of = callee.expression(ast);
        let mut arguments = call.arguments(ast).iter();
        let (function, first) = (arguments.next(), arguments.next());
        // (With none to start from, an empty list throws, and another gives its first.)
        let start = match first {
            Some(first) => self.lacks_by(first, names, within),
            None => self.lacks_of_elements(of, within),
        };
        let Some(function) = function.map(|one| skip_parentheses(ast, one)) else {
            return start;
        };
        let run = match function.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => Some(vec![function]),
            _ => self.functions_called(function),
        };
        // (One that the caller gives gives what its type says.)
        let Some(run) = run else {
            let is_callers = self.is_function_of_caller(function, within);
            return if is_callers {
                start
            } else {
                start | self.lacks_unknown()
            };
        };
        let given = Given::each(start | self.lacks_of_elements_given(of, within));
        run.into_iter().fold(start, |lacks, function| {
            lacks | self.lacks_of_function((function, given), None, names, within)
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
        if self.checker.is_symbol_assigned(symbol) || self.is_given_by_itself(symbol, within) {
            return false;
        }
        at == callee
            || !self.may_put_into(callee.expression(ast), within)
                && !self.is_method_of_program(callee)
    }

    /// What a `return` of `function` may give that is missing.
    fn lacks_given_back(&mut self, function: Node, names: usize, within: &Within) -> Lacks {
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
        let mut lacks = Lacks::NONE;
        for value in returned {
            lacks = lacks
                | if value.is_nil() {
                    Lacks::UNDEFINED
                } else {
                    self.lacks_by(value, names, within)
                };
        }
        lacks
    }

    /// Whether the access `node` is of a member that its object's type names, not
    /// of one that an index reads.
    pub(super) fn is_of_declared_member(&self, node: Node) -> bool {
        let facts = self.checker.typed_facts().expression(node);
        facts
            .and_then(|facts| facts.symbol)
            .is_some_and(|member| member != SymbolId::NIL)
    }

    /// [`Self::lacks_by`] of the name `name`: asked once, as each value given to it asks of the
    /// names before it.
    fn lacks_of_name(&mut self, name: Node, names: usize, within: &Within) -> Lacks {
        let asked = (name, names, within.clone());
        if let Some(&known) = self.writers.missing.get(&asked) {
            return known;
        }
        let lacks = self.lacks_of_name_now(name, names, within);
        self.writers.missing.insert(asked, lacks);
        lacks
    }

    fn lacks_of_name_now(&mut self, name: Node, names: usize, within: &Within) -> Lacks {
        let symbol = self.checker.get_resolved_symbol(name);
        // (Its type says what it is.)
        if symbol == self.checker.undefined_symbol {
            return Lacks::NONE;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || !self.pay(1) {
            return Lacks::EITHER;
        }
        let declared = self.lacks_declared(declaration, names, within);
        let is_assigned = self.checker.is_symbol_assigned(symbol);
        let mut given: Vec<(Node, Lacks)> = Vec::new();
        let mut elsewhere = Lacks::NONE;
        if is_assigned {
            match self.lacks_assigned(name, symbol, names, within) {
                Some((here, others)) => (given, elsewhere) = (here, others),
                None => return Lacks::EITHER,
            }
        }
        let may_be = declared | given.iter().map(|&(_, lacks)| lacks).collect();
        let mut lacks = elsewhere;
        for lack in Lack::EACH {
            if !may_be.has(lack) || lacks.has(lack) {
                continue;
            }
            let is_told =
                self.is_told_before(name, !is_assigned, &mut |rules, passed| match passed {
                    Passed::Test(test, outcome) => {
                        let is_told = rules.tells_there(test, outcome, (What::Name(symbol), lack));
                        is_told.then_some(true)
                    }
                    Passed::Given(target) if target == declaration => Some(!declared.has(lack)),
                    Passed::Given(target) if rules.is_name_of(target, symbol) => {
                        let known = given.iter().find(|&&(one, _)| one == target);
                        let lacks = match known {
                            Some(&(_, lacks)) => lacks,
                            None => rules.lacks_assigned_to(target, names, within),
                        };
                        Some(!lacks.has(lack))
                    }
                    Passed::Given(_) | Passed::Called(_) | Passed::Grown(_) | Passed::Case(_) => {
                        None
                    }
                });
            lacks = lacks | Lacks::only(lack).when(!is_told);
        }
        lacks
    }

    /// What is assigned to `target`, a name, may be: not an element that a loop gives it, but one
    /// that was given what is missing.
    fn lacks_assigned_to(&mut self, target: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let given = write_of(ast, target).filter(|write| {
            write.kind(ast) == SyntaxKind::BinaryExpression
                && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        });
        if let Some(write) = given {
            return match names.checked_sub(1) {
                Some(names) => {
                    let symbol = self.symbol_named(target);
                    let declaration =
                        symbol.map(|symbol| self.checker.sym(symbol).value_declaration);
                    let declaration = declaration.filter(|declaration| declaration.is_some());
                    self.lacks_given(write.right(ast), declaration, names, within)
                }
                None => self.lacks_unknown(),
            };
        }
        let around = target.parent(ast);
        let is_of_loop =
            around.kind(ast) == SyntaxKind::ForOfStatement && around.initializer(ast) == target;
        if is_of_loop {
            self.lacks_of_elements(around.expression(ast), within)
        } else {
            self.lacks_unknown()
        }
    }

    /// What each assignment to the name `symbol` may give it that is missing: those of the function
    /// that reads it by `name`, and of all others together, which no flow there passes. None where
    /// they are not told.
    fn lacks_assigned(
        &mut self,
        name: Node,
        symbol: SymbolId,
        names: usize,
        within: &Within,
    ) -> Option<(Vec<(Node, Lacks)>, Lacks)> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        let mut around = function_around(ast, declaration);
        if around.is_nil() {
            around = self.root;
        }
        if !self.pay_walk(around) {
            return None;
        }
        let function = function_around(ast, name);
        let mut here = Vec::new();
        let mut others = Lacks::NONE;
        for found in uses_of(ast, around, name.text(ast)) {
            // (`(r satisfies T) = e`.)
            let mut written = found;
            while wider::is_written_on(ast, written.parent(ast)) {
                written = written.parent(ast);
            }
            let is_assigned =
                is_assignment_target(ast, found) || is_assignment_target(ast, written);
            if !is_assigned || !self.is_name_of(found, symbol) {
                continue;
            }
            let lacks = self.lacks_assigned_to(found, names, within);
            if function_around(ast, found) == function {
                here.push((found, lacks));
            } else {
                others = others | lacks;
            }
        }
        Some((here, others))
    }

    /// What `declaration` may give its name that is missing.
    fn lacks_declared(&mut self, declaration: Node, names: usize, within: &Within) -> Lacks {
        let ast = self.ast;
        let is_named = declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
        let by_value = |rules: &mut Self, value: Node| match names.checked_sub(1) {
            Some(names) => rules.lacks_given(value, Some(declaration), names, within),
            None => rules.lacks_unknown(),
        };
        match declaration.kind(ast) {
            // (The list of the rest is there.)
            SyntaxKind::Parameter if is_named && declaration.dot_dot_dot_token(ast).is_some() => {
                Lacks::NONE
            }
            SyntaxKind::Parameter if is_named => {
                let function = declaration.parent(ast);
                let lacks = place_of(ast, function, declaration)
                    .into_iter()
                    .flat_map(|place| {
                        within
                            .iter()
                            .filter(|(run, _)| *run == function)
                            .map(move |(_, given)| given.at(place))
                    })
                    .collect::<Lacks>()
                    | self.lacks_given_by_itself(declaration, within);
                let value = declaration.initializer(ast);
                if value.is_nil() {
                    return lacks;
                }
                // (A default is there in the place of `undefined`.)
                lacks.without(Lacks::UNDEFINED) | by_value(self, value)
            }
            SyntaxKind::VariableDeclaration if is_named => {
                // (With none, its type says so.)
                if let Some(statement) = loop_of(ast, declaration) {
                    return if statement.kind(ast) == SyntaxKind::ForOfStatement {
                        self.lacks_of_elements(statement.expression(ast), within)
                    } else {
                        Lacks::NONE
                    };
                }
                let value = declaration.initializer(ast);
                if value.is_some() {
                    by_value(self, value)
                } else {
                    Lacks::NONE
                }
            }
            SyntaxKind::BindingElement if is_named => {
                self.lacks_of_part(declaration, names, within)
            }
            // (What a pattern takes apart may lack the part.)
            _ => self.lacks_unknown(),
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
            let (passed, told) = match self.passed_at(at) {
                Some(passed) => (Some(passed), tells(self, passed)),
                None => self.told_by_asserted(at, tells).unzip(),
            };
            match told {
                // (What is told before a function that is run again is of its first run.)
                Some(true)
                    if !is_kept
                        && passed.is_some_and(|passed| self.is_out_of_run(passed.node(), read)) =>
                {
                    return false;
                }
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

    /// What `tells` says of a test of the condition that the call whose flow node is
    /// `at` asserts, with the test: nothing where it says something of the call itself.
    fn told_by_asserted(
        &mut self,
        at: FlowNodeId,
        tells: &mut dyn FnMut(&mut Self, Passed) -> Option<bool>,
    ) -> Option<(Passed, bool)> {
        let ast = self.ast;
        let data = at.get_flow(ast);
        let condition = self.condition_asserted(data)?;
        // (The call is run past its condition, and has a flow node of its own before.)
        if tells(self, Passed::Called(data.node)).is_some() {
            return None;
        }
        let tests = tests_asserted(ast, condition);
        tests.into_iter().rev().find_map(|(test, outcome)| {
            let passed = Passed::Test(test, outcome);
            tells(self, passed).map(|told| (passed, told))
        })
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
        } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            let switch = data.as_flow_switch_clause_data(ast);
            Some(Passed::Case(Case {
                statement: switch.switch_statement,
                start: switch.clause_start,
                end: switch.clause_end,
            }))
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

    /// Whether what `what` says is not what `lack` is where `test` has the outcome `outcome`.
    fn tells_there(&mut self, test: Node, outcome: bool, (what, lack): (What<'_>, Lack)) -> bool {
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
                                self.is_there_beside(
                                    one,
                                    (what, lack),
                                    (other, is_equal, is_strict),
                                )
                            })
                    })
            }
            SyntaxKind::CallExpression => {
                self.is_array_test(test, outcome, what) || self.reads_member_of(test, what)
            }
            _ => self.reads_member_of(test, what),
        }
    }

    /// Whether `test`, of the outcome `outcome`, tells by `Array.isArray` that what `what` says
    /// is an array.
    fn is_array_test(&mut self, test: Node, outcome: bool, what: What<'_>) -> bool {
        let ast = self.ast;
        let (test, Some(true)) = past_negations(ast, test, Some(outcome)) else {
            return false;
        };
        if test.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let callee = skip_parentheses(ast, test.expression(ast));
        callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && callee.name(ast).text(ast) == "isArray"
            && self.is_global(skip_parentheses(ast, callee.expression(ast)))
            && test
                .arguments(ast)
                .first()
                .is_some_and(|argument| self.is_what(argument, what))
    }

    /// Whether what `what` says is not what `lack` is where `one`, that or its `typeof`, is
    /// equal to `other`, or (not `is_equal`) is not.
    fn is_there_beside(
        &mut self,
        one: Node,
        (what, lack): (What<'_>, Lack),
        (other, is_equal, is_strict): (Node, bool, bool),
    ) -> bool {
        let ast = self.ast;
        let one = skip_parentheses(ast, one);
        if one.kind(ast) == SyntaxKind::TypeOfExpression {
            let kind = skip_parentheses(ast, other);
            return kind.kind(ast) == SyntaxKind::StringLiteral
                && (kind.text(ast) == lack.kind()) != is_equal
                && self.is_what(one.expression(ast), what);
        }
        nullish(ast, other)
            .is_some_and(|is_null| !is_equal && (!is_strict || is_null == (lack == Lack::Null)))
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
