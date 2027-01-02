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
//!   STC0088) that its body does not show: of a parameter with a default.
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
//! `typeof v.name === "string"` of a `v is { name: string }`.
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
mod missing;
mod stale;
mod throws;
mod writers;
mod writes;

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use members::{Conditions, Flag, Members, Shared, Tests, Told, Unshown};
use writers::{PRIMITIVE, Thrower, Writers, is_host_module};
use writes::{Around, Guards, Ways, Writes};

use crate::asserted::condition_asserted;
use crate::ast::{
    Ast, for_each_return_statement, get_this_parameter, is_block, is_class_like, is_function_like,
    is_node_descendant_of, is_static, skip_parentheses,
};
use crate::diagnostic::{Diagnostic, Stc};
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::is_library_file;
use crate::prelude::{
    Checker, FlowFlags, FlowNode, FlowNodeId, Name, Node, ObjectFlags, SignatureKind, SymbolFlags,
    SymbolId, SyntaxKind, TypeFacts, TypeFlags, TypeId, TypePredicateId, TypePredicateKind,
    get_flow_node_of_node,
};
use crate::program::{CheckerPool, Program, source_files};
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
    is_script: bool,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut diagnostics = Vec::new();
    let mut allowance = files.roots().fold(WORK, |work, root| {
        let length = usize::try_from(root.end(ast)).unwrap_or(0);
        work.saturating_add(length.saturating_mul(WORK_OF_A_BYTE))
    });
    let mut writers = Writers::default();
    let has_packages = has_packages(program);
    for root in files.roots() {
        let mut rules = Rules {
            checker: &mut *checker,
            ast,
            files,
            pin_errors,
            root,
            found: Vec::new(),
            is_script,
            has_packages,
            writers: &mut writers,
            callbacks: FxHashMap::default(),
            nested: 0,
            taken_by_name: FxHashMap::default(),
            allowance: &mut allowance,
        };
        // The functions whose predicate, if any, TypeScript infers.
        let mut unwritten = Vec::new();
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
            rules.inferred_guard(function)?;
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

/// Whether a library file of `program` declares a package that is not the
/// runtime's own.
fn has_packages(program: &Program) -> bool {
    let ast = program.ast();
    source_files(program)
        .into_iter()
        .filter(|&file| is_library_file(FileLike::Source(file).file_name(ast)))
        .flat_map(|file| file.statements(ast).iter().collect::<Vec<Node>>())
        .any(|statement| {
            statement.kind(ast) == SyntaxKind::ModuleDeclaration
                && statement.name(ast).kind(ast) == SyntaxKind::StringLiteral
                && !is_host_module(ast, statement)
        })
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
    /// Other reads of the value that are no name: an element by the index of
    /// its loop or callback (`v[i]`).
    read_as: Rc<FxHashSet<Node>>,
    /// The value's type at the function's start.
    declared: TypeId,
    /// Where the function's result says nothing: the name whose outcome does,
    /// once the function has run (`v.forEach((e) => { if (…) ok = false; })`).
    flag: Option<Flag>,
}

/// A place where a function returns.
struct Exit {
    /// The returned expression, if any.
    value: Option<Node>,
    /// The flow node before it.
    flow: FlowNodeId,
    at: Range,
    /// What may throw, so that the `catch` that it is in is run.
    thrower: Option<Thrower>,
}

/// Where a guard returns what its body does not test, each place with what
/// the value is there.
#[derive(Default)]
struct Returns {
    /// `true`, for a value it has not narrowed to its type.
    wide: Vec<(Range, String)>,
    /// `false`, for some values of its type.
    missed: Vec<(Range, String)>,
    /// What may throw, where one of `missed` is in a `catch`.
    throwers: Vec<Thrower>,
    /// What the first of `wide` leaves open.
    unshown: Option<Unshown>,
}

/// What the proof of one predicate asks of its function's body.
struct Proof {
    /// The type that the value is declared with.
    declared: TypeId,
    /// The calls that narrow the value by what it holds.
    tests: Tests,
    /// What the body's writes undo, until its reads are read.
    undone: Writes,
    /// What it reads of the value, read once the value's own type does not
    /// tell.
    members: Option<Members>,
    /// The guards it calls by their types, once each is asked apart.
    guards: Option<Guards>,
    /// Where the exit that is asked about ends.
    asked_at: i32,
}

impl Proof {
    /// What the body's writes undo.
    fn undone(&mut self) -> &mut Writes {
        match &mut self.members {
            Some(members) => &mut members.undone,
            None => &mut self.undone,
        }
    }

    /// Whether the proof of the value's members took all the work one
    /// function has.
    fn is_spent(&self) -> bool {
        self.members.as_ref().is_some_and(Members::is_spent)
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
    /// Whether the program is a script, which no other extends a class of.
    is_script: bool,
    /// Whether it may import a package that is not the runtime's own.
    has_packages: bool,
    /// What the functions of the program are known to write.
    writers: &'s mut Writers,
    /// What the functions given to `every` and `some` are known to show of an
    /// element ([`Rules::callback_tells`]), and how many are asked about now,
    /// one within another.
    callbacks: FxHashMap<(Node, TypeId, TypeId, bool, SymbolId), Told>,
    nested: usize,
    /// Whether each function met has its arguments by its parameters' names
    /// alone (`members::pairs`).
    taken_by_name: FxHashMap<Node, bool>,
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
        if asserts {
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
            read_as: Rc::default(),
            declared: self.checker.get_type_of_symbol(symbol),
            flag: None,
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
            read_as: Rc::default(),
            declared,
            flag: None,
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
        let returned = (!asserts)
            .then(|| self.exits(function, None))
            .and_then(|exits| {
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

    /// The error of the guard, if any, that TypeScript infers of `function`,
    /// which writes no return type, of a parameter with a default: its body
    /// does not show it (O-207).
    fn inferred_guard(&mut self, function: Node) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        let has_default = function
            .parameters(ast)
            .iter()
            .any(|parameter| parameter.initializer(ast).is_some());
        if !has_default || self.has_pin_error(function)? {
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
        let Some(parameter) = parameter_at(ast, function, index)
            .filter(|parameter| parameter.initializer(ast).is_some())
        else {
            return Ok(());
        };
        let text = self.checker.type_predicate_to_string(predicate);
        let name = parameter.name(ast).text(ast).to_string();
        self.found.push(Finding {
            code: Stc::InferredGuard,
            at: self.range(parameter),
            message: format!(
                "TypeScript infers the guard `{text}` of this function, but the body does not show it: the body tests the default of `{name}`, not the argument, where that is `undefined`"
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

    /// What is asked of the body of `function` to prove that the value `subject`
    /// is of the type `ty`: where it returns, or, given `ways`, at the one exit
    /// they lead to.
    fn proof_of(
        &mut self,
        function: Node,
        subject: &Subject,
        ty: TypeId,
        ways: Option<Ways>,
    ) -> Proof {
        let declared = subject.declared;
        let around = Around {
            value: subject.reference.map(|reference| {
                if reference.kind(self.ast) == SyntaxKind::Identifier {
                    reference.parent(self.ast).symbol(self.ast)
                } else {
                    SymbolId::NIL
                }
            }),
            flag: subject.flag,
            ways: ways.map(Rc::new),
        };
        let tests = self.tests_in(function, around);
        let undone = if ty.is_nil() {
            Writes::default()
        } else {
            self.writes_in(function, (declared, ty), &tests)
        };
        Proof {
            declared,
            tests,
            undone,
            members: None,
            guards: None,
            asked_at: 0,
        }
    }

    /// The proof `proof` of the one exit `exit`, past which its expression, if
    /// any, has its outcome, where the names of conditions rule out ways there
    /// (`if (!ok) { v.a = null; } return ok;`): by the writes on the others.
    /// None where they rule out none.
    fn proof_by_names(
        &mut self,
        proof: &mut Proof,
        (function, subject): (Node, &Subject),
        exit: &Exit,
        condition: Option<(Node, bool)>,
        ty: TypeId,
    ) -> Option<Proof> {
        if proof.undone().places().is_empty() {
            return None;
        }
        let members = self.members(proof, function, subject);
        let ruled_out = self.ruled_out_before(members, exit.flow, condition);
        if ruled_out.is_empty() {
            return None;
        }
        let ways = Ways {
            flow: exit.flow,
            value: exit.value,
            ruled_out,
        };
        let mut proof = self.proof_of(function, subject, ty, Some(ways));
        proof.asked_at = exit.at.1;
        Some(proof)
    }

    /// What the body of `function` reads of the value `subject`.
    fn members<'p>(
        &mut self,
        proof: &'p mut Proof,
        function: Node,
        subject: &Subject,
    ) -> &'p mut Members {
        let Proof {
            tests,
            undone,
            members,
            ..
        } = proof;
        members.get_or_insert_with(|| {
            let shared = Shared {
                undone: std::mem::take(undone),
                everies: &tests.everies,
                conditions: Conditions::default(),
            };
            self.members_of(function, subject, shared)
        })
    }

    /// What the proof `proof` met, where it or a walk gave no answer.
    fn limit(&self, proof: &Proof) -> Limit {
        if *self.allowance == 0 {
            Limit::Program
        } else if proof.is_spent() {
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
    /// A `return` of an expression that never completes is none. Where the
    /// outcome of `flag` is asked about, each is past what is returned.
    fn exits(&mut self, function: Node, flag: Option<Flag>) -> Vec<Exit> {
        let ast = self.ast;
        let body = function.body(ast);
        let mut exits = Vec::new();
        if !is_block(ast, body) && flag.is_some() {
            exits.push(Exit {
                value: None,
                flow: function.end_flow_node(ast),
                at: self.range(body),
                thrower: None,
            });
        } else if !is_block(ast, body) {
            exits.push(Exit {
                value: Some(body),
                flow: get_flow_node_of_node(ast, body),
                at: self.range(body),
                thrower: None,
            });
        } else {
            let mut returns = Vec::new();
            for_each_return_statement(ast, body, |statement| {
                returns.push(statement);
                false
            });
            for statement in returns {
                if self.is_past_no_throw(statement, function) {
                    continue;
                }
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
                    thrower: self.thrower_of(statement, function),
                });
            }
            let end = function.end_flow_node(ast);
            if end.is_some() {
                exits.push(Exit {
                    value: None,
                    flow: end,
                    at: (body.end(ast).saturating_sub(1), body.end(ast)),
                    thrower: None,
                });
            }
        }
        exits.retain(|exit| {
            let completes = exit.value.is_none_or(|value| {
                let facts = self.checker.typed_facts().expression(value);
                facts.is_none_or(|facts| !self.is_never(facts.ty)) || self.is_stale_never(value)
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

    /// [`condition_asserted`] of the flow node `data`, which each walk asks again.
    fn condition_asserted(&mut self, data: &FlowNode) -> Option<Node> {
        if !data.flags.intersects(FlowFlags::CALL) {
            return None;
        }
        if let Some(&known) = self.writers.asserted.get(&data.node) {
            return known;
        }
        let condition = condition_asserted(self.checker, self.ast, data);
        self.writers.asserted.insert(data.node, condition);
        condition
    }

    /// Takes `cost` off the program's allowance, if so much is left.
    fn pay(&mut self, cost: usize) -> bool {
        // (A program out of work is not gone on with.)
        if self.checker.out_of_work() {
            return false;
        }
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
        // (The outcome of a name that the function assigns narrows nothing.)
        let condition =
            condition.filter(|&(tested, _)| subject.flag.is_none_or(|flag| flag.name != tested));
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
        let ty = self.checker.flow_type_of_predicate(
            reference,
            (subject.declared, initial),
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
    /// the predicate's type `ty`: the strict assignability as the value is
    /// read ([`Checker::is_read_as_in_profile`]: a guard says what the value
    /// is, not what may be written into it), and an `object`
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
        if self.checker.is_read_as_in_profile(held, ty) {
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
                let primitive = object && self.checker.may_be_a_primitive(part);
                self.checker.is_read_as_in_profile(part, ty)
                    || object
                        && targets.iter().any(|target| {
                            // (`{}` holds a number, which is no record: row
                            // `routed-primitive-view`, O-597.)
                            (!primitive
                                || target.iter().any(|&member| {
                                    self.checker.requires_a_member_of_no_primitive(member)
                                }))
                                && target.iter().all(|&member| {
                                    self.says_nothing(member)
                                        || self.checker.is_read_as_in_profile(part, member)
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
    /// members that are both an array and an object of an index signature
    /// that the array is assignable to no type of
    /// ([`Self::is_array_record`]), as `unknown[]` tested of a `Record<string,
    /// unknown>` is, or `Json[]` of a `{ [key: string]: Json }` (row
    /// `record-guard-array`, O-208), or both an array and a primitive, as
    /// TypeScript narrows a `string` where `Array.isArray(v)` is `true`: the
    /// guard's `false` for an array hides no value of its own type. A `ty` that
    /// states such a member itself is held to it.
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

    /// Whether `ty` is an intersection of arrays and of an object of a
    /// `string` index signature to which none of them is assignable, or of a
    /// primitive, which no array is. (An array is to one of a `number` index
    /// signature alone, and to one of `any`.)
    fn is_array_record(&mut self, ty: TypeId) -> bool {
        let (arrays, others): (Vec<TypeId>, Vec<TypeId>) = self
            .parts_of(ty, TypeFlags::INTERSECTION)
            .into_iter()
            .partition(|&part| self.checker.is_array_or_tuple_type(part));
        !arrays.is_empty()
            && others.into_iter().any(|other| {
                self.checker.ty(other).flags.intersects(PRIMITIVE)
                    || self.has_string_index(other)
                        && !arrays
                            .iter()
                            .any(|&array| self.checker.is_type_assignable_in_profile(array, other))
            })
    }

    /// Whether `ty` is an object type with a `string` index signature.
    fn has_string_index(&mut self, ty: TypeId) -> bool {
        self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT)
            && self
                .checker
                .get_index_infos_of_type(ty)
                .iter()
                .any(|&info| {
                    let key = self.checker.index_info(info).key_type;
                    self.checker.ty(key).flags.intersects(TypeFlags::STRING)
                })
    }

    fn is_never(&self, ty: TypeId) -> bool {
        self.checker.ty(ty).flags.intersects(TypeFlags::NEVER)
    }

    /// The errors of the type guard `node` (`text`: `subject` is `ty`) that
    /// `function` implements (O-43, O-138).
    fn guard(&mut self, node: Node, function: Node, subject: &Subject, ty: TypeId, text: &str) {
        let returns = match self.guard_returns(function, subject, ty, true) {
            Ok(returns) => returns,
            Err(limit) => return self.too_large(Stc::UserPredicate, node, text, limit),
        };
        // (Where the body leaves the value wider, its test is not the
        // type's at all: the one repair is said once.)
        if !returns.wide.is_empty() {
            self.wide_guard(node, subject, ty, text, returns);
        } else if !returns.missed.is_empty() {
            self.partial_guard(node, function, subject, (ty, text), returns);
        }
    }

    /// Where `function`, whose result `kept` says that `subject` is of the
    /// type `ty`, returns what it does not test: a guard's `true`.
    ///
    /// # Errors
    ///
    /// The limit that the proof met, so that nothing is known.
    fn guard_returns(
        &mut self,
        function: Node,
        subject: &Subject,
        ty: TypeId,
        kept: bool,
    ) -> Result<Returns, Limit> {
        let ast = self.ast;
        // What a caller's value of the type is within the function.
        let guarded = self
            .checker
            .get_narrowed_type(subject.declared, ty, true, false);
        // (Without the members of a union that no value is of, which a guard's
        // narrowing would keep alone, I-1646.)
        let guarded = self.checker.get_reduced_type(guarded);
        let mut returns = Returns::default();
        let mut proof = self.proof_of(function, subject, ty, None);
        let is_overridden = self.is_overridden_by(function, subject, ty);
        for exit in self.exits(function, subject.flag) {
            self.checker.begin_query();
            proof.asked_at = exit.at.1;
            // (The end of the body, or a `return` of no value: the pin's
            // error of a guard, and `undefined` of any other function.)
            let value = match subject.flag {
                Some(flag) => Some(flag.name),
                None => exit.value.map(|value| skip_parentheses(ast, value)),
            };
            let constant = match value.map(|value| value.kind(ast)) {
                Some(SyntaxKind::TrueKeyword) => Some(true),
                Some(SyntaxKind::FalseKeyword) | None => Some(false),
                Some(_) => None,
            };
            let condition = |outcome| {
                value
                    .filter(|_| constant.is_none())
                    .map(|value| (value, outcome))
            };
            if constant != Some(!kept) {
                let Some(held) = self.type_at(
                    function,
                    subject,
                    subject.declared,
                    exit.flow,
                    condition(kept),
                ) else {
                    return Err(self.limit(&proof));
                };
                let asked = (exit.flow, condition(kept));
                if let Err(member) = self.is_kept(&mut proof, held, (function, subject), asked, ty)
                    && !self
                        .proof_by_names(&mut proof, (function, subject), &exit, asked.1, ty)
                        .is_some_and(|mut proof| {
                            self.is_kept(&mut proof, held, (function, subject), asked, ty)
                                .is_ok()
                        })
                {
                    if self.limit(&proof) != Limit::Flow {
                        return Err(self.limit(&proof));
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
                    // (Of a guard it is said alone; what a function says of an
                    // element by the other outcome is asked too.)
                    if self.nested == 0 {
                        continue;
                    }
                }
            }
            if constant != Some(kept) && !is_overridden {
                let asked = (exit.flow, condition(!kept));
                let types = (guarded, ty);
                let mut left = self.left_by_exit(&mut proof, (function, subject), asked, types)?;
                if left.is_some()
                    && let Some(mut proof) =
                        self.proof_by_names(&mut proof, (function, subject), &exit, asked.1, ty)
                    && let Ok(None) =
                        self.left_by_exit(&mut proof, (function, subject), asked, types)
                {
                    left = None;
                }
                if let Some(left) = left {
                    if self.limit(&proof) != Limit::Flow {
                        return Err(self.limit(&proof));
                    }
                    // (What the names tell was not followed to its end. A callback
                    // still tells what its `true` does.)
                    if self.nested == 0
                        && proof.members.as_ref().is_some_and(Members::is_spent_aside)
                    {
                        return Err(Limit::Members);
                    }
                    let left = self.checker.type_to_string(left);
                    returns.missed.push((
                        exit.at,
                        format!(
                            "`false` is returned here with `{}` possibly of type `{left}`",
                            subject.name
                        ),
                    ));
                    returns.throwers.extend(exit.thrower);
                }
            }
        }
        Ok(returns)
    }

    /// What a value of the type `guarded` may be at the flow node of an exit
    /// that says that it is none of `ty`, past which its expression, if any, has
    /// its outcome; none where the body's tests leave no such value.
    ///
    /// # Errors
    ///
    /// The limit that the walk met.
    fn left_by_exit(
        &mut self,
        proof: &mut Proof,
        (function, subject): (Node, &Subject),
        (flow, condition): (FlowNodeId, Option<(Node, bool)>),
        (guarded, ty): (TypeId, TypeId),
    ) -> Result<Option<TypeId>, Limit> {
        let undone = proof.undone();
        let Some(left) = self.type_past_fills(undone, function, subject, guarded, flow, condition)
        else {
            return Err(self.limit(proof));
        };
        let left = self.but_array_records(left, ty);
        let is_excluded = self.is_never(left)
            || self.excluded_by_guards(
                proof,
                (function, subject),
                (flow, condition),
                (guarded, left, ty),
            )
            || self.excluded_by_members(
                proof,
                (function, subject),
                (flow, condition),
                (guarded, ty),
            );
        Ok((!is_excluded).then_some(left))
    }

    /// Whether `function`, whose predicate is of `this`, is run by no value of
    /// the type `ty`: each has a method of its own in its place (`isLeaf(): this
    /// is Leaf { return false; }` of a base whose `Leaf` overrides it), or is of
    /// a class that neither extends the method's nor is extended by it, as no
    /// object is an instance of both.
    fn is_overridden_by(&mut self, function: Node, subject: &Subject, ty: TypeId) -> bool {
        let ast = self.ast;
        let class = function.parent(ast);
        if subject.name != "this"
            || function.kind(ast) != SyntaxKind::MethodDeclaration
            || is_static(ast, function)
            || !is_class_like(ast, class)
        {
            return false;
        }
        let name = self.checker.sym(function.symbol(ast)).name;
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            let symbol = self.checker.ty(part).symbol;
            if symbol == SymbolId::NIL
                || !self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::CLASS)
            {
                return false;
            }
            let own = self.checker.get_symbol_of_declaration(class);
            let own = self.checker.get_declared_type_of_symbol(own);
            let of = self.checker.get_declared_type_of_symbol(symbol);
            if of != own
                && !self.checker.has_base_type(of, own)
                && !self.checker.has_base_type(own, of)
            {
                return true;
            }
            let method = self.checker.get_property_of_type(part, &name);
            if method == SymbolId::NIL {
                return false;
            }
            let declarations = self.checker.sym(method).declarations.clone();
            declarations.iter().any(|declaration| {
                let of = declaration.parent(ast);
                if declaration.kind(ast) != SyntaxKind::MethodDeclaration
                    || declaration.body(ast).is_nil()
                    || of == class
                {
                    return false;
                }
                // (Not the one that this method overrides: a class that
                // extends the type runs its own body.)
                let of = self.checker.get_symbol_of_declaration(of);
                let of = self.checker.get_declared_type_of_symbol(of);
                self.checker.has_base_type(of, own)
            })
        })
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
                    "`{writer}` may write a member the body tested, so no test of a member before it counts: do it before the tests, or outside the guard; a guard may call the global scope's functions and the program's own by name, where they write no member"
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
            None => "`typeof`, `instanceof`, `in`, a `kind` compared, a test of each member, `Array.isArray(v) && v.every(guard)` for the elements of an array, `v.length === 2` too for a tuple, a guard of each part".to_string(),
        }
    }

    /// The error of a guard that returns `false` for some values of `ty`, at
    /// `missed`.
    fn partial_guard(
        &mut self,
        node: Node,
        function: Node,
        subject: &Subject,
        (ty, text): (TypeId, &str),
        returns: Returns,
    ) {
        let name = &subject.name;
        let target = self.checker.type_to_string(ty);
        let mut paths = returns.missed;
        let tests = tested(&paths, self.ast, self.root);
        let inferred = self.inferred(function);
        let mut thrown = String::new();
        let mut repair = String::new();
        let mut met = FxHashSet::default();
        for thrower in returns.throwers {
            if !met.insert(thrower.at) {
                continue;
            }
            let (why, help) = self.thrower_text(thrower);
            if thrown.is_empty() {
                let at = crate::quoting::quoted_source(self.ast, self.root, thrower.at);
                thrown = format!("; the `catch` runs where `{at}` throws{why}");
                repair = help;
            }
            paths.push((self.range(thrower.at), format!("this may throw{why}")));
        }
        let at = self.range(node);
        self.found.push(Finding {
            code: Stc::GuardFalseBranch,
            at,
            message: format!(
                "the guard says `{text}`, so a caller takes `{target}` out of the type of `{name}` where it returns `false`, but its body does not show that it returns `true` for every `{target}`: {tests}{thrown}"
            ),
            repair: format!(
                "{repair}write the body as the one test that is true for every `{target}` and test the rest at the call, or remove the predicate{inferred}"
            ),
            paths,
        });
    }

    /// Why `thrower` may throw, and what keeps it from it, up to the other repairs.
    fn thrower_text(&self, thrower: Thrower) -> (String, String) {
        let ast = self.ast;
        let Some(row) = thrower.row else {
            return (
                String::new(),
                "take what may throw out of the `try`; otherwise ".to_string(),
            );
        };
        let quoted = crate::quoting::quoted_source(ast, self.root, row);
        let is_name = row.kind(ast) == SyntaxKind::Identifier;
        let named = if is_name { quoted.as_ref() } else { "row" };
        let (lack, test) = match (thrower.lacks.undefined, thrower.lacks.null) {
            (true, true) => (
                "`undefined` or `null`",
                format!("{named} !== undefined && {named} !== null"),
            ),
            (false, true) => ("`null`", format!("{named} !== null")),
            _ => ("`undefined`", format!("{named} !== undefined")),
        };
        let help = if thrower.is_made_there {
            format!(
                "declare `{quoted}` before the `try` and test it (`if ({test}) {{ … }}`); otherwise "
            )
        } else if is_name {
            format!("test `{quoted}` before it is read there (`if ({test}) {{ … }}`); otherwise ")
        } else {
            format!(
                "give `{quoted}` to a `const` before the `try` and test that (`if ({test}) {{ … }}`); otherwise "
            )
        };
        (format!(": `{quoted}` may be {lack} there"), help)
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
                    // the prelude's by what the runtime has for it. The
                    // value of a class, `typeof C`, has the class's symbol
                    // and is no instance of it.)
                    let is_class = self
                        .checker
                        .sym(symbol)
                        .flags
                        .intersects(SymbolFlags::CLASS)
                        && self
                            .checker
                            .ty(ty)
                            .object_flags
                            .intersects(ObjectFlags::CLASS | ObjectFlags::REFERENCE);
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
    /// of an exit past which its expression, if any, has its outcome, is of the
    /// type `ty` there: by that type, or by what else the body tests
    /// ([`Self::shown_otherwise`]). Otherwise what is left open.
    fn is_kept(
        &mut self,
        proof: &mut Proof,
        held: TypeId,
        subject: (Node, &Subject),
        exit: (FlowNodeId, Option<(Node, bool)>),
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        let Err(unshown) = self.is_shown_here(proof, held, subject, exit, ty) else {
            return Ok(());
        };
        // (Where it is shown but for what is written past a test, that is
        // the reason.)
        let mut unshown = unshown;
        if let Some(writer) = self.writer_before(proof) {
            proof.undone().ignore(true);
            let steps = proof.members.as_mut().map(|members| members.renew(None));
            let is_shown = self.is_shown_here(proof, held, subject, exit, ty).is_ok();
            if is_shown
                || matches!(&unshown, Some(Unshown::Member { member, .. })
                    if self.is_write_of(writer, member))
            {
                unshown = Some(Unshown::Writer(writer));
            }
            if let Some(members) = &mut proof.members {
                members.renew(steps);
            }
            proof.undone().ignore(false);
        }
        // (An `every` where nothing else is read is not relied on; another
        // call may have given the type. What writes past it is the reason,
        // where something does.)
        let Some(every) = proof.tests.enclosed.filter(|_| self.is_of(held, ty)) else {
            return Err(unshown);
        };
        let ast = self.ast;
        let writer = proof
            .undone()
            .writers()
            .into_iter()
            .find(|&writer| !is_node_descendant_of(ast, every, writer));
        Err(Some(
            writer.map_or(Unshown::Enclosed(every), Unshown::Writer),
        ))
    }

    /// The write that undoes the most of what is tested before the exit that
    /// is asked about: the last before it, or one past it, of a loop or a
    /// `finally`.
    fn writer_before(&self, proof: &mut Proof) -> Option<Node> {
        let end = proof.asked_at;
        let writers = proof.undone().writers();
        writers
            .iter()
            .rev()
            .find(|writer| writer.end(self.ast) <= end)
            .or_else(|| writers.first())
            .copied()
    }

    /// Whether `writer` is an assignment to what a message names `member`.
    fn is_write_of(&self, writer: Node, member: &str) -> bool {
        writer.kind(self.ast) == SyntaxKind::BinaryExpression
            && crate::quoting::quoted_source(self.ast, self.root, writer.left(self.ast)) == member
    }

    /// [`Self::is_kept`], by the writes that count now.
    fn is_shown_here(
        &mut self,
        proof: &mut Proof,
        held: TypeId,
        subject: (Node, &Subject),
        exit: (FlowNodeId, Option<(Node, bool)>),
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        if self.is_narrowed(proof, held, subject, exit, ty) {
            return Ok(());
        }
        self.shown_otherwise(proof, subject, exit, ty)
    }

    /// Whether what the body tests shows the value to be of the type `ty` at
    /// the flow node of an exit, past which its expression, if any, has
    /// its outcome, where the type TypeScript narrows it to does not: a test that
    /// would show it of a value of any type (`r === "none"` of an `r: T |
    /// "none"`, which TypeScript leaves a `T` too), or those of its members
    /// (`members`). Otherwise the member they leave open.
    fn shown_otherwise(
        &mut self,
        proof: &mut Proof,
        (function, subject): (Node, &Subject),
        (flow, value): (FlowNodeId, Option<(Node, bool)>),
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        let unknown = self.checker.unknown_type;
        if subject.declared != unknown {
            let of_any_type = Subject {
                declared: unknown,
                ..subject.clone()
            };
            if let Some(held) = self.type_at(function, &of_any_type, unknown, flow, value)
                && self.is_narrowed(proof, held, (function, &of_any_type), (flow, value), ty)
            {
                return Ok(());
            }
        }
        let members = self.members(proof, function, subject);
        self.shown(members, flow, value, ty)
    }

    /// Whether the tests of the members of the value leave no value of the
    /// type `guarded` at the flow node of an exit, past which its expression,
    /// if any, has its outcome; a way there that no value of a guard to `ty` takes
    /// by its own type ([`Self::but_array_records`]) is none.
    fn excluded_by_members(
        &mut self,
        proof: &mut Proof,
        (function, subject): (Node, &Subject),
        (flow, value): (FlowNodeId, Option<(Node, bool)>),
        (guarded, ty): (TypeId, TypeId),
    ) -> bool {
        let members = self.members(proof, function, subject);
        self.excluded(members, flow, value, guarded, &mut |rules, undone, way| {
            rules
                .type_past_fills(undone, function, subject, guarded, way, None)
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
        let mut writer = None;
        let mut proof = self.proof_of(function, subject, ty, None);
        // Whether the body tests that it is not `null` or `undefined`, and
        // nothing more.
        let nullish = TypeFacts::EQ_UNDEFINED_OR_NULL;
        let mut is_non_null = ty.is_nil() && self.checker.has_type_facts(falsy, nullish);
        for exit in self.exits(function, subject.flag) {
            self.checker.begin_query();
            proof.asked_at = exit.at.1;
            if ty.is_nil() {
                let Some(left) = self.type_at(function, subject, falsy, exit.flow, None) else {
                    let limit = self.limit(&proof);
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
                    let limit = self.limit(&proof);
                    return self.too_large(Stc::AssertionPredicate, node, text, limit);
                };
                let asked = (exit.flow, None);
                if let Err(member) = self.is_kept(&mut proof, held, (function, subject), asked, ty)
                    && !self
                        .proof_by_names(&mut proof, (function, subject), &exit, None, ty)
                        .is_some_and(|mut proof| {
                            self.is_kept(&mut proof, held, (function, subject), asked, ty)
                                .is_ok()
                        })
                {
                    let limit = self.limit(&proof);
                    if limit != Limit::Flow {
                        return self.too_large(Stc::AssertionPredicate, node, text, limit);
                    }
                    let held = self.checker.type_to_string(held);
                    let shown = self.unshown_text(member.as_ref());
                    if let Some(Unshown::Writer(_)) = member {
                        writer = writer.or(member);
                    }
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
        let repair = if writer.is_some() {
            format!(
                "{}; or remove the predicate and test at the call",
                self.how_to_show(subject, writer.as_ref())
            )
        } else {
            format!(
                "throw on that path ({test}) before the function returns, in the body itself: a helper that throws establishes it only if the helper is an assertion function (`asserts`) or returns `never`, called as a statement{tested_type}; or remove the predicate and test at the call"
            )
        };
        self.found.push(Finding {
            code: Stc::AssertionPredicate,
            at,
            message: format!(
                "the function says `{text}`, but it can return without {state}: {paths}"
            ),
            repair,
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

/// The parameter of `function` at `index`, `this` aside.
fn parameter_at(ast: &Ast, function: Node, index: i32) -> Option<Node> {
    let this = get_this_parameter(ast, function);
    let index = usize::try_from(index).ok()?;
    function
        .parameters(ast)
        .iter()
        .filter(|&parameter| parameter != this)
        .nth(index)
}
