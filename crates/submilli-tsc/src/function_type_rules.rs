//! Row `no-function-type` (the operator's O-18; PRF-017, D-898): this
//! language profile has no `Function` type, so a `typeof x === "function"`
//! test of a value of no function type narrows it to nothing (an
//! `unknown` stays `unknown`), where TypeScript narrows it to the global
//! `Function` (of an `unknown`, a `{}` or an `object`) or to `T &
//! Function` (of a type parameter's value). A rule of the layer after the
//! check (D-231), STC0072, at each read TypeScript narrows to a type that
//! holds the checker's `Function` where the read's type before the
//! narrowing does not: a name, a member or an element read, `this`, or an
//! element of a pattern, narrowed as the member it takes (I-780).
//! The test itself is TypeScript's, and so is a union's narrowing to its
//! function types (`string | (() => number)` to `() => number`), which
//! holds no `Function`.
//!
//! The narrowing is the only way the type comes into a program: the name
//! `Function` is the checker's alone (STC0027, row `absent-globals`, whose
//! error at the written type covers what holds it), and no declaration of
//! the global scope names it. What holds a narrowed read's type (`[x]`,
//! a function that returns `x`) is this error's: the lowering's covering
//! takes it as the root of its refusals of the type, as an implicit
//! `any`'s, of the value it is at, whatever holds it (`lowering::covering`).
//!
//! What it does not own: a call of such a value, whose `any` row `any-ban`
//! takes as the callee's (`any_rules`, which runs after it, finds this
//! error within the call).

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

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::pattern_reads::destructuring;
use crate::prelude::{Checker, ExpressionFacts, Node, SyntaxKind, TypeData, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The repair of a read narrowed to a type of `Function`.
const REPAIR: &str = "declare the value with a type that names the function types it may hold (`number | ((n: number) => number)`), which the test then narrows to; a value of no function type cannot be called";

/// The errors of row `no-function-type` over the caller's sources, by
/// position in each, in the caller's order of the files. An error within
/// a read (the pin's TS18048 at a receiver that may be `undefined`) leaves
/// it narrowed to `Function` once fixed: the read is a finding still.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    // (Once for the rule: each question is a walk of a type the check
    // made, or the type of `this` before its narrowing.)
    checker.begin_query();
    let mut holds: FxHashMap<TypeId, bool> = FxHashMap::default();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, String)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            // (A binding, which has the type of the member it takes, narrowed
            // as a read of it, I-780.)
            if let Some((pattern, value)) = destructuring(ast, node) {
                for read in crate::pattern_reads::reads(checker, ast, pattern, value) {
                    if holds_function(checker, &mut holds, read.narrowed)
                        && !holds_function(checker, &mut holds, read.declared)
                    {
                        found.push(finding(ast, checker, root, read.element, read.narrowed));
                    }
                }
            }
            let Some(facts) = checker.typed_facts().expression(node).copied() else {
                continue;
            };
            let Some(declared) = declared_before_narrowing(ast, checker, node, &facts) else {
                continue;
            };
            if holds_function(checker, &mut holds, declared) {
                continue;
            }
            if holds_function(checker, &mut holds, facts.ty) {
                found.push(finding(ast, checker, root, node, facts.ty));
            }
        }
        found.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        for (start, end, message) in found {
            diagnostics.push(
                Diagnostic::stc(Stc::FunctionType, files.span(root, start, end)?, message)
                    .with_note(REPAIR),
            );
        }
    }
    Ok(diagnostics)
}

/// The finding at `node` of the source `root`, which TypeScript narrows to
/// `narrowed`: its range and its message.
fn finding(
    ast: &Ast,
    checker: &mut Checker<'_>,
    root: Node,
    node: Node,
    narrowed: TypeId,
) -> (i32, i32, String) {
    let message = format!(
        "TypeScript narrows '{}' here to '{}', and this language profile has no 'Function' type: a 'typeof' test of \"function\" narrows a value of no function type to nothing.",
        crate::quoting::quoted_source(ast, root, node),
        crate::quoting::shortened(&checker.type_to_string(narrowed)),
    );
    (
        get_token_pos_of_node(ast, node, root, false),
        node.end(ast),
        message,
    )
}

/// Of a read `node` recorded with `facts`, the type before the flow
/// narrowed it: a name's declared type, a member's or an element's that
/// the check asked the flow walk with, `this`'s before its narrowing; none
/// of any other expression, nor of a read the flow walk was not asked
/// about (a function's or a class's name). An element access whose key
/// names a property, which the walk narrows inside the indexed access and
/// again as a whole, records the first narrowing's type as its declared
/// one: the property's type is the one before (as `any_rules` reads it).
fn declared_before_narrowing(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    facts: &ExpressionFacts,
) -> Option<TypeId> {
    match node.kind(ast) {
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
            match facts.symbol {
                Some(symbol) if facts.narrowed_inside => Some(checker.get_type_of_symbol(symbol)),
                _ => facts.declared,
            }
        }
        SyntaxKind::Identifier => facts.declared,
        SyntaxKind::ThisKeyword => crate::any_rules::declared_this(ast, checker, node),
        _ => None,
    }
}

/// Whether the checker's type `ty` holds its global `Function` where a
/// narrowing puts it (`narrowTypeByTypeFacts` maps each member of the
/// type it narrows to itself, to the implied `Function` or to its
/// intersection with it): `ty` itself, a member of a union or of an
/// intersection, or a member of an intersection that is a member of a
/// union. Each member asked once: the walk is as long as the type.
pub(crate) fn holds_function(
    checker: &mut Checker<'_>,
    holds: &mut FxHashMap<TypeId, bool>,
    ty: TypeId,
) -> bool {
    if let Some(held) = holds.get(&ty) {
        return *held;
    }
    let function = checker.global_function_type;
    let is_or_holds = |part: TypeId| {
        part == function
            || matches!(&checker.ty(part).data, TypeData::Intersection(intersection)
                if intersection.union_or_intersection.types.contains(&function))
    };
    let held = is_or_holds(ty)
        || matches!(&checker.ty(ty).data, TypeData::Union(union)
            if union.union_or_intersection.types.iter().any(|member| is_or_holds(*member)));
    holds.insert(ty, held);
    held
}
