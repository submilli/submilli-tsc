//! The rules of exceptions after the check (D-231; PRF-012), which only add
//! their errors in `submilli` mode, each with the repair:
//!
//! - **a thrown value of no `Error` class** (row `throw-error-only`, the
//!   operator's O-19; STC0043): `throw` takes an instance of the global
//!   `Error` class or of a class derived from it, as upstream's checker
//!   does (`expected `Error`, got `T``). It is what makes an unannotated
//!   catch variable an `Error` (row `catch-binding-error`, O-19) and an
//!   `Error` annotation (row `typed-multi-catch`, O-96) sound: nothing
//!   else reaches a catch clause. TypeScript takes a value of any type
//!   (`checkThrowStatement`);
//! - **a catch clause no error reaches** (row `typed-multi-catch`, the
//!   operator's O-96; STC0042): `submilli` mode's grammar gives a `try`
//!   several catch clauses, which the caught error is tried against in
//!   their order. A clause annotated with a class derived from the global
//!   `Error` binds the errors of that class and of its subclasses only (by
//!   the class's nominal identity), and a clause of `Error`, `unknown` or
//!   `any`, of no annotation or of no variable binds every error. A clause
//!   an earlier clause leaves no error to is an error (upstream's
//!   `infer_catch_type`): after a clause that binds every error; of the
//!   class of an earlier clause (a duplicate), or of a class derived from
//!   it (the checker's `hasBaseType`, the base classes' chain).
//!
//! The thrown value's error is at the value. A clause's is at its
//! variable's annotation (its variable where it has none, its `catch`
//! keyword where it has no variable), with the earlier clause as a note.
//!
//! What they do not own: a file the checker does not check (none in
//! `submilli` mode, where a `// @ts-nocheck` file is checked, row
//! `suppression-directives`); a thrown value the checker types `any` (the
//! lowering's refusal) or `never` (no value is thrown); a catch clause
//! whose annotation the checker rejects (TS1196, a type that is no `Error`
//! class, or TS2304, a name that resolves to nothing: its variable is of
//! the error type), which binds nothing and makes no later clause
//! unreachable; a `try` of one clause, which every error may reach. They
//! report under a `// @ts-ignore` as anywhere: no directive hides an error
//! in `submilli` mode, and a profile row's error is no error of
//! TypeScript's to suppress.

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

use crate::diagnostic::{Diagnostic, Stc};
use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};

use crate::ast::Ast;
use crate::prelude::{Checker, Node, ObjectFlags, SyntaxKind, TypeFlags, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The help of a thrown value of no `Error` class (upstream's).
const THROW_AN_ERROR: &str =
    "throw `new Error(\"...\")` or an instance of a class that `extends Error`";

/// The help of a thrown catch variable annotated `unknown`: a rethrow,
/// whose repair keeps the caught error.
const RETHROW_UNKNOWN: &str = "remove the `: unknown` annotation (an unannotated catch variable is an `Error`), or narrow the value with `if (e instanceof Error) throw e;`";

/// The help of a thrown value TypeScript assigns to `Error` by its members
/// alone: an interface's or an object type's.
const ERROR_SHAPED: &str = "a value of an interface or an object type may be a plain object, which is no `Error` though it has `Error`'s members: throw `new Error(\"...\")` or an instance of a class that `extends Error`";

/// The help of a clause after one that binds every error.
const AFTER_EVERY_ERROR: &str = "remove the clause, or move it before the clause that catches every error: the clauses are tried in their order";

/// The help of a clause of a class derived from an earlier clause's
/// (upstream's).
const REORDER: &str = "reorder the clauses so the more specific error class comes first";

/// The STC0042 and STC0043 errors of the caller's sources, in the caller's
/// order and by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file, or
/// when the checker recorded no type for a thrown value.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let error = checker.get_global_type("Error", 0, false);
    // A global scope of no `Error` class (a caller's prelude of none): the
    // checker's hooks keep the pin's catch variables and annotations
    // there (`global_error_class`), so no value is an `Error` the rules
    // could ask for, and they report nothing.
    if !checker
        .ty(error)
        .object_flags
        .intersects(ObjectFlags::CLASS)
    {
        return Ok(Vec::new());
    }
    let mut memo = Memo::default();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        // A file the checker does not check has no rule's error either:
        // neither a thrown value's type nor a clause's is checked there (a
        // `// @ts-nocheck` file is checked in `submilli` mode, row
        // `suppression-directives`).
        if crate::program::skip_type_checking(program, root, false) {
            continue;
        }
        let mut found = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            match node.kind(ast) {
                SyntaxKind::ThrowStatement => {
                    checker.begin_query();
                    thrown_value(checker, ast, root, node, error, &mut memo, &mut found)?;
                }
                SyntaxKind::TryStatement => {
                    checker.begin_query();
                    unreachable_clauses(checker, ast, root, node, error, &mut found);
                }
                _ => {}
            }
        }
        found.sort_unstable_by_key(|finding| finding.at);
        for finding in found {
            let span = files.span(root, finding.at.0, finding.at.1)?;
            let mut diagnostic =
                Diagnostic::stc(finding.code, span, finding.message).with_note(finding.help);
            if let Some(((start, end), note)) = finding.note {
                diagnostic = diagnostic.with_related(files.span(root, start, end)?, note);
            }
            diagnostics.push(diagnostic);
        }
    }
    Ok(diagnostics)
}

