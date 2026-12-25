//! The type predicates a program writes (PRF-006, D-1012), rules of the
//! layer after the check (D-231), which only add their errors in `submilli`
//! mode. TypeScript types what a caller reads by the predicate a function
//! writes and holds the function's body to nothing; these rules hold it:
//!
//! - **a type guard's `true`** (row `user-predicates`, the operator's O-43;
//!   STC0082): where a guard `x is T` (or `this is T`) returns `true`, the
//!   body has narrowed the value to `T`;
//! - **a type guard's `false`** (row `guard-false-branch`, O-138; STC0083):
//!   where it returns `false`, the value is none of `T`, as TypeScript
//!   takes `T` out of the caller's type there. And a call of a union of
//!   guards of different types, whose `false` is one guard's alone while
//!   TypeScript takes every guard's type out;
//! - **an assertion's return** (row `assertion-predicates`, O-139;
//!   STC0084): on every path where a function `asserts x is T` (or `asserts
//!   x`) returns, the value has been narrowed to `T` (or is truthy);
//! - **a guard TypeScript infers** (row `inferred-guard-default`, O-207;
//!   STC0088) that its body does not show: of a parameter with a default, or
//!   of a returned condition that holds an `&&=`.
//!
//! They ask what `getTypePredicateFromBody` asks to infer a guard, of the
//! written type and of each `return`: the flow type of the parameter where
//! the returned condition is true, and where it is false of a value that
//! was a `T`, which must be `never`. So a guard TypeScript infers holds, and
//! so do ones it does not infer though they are exact: of several
//! `return`s, of `this`, of a type wider than the one the body tests that
//! the parameter's type makes the same (`x !== undefined` of a `number |
//! string | undefined` at `x is number | string`). Where the value's own
//! type shows nothing, the body's tests of its members may ([`members`]):
//! `typeof v.name === "string"` of a `v is { name: string }`. A body whose
//! narrowing may itself be wrong shows nothing ([`trust`]).
//!
//! A parameter the body assigns, or that has a default, is another value
//! than the caller's argument, so its tests say nothing of it: a guard or
//! an assertion of one is an error of its row.
//!
//! The relation of two function types is the checker's
//! (`hook_predicates`): a guard taken at a guard of a wider type, a
//! function of no assertion taken at an assertion's type.
//!
//! What they do not own: a function the pin reports an error in; a function
//! of no body (an overload's
//! signature, held at its implementation; an interface's method; a
//! package's or the prelude's declaration, which is trusted, D-296). The
//! lowering lowers a function any of them rejects as TypeScript means it, so
//! their errors cover none of it (`front_end`'s `UNCOVERING`).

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

mod members;
mod trust;
mod writers;

use rustc_hash::FxHashSet;
use submilli_front_end::compiler_error::CompilerFailure;

use members::{Members, Unread, Unshown};
use trust::{Doubt, Trust, Used, is_and_assignment, parameter_at};
use writers::Writers;

use crate::ast::{
    Ast, for_each_return_statement, is_block, is_class_like, is_function_like,
    is_logical_or_coalescing_assignment_expression, is_node_descendant_of, is_static,
    skip_parentheses,
};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    Checker, FlowFlags, FlowNodeId, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId,
    SyntaxKind, TypeFacts, TypeFlags, TypeId, TypePredicateId, TypePredicateKind,
    get_flow_node_of_node,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;
use crate::this_construct::instance_of_class;

/// A range of a source file: its start and end.
type Range = (i32, i32);

/// The work the rules do for a program at most, beside
/// [`WORK_OF_A_BYTE`] for each byte of its sources: a flow walk costs a
/// 64th of the length of the function it is within, and [`WALK`]; a
/// comparison of two unions, a quarter of the pairs of their members. Past
/// it a predicate cannot be checked, which is an error.
const WORK: usize = 1 << 24;
const WORK_OF_A_BYTE: usize = 64;
const WALK: usize = 4;
/// The parts of a type a repair looks at before it offers a cast to it.
const CAST_PARTS: usize = 64;

/// The STC0082, STC0083, STC0084 and STC0088 errors of the caller's
/// sources, in the caller's order and by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut diagnostics = Vec::new();
    let mut allowance = files.roots().fold(WORK, |work, root| {
        let length = usize::try_from(root.end(ast)).unwrap_or(0);
        work.saturating_add(length.saturating_mul(WORK_OF_A_BYTE))
    });
    let mut writers = Writers::default();
    let mut trust = Trust::default();
    for root in files.roots() {
        let mut rules = Rules {
            checker: &mut *checker,
            ast,
            files,
            pin_errors,
            root,
            found: Vec::new(),
            writers: &mut writers,
            trust: &mut trust,
            allowance: &mut allowance,
        };
        // The functions whose predicate, if any, TypeScript infers, and
        // whether the file has an `&&=`, without which only one of a
        // parameter with a default may be wrong.
        let mut unwritten = Vec::new();
        let mut assigns = false;
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            match node.kind(ast) {
                SyntaxKind::TypePredicate => rules.predicate(node)?,
                SyntaxKind::CallExpression => rules.call(node),
                SyntaxKind::BinaryExpression => assigns |= is_and_assignment(ast, node),
                SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::MethodDeclaration
                    if node.type_(ast).is_nil() && node.body(ast).is_some() =>
                {
                    unwritten.push(node);
                }
                _ => {}
            }
        }
        for function in unwritten {
            rules.inferred_guard(function, assigns)?;
        }
        let mut found = rules.found;
        found.sort_by_key(|finding| finding.at);
        for finding in found {
            let mut diagnostic = Diagnostic::stc(
                finding.code,
                files.span(root, finding.at.0, finding.at.1)?,
                finding.message,
            )
            .with_note(finding.repair);
            for ((start, end), text) in finding.paths {
                diagnostic = diagnostic.with_related(files.span(root, start, end)?, text);
            }
            diagnostics.push(diagnostic);
        }
    }
    Ok(diagnostics)
}

/// A finding: where it is reported, its texts, and the places in the body
/// that break the predicate, each with what the value is there.
struct Finding {
    code: Stc,
    at: Range,
    message: String,
    repair: String,
    paths: Vec<(Range, String)>,
}

/// The value a predicate names, in the body of the function that writes it.
#[derive(Clone)]
struct Subject {
    /// As a message names it: the parameter's name, or `this`.
    name: String,
    /// The node the flow walk narrows: the parameter's name, or a `this`
    /// of the body (none where the body has none, which narrows nothing).
    reference: Option<Node>,
    /// The value's type at the function's start.
    declared: TypeId,
}

/// A place where a function returns.
struct Exit {
    /// The returned expression, if any.
    value: Option<Node>,
    /// The flow node before it.
    flow: FlowNodeId,
    at: Range,
}

