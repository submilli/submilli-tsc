//! Row `prototype-mutation` (the operator's O-85; PRF-009): a program sets
//! and reads no prototype, a rule of the layer after the check (D-231),
//! which only adds its errors in `submilli` mode (STC0126). The runtime's
//! objects have none: a class's methods are its own table's.
//!
//! - **`__proto__: v`** in an object literal, by an identifier or a string
//!   name, which sets the literal's prototype in JavaScript (Annex B) and
//!   which TypeScript types as a property of the literal: the error is at
//!   the name. A shorthand `{ __proto__ }`, a method and a computed
//!   `["__proto__"]: v` are own properties, and a name in an assignment
//!   pattern reads one.
//! - **`C.prototype`** (or `C["prototype"]`) of a class, the member the
//!   binder declares of each: the error is at the access.
//!
//! The rest of the row is the pin's: the prelude declares no `prototype`
//! of a function, no `__proto__`, `Object.create`, `Object.defineProperty`,
//! `Object.setPrototypeOf` nor `Object.getPrototypeOf` (TS2339), and no
//! `Reflect` (TS2304).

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

use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, get_source_file_of_node};
use crate::diagnostic::{Diagnostic, Stc};
use crate::early_error_rules::Patterns;
use crate::prelude::{Checker, Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, literal_text};
use crate::span_sets::Inners;

/// The message of a literal's `__proto__: v`.
const LITERAL: &str =
    "`__proto__` sets the prototype of the object literal, and objects have no prototype to set";

/// Its repair.
const LITERAL_REPAIR: &str = "spread the value to copy its properties (`{ ...base, x: 1 }`), or write a class that extends its class; for a property of that name, write its key computed (`[\"__proto__\"]: value`)";

/// The errors of the row over the caller's sources, in the caller's order
/// and by position in each; none where the pin reports an error
/// (`pin_errors`) within the finding's node.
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
    checker.begin_query();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, String, String)> = Vec::new();
        let mut patterns = Patterns::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let (at, message, repair) = if sets_a_prototype(ast, &mut patterns, node) {
                (
                    node.name(ast),
                    LITERAL.to_string(),
                    LITERAL_REPAIR.to_string(),
                )
            } else if let Some(class) = prototype_of(ast, checker, node) {
                let data = checker.sym(class);
                let name = literal_text(ast.names.text(&data.name));
                let own = data
                    .declarations
                    .iter()
                    .any(|&declaration| files.is_source(get_source_file_of_node(ast, declaration)));
                let message = format!("the class `{name}` has no prototype object to read");
                let repair = if own {
                    format!(
                        "declare the member in the class `{name}`, and call its methods on an instance"
                    )
                } else {
                    format!(
                        "call the methods of `{name}` on an instance; a member to add to a class declared outside this program is a function of your own that takes the instance"
                    )
                };
                (node, message, repair)
            } else {
                continue;
            };
            let start = get_token_pos_of_node(ast, at, root, false);
            if !pin_errors.any_within(files.span(root, start, at.end(ast))?) {
                found.push((start, at.end(ast), message, repair));
            }
        }
        found.sort_unstable();
        for (start, end, message, repair) in found {
            diagnostics.push(
                Diagnostic::stc(
                    Stc::PrototypeMutation,
                    files.span(root, start, end)?,
                    message,
                )
                .with_note(repair),
            );
        }
    }
    Ok(diagnostics)
}

/// Whether `node` is a property `__proto__: v` of an object literal that is
/// no assignment pattern, by a name that is not computed.
fn sets_a_prototype(ast: &Ast, patterns: &mut Patterns, node: Node) -> bool {
    if node.kind(ast) != SyntaxKind::PropertyAssignment {
        return false;
    }
    let name = node.name(ast);
    matches!(
        name.kind(ast),
        SyntaxKind::Identifier | SyntaxKind::StringLiteral
    ) && name.text(ast) == "__proto__"
        && !patterns.is_assignment_pattern(ast, node.parent(ast))
}

/// The class whose `prototype`, the member the binder declares of each, the
/// access `node` reads.
pub(crate) fn prototype_of(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<SymbolId> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    ) {
        return None;
    }
    let symbol = checker.typed_facts().expression(node)?.symbol?;
    checker
        .sym(symbol)
        .flags
        .intersects(SymbolFlags::PROTOTYPE)
        .then(|| checker.get_parent_of_symbol_exported(symbol))
}