/// A finding: where it is reported, its texts, and its note (the earlier
/// clause's anchor and text), if any.
struct Finding {
    /// STC0043 of a thrown value, STC0042 of a clause.
    code: Stc,
    at: (i32, i32),
    message: String,
    help: String,
    note: Option<((i32, i32), String)>,
}

/// The STC0043 error of the `throw` statement `statement` of the file
/// `root`, if its value is of no `Error` class, added to `found`.
///
/// # Errors
///
/// An internal failure when the checker recorded no type for the value
/// it checked: every checked expression has one.
fn thrown_value(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    statement: Node,
    error: TypeId,
    memo: &mut Memo,
    found: &mut Vec<Finding>,
) -> Result<(), CompilerFailure> {
    let value = statement.expression(ast);
    // The type the checker recorded for the value (of none where the
    // statement has none, which is a syntax error).
    let Some(ty) = checker
        .typed_facts()
        .expression(value)
        .map(|facts| facts.ty)
    else {
        return Ok(());
    };
    if ty.is_nil() {
        return Err(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "the checker recorded no type for a thrown value".to_string(),
        });
    }
    if instance_of(checker, ty, error, memo, 0) {
        return Ok(());
    }
    let text = checker.type_to_string(ty);
    let help = if is_unknown_catch_variable(checker, ast, value) {
        RETHROW_UNKNOWN
    } else if checker.is_type_assignable_to(ty, error) {
        ERROR_SHAPED
    } else {
        THROW_AN_ERROR
    };
    found.push(Finding {
        code: Stc::ThrowOfNoError,
        at: (
            get_token_pos_of_node(ast, value, root, false),
            value.end(ast),
        ),
        message: format!("expected `Error`, got `{text}`"),
        help: help.to_string(),
        note: None,
    });
    Ok(())
}

/// Whether the thrown `value`, of no `Error`, is a name of a catch
/// clause's variable (in parentheses or not), which is then annotated
/// `unknown`: a rethrow.
fn is_unknown_catch_variable(checker: &mut Checker<'_>, ast: &Ast, value: Node) -> bool {
    let name = crate::ast::skip_parentheses(ast, value);
    if name.kind(ast) != SyntaxKind::Identifier {
        return false;
    }
    // A name the checker resolves to nothing is its unknown symbol, of
    // no declaration; so is `arguments`.
    let symbol = checker.get_resolved_symbol(name);
    let declaration = checker.sym(symbol).value_declaration;
    if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::VariableDeclaration {
        return false;
    }
    // A catch variable of no `Error` is one annotated `unknown` (or an
    // alias of it): an unannotated one is an `Error`, one of `any` or a
    // class an instance, a rejected annotation the error type.
    declaration.parent(ast).kind(ast) == SyntaxKind::CatchClause
}