/// Where a guard returns what its body does not test, each place with what
/// the value is there.
#[derive(Default)]
struct Returns {
    /// `true`, for a value it has not narrowed to its type.
    wide: Vec<(Range, String)>,
    /// `false`, for some values of its type.
    missed: Vec<(Range, String)>,
    /// What the first of `wide` leaves open.
    unshown: Option<Unshown>,
}

/// What a body reads of its value, read once a value's own type does not
/// tell; or what in the body writes a member.
type MembersRead = Option<Result<Members, Unread>>;

/// Whether the proof of a value's members took all the work one function
/// has.
fn is_spent(members: &MembersRead) -> bool {
    match members {
        Some(Ok(members)) => members.is_spent(),
        Some(Err(_)) | None => false,
    }
}

/// What ends the proof of a predicate with no answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Limit {
    /// The pin's flow analysis, in a function too large for it.
    Flow,
    /// The work of one function's member proof.
    Members,
    /// The work of the program's predicates ([`WORK`]).
    Program,
}

/// The rules over one file's functions.
struct Rules<'c, 'a, 's> {
    checker: &'c mut Checker<'a>,
    ast: &'s Ast,
    files: &'s Files<'s>,
    pin_errors: &'s Inners,
    root: Node,
    found: Vec<Finding>,
    /// The functions of the program known to write a property, or to write
    /// none.
    writers: &'s mut Writers,
    /// What the narrowing of the functions asked rests on.
    trust: &'s mut Trust,
    /// The work left of the program's, in the units of [`WORK`].
    allowance: &'s mut usize,
}

