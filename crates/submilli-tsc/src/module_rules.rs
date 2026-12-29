//! Row `default-exports` (STC0115; the operator's O-74; PRF-008): a rule
//! of the layer after the check (D-231).
//!
//! An export of the name `default` of a module of the caller's, however
//! it is written: `export default` of a declaration or an expression,
//! `export { a as default }`, `export { default } from "…"` and `export *
//! as default from "…"`. The runtime's modules export by name alone.
//!
//! Accepted: an import of a package by a default import (`import x from
//! "pkg"`), which is the package's namespace (O-74), alone or beside named
//! imports (`import x, { y } from "pkg"`, D-1068). A default import of the
//! package's own relative module, which can have no default export, is
//! TypeScript's TS1192, and `import { default as d }` its TS2305.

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

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, ModifierFlags, Node, SyntaxKind};
use crate::program::{CheckerPool, Program};
use crate::quoting::quoted_source;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The error of a default export.
const DEFAULT_EXPORT: &str = "`export default` is not supported";

/// The error of an export of the name `default`.
const EXPORT_AS_DEFAULT: &str =
    "an export of the name `default` is a default export, which is not supported";

/// The errors of the row over the caller's sources, in the caller's order
/// and by position in each.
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
        // (An export below the top level is TypeScript's error, or of an
        // ambient module, which no source of a program declares.)
        for statement in root.statements(ast).iter() {
            for export in default_exports(ast, statement) {
                let start = get_token_pos_of_node(ast, export, root, false);
                let (end, message) = if export == statement {
                    (keywords_end(ast, statement), DEFAULT_EXPORT)
                } else {
                    (export.end(ast), EXPORT_AS_DEFAULT)
                };
                diagnostics.push(
                    Diagnostic::stc(Stc::DefaultExport, files.span(root, start, end)?, message)
                        .with_note(repair(ast, checker, root, statement, export)),
                );
            }
        }
    }
    Ok(diagnostics)
}

/// The default exports the statement `statement` makes: itself (`export
/// default …`), or each of its clause's names that is one. Shared with the
/// lowering (`lowering/exports`).
pub(crate) fn default_exports(ast: &Ast, statement: Node) -> Vec<Node> {
    match statement.kind(ast) {
        SyntaxKind::ExportAssignment if !statement.is_export_equals(ast) => vec![statement],
        SyntaxKind::ExportDeclaration => {
            let clause = statement.export_clause(ast);
            if clause.is_nil() {
                return Vec::new();
            }
            match clause.kind(ast) {
                SyntaxKind::NamespaceExport if is_default(ast, clause.name(ast)) => vec![clause],
                SyntaxKind::NamedExports => clause
                    .elements(ast)
                    .iter()
                    .filter(|specifier| is_default(ast, specifier.name(ast)))
                    .collect(),
                _ => Vec::new(),
            }
        }
        _ if statement
            .modifier_flags(ast)
            .intersects(ModifierFlags::DEFAULT) =>
        {
            vec![statement]
        }
        _ => Vec::new(),
    }
}

/// Whether the name `name` of an export, an identifier or a string, is
/// `default`.
pub(crate) fn is_default(ast: &Ast, name: Node) -> bool {
    name.is_some() && crate::sources::literal_text(name.text(ast)) == "default"
}

/// The end of the keywords `export default` of the statement `statement`:
/// a declaration's modifier `default`, or the keyword of an `export
/// default <expression>`.
fn keywords_end(ast: &Ast, statement: Node) -> i32 {
    let modifier = statement
        .modifiers(ast)
        .nodes(ast)
        .iter()
        .find(|modifier| modifier.kind(ast) == SyntaxKind::DefaultKeyword);
    if let Some(modifier) = modifier {
        return modifier.end(ast);
    }
    // (The expression's leading trivia starts where the keyword ends.)
    let expression = statement.expression(ast);
    if expression.is_some() {
        expression.pos(ast)
    } else {
        statement.end(ast)
    }
}