/// The answers of a check's walks, shared by every thrown value of the
/// program: a type's answer is the type's alone.
#[derive(Default)]
struct Memo {
    /// Whether every value of a type is an `Error` ([`instance_of`]):
    /// `None` while it is decided (a type met again on its own walk, a
    /// constraint's cycle, is no instance).
    instances: FxHashMap<TypeId, Option<bool>>,
    /// Whether a class or interface (a target type) or an intersection is
    /// or derives from the global `Error` ([`derives_from`]).
    derived: FxHashMap<TypeId, bool>,
}

/// How deep [`instance_of`] goes into a type's members and constraints: a
/// base constraint is resolved (no type variable), a union's members are
/// no unions and an intersection's no intersections, so a type the
/// checker built is a few levels deep and never reaches it. It is a
/// defence of the recursion; a deeper type would be taken as no instance
/// (and that answer kept, which no type the checker builds meets).
const TYPE_DEPTH: usize = 8;

/// Whether every value of `ty` is an instance of the class `error` or of a
/// class derived from it, at `depth`: `any` and `never` too (see the module
/// documentation); each member of a union; some member of an
/// intersection; a type variable's base constraint. Each type's answer is
/// kept in `memo`, so a type is decided once in the whole check.
fn instance_of(
    checker: &mut Checker<'_>,
    ty: TypeId,
    error: TypeId,
    memo: &mut Memo,
    depth: usize,
) -> bool {
    if let Some(answer) = memo.instances.get(&ty) {
        return answer.unwrap_or(false);
    }
    if depth > TYPE_DEPTH {
        return false;
    }
    memo.instances.insert(ty, None);
    let answer = decide_instance(checker, ty, error, memo, depth.saturating_add(1));
    memo.instances.insert(ty, Some(answer));
    answer
}

/// [`instance_of`] of `ty`, its members and constraint at `below`.
fn decide_instance(
    checker: &mut Checker<'_>,
    ty: TypeId,
    error: TypeId,
    memo: &mut Memo,
    below: usize,
) -> bool {
    let (flags, object_flags) = {
        let data = checker.ty(ty);
        (data.flags, data.object_flags)
    };
    if flags.intersects(TypeFlags::ANY | TypeFlags::NEVER) {
        return true;
    }
    if flags.intersects(TypeFlags::UNION) {
        let members = checker.ty(ty).types_list();
        return members
            .iter()
            .all(|&member| instance_of(checker, member, error, memo, below));
    }
    if flags.intersects(TypeFlags::INTERSECTION) {
        let members = checker.ty(ty).types_list();
        return members
            .iter()
            .any(|&member| instance_of(checker, member, error, memo, below));
    }
    if flags.intersects(TypeFlags::INSTANTIABLE) {
        let constraint = checker.get_base_constraint_of_type(ty);
        return !constraint.is_nil() && instance_of(checker, constraint, error, memo, below);
    }
    if !object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE) {
        return false;
    }
    // An instance of a class: an interface's value may be any object of
    // its members (TypeScript's structural assignability), which no class
    // made.
    let target = checker.get_target_type(ty);
    if !checker
        .ty(target)
        .object_flags
        .intersects(ObjectFlags::CLASS)
    {
        return false;
    }
    derives_from(checker, target, error, memo)
}

/// The node of [`derives_from`]'s walk that `ty` is: a class's or an
/// interface's target type, or an intersection (a mixin's base); none for
/// any other type, which derives from nothing.
fn base_node(checker: &mut Checker<'_>, ty: TypeId) -> Option<TypeId> {
    let (flags, object_flags) = {
        let data = checker.ty(ty);
        (data.flags, data.object_flags)
    };
    if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE) {
        Some(checker.get_target_type(ty))
    } else if flags.intersects(TypeFlags::INTERSECTION) {
        Some(ty)
    } else {
        None
    }
}

