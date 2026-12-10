//! The Submilli rules of what an import binds and what a script may
//! declare (INT-013; rows `prelude-import-noop` and the script mode of
//! `ambient-declarations` of `docs/divergences.md`), checked after the
//! pin's check, which they only add to:
//!
//! - A package module's export list that names a name a forgiven import of
//!   prelude namespaces binds is STC0033 (the operator's O-110: the import
//!   is a no-op, so the name is a global, which TypeScript cannot export
//!   either).
//! - A script declares nothing ambient: each `declare` is STC0032 (the
//!   operator's ruling O-86; a package compile accepts `declare` as the
//!   pin does).
//!
//! The command line checks files that import each other, as a package's
//! modules do, so the script rules are not its; it reports STC0033 as it
//! reports STC0027 (`command_line`).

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

use std::collections::BTreeSet;

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_tsc_core::options::SubmilliScope;

use crate::ast::{Ast, is_namespace_import};
use crate::checker::is_prelude_import_noop;
use crate::diagnostic::{Diagnostic, Stc};
use crate::frontend::diagnosticwriter::FileLike;
use crate::modules::ModuleTable;
use crate::prelude::{Node, SyntaxKind};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};

/// One finding of a rule: its file, its range in the program (from a
/// token's start), its message and its help.
pub(crate) struct Finding {
    pub(crate) code: Stc,
    pub(crate) root: Node,
    pub(crate) start: i32,
    pub(crate) end: i32,
    pub(crate) message: String,
    pub(crate) help: Vec<String>,
}

impl Finding {
    /// The finding's error, in the caller's file.
    pub(crate) fn diagnostic(&self, files: &Files<'_>) -> Result<Diagnostic, CompilerFailure> {
        Ok(Diagnostic::stc(
            self.code,
            files.span(self.root, self.start, self.end)?,
            self.message.clone(),
        )
        .with_notes(self.help.iter().cloned()))
    }
}

/// What a compile is, for the rules that hold in one kind only.
#[derive(Clone, Copy)]
pub(crate) enum Compile<'t> {
    /// A script (an `infer*` script, `compile`'s, a package test): its
    /// rule is STC0032.
    Script,
    /// A package, whose modules `table` names: STC0033.
    Package(&'t ModuleTable),
}

/// For a script, the STC0032 errors of the caller's sources, or, for a
/// package, its modules' STC0033 errors: by file, then by position.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    files: &Files<'_>,
    scope: &SubmilliScope,
    compile: Compile<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = files.ast();
    let roots: Vec<Node> = files.roots().collect();
    let mut found = Vec::new();
    for root in &roots {
        match compile {
            Compile::Script => found.extend(script_rules(ast, *root)),
            Compile::Package(table) => {
                if let Some(module) = table.module(FileLike::Source(*root).file_name(ast)) {
                    found.extend(forgiven_exports(ast, *root, module.as_str(), scope));
                }
            }
        }
    }
    found
        .iter()
        .map(|finding| finding.diagnostic(files))
        .collect()
}

// ---- prelude-import-noop: a forgiven import is no export ----------------

/// The STC0033 findings of the package module `root`, whose module is
/// `module`: each name of its top-level export lists (no `from`) that a
/// forgiven prelude import binds. The import is a no-op (row
/// `prelude-import-noop`, O-110), so the module declares nothing of the
/// name to export.
pub(crate) fn forgiven_exports(
    ast: &Ast,
    root: Node,
    module: &str,
    scope: &SubmilliScope,
) -> Vec<Finding> {
    let mut forgiven = BTreeSet::new();
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ImportDeclaration
            || !is_prelude_import_noop(ast, statement, scope)
        {
            continue;
        }
        let clause = statement.import_clause(ast);
        if clause.name(ast).is_some() {
            forgiven.insert(text_of(clause.name(ast).text(ast)));
        }
        let bindings = clause.named_bindings(ast);
        if bindings.is_some() && is_namespace_import(ast, bindings) {
            forgiven.insert(text_of(bindings.name(ast).text(ast)));
        } else if bindings.is_some() {
            for element in bindings.elements(ast).iter() {
                forgiven.insert(text_of(element.name(ast).text(ast)));
            }
        }
    }
    let mut found = Vec::new();
    if forgiven.is_empty() {
        return found;
    }
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ExportDeclaration
            || statement.module_specifier(ast).is_some()
        {
            continue;
        }
        let clause = statement.export_clause(ast);
        if clause.is_nil() || clause.kind(ast) != SyntaxKind::NamedExports {
            continue;
        }
        for element in clause.elements(ast).iter() {
            let property = element.property_name(ast);
            let local = if property.is_some() {
                property
            } else {
                element.name(ast)
            };
            let name = text_of(local.text(ast));
            if forgiven.contains(&name) {
                found.push(Finding {
                    code: Stc::ForgivenPreludeExport,
                    root,
                    start: get_token_pos_of_node(ast, local, root, false),
                    end: local.end(ast),
                    message: format!("module `{module}` does not export `{name}`"),
                    help: vec![format!(
                        "`{name}` is built in: every module sees it without an import, which binds nothing to export; remove it from the export list"
                    )],
                });
            }
        }
    }
    found
}

// ---- ambient-declarations ----------------------------------------------

/// The STC0032 findings of the script `root`, by position.
fn script_rules(ast: &Ast, root: Node) -> Vec<Finding> {
    let mut found = Vec::new();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if node.kind(ast) == SyntaxKind::DeclareKeyword {
            found.push(Finding {
                code: Stc::DeclareInScript,
                root,
                start: get_token_pos_of_node(ast, node, root, false),
                end: node.end(ast),
                message: "`declare` is not allowed in a script".to_string(),
                help: vec![
                    "`declare` describes what something else provides, and nothing provides a script's: give the declaration its value without `declare`, or remove an ambient block (`declare global`, `declare module`)"
                        .to_string(),
                ],
            });
        }
    }
    found.sort_by_key(|finding| finding.start);
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests;