impl Rules<'_, '_, '_> {
    /// The range of `node`, from its first token.
    fn range(&self, node: Node) -> Range {
        (
            get_token_pos_of_node(self.ast, node, self.root, false),
            node.end(self.ast),
        )
    }

    /// Whether the pin reports an error in `node`.
    fn has_pin_error(&self, node: Node) -> Result<bool, CompilerFailure> {
        let (start, end) = self.range(node);
        Ok(self
            .pin_errors
            .any_within(self.files.span(self.root, start, end)?))
    }

    /// The errors of the predicate `node` a function writes as its result:
    /// of its own body, or of the implementation of the overload whose
    /// signature writes it.
    fn predicate(&mut self, node: Node) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        let written = node.parent(ast);
        if !matches!(
            written.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::MethodDeclaration
        ) || written.type_(ast) != node
            || self.has_pin_error(node)?
        {
            return Ok(());
        }
        let Some(function) = self.implementation(written) else {
            return Ok(());
        };
        // (What an error in the body types, the fixed program types
        // otherwise.)
        if self.has_pin_error(function)? {
            return Ok(());
        }
        self.checker.begin_query();
        let signature = self.checker.get_signature_from_declaration(written);
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL {
            return Ok(());
        }
        let (kind, index, ty, name) = {
            let predicate = self.checker.pred(predicate);
            (
                predicate.kind,
                predicate.parameter_index,
                predicate.t,
                predicate.parameter_name.clone(),
            )
        };
        let of_this = matches!(
            kind,
            TypePredicateKind::THIS | TypePredicateKind::ASSERTS_THIS
        );
        let asserts = matches!(
            kind,
            TypePredicateKind::ASSERTS_IDENTIFIER | TypePredicateKind::ASSERTS_THIS
        );
        let text = self.checker.type_predicate_to_string(predicate);
        let subject = if of_this {
            self.this_of(function)
        } else {
            match self.parameter_of(function, index) {
                Ok(subject) => subject,
                Err(reason) => {
                    self.replaced(node, function, asserts, &text, &name, reason);
                    return Ok(());
                }
            }
        };
        if let Some(doubt) = self.doubt(function) {
            self.doubted(node, asserts, &text, doubt);
        } else if asserts {
            self.assertion(node, function, &subject, ty, &text);
        } else {
            self.guard(node, function, &subject, ty, &text);
        }
        Ok(())
    }

    /// The function with a body that `written`, a declaration of a
    /// predicate, is held at: itself, or its symbol's implementation. None
    /// for a declaration nothing implements here (an abstract method, a
    /// `declare`d function).
    fn implementation(&mut self, written: Node) -> Option<Node> {
        let ast = self.ast;
        if written.body(ast).is_some() {
            return Some(written);
        }
        let symbol = written.symbol(ast);
        if symbol == SymbolId::NIL {
            return None;
        }
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| {
                declaration.kind(ast) == written.kind(ast) && declaration.body(ast).is_some()
            })
    }

    /// The parameter of `function` at `index` (`this` aside), or why its
    /// tests say nothing of the caller's argument.
    fn parameter_of(&mut self, function: Node, index: i32) -> Result<Subject, &'static str> {
        const NO_NAME: &str = "the implementation has no parameter of its own there to test";
        let ast = self.ast;
        let parameter = parameter_at(ast, function, index).ok_or(NO_NAME)?;
        let name = parameter.name(ast);
        if name.kind(ast) != SyntaxKind::Identifier || parameter.dot_dot_dot_token(ast).is_some() {
            return Err(NO_NAME);
        }
        if parameter.initializer(ast).is_some() {
            return Err(
                "the parameter has a default, so the body tests that value where the argument is `undefined`",
            );
        }
        let symbol = parameter.symbol(ast);
        if self.checker.is_symbol_assigned(symbol) {
            return Err(
                "the function assigns the parameter, so the body tests another value than the argument",
            );
        }
        Ok(Subject {
            name: name.text(ast).to_string(),
            reference: Some(name),
            declared: self.checker.get_type_of_symbol(symbol),
        })
    }

    /// The `this` of `function`: its declared `this` parameter's type, the
    /// one its context gives, or its class's.
    fn this_of(&mut self, function: Node) -> Subject {
        let ast = self.ast;
        let signature = self.checker.get_signature_from_declaration(function);
        let mut declared = self.checker.get_this_type_of_signature(signature);
        if declared.is_nil() {
            declared = self.checker.get_contextual_this_parameter_type(function);
        }
        let class = function.parent(ast);
        if declared.is_nil() && class.is_some() && is_class_like(ast, class) {
            let symbol = self.checker.get_symbol_of_declaration(class);
            declared = if is_static(ast, function) {
                self.checker.get_type_of_symbol(symbol)
            } else {
                let class = self.checker.get_declared_type_of_symbol(symbol);
                self.checker.ty(class).as_interface_type().this_type
            };
        }
        if declared.is_nil() {
            // (A defence: a `this` predicate is written in a class's or an
            // object literal's method.)
            declared = self.checker.unknown_type;
        }
        Subject {
            name: "this".to_string(),
            reference: this_within(ast, function),
            declared,
        }
    }

    /// The error of a predicate of a parameter the body does not test as
    /// the caller passed it, for `reason`: a guard's at its first `return`
    /// that may be `true`, an assertion's at the predicate.
    fn replaced(
        &mut self,
        node: Node,
        function: Node,
        asserts: bool,
        text: &str,
        name: &str,
        reason: &str,
    ) {
        let ast = self.ast;
        let returned = (!asserts).then(|| self.exits(function)).and_then(|exits| {
            exits.into_iter().find(|exit| {
                exit.value.is_some_and(|value| {
                    skip_parentheses(ast, value).kind(ast) != SyntaxKind::FalseKeyword
                })
            })
        });
        let (at, paths) = match returned {
            Some(exit) => (exit.at, self.written_at(node, text)),
            None => (self.range(node), Vec::new()),
        };
        self.found.push(Finding {
            code: if asserts {
                Stc::AssertionPredicate
            } else {
                Stc::UserPredicate
            },
            at,
            message: format!("the predicate `{text}` is of the caller's argument: {reason}"),
            repair: format!(
                "test `{name}` as it was passed: declare it with no default and assign it nowhere (a changed copy goes in a `const` of its own), or remove the predicate"
            ),
            paths,
        });
    }

    /// The error of the predicate `node` (`text`) of a function whose
    /// narrowing may be wrong by `doubt`.
    fn doubted(&mut self, node: Node, asserts: bool, text: &str, doubt: Doubt) {
        let code = if asserts {
            Stc::AssertionPredicate
        } else {
            Stc::UserPredicate
        };
        let Some((at, reason)) = self.reason_of(doubt) else {
            return self.too_large(code, node, text, Limit::Program);
        };
        self.found.push(Finding {
            code,
            at: self.range(at),
            message: format!("the predicate `{text}` cannot be checked: {reason}"),
            repair: "write the test in a condition of its own, and assign the other name in a statement of its own".to_string(),
            paths: self.written_at(node, text),
        });
    }

    /// What `doubt` is of, and what is wrong of it, as a message says it;
    /// none where nothing is known.
    fn reason_of(&self, doubt: Doubt) -> Option<(Node, String)> {
        let quoted = |at| crate::quoting::quoted_source(self.ast, self.root, at);
        match doubt {
            Doubt::Unknown => None,
            Doubt::Assigned(at) => Some((
                at,
                format!(
                    "TypeScript narrows by the right side of `{}` alone, but its value may be the one its left side had",
                    quoted(at)
                ),
            )),
            Doubt::Within(used) => {
                let (at, by) = match used {
                    Used::Function(at) => (at, format!("the function `{}`", quoted(at))),
                    Used::Held(at) => (at, format!("what `{}` holds", quoted(at))),
                };
                Some((
                    at,
                    format!(
                        "TypeScript narrows by {by}, but it tests the value of an `&&=`, which may be the one its left side had"
                    ),
                ))
            }
        }
    }

    /// The error of the guard, if any, that TypeScript infers of `function`,
    /// which writes no return type, where its body does not show it (O-207):
    /// it is of a parameter with a default, or of a returned condition that
    /// holds an `&&=`, which only a file that `assigns` one has.
    fn inferred_guard(&mut self, function: Node, assigns: bool) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        let has_default = function
            .parameters(ast)
            .iter()
            .any(|parameter| parameter.initializer(ast).is_some());
        if !has_default && !assigns || self.has_pin_error(function)? {
            return Ok(());
        }
        self.checker.begin_query();
        let disabled = std::mem::replace(&mut self.checker.flow_analysis_disabled, false);
        let signature = self.checker.get_signature_from_declaration(function);
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        self.checker.flow_analysis_disabled = disabled;
        if predicate == TypePredicateId::NIL {
            return Ok(());
        }
        let index = self.checker.pred(predicate).parameter_index;
        let defaulted = parameter_at(ast, function, index)
            .filter(|parameter| parameter.initializer(ast).is_some());
        let (at, reason) = if let Some(parameter) = defaulted {
            let name = parameter.name(ast).text(ast).to_string();
            (
                parameter,
                format!(
                    "the body tests the default of `{name}`, not the argument, where that is `undefined`"
                ),
            )
        } else if assigns && let Some(doubt) = self.returned_doubt(function) {
            self.reason_of(doubt).unwrap_or_else(|| {
                (
                    function,
                    "the predicates of the program take more work than one check does".to_string(),
                )
            })
        } else {
            return Ok(());
        };
        let text = self.checker.type_predicate_to_string(predicate);
        self.found.push(Finding {
            code: Stc::InferredGuard,
            at: self.range(at),
            message: format!(
                "TypeScript infers the guard `{text}` of this function, but the body does not show it: {reason}"
            ),
            repair: "write the function's return type, `: boolean`, after its parameters, so that it is no guard".to_string(),
            paths: Vec::new(),
        });
        Ok(())
    }

    /// Where the predicate `node` (`text`) is written, for an error at a
    /// `return`.
    fn written_at(&self, node: Node, text: &str) -> Vec<(Range, String)> {
        vec![(self.range(node), format!("the guard says `{text}` here"))]
    }

    /// What a proof of the function's predicate met, where a walk or the
    /// proof of the members `members` gave no answer.
    fn limit(&self, members: &MembersRead) -> Limit {
        if *self.allowance == 0 {
            Limit::Program
        } else if is_spent(members) {
            Limit::Members
        } else {
            Limit::Flow
        }
    }

    /// The error of the predicate `node` of a function whose flow the
    /// checker's analysis does not follow to a `return`, or that tests more
    /// than one check follows: nothing shows that it keeps the predicate.
    fn too_large(&mut self, code: Stc, node: Node, text: &str, limit: Limit) {
        let at = self.range(node);
        let reason = match limit {
            Limit::Program => "the predicates of the program take more work than one check does",
            Limit::Members => {
                "the function's body tests more members of the value than one check follows"
            }
            Limit::Flow => "the function's body is too large for control flow analysis",
        };
        self.found.push(Finding {
            code,
            at,
            message: format!("the predicate `{text}` cannot be checked: {reason}"),
            repair: "test the value in fewer steps (a `switch`, a `Set` of the values, a guard of each part called by one that joins them), or remove the predicate".to_string(),
            paths: Vec::new(),
        });
    }

    /// The places where `function` returns that the flow reaches: each
    /// `return`, an arrow function's expression, and the end of the body.
    /// A `return` of an expression that never completes is none.
    fn exits(&mut self, function: Node) -> Vec<Exit> {
        let ast = self.ast;
        let body = function.body(ast);
        let mut exits = Vec::new();
        if !is_block(ast, body) {
            exits.push(Exit {
                value: Some(body),
                flow: get_flow_node_of_node(ast, body),
                at: self.range(body),
            });
        } else {
            let mut returns = Vec::new();
            for_each_return_statement(ast, body, |statement| {
                returns.push(statement);
                false
            });
            for statement in returns {
                let value = statement.expression(ast);
                let own = if value.is_some() {
                    get_flow_node_of_node(ast, skip_parentheses(ast, value))
                } else {
                    FlowNodeId::NIL
                };
                exits.push(Exit {
                    value: value.is_some().then_some(value),
                    flow: if own.is_nil() {
                        get_flow_node_of_node(ast, statement)
                    } else {
                        own
                    },
                    at: self.range(if value.is_some() { value } else { statement }),
                });
            }
            let end = function.end_flow_node(ast);
            if end.is_some() {
                exits.push(Exit {
                    value: None,
                    flow: end,
                    at: (body.end(ast).saturating_sub(1), body.end(ast)),
                });
            }
        }
        exits.retain(|exit| {
            let completes = exit.value.is_none_or(|value| {
                self.checker
                    .typed_facts()
                    .expression(value)
                    .is_none_or(|facts| {
                        !self.checker.ty(facts.ty).flags.intersects(TypeFlags::NEVER)
                    })
            });
            completes && (exit.flow.is_nil() || self.checker.is_reachable_flow_node(exit.flow))
        });
        exits
    }

    /// The flow node `flow`, or a function's start where the binder gave the
    /// place none (an arrow function's body that is an expression).
    fn flow_or_start(&mut self, flow: FlowNodeId) -> FlowNodeId {
        if flow.is_nil() {
            self.checker
                .new_synthetic_flow_node(FlowFlags::START, Node::NIL, FlowNodeId::NIL)
        } else {
            flow
        }
    }

    /// Takes `cost` off the program's allowance, if so much is left.
    fn pay(&mut self, cost: usize) -> bool {
        let left = self.allowance.checked_sub(cost);
        *self.allowance = left.unwrap_or(0);
        left.is_some()
    }

    /// [`Self::pay`] of a flow walk within `function`.
    fn pay_walk(&mut self, function: Node) -> bool {
        let length = function
            .end(self.ast)
            .saturating_sub(function.pos(self.ast));
        let cost = usize::try_from(length / 64)
            .unwrap_or(0)
            .saturating_add(WALK);
        self.pay(cost)
    }

    /// The type of `subject` at `flow` in `function`, of a value of the type
    /// `initial` at the function's start; where `condition` is given, once
    /// that expression, evaluated at `flow`, gave that outcome. `None` where
    /// the walk meets the pin's limit, which a read of the subject there
    /// would report (TS2563).
    fn type_at(
        &mut self,
        function: Node,
        subject: &Subject,
        initial: TypeId,
        flow: FlowNodeId,
        condition: Option<(Node, bool)>,
    ) -> Option<TypeId> {
        let Some(reference) = subject.reference else {
            return Some(initial);
        };
        if !self.pay_walk(function) {
            return None;
        }
        let mut flow = self.flow_or_start(flow);
        if let Some((expression, outcome)) = condition {
            let flags = if outcome {
                FlowFlags::TRUE_CONDITION
            } else {
                FlowFlags::FALSE_CONDITION
            };
            flow = self
                .checker
                .new_synthetic_flow_node(flags, expression, flow);
        }
        // (The check is over: a function it left out of its flow analysis
        // stays so, and no other becomes one.)
        let disabled = std::mem::replace(&mut self.checker.flow_analysis_disabled, false);
        let ty = self.checker.get_flow_type_of_reference_ex(
            reference,
            subject.declared,
            initial,
            function,
            flow,
        );
        let limited = std::mem::replace(&mut self.checker.flow_analysis_disabled, disabled);
        if limited {
            return None;
        }
        let ty = self.checker.get_reduced_type(ty);
        Some(self.at_known_arguments(ty, initial))
    }

    /// `ty`, a type an `instanceof` test may have narrowed a value of the
    /// type `declared` to, with each type argument the test leaves `any`
    /// (`x instanceof Box` is a `Box<any>`, which would be of every type
    /// `Box` is at any arguments) what the value's type says of it: the
    /// argument of the base the class passes its own parameter to (a
    /// `Leaf<number>` of a `Box<number>`, for a `Leaf<T> extends Box<T>`),
    /// otherwise `unknown`.
    fn at_known_arguments(&mut self, ty: TypeId, declared: TypeId) -> TypeId {
        let parts = self.parts_of(ty, TypeFlags::UNION);
        let mut known = Vec::with_capacity(parts.len());
        for &part in &parts {
            let members = self.parts_of(part, TypeFlags::INTERSECTION);
            let mut at_known = Vec::with_capacity(members.len());
            for &member in &members {
                at_known.push(self.instance_at_known_arguments(member, declared));
            }
            known.push(if at_known == members {
                part
            } else {
                self.checker.get_intersection_type(&at_known)
            });
        }
        if known == parts {
            return ty;
        }
        self.checker.get_union_type(&known)
    }

    /// [`Self::at_known_arguments`] of one instance.
    fn instance_at_known_arguments(&mut self, ty: TypeId, declared: TypeId) -> TypeId {
        if !self
            .checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::REFERENCE)
        {
            return ty;
        }
        let arguments = self.checker.type_arguments_of(ty).to_vec();
        let any = |checker: &Checker<'_>, argument: TypeId| {
            checker.ty(argument).flags.intersects(TypeFlags::ANY)
        };
        if !arguments
            .iter()
            .any(|&argument| any(self.checker, argument))
        {
            return ty;
        }
        let class = self.checker.get_target_type(ty);
        // (A class's declared type is the reference to itself at its own
        // type parameters.)
        let parameters = self.checker.type_arguments_of(class).to_vec();
        let mut said: Vec<Option<TypeId>> = vec![None; parameters.len()];
        for part in self.parts_of(declared, TypeFlags::UNION) {
            let base = self.checker.get_target_type(part);
            let Some(through) = instance_of_class(self.checker, class, base) else {
                continue;
            };
            let passed = self.checker.type_arguments_of(through).to_vec();
            let given = self.checker.type_arguments_of(part).to_vec();
            for (parameter, said) in parameters.iter().zip(&mut said) {
                let of_part = passed
                    .iter()
                    .position(|argument| argument == parameter)
                    .and_then(|index| given.get(index).copied())
                    .unwrap_or(self.checker.unknown_type);
                // (Of two parts that say otherwise, neither is known.)
                *said = match *said {
                    Some(before) if before != of_part => Some(self.checker.unknown_type),
                    _ => Some(of_part),
                };
            }
        }
        let mut known = Vec::with_capacity(arguments.len());
        for (index, &argument) in arguments.iter().enumerate() {
            known.push(if any(self.checker, argument) {
                said.get(index)
                    .copied()
                    .flatten()
                    .unwrap_or(self.checker.unknown_type)
            } else {
                argument
            });
        }
        self.checker.create_type_reference(class, &known)
    }

    /// The members of `ty` where it is of the flag `kind` (a union, an
    /// intersection), or itself.
    fn parts_of(&self, ty: TypeId, kind: TypeFlags) -> Vec<TypeId> {
        let ty_data = self.checker.ty(ty);
        if ty_data.flags.intersects(kind) {
            ty_data.types_list().to_vec()
        } else {
            vec![ty]
        }
    }

    /// Whether every value of the type `held` the body has narrowed to is of
    /// the predicate's type `ty`: the strict assignability, and an `object`
    /// (`typeof x === "object" && x !== null`) is a `Record<string,
    /// unknown>`, whatever object it is: such a type says nothing of the
    /// value under any key ([`Self::says_nothing`]). TypeScript relates the
    /// two in no assignment, as `object` has no index signature.
    fn is_of(&mut self, held: TypeId, ty: TypeId) -> bool {
        // (Each member of a union is compared with each of the other's.)
        let members = |ty| match self.checker.ty(ty).flags.intersects(TypeFlags::UNION) {
            true => self.checker.ty(ty).types_list().len(),
            false => 1,
        };
        if !self.pay(members(held).saturating_mul(members(ty)) / 4) {
            return false;
        }
        if self.checker.is_type_assignable_in_profile(held, ty) {
            return true;
        }
        // (The members of `ty` that hold a type that says nothing, which
        // alone the assignability may miss.)
        let mut targets: Vec<Vec<TypeId>> = Vec::new();
        for target in self.parts_of(ty, TypeFlags::UNION) {
            let parts = self.parts_of(target, TypeFlags::INTERSECTION);
            if parts.iter().any(|&part| self.says_nothing(part)) {
                targets.push(parts);
            }
        }
        if targets.is_empty() {
            return false;
        }
        self.parts_of(held, TypeFlags::UNION)
            .into_iter()
            .all(|part| {
                let object = self
                    .parts_of(part, TypeFlags::INTERSECTION)
                    .iter()
                    .any(|&member| {
                        self.checker
                            .ty(member)
                            .flags
                            .intersects(TypeFlags::NON_PRIMITIVE | TypeFlags::OBJECT)
                    });
                self.checker.is_type_assignable_in_profile(part, ty)
                    || object
                        && targets.iter().any(|target| {
                            target.iter().all(|&member| {
                                self.says_nothing(member)
                                    || self.checker.is_type_assignable_in_profile(part, member)
                            })
                        })
            })
    }

    /// Whether every object is of the object type `ty`: it has no property
    /// and no signature, and each of its index signatures is of `unknown`.
    fn says_nothing(&mut self, ty: TypeId) -> bool {
        if !self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT) {
            return false;
        }
        let infos = self.checker.get_index_infos_of_type(ty);
        !infos.is_empty()
            && infos.iter().all(|&info| {
                self.checker
                    .ty(self.checker.index_info(info).value_type)
                    .flags
                    .intersects(TypeFlags::UNKNOWN)
            })
            && self.checker.get_properties_of_type(ty).is_empty()
            && [SignatureKind::CALL, SignatureKind::CONSTRUCT]
                .into_iter()
                .all(|kind| self.checker.get_signatures_of_type(ty, kind).is_empty())
    }

    /// `left`, what a guard to `ty` leaves of it where it is `false`, but its
    /// members that are both an array and a record of `unknown`
    /// ([`Self::is_array_record`]), as `unknown[]` tested of a
    /// `Record<string, unknown>` is (row `record-guard-array`, O-208): an
    /// array is assignable to no such type, so the guard's `false` for one
    /// hides no value of its own type. A `ty` that states such a member
    /// itself is held to it.
    fn but_array_records(&mut self, left: TypeId, ty: TypeId) -> TypeId {
        let members = self.parts_of(left, TypeFlags::UNION);
        let mut kept = Vec::with_capacity(members.len());
        for &member in &members {
            if !self.is_array_record(member) {
                kept.push(member);
            }
        }
        let is_stated = kept.len() < members.len()
            && self
                .parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|member| self.is_array_record(member));
        if kept.len() == members.len() || is_stated {
            left
        } else {
            self.checker.get_union_type(&kept)
        }
    }

    /// Whether `ty` is an intersection of an array and of an object of a
    /// `string` index signature of `unknown` that says nothing more
    /// ([`Self::says_nothing`]). (An array is assignable to an object of a
    /// `number` index signature alone.)
    fn is_array_record(&mut self, ty: TypeId) -> bool {
        let parts = self.parts_of(ty, TypeFlags::INTERSECTION);
        parts
            .iter()
            .any(|&part| self.checker.is_array_or_tuple_type(part))
            && parts.iter().any(|&part| {
                self.says_nothing(part)
                    && self
                        .checker
                        .get_index_infos_of_type(part)
                        .iter()
                        .any(|&info| {
                            let key = self.checker.index_info(info).key_type;
                            self.checker.ty(key).flags.intersects(TypeFlags::STRING)
                        })
            })
    }

    fn is_never(&self, ty: TypeId) -> bool {
        self.checker.ty(ty).flags.intersects(TypeFlags::NEVER)
    }

    /// The errors of the type guard `node` (`text`: `subject` is `ty`) that
    /// `function` implements (O-43, O-138).
    fn guard(&mut self, node: Node, function: Node, subject: &Subject, ty: TypeId, text: &str) {
        let returns = match self.guard_returns(function, subject, ty) {
            Ok(returns) => returns,
            Err(limit) => return self.too_large(Stc::UserPredicate, node, text, limit),
        };
        // (Where the body leaves the value wider, its test is not the
        // type's at all: the one repair is said once.)
        if !returns.wide.is_empty() {
            self.wide_guard(node, subject, ty, text, returns);
        } else if !returns.missed.is_empty() {
            self.partial_guard(node, function, subject, ty, text, returns.missed);
        }
    }

    /// Where the guard `function` of `subject` as `ty` returns what it does
    /// not test.
    ///
    /// # Errors
    ///
    /// The limit that the proof met, so that nothing is known.
    fn guard_returns(
        &mut self,
        function: Node,
        subject: &Subject,
        ty: TypeId,
    ) -> Result<Returns, Limit> {
        let ast = self.ast;
        // What a caller's value of the type is within the function.
        let guarded = self
            .checker
            .get_narrowed_type(subject.declared, ty, true, false);
        let mut returns = Returns::default();
        // (Read once, where a value's own type does not tell.)
        let mut members = self.members_by_every(function, subject);
        for exit in self.exits(function) {
            // (The end of the body, or a `return` of no value: the pin's
            // error, of a function that returns a `boolean`.)
            let Some(value) = exit.value else {
                continue;
            };
            self.checker.begin_query();
            let value = skip_parentheses(ast, value);
            let constant = match value.kind(ast) {
                SyntaxKind::TrueKeyword => Some(true),
                SyntaxKind::FalseKeyword => Some(false),
                _ => None,
            };
            let condition = |outcome| constant.is_none().then_some((value, outcome));
            if constant != Some(false) {
                let Some(held) = self.type_at(
                    function,
                    subject,
                    subject.declared,
                    exit.flow,
                    condition(true),
                ) else {
                    return Err(self.limit(&members));
                };
                if let Err(member) = self.is_kept(
                    &mut members,
                    held,
                    (function, subject),
                    (exit.flow, constant.is_none().then_some(value)),
                    ty,
                ) {
                    if self.limit(&members) != Limit::Flow {
                        return Err(self.limit(&members));
                    }
                    let held = self.checker.type_to_string(held);
                    let shown = self.unshown_text(member.as_ref());
                    returns.unshown = returns.unshown.or(member);
                    returns.wide.push((
                        exit.at,
                        format!(
                            "`true` is returned here with `{}` of type `{held}`{shown}",
                            subject.name
                        ),
                    ));
                    continue;
                }
            }
            if constant != Some(true) {
                let Some(left) =
                    self.type_at(function, subject, guarded, exit.flow, condition(false))
                else {
                    return Err(self.limit(&members));
                };
                let left = self.but_array_records(left, ty);
                if !self.is_never(left)
                    && !self.excluded_by_members(
                        &mut members,
                        (function, subject),
                        (exit.flow, constant.is_none().then_some(value)),
                        (guarded, ty),
                    )
                {
                    if self.limit(&members) != Limit::Flow {
                        return Err(self.limit(&members));
                    }
                    let left = self.checker.type_to_string(left);
                    returns.missed.push((
                        exit.at,
                        format!(
                            "`false` is returned here with `{}` possibly of type `{left}`",
                            subject.name
                        ),
                    ));
                }
            }
        }
        Ok(returns)
    }

    /// The error of a guard that returns `true` for a value its body has not
    /// narrowed to `ty`.
    fn wide_guard(
        &mut self,
        node: Node,
        subject: &Subject,
        ty: TypeId,
        text: &str,
        returns: Returns,
    ) {
        let Returns { wide, unshown, .. } = returns;
        let name = &subject.name;
        let target = self.checker.type_to_string(ty);
        // (A cast the run time cannot test is itself an error, rows
        // `cast-targets` and `cast-erased`.)
        let cast = if self.is_castable(ty) {
            format!(
                " and write `{name} as {target}` where the value is used, a cast checked at run time"
            )
        } else {
            " and test what is used of the value where it is used".to_string()
        };
        let how = self.how_to_show(subject, unshown.as_ref());
        let tests = tested(&wide, self.ast, self.root);
        // (At the first `return` that is `true` of another value: the
        // body is what the repair changes.)
        let mut places = wide.into_iter();
        let at = places
            .next()
            .map_or_else(|| self.range(node), |(first, _)| first);
        let mut paths = self.written_at(node, text);
        paths.extend(places);
        self.found.push(Finding {
            code: Stc::UserPredicate,
            at,
            message: format!(
                "the guard says `{text}`, but its body does not narrow `{name}` to `{target}`: {tests}"
            ),
            repair: format!(
                "write the body as a test that narrows `{name}` to `{target}` ({how}), or remove the predicate{cast}"
            ),
            paths,
        });
    }

    /// How a guard's body shows what `unshown` leaves open of `subject`, as
    /// the repair says it.
    fn how_to_show(&mut self, subject: &Subject, unshown: Option<&Unshown>) -> String {
        let name = &subject.name;
        let untyped = self
            .checker
            .ty(subject.declared)
            .flags
            .intersects(TypeFlags::UNKNOWN | TypeFlags::NON_PRIMITIVE);
        match unshown {
            Some(Unshown::Writer(writer)) => {
                let writer = crate::quoting::quoted_source(self.ast, self.root, *writer);
                format!(
                    "`{writer}` may write a member the body tested, so no test of a member counts: do it outside the guard; a guard may call the global scope's functions and the program's own by name, where they write no member"
                )
            }
            Some(Unshown::Enclosed(every)) => {
                let every = crate::quoting::quoted_source(self.ast, self.root, *every);
                format!(
                    "call `{every}` in the guard's own body, not in a function, a class or a parameter's default within it"
                )
            }
            Some(Unshown::Member { member, wanted }) if self.is_callable(*wanted) => format!(
                "no test shows what the function `{member}` takes and returns, so the type cannot be guarded"
            ),
            Some(Unshown::Member { member, .. }) if untyped => format!(
                "test `{member}` too; a member of untyped data is tested as `typeof {name} === \"object\" && {name} !== null && \"id\" in {name} && typeof {name}.id === \"string\"`, an optional one as `(!(\"id\" in {name}) || {name}.id === undefined || typeof {name}.id === \"string\")`, an array as `\"ids\" in {name} && Array.isArray({name}.ids) && {name}.ids.every((id) => typeof id === \"string\")`, and a nested object by a guard called for it"
            ),
            Some(Unshown::Member { member, .. }) => {
                format!("test `{member}` too, by a comparison, a `typeof` or a guard of it")
            }
            None => "`typeof`, `instanceof`, `in`, a `kind` compared, a test of each member, `Array.isArray(v) && v.every(guard)` for the elements of an array, a guard of each part".to_string(),
        }
    }

    /// The error of a guard that returns `false` for some values of `ty`, at
    /// `missed`.
    fn partial_guard(
        &mut self,
        node: Node,
        function: Node,
        subject: &Subject,
        ty: TypeId,
        text: &str,
        missed: Vec<(Range, String)>,
    ) {
        let name = &subject.name;
        let target = self.checker.type_to_string(ty);
        let tests = tested(&missed, self.ast, self.root);
        let inferred = self.inferred(function);
        let at = self.range(node);
        self.found.push(Finding {
            code: Stc::GuardFalseBranch,
            at,
            message: format!(
                "the guard says `{text}`, so a caller takes `{target}` out of the type of `{name}` where it returns `false`, but its body does not show that it returns `true` for every `{target}`: {tests}"
            ),
            repair: format!(
                "write the body as the one test that is true for every `{target}` and test the rest at the call, or remove the predicate{inferred}"
            ),
            paths: missed,
        });
    }

    /// Whether a value of the type `ty` is called.
    fn is_callable(&mut self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
            !self
                .checker
                .get_signatures_of_type(part, SignatureKind::CALL)
                .is_empty()
        })
    }

    /// Whether a cast to `ty` is checked at run time in all its parts, as
    /// far as a repair says so: it holds no function's type, no interface of
    /// the prelude's, no instance of a generic class and no type computed
    /// from type parameters, within [`CAST_PARTS`] parts.
    fn is_castable(&mut self, ty: TypeId) -> bool {
        let mut met = FxHashSet::default();
        let mut stack = vec![ty];
        while let Some(ty) = stack.pop() {
            if !met.insert(ty) {
                continue;
            }
            if met.len() > CAST_PARTS {
                return false;
            }
            let flags = self.checker.ty(ty).flags;
            if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
                stack.extend(self.checker.ty(ty).types_list().iter().copied());
            } else if flags.intersects(TypeFlags::INSTANTIABLE) {
                if !flags.intersects(TypeFlags::TYPE_PARAMETER) {
                    return false;
                }
            } else if self.checker.is_array_or_tuple_type(ty) {
                stack.extend_from_slice(&self.checker.type_arguments_of(ty).to_vec());
            } else if flags.intersects(TypeFlags::OBJECT) {
                let symbol = self.checker.ty(ty).symbol;
                if symbol.is_some() && self.is_declared_apart(symbol) {
                    // (A class is tested by itself alone, an interface of
                    // the prelude's by what the runtime has for it.)
                    let is_class = self
                        .checker
                        .sym(symbol)
                        .flags
                        .intersects(SymbolFlags::CLASS);
                    if is_class && self.checker.type_arguments_of(ty).is_empty() {
                        continue;
                    }
                    return false;
                }
                if self.is_callable(ty) || self.checker.is_generic_mapped_type(ty) {
                    return false;
                }
                for property in self.checker.get_properties_of_type(ty).iter().copied() {
                    stack.push(self.checker.get_type_of_symbol(property));
                }
                for info in self.checker.get_index_infos_of_type(ty).iter().copied() {
                    stack.push(self.checker.index_info(info).value_type);
                }
            }
        }
        true
    }

    /// Whether the value, which TypeScript narrows to `held` at the flow node
    /// of an exit past which its expression, if any, is `true`, is of the
    /// type `ty` there: by that type, or by what else the body tests
    /// ([`Self::shown_otherwise`]). Otherwise what is left open.
    fn is_kept(
        &mut self,
        members: &mut MembersRead,
        held: TypeId,
        subject: (Node, &Subject),
        exit: (FlowNodeId, Option<Node>),
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        // (An array's elements as `every` showed them are as any member is:
        // so only if nothing the body runs writes one, the callback above
        // all, which is given the array.)
        if self.is_narrowed(members, held, subject, exit, ty) {
            return Ok(());
        }
        let Err(unshown) = self.shown_otherwise(members, subject, exit, ty) else {
            return Ok(());
        };
        let Some(every) = self.enclosed_every(members, held, ty) else {
            return Err(unshown);
        };
        // (What writes is the reason, unless it is what the call is in.)
        match unshown {
            Some(Unshown::Writer(writer)) if !is_node_descendant_of(self.ast, every, writer) => {
                Err(unshown)
            }
            _ => Err(Some(Unshown::Enclosed(every))),
        }
    }

    /// Whether what the body tests shows the value to be of the type `ty` at
    /// the flow node of an exit, past which its expression, if any, is
    /// `true`, where the type TypeScript narrows it to does not: a test that
    /// would show it of a value of any type (`r === "none"` of an `r: T |
    /// "none"`, which TypeScript leaves a `T` too), or those of its members
    /// (`members`). Otherwise the member they leave open.
    fn shown_otherwise(
        &mut self,
        members: &mut MembersRead,
        (function, subject): (Node, &Subject),
        (flow, value): (FlowNodeId, Option<Node>),
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        let unknown = self.checker.unknown_type;
        if subject.declared != unknown {
            let of_any_type = Subject {
                declared: unknown,
                ..subject.clone()
            };
            let condition = value.map(|value| (value, true));
            if let Some(held) = self.type_at(function, &of_any_type, unknown, flow, condition)
                && self.is_narrowed(members, held, (function, &of_any_type), (flow, value), ty)
            {
                return Ok(());
            }
        }
        match members.get_or_insert_with(|| self.members_of(function, subject)) {
            Ok(members) => self.shown(members, flow, value, ty),
            Err(unread) => Err(unread.writer.map(Unshown::Writer)),
        }
    }

    /// Whether the tests of the members of the value leave no value of the
    /// type `guarded` at the flow node of an exit, past which its expression,
    /// if any, is `false`; a way there that no value of a guard to `ty` takes
    /// by its own type ([`Self::but_array_records`]) is none.
    fn excluded_by_members(
        &mut self,
        members: &mut MembersRead,
        (function, subject): (Node, &Subject),
        (flow, value): (FlowNodeId, Option<Node>),
        (guarded, ty): (TypeId, TypeId),
    ) -> bool {
        let members = match members.get_or_insert_with(|| self.members_of(function, subject)) {
            Ok(members) => members,
            Err(_) => return false,
        };
        self.excluded(members, flow, value, guarded, &mut |rules, way| {
            rules
                .type_at(function, subject, guarded, way, None)
                .is_some_and(|left| {
                    let left = rules.but_array_records(left, ty);
                    rules.is_never(left)
                })
        })
    }

    /// What the body leaves open of the value, as a message adds it.
    fn unshown_text(&mut self, unshown: Option<&Unshown>) -> String {
        match unshown {
            Some(Unshown::Member { member, wanted }) => {
                let wanted = self.checker.type_to_string(*wanted);
                format!(", whose `{member}` no test shows to be `{wanted}`")
            }
            Some(Unshown::Writer(writer)) => {
                let writer = crate::quoting::quoted_source(self.ast, self.root, *writer);
                format!(", as `{writer}` may write a member it tested")
            }
            Some(Unshown::Enclosed(every)) => {
                let every = crate::quoting::quoted_source(self.ast, self.root, *every);
                format!(
                    ", which does not count while `{every}` is in a function, a class or a parameter's default within the body"
                )
            }
            None => String::new(),
        }
    }

    /// What TypeScript infers of `function` once its predicate is removed,
    /// as the repair says it.
    fn inferred(&mut self, function: Node) -> String {
        let disabled = std::mem::replace(&mut self.checker.flow_analysis_disabled, false);
        let inferred = self.checker.get_type_predicate_from_body(function);
        self.checker.flow_analysis_disabled = disabled;
        if inferred == TypePredicateId::NIL {
            return " (the function then returns a `boolean`)".to_string();
        }
        let inferred = self.checker.type_predicate_to_string(inferred);
        format!(" (TypeScript infers `{inferred}` from the body)")
    }

    /// The error of the assertion `node` (`text`: `subject` is `ty`, or is
    /// truthy) that `function` implements (O-139).
    fn assertion(&mut self, node: Node, function: Node, subject: &Subject, ty: TypeId, text: &str) {
        let falsy = if ty.is_nil() {
            match self.falsy_part(subject.declared) {
                Some(falsy) => falsy,
                // (No value of the type is falsy.)
                None => return,
            }
        } else {
            TypeId::NIL
        };
        let name = &subject.name;
        let mut open = Vec::new();
        let mut members = self.members_by_every(function, subject);
        // Whether the body tests that it is not `null` or `undefined`, and
        // nothing more.
        let nullish = TypeFacts::EQ_UNDEFINED_OR_NULL;
        let mut is_non_null = ty.is_nil() && self.checker.has_type_facts(falsy, nullish);
        for exit in self.exits(function) {
            self.checker.begin_query();
            if ty.is_nil() {
                let Some(left) = self.type_at(function, subject, falsy, exit.flow, None) else {
                    let limit = self.limit(&members);
                    return self.too_large(Stc::AssertionPredicate, node, text, limit);
                };
                if !self.is_never(left) {
                    is_non_null &= !self.checker.has_type_facts(left, nullish);
                    let left = self.checker.type_to_string(left);
                    open.push((
                        exit.at,
                        format!(
                            "the function returns here with `{name}` possibly falsy (`{left}`)"
                        ),
                    ));
                }
            } else {
                let Some(held) = self.type_at(function, subject, subject.declared, exit.flow, None)
                else {
                    let limit = self.limit(&members);
                    return self.too_large(Stc::AssertionPredicate, node, text, limit);
                };
                if let Err(member) = self.is_kept(
                    &mut members,
                    held,
                    (function, subject),
                    (exit.flow, None),
                    ty,
                ) {
                    let limit = self.limit(&members);
                    if limit != Limit::Flow {
                        return self.too_large(Stc::AssertionPredicate, node, text, limit);
                    }
                    let held = self.checker.type_to_string(held);
                    let shown = self.unshown_text(member.as_ref());
                    open.push((
                        exit.at,
                        format!("the function returns here with `{name}` of type `{held}`{shown}"),
                    ));
                }
            }
        }
        if open.is_empty() {
            return;
        }
        let at = self.range(node);
        let (state, test) = if ty.is_nil() {
            (
                format!("`{name}` truthy"),
                format!("`if (!{name}) {{ throw new Error(\"...\"); }}`"),
            )
        } else {
            let target = self.checker.type_to_string(ty);
            (
                format!("`{name}` of type `{target}`"),
                format!("a test that throws where `{name}` is no `{target}`"),
            )
        };
        let tested_type = if is_non_null {
            let declared = self.checker.type_to_string(subject.declared);
            format!("; or say what the body tests, `asserts {name} is NonNullable<{declared}>`")
        } else {
            String::new()
        };
        let paths = tested(&open, self.ast, self.root);
        self.found.push(Finding {
            code: Stc::AssertionPredicate,
            at,
            message: format!(
                "the function says `{text}`, but it can return without {state}: {paths}"
            ),
            repair: format!(
                "throw on that path ({test}) before the function returns, in the body itself: a helper that throws establishes it only if the helper is an assertion function (`asserts`) or returns `never`, called as a statement{tested_type}; or remove the predicate and test at the call"
            ),
            paths: open,
        });
    }

    /// The falsy values a value of type `ty` may be, as a union of literal
    /// types; none if it has none. (`NaN` is a `number` no literal type
    /// names: a caller's type tells it from no other.)
    fn falsy_part(&mut self, ty: TypeId) -> Option<TypeId> {
        // (A type parameter, alone or a member of a union, is what its
        // constraint is.)
        let mut members = Vec::new();
        for part in self.parts_of(ty, TypeFlags::UNION) {
            let flags = self.checker.ty(part).flags;
            let of = if flags.intersects(TypeFlags::INSTANTIABLE | TypeFlags::INTERSECTION) {
                let constraint = self.checker.get_base_constraint_of_type(part);
                if constraint.is_nil() {
                    self.checker.unknown_type
                } else {
                    constraint
                }
            } else {
                part
            };
            members.extend(self.parts_of(of, TypeFlags::UNION));
        }
        let literals = [
            self.checker.undefined_type,
            self.checker.null_type,
            self.checker.regular_false_type,
            self.checker.empty_string_type,
            self.checker.zero_type,
            self.checker.zero_big_int_type,
        ];
        let mut falsy = Vec::new();
        for member in members {
            if !self.checker.has_type_facts(member, TypeFacts::FALSY) {
                continue;
            }
            if self
                .checker
                .ty(member)
                .flags
                .intersects(TypeFlags::UNIT | TypeFlags::VOID)
            {
                falsy.push(member);
                continue;
            }
            for literal in literals {
                if self.checker.is_type_assignable_to(literal, member) {
                    falsy.push(literal);
                }
            }
        }
        (!falsy.is_empty()).then(|| self.checker.get_union_type(&falsy))
    }

    /// The error of the call `node` of a union of type guards that do not
    /// all guard the type TypeScript gives the call (O-138): it narrows by
    /// the union of their types, both ways.
    fn call(&mut self, node: Node) {
        let ast = self.ast;
        let callee = node.expression(ast);
        let Some(facts) = self.checker.typed_facts().expression(callee) else {
            return;
        };
        if !self.checker.ty(facts.ty).flags.intersects(TypeFlags::UNION) {
            return;
        }
        self.checker.begin_query();
        let signature = self.checker.get_resolved_signature_exported(node);
        let composite = self.checker.sig(signature).composite.clone();
        let Some(composite) = composite.filter(|composite| composite.is_union) else {
            return;
        };
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL {
            return;
        }
        let union = self.checker.pred(predicate).t;
        let own = composite.signatures.iter().find_map(|&member| {
            let own = self.checker.get_type_predicate_of_signature(member);
            if own == TypePredicateId::NIL {
                return None;
            }
            let ty = self.checker.pred(own).t;
            (!self.checker.is_type_assignable_in_profile(union, ty)).then_some(own)
        });
        let Some(own) = own else {
            return;
        };
        let text = self.checker.type_predicate_to_string(predicate);
        let own = self.checker.type_predicate_to_string(own);
        let at = self.range(callee);
        self.found.push(Finding {
            code: Stc::GuardFalseBranch,
            at,
            message: format!(
                "one of these guards is called, but the call is taken as `{text}`: where the guard of `{own}` returns `false`, the value may still be of another guard's type"
            ),
            repair: "call each guard by its own name (`flag ? isA(v) : isB(v)`), or test the value in place".to_string(),
            paths: Vec::new(),
        });
    }
}

/// The places `paths` of the file `root`, quoted as a message names them: the
/// first one's text, and how many more there are.
fn tested(paths: &[(Range, String)], ast: &Ast, root: Node) -> String {
    let Some(((start, end), text)) = paths.first() else {
        return String::new();
    };
    let quoted = crate::quoting::quoted_range(ast, root, *start, *end);
    let more = match paths.len().saturating_sub(1) {
        0 => String::new(),
        1 => ", and at one more place".to_string(),
        more => format!(", and at {more} more places"),
    };
    if quoted == "}" {
        format!("at the end of the body, {text}{more}")
    } else {
        format!("at `{quoted}`, {text}{more}")
    }
}

/// A `this` of the body of `function` that is its own: in none of its
/// nested functions but arrow functions, nor in a class it declares.
fn this_within(ast: &Ast, function: Node) -> Option<Node> {
    let mut stack = vec![function.body(ast)];
    while let Some(node) = stack.pop() {
        if node.kind(ast) == SyntaxKind::ThisKeyword {
            return Some(node);
        }
        if is_class_like(ast, node)
            || is_function_like(ast, node) && node.kind(ast) != SyntaxKind::ArrowFunction
        {
            continue;
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    None
}