/// The walk's nodes below `node`: a target's base types, an
/// intersection's members.
fn base_children(checker: &mut Checker<'_>, node: TypeId) -> Vec<TypeId> {
    if checker.ty(node).flags.intersects(TypeFlags::INTERSECTION) {
        checker.ty(node).types_list().to_vec()
    } else {
        checker.get_base_types_shared(node).to_vec()
    }
}

/// Whether the walk's node `node` is the global `error` class or derives
/// from it, through its base types (the checker's `hasBaseType`) and an
/// intersection's members. Each node's answer is kept in `memo`, so the
/// classes of a chain are decided once each in the whole check: an
/// explicit post-order walk, a node on the walk (a cycle of bases, which
/// the checker reports) counted as no `Error`.
fn derives_from(checker: &mut Checker<'_>, node: TypeId, error: TypeId, memo: &mut Memo) -> bool {
    let mut on_walk: FxHashSet<TypeId> = FxHashSet::default();
    let mut stack = vec![(node, false)];
    while let Some((at, expanded)) = stack.pop() {
        if memo.derived.contains_key(&at) {
            continue;
        }
        if at == error {
            memo.derived.insert(at, true);
            continue;
        }
        let children = base_children(checker, at);
        let mut below = Vec::with_capacity(children.len());
        for child in children {
            if let Some(child) = base_node(checker, child) {
                below.push(child);
            }
        }
        if expanded {
            let answer = below
                .iter()
                .any(|child| memo.derived.get(child).copied().unwrap_or(false));
            on_walk.remove(&at);
            memo.derived.insert(at, answer);
            continue;
        }
        if !on_walk.insert(at) {
            continue;
        }
        stack.push((at, true));
        for child in below {
            if !memo.derived.contains_key(&child) && !on_walk.contains(&child) {
                stack.push((child, false));
            }
        }
    }
    memo.derived.get(&node).copied().unwrap_or(false)
}

/// What errors a catch clause binds.
#[derive(Clone, Copy)]
enum Binds {
    /// Every error: of no variable, or of `Error`, `unknown` or `any`.
    Every,
    /// The errors of this class and of its subclasses.
    Class(TypeId),
    /// None that the rule can tell: the variable's annotation is the
    /// checker's error (TS1196, TS2304), which is that error's.
    Rejected,
}

/// The unreachable clauses of the `try` statement `statement` of the file
/// `root`, added to `found`.
fn unreachable_clauses(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    statement: Node,
    error: TypeId,
    found: &mut Vec<Finding>,
) {
    let later = statement.later_catch_clauses(ast).nodes(ast);
    if later.is_empty() {
        return;
    }
    let first = statement.catch_clause(ast);
    // The earlier clauses that bind something: those of a class, by the
    // class (the first of each), and the first that binds every error.
    let mut classes: FxHashMap<TypeId, (usize, Node)> = FxHashMap::default();
    let mut every: Option<Node> = None;
    for (index, clause) in std::iter::once(first).chain(later).enumerate() {
        let binds = binds(checker, ast, clause, error);
        let at = anchor(ast, root, clause);
        if let Some(earlier) = every {
            found.push(Finding {
                code: Stc::UnreachableCatch,
                at,
                message:
                    "unreachable `catch` clause: an earlier clause already catches every error"
                        .to_string(),
                help: AFTER_EVERY_ERROR.to_string(),
                note: Some((
                    anchor(ast, root, earlier),
                    "every error is caught here".to_string(),
                )),
            });
            continue;
        }
        match binds {
            Binds::Every => every = Some(clause),
            Binds::Class(class) => match shadowing(checker, class, &classes) {
                Some((earlier_class, earlier)) => {
                    let name = checker.type_to_string(class);
                    let finding = if earlier_class == class {
                        Finding {
                            code: Stc::UnreachableCatch,
                            at,
                            message: format!("duplicate `catch` clause for `{name}`"),
                            help: format!(
                                "remove the clause: an earlier clause already catches `{name}`"
                            ),
                            note: Some((
                                anchor(ast, root, earlier),
                                "previously caught here".to_string(),
                            )),
                        }
                    } else {
                        let earlier_name = checker.type_to_string(earlier_class);
                        Finding {
                            code: Stc::UnreachableCatch,
                            at,
                            message: format!(
                                "unreachable `catch` clause: `{name}` extends `{earlier_name}`, which an earlier clause already catches"
                            ),
                            help: REORDER.to_string(),
                            note: Some((
                                anchor(ast, root, earlier),
                                format!("`{earlier_name}` caught here"),
                            )),
                        }
                    };
                    found.push(finding);
                }
                None => {
                    classes.insert(class, (index, clause));
                }
            },
            Binds::Rejected => {}
        }
    }
}

