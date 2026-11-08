//! The names user code cannot use (row `absent-globals`, D-106): the
//! global scope holds a few declarations only for the pin's checker
//! (`global_scope::CHECKER_ONLY`: `Function`, `Symbol`, ...), names the
//! renderer makes for itself (`global_scope::RESERVED_PREFIX`: placeholders,
//! hidden types, module namespaces, encoded names, in any library file),
//! and the checker makes `globalThis` itself. The runtime has none of them. A reference in the caller's
//! sources that resolves to one is an error (STC0027) at the reference,
//! after the check, which only adds it: a name the caller declares itself
//! resolves to the caller's declaration and is not reported, while a
//! global augmentation of a checker-only name is still the checker's.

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

use submilli_tsc_contract::compiler_error::CompilerFailure;
use submilli_tsc_contract::{Diagnostic, Severity};

use crate::ast::get_source_file_of_node;
use std::collections::{BTreeMap, BTreeSet};

use crate::global_scope::{
    CHECKER_ONLY, GlobalScope, INTERNAL_FILE, LIBRARY_DIRECTORY, RESERVED_PREFIX,
};
use crate::prelude::{Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::{self, CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};

/// The STC0027 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a reference's range is outside its file.
pub fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let internal =
        program::get_source_file(program, &format!("{LIBRARY_DIRECTORY}/{INTERNAL_FILE}"));
    let library: BTreeSet<Node> = scope
        .files()
        .iter()
        .map(|file| {
            program::get_source_file(program, &format!("{LIBRARY_DIRECTORY}/{}", file.name))
        })
        .collect();
    let checker = pool.checker();
    let mut found = Vec::new();
    // Per symbol, whether the internal file declares it and whether a
    // library file does: a symbol merged from many declarations is read
    // once.
    let mut verdicts: BTreeMap<SymbolId, (bool, bool)> = BTreeMap::new();
    for root in files.roots() {
        let first = found.len();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            // A name, or a string naming a member by element access
            // (`Math["__submilli_name_…"]`).
            let named = match node.kind(ast) {
                SyntaxKind::Identifier => true,
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                    node.parent(ast).kind(ast) == SyntaxKind::ElementAccessExpression
                }
                _ => false,
            };
            if !named {
                continue;
            }
            let name = text_of(&node.text(ast));
            if !name.starts_with(RESERVED_PREFIX) && !CHECKER_ONLY.contains(&name.as_str()) {
                continue;
            }
            // `{ Symbol }` names the property and reads the value.
            let parent = node.parent(ast);
            let mut symbol = if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment {
                checker.get_shorthand_assignment_value_symbol(parent)
            } else {
                checker.get_symbol_at_location(node, true)
            };
            if symbol.is_nil() {
                continue;
            }
            // `export { Symbol }` is an alias of what it names.
            if checker.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
                symbol = checker.resolve_alias(symbol);
            }
            // A declaration of the internal file makes it the checker's,
            // even merged with a global augmentation of the caller's; so
            // does one of any library file under a name the renderer made
            // (`Temporal.__submilli_name_…` of a namespace member whose key
            // is no identifier), but not a caller's export spelled with the
            // prefix, which is declared under its encoding, nor a caller's
            // member.
            let merged = checker.get_merged_symbol(symbol);
            let (in_internal, in_library) = *verdicts.entry(merged).or_insert_with(|| {
                let declarations = &checker.sym(merged).declarations;
                let files = || {
                    declarations
                        .iter()
                        .map(|declaration| get_source_file_of_node(ast, *declaration))
                };
                (
                    files().any(|file| file == internal),
                    files().any(|file| library.contains(&file)),
                )
            });
            // A member is named by the caller's own name, written as is
            // (the renderer's one member is keyed by a unique symbol).
            let merged_symbol = checker.sym(merged);
            let renderers_name = in_library
                && name.starts_with(RESERVED_PREFIX)
                && !merged_symbol
                    .flags
                    .intersects(SymbolFlags::CLASS_MEMBER | SymbolFlags::ENUM_MEMBER)
                && ast.names.text(&merged_symbol.name) == name;
            let checker_only =
                symbol == checker.global_this_symbol || in_internal || renderers_name;
            if checker_only {
                found.push(unavailable(files, root, node, &name)?);
            }
        }
        if let Some(of_root) = found.get_mut(first..) {
            of_root.sort_by_key(|diagnostic| diagnostic.span.start);
        }
    }
    Ok(found)
}

fn unavailable(
    files: &Files<'_>,
    root: Node,
    node: Node,
    name: &str,
) -> Result<Diagnostic, CompilerFailure> {
    let ast = files.ast();
    let start = get_token_pos_of_node(ast, node, root, false);
    Ok(Diagnostic {
        severity: Severity::Error,
        span: files.span(root, start, node.end(ast))?,
        message: format!("`{name}` is not available in Submilli"),
        help: vec![
            "the runtime has no such global; the type checker declares it for its own use only"
                .to_string(),
        ],
        notes: Vec::new(),
    })
}