/// What a module exports by a name one of its own values has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exported {
    /// The value itself.
    Itself,
    /// Another (`export { m as n }`).
    Another,
    /// Nothing.
    Nothing,
}

/// What the module `root` exports by the name `name` of its own.
pub(crate) fn exported_by_name(
    ast: &Ast,
    checker: &mut Checker<'_>,
    root: Node,
    name: Node,
) -> Exported {
    let module = checker.get_symbol_of_declaration_exported(root);
    if module.is_nil() {
        return Exported::Nothing;
    }
    let exports = checker.sym(module).exports;
    let Some(name) = ast.names.find(name.text(ast)) else {
        return Exported::Nothing;
    };
    let exported = checker.symbols.get(exports, &name);
    if exported.is_nil() {
        return Exported::Nothing;
    }
    let renamed = checker
        .sym(exported)
        .declarations
        .iter()
        .any(|declaration| {
            declaration.kind(ast) == SyntaxKind::ExportSpecifier
                && declaration.property_name(ast).is_some()
        });
    if renamed {
        Exported::Another
    } else {
        Exported::Itself
    }
}

/// The repair of the default export `export`, of the statement `statement`
/// of the source `root`.
fn repair(
    ast: &Ast,
    checker: &mut Checker<'_>,
    root: Node,
    statement: Node,
    export: Node,
) -> String {
    let remove = |name: &str| {
        format!("remove it, as the module exports `{name}` by its name, and import it by that name")
    };
    let name = |node: Node| quoted_source(ast, root, node);
    // (A name the module exports another value by is taken.)
    let renamed = |name: &str| {
        format!(
            "the module exports another value as `{name}`: export this one by a name of its own, `export {{ {name} as <name> }};`"
        )
    };
    match export.kind(ast) {
        SyntaxKind::ExportAssignment => {
            let value = crate::prelude::skip_parentheses(ast, export.expression(ast));
            if value.kind(ast) != SyntaxKind::Identifier {
                return "declare a `const` that holds the value and export it by its name: `export const <name> = …;`".to_string();
            }
            match exported_by_name(ast, checker, root, value) {
                Exported::Itself => remove(&name(value)),
                Exported::Another => renamed(&name(value)),
                Exported::Nothing => {
                    format!("export it by its name: `export {{ {} }};`", name(value))
                }
            }
        }
        SyntaxKind::NamespaceExport => {
            "export the namespace by a name of its own: `export * as <name> from …`".to_string()
        }
        SyntaxKind::ExportSpecifier => {
            let exported = export.property_name(ast);
            if exported.is_nil() || is_default(ast, exported) {
                "no module has a default export: export the names it exports, `export { <name> } from …`".to_string()
            } else if statement.module_specifier(ast).is_some() {
                format!(
                    "export it by its name: `export {{ {} }} from …`",
                    name(exported)
                )
            } else {
                match exported_by_name(ast, checker, root, exported) {
                    Exported::Itself => remove(&name(exported)),
                    Exported::Another => renamed(&name(exported)),
                    Exported::Nothing => {
                        format!("export it by its name: `export {{ {} }}`", name(exported))
                    }
                }
            }
        }
        _ => {
            let keyword = match export.kind(ast) {
                SyntaxKind::ClassDeclaration => "class",
                SyntaxKind::InterfaceDeclaration => "interface",
                _ if export.asterisk_token(ast).is_some() => "function*",
                _ => "function",
            };
            // (`abstract`, `async`.)
            let mut modifiers = crate::quoting::keywords(ast, root, export);
            if !modifiers.is_empty() {
                modifiers.push(' ');
            }
            let declared = export.name(ast);
            let declared = if declared.is_some() {
                name(declared)
            } else {
                "<name>".to_string()
            };
            format!(
                "export the declaration by its name, `export {modifiers}{keyword} {declared}`, and import it by that name"
            )
        }
    }
}