/// The first of the earlier clauses' `classes` (by its clause's position)
/// that `class` is or derives from, with its clause: the checker's
/// `hasBaseType` against each, as one walk of `class`'s base types (its
/// base classes, an intersection's parts) that visits each type once.
fn shadowing(
    checker: &mut Checker<'_>,
    class: TypeId,
    classes: &FxHashMap<TypeId, (usize, Node)>,
) -> Option<(TypeId, Node)> {
    let mut first: Option<(usize, TypeId, Node)> = None;
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut stack = vec![class];
    while let Some(t) = stack.pop() {
        let (flags, object_flags) = {
            let ty = checker.ty(t);
            (ty.flags, ty.object_flags)
        };
        if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE) {
            let target = checker.get_target_type(t);
            if !seen.insert(target) {
                continue;
            }
            if let Some(&(index, clause)) = classes.get(&target)
                && first.is_none_or(|(earliest, _, _)| index < earliest)
            {
                first = Some((index, target, clause));
            }
            stack.extend(checker.get_base_types_shared(target).iter().copied());
        } else if flags.intersects(TypeFlags::INTERSECTION) && seen.insert(t) {
            stack.extend(checker.ty(t).types_list().iter().copied());
        }
    }
    first.map(|(_, class, clause)| (class, clause))
}

/// What errors the catch clause `clause` binds, by the checker's type of
/// its variable.
fn binds(checker: &mut Checker<'_>, ast: &Ast, clause: Node, error: TypeId) -> Binds {
    let declaration = clause.variable_declaration(ast);
    if declaration.is_nil() {
        return Binds::Every;
    }
    let symbol = checker.get_symbol_of_declaration(declaration);
    // The variable's type, of a name or of a pattern alike.
    let t = if symbol.is_some() {
        checker.get_type_of_symbol(symbol)
    } else {
        checker.get_type_for_binding_element_parent(declaration, crate::prelude::CheckMode::NORMAL)
    };
    // The checker's error type: TS1196's, or an annotation that names
    // nothing (TS2304), whose own error is the root.
    if checker.is_error_type(t) {
        return Binds::Rejected;
    }
    if checker.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
        return Binds::Every;
    }
    // A clause of the global `Error` binds every error: no other is
    // thrown (row `throw-error-only`, O-19), and the back end binds every
    // error so (`catch_filter_class`).
    if declaration.type_(ast).is_nil() || t == error {
        return Binds::Every;
    }
    Binds::Class(t)
}

/// The range a finding about the catch clause `clause` of the file `root`
/// is anchored at: its variable's annotation, else its variable, else its
/// `catch` keyword.
fn anchor(ast: &Ast, root: Node, clause: Node) -> (i32, i32) {
    let declaration = clause.variable_declaration(ast);
    let node = if declaration.is_nil() {
        let start = get_token_pos_of_node(ast, clause, root, false);
        // The keyword's five bytes, within the clause.
        let end = start.saturating_add(5).min(clause.end(ast));
        return (start, end);
    } else if declaration.type_(ast).is_some() {
        declaration.type_(ast)
    } else {
        declaration.name(ast)
    };
    (get_token_pos_of_node(ast, node, root, false), node.end(ast))
}
