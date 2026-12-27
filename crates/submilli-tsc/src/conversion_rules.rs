//! Row `to-string-shape` (STC0117, a warning; the operator's O-17;
//! PRF-008): a rule of the layer after the check (D-231).
//!
//! String conversion (`String(x)`, a template, `+`) calls a value's
//! `toString` and `JSON.stringify` its `toJson` as `(): string`. A member
//! of one of the names that a class (an instance's), an interface, a type
//! literal or an object literal declares and that cannot be called so is
//! allowed, and no conversion uses it: the warning is at its name, once for
//! a member of several declarations (an overload set, where one signature
//! `(): string` is the conversion's), and not at an object literal's where
//! the type it is written for declares the member.
//!
//! A signature can be called so where it requires no argument and its
//! result is a string (D-1067): `toString(radix?: number): string` is, as
//! in JavaScript.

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

use submilli_front_end::Severity;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    Checker, ContextFlags, ModifierFlags, Node, SignatureKind, SymbolId, SyntaxKind, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::quoting::shortened;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The repair of a member no conversion uses.
const REPAIR: &str = "give it a signature with no required parameter and a `string` result, or rename it and call it by name";

/// The methods conversions call, each with the conversion as a message
/// names it.
const CONVERSIONS: [(&str, &str); 2] = [
    ("toString", "string conversion"),
    ("toJson", "`JSON.stringify`"),
];

/// The warnings of the row over the caller's sources, in the caller's
/// order and by position in each.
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
            let Some((name, conversion)) = conversion_of(checker, ast, node) else {
                continue;
            };
            if let Some(ty) = unused_type(checker, ast, files, node, name) {
                let at = node.name(ast);
                let text = shortened(&checker.type_to_string(ty));
                found.push((
                    get_token_pos_of_node(ast, at, root, false),
                    at.end(ast),
                    format!(
                        "`{name}` of the type `{text}` is not used by {conversion}, which calls `{name}(): string`"
                    ),
                ));
            }
        }
        found.sort_unstable();
        for (start, end, message) in found {
            let mut warning =
                Diagnostic::stc(Stc::ToStringShape, files.span(root, start, end)?, message)
                    .with_note(REPAIR);
            warning.severity = Severity::Warning;
            diagnostics.push(warning);
        }
    }
    Ok(diagnostics)
}

/// The conversion that calls the member `node` declares, by its name.
fn conversion_of(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
) -> Option<(&'static str, &'static str)> {
    let member = match node.kind(ast) {
        SyntaxKind::MethodDeclaration
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::GetAccessor => !node.modifier_flags(ast).intersects(ModifierFlags::STATIC),
        SyntaxKind::MethodSignature
        | SyntaxKind::PropertySignature
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::ShorthandPropertyAssignment => true,
        SyntaxKind::Parameter => {
            crate::ast::is_parameter_property_declaration(ast, node, node.parent(ast))
        }
        _ => false,
    };
    if !member {
        return None;
    }
    let name = node.name(ast);
    // (The port's text of an ASCII name is the name itself.)
    let conversion = match name.kind(ast) {
        SyntaxKind::Identifier | SyntaxKind::StringLiteral => {
            let text = name.text(ast);
            CONVERSIONS.into_iter().find(|(method, _)| *method == text)
        }
        // `["toString"]`, or `[k]` of a `const k = "toString"`, by the name
        // the checker binds it to.
        SyntaxKind::ComputedPropertyName => {
            let symbol = checker.get_symbol_of_declaration_exported(node);
            if symbol.is_nil() {
                return None;
            }
            let text = ast.names.text(&checker.sym(symbol).name);
            CONVERSIONS.into_iter().find(|(method, _)| text == *method)
        }
        _ => None,
    };
    // (A pattern of a destructuring assignment, `({ toString: x } = o)`,
    // reads the member and declares none.)
    conversion.filter(|_| {
        node.parent(ast).kind(ast) != SyntaxKind::ObjectLiteralExpression
            || !crate::ast::is_assignment_target(ast, node.parent(ast))
    })
}

/// The type of the member `name` that `node` declares, where no signature
/// of it is one a conversion calls: `None` of a declaration that is not the
/// member's first in the caller's files, and of an object literal's member
/// that the type it is written for declares in them.
fn unused_type(
    checker: &mut Checker<'_>,
    ast: &Ast,
    files: &Files<'_>,
    node: Node,
    name: &str,
) -> Option<TypeId> {
    checker.begin_query();
    let symbol = checker.get_symbol_of_declaration_exported(node);
    if symbol.is_nil() || first_in_sources(checker, ast, files, symbol) != Some(node) {
        return None;
    }
    let literal = node.parent(ast);
    let ty = match crate::type_parts::recorded_type(checker, literal) {
        Some(recorded) => type_in_literal(checker, recorded, node, name)?,
        None => checker.get_type_of_symbol(symbol),
    };
    if checker.is_type_any(ty) || is_convertible(checker, ty) {
        return None;
    }
    if literal.kind(ast) == SyntaxKind::ObjectLiteralExpression {
        let context = checker.get_contextual_type(literal, ContextFlags::NONE);
        if !context.is_nil() {
            let declared = checker.get_property_of_type_exported(context, name);
            // (The member of a type inferred from the literal, a generic
            // call's argument, is the literal's own.)
            let declaration = (!declared.is_nil())
                .then(|| first_in_sources(checker, ast, files, declared))
                .flatten();
            if declaration.is_some_and(|declaration| declaration != node) {
                return None;
            }
        }
    }
    Some(ty)
}

/// The type of the member `name` that `node` declares in an object literal
/// of the type `recorded`, which the checker recorded for it: asked of the
/// member's own symbol, the checker checks its value again, which holds
/// every literal nested in it. `None` where a later member or a spread of
/// the name overwrites `node`'s, which no conversion meets then.
fn type_in_literal(
    checker: &mut Checker<'_>,
    recorded: TypeId,
    node: Node,
    name: &str,
) -> Option<TypeId> {
    let member = checker.get_property_of_type_exported(recorded, name);
    let declared = !member.is_nil() && checker.sym(member).declarations.contains(&node);
    declared.then(|| checker.get_type_of_symbol(member))
}

/// The first declaration of `symbol` in the caller's files.
fn first_in_sources(
    checker: &Checker<'_>,
    ast: &Ast,
    files: &Files<'_>,
    symbol: SymbolId,
) -> Option<Node> {
    checker
        .sym(symbol)
        .declarations
        .iter()
        .copied()
        .find(|declaration| files.is_source(crate::ast::get_source_file_of_node(ast, *declaration)))
}

/// Whether a value of `ty` (without `null` and `undefined`, an optional
/// member's) is called with no argument for a string.
fn is_convertible(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let ty = checker.get_non_nullable_type(ty);
    let string = checker.string_type;
    let signatures = checker.get_signatures_of_type(ty, SignatureKind::CALL);
    signatures.iter().any(|&signature| {
        checker.get_min_argument_count(signature) == 0 && {
            let result = checker.get_return_type_of_signature(signature);
            checker.is_type_assignable_to(result, string)
        }
    })
}
