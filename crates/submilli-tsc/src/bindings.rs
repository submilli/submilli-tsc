//! The Submilli rules of what an import binds and what a script may
//! declare (INT-013, INT-015; rows `namespace-import-members`,
//! `prelude-import-noop`, `script-export` and the script mode of
//! `ambient-declarations` of `docs/divergences.md`), checked after the
//! pin's check, which they only add to. Each is a rule of Submilli's
//! module model (`~/git/submilli/spec.md` §1.10, D-170), over what our
//! checker binds:
//!
//! - A namespace a program imports (`import * as L from "m"`, or
//!   `import L from "m"`, which binds the namespace too, row
//!   `default-import-namespace`; or a named import of a namespace another
//!   module re-exports) is no value: "A namespace binding may only appear
//!   as the left side of a member access", and "A namespace member may only
//!   appear in call position". `L` alone and a member not called (`L.x`
//!   read or written, `L.f` as a value, `new L.C()`, `L.C.k()`, `extends
//!   L.Base`) are STC0030; `L.f(…)`, `L["f"](…)`, `L?.f()` and `L.f?.()`
//!   are calls, parentheses and `!` aside. Types (`L.T`, `typeof L`) are no
//!   values and stay. A forgiven import of prelude namespaces (row
//!   `prelude-import-noop`) binds the globals, no namespace of a module; a
//!   package module's export list that names one is STC0033, as the
//!   import binds nothing to export.
//! - A script has one module, so an export list (`export { main }`,
//!   `export {}`, with `from` or not) or an `export * from` is STC0031:
//!   the spec rejects the list form. `export` on a declaration stays, as
//!   the spec accepts it and ignores it in a script.
//! - A script declares nothing ambient: each `declare` is STC0032 (the
//!   operator's ruling O-86; a package compile accepts `declare` as the
//!   pin does).
//!
//! The command line checks files that import each other, as a package's
//! modules do, so the script rules are not its; it reports STC0030 and
//! STC0033 as it reports STC0027 (`command_line`).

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

use std::collections::{BTreeMap, BTreeSet};

use submilli_tsc_contract::compiler_error::CompilerFailure;
use submilli_tsc_contract::{Diagnostic, Severity};
use submilli_tsc_core::options::SubmilliScope;

use crate::ast::{Ast, is_expression_node, is_namespace_import, is_part_of_type_query};
use crate::checker::Checker;
use crate::checker::is_prelude_import_noop;
use crate::frontend::diagnosticwriter::FileLike;
use crate::modules::ModuleTable;
use crate::prelude::{Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::CheckerPool;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, literal_text, text_of};

/// One finding of a rule: its file, its range in the program (from a
/// token's start), its message and its help.
pub(crate) struct Finding {
    pub(crate) root: Node,
    pub(crate) start: i32,
    pub(crate) end: i32,
    pub(crate) message: String,
    pub(crate) help: Vec<String>,
}

impl Finding {
    /// The contract's error of the finding, in the caller's file.
    fn diagnostic(&self, files: &Files<'_>) -> Result<Diagnostic, CompilerFailure> {
        Ok(Diagnostic {
            severity: Severity::Error,
            span: files.span(self.root, self.start, self.end)?,
            message: self.message.clone(),
            help: self.help.clone(),
            notes: Vec::new(),
        })
    }
}

/// What a compile is, for the rules that hold in one kind only.
#[derive(Clone, Copy)]
pub(crate) enum Compile<'t> {
    /// A script (an `infer*` script, `compile`'s, a package test): its
    /// rules are STC0031 and STC0032.
    Script,
    /// A package, whose modules `table` names: STC0033.
    Package(&'t ModuleTable),
}

/// The STC0030 errors of the caller's sources, then, for a script, its
/// STC0031 and STC0032 errors, or, for a package, its modules' STC0033
/// errors: the namespace members' first, by file and position, then each
/// file's other errors by position.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &SubmilliScope,
    compile: Compile<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = files.ast();
    let roots: Vec<Node> = files.roots().collect();
    let mut found = namespace_members(pool, ast, &roots, scope);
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

// ---- namespace-import-members ------------------------------------------

/// The import bindings of `root` that may name a namespace: each local name
/// of its top-level import declarations (a default, namespace or named
/// import; but a forgiven prelude import's), with its alias declaration
/// and, for a default or namespace import, the import's specifier (literal
/// text).
fn import_bindings(
    ast: &Ast,
    root: Node,
    scope: &SubmilliScope,
) -> BTreeMap<String, (Node, Option<String>)> {
    let mut found = BTreeMap::new();
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ImportDeclaration
            || is_prelude_import_noop(ast, statement, scope)
        {
            continue;
        }
        let clause = statement.import_clause(ast);
        if clause.is_nil() {
            continue;
        }
        let specifier = || literal_text(statement.module_specifier(ast).text(ast));
        let mut add = |declaration: Node, specifier: Option<String>| {
            found
                .entry(text_of(declaration.name(ast).text(ast)))
                .or_insert((declaration, specifier));
        };
        if clause.name(ast).is_some() {
            add(clause, Some(specifier()));
        }
        let bindings = clause.named_bindings(ast);
        if bindings.is_nil() {
            continue;
        }
        if is_namespace_import(ast, bindings) {
            add(bindings, Some(specifier()));
        } else {
            for element in bindings.elements(ast).iter() {
                add(element, None);
            }
        }
    }
    found
}

/// Whether `symbol` is an external module: a source file's, or an ambient
/// module's of a string name.
fn is_external_module(checker: &Checker<'_>, ast: &Ast, symbol: SymbolId) -> bool {
    let data = checker.sym(symbol);
    data.flags.intersects(SymbolFlags::VALUE_MODULE)
        && data
            .declarations
            .iter()
            .any(|declaration| match declaration.kind(ast) {
                SyntaxKind::SourceFile => true,
                SyntaxKind::ModuleDeclaration => {
                    declaration.name(ast).kind(ast) == SyntaxKind::StringLiteral
                }
                _ => false,
            })
}

/// One import binding of a file that binds something: its local name, its
/// alias declaration, the specifier of a default or namespace import, and
/// its alias's symbol and resolved target.
struct Resolved<'b> {
    name: &'b str,
    declaration: Node,
    specifier: Option<&'b str>,
    alias: SymbolId,
    target: SymbolId,
}

/// The STC0030 findings of `roots` (see the module documentation), in the
/// order of `roots` and by position in each. A binding is a namespace when
/// its alias resolves to a module: a namespace or default import, or a
/// named import of a namespace another module re-exports.
pub(crate) fn namespace_members(
    pool: &mut CheckerPool<'_>,
    ast: &Ast,
    roots: &[Node],
    scope: &SubmilliScope,
) -> Vec<Finding> {
    let checker = pool.checker();
    let mut findings = Vec::new();
    for root in roots {
        let bindings = import_bindings(ast, *root, scope);
        // Each binding's alias resolved once; an unresolved one binds nothing
        // (the pin's TS2307 or TS2305).
        let resolved: Vec<Resolved<'_>> = bindings
            .iter()
            .filter_map(|(name, (declaration, specifier))| {
                let alias = checker.get_symbol_of_declaration(*declaration);
                let target = checker.resolve_alias(alias);
                (target != checker.unknown_symbol).then_some(Resolved {
                    name,
                    declaration: *declaration,
                    specifier: specifier.as_deref(),
                    alias,
                    target,
                })
            })
            .collect();
        let namespaces: Vec<&Resolved<'_>> = resolved
            .iter()
            .filter(|binding| is_external_module(checker, ast, binding.target))
            .collect();
        if namespaces.is_empty() {
            continue;
        }
        let mut members = member_misuses(checker, ast, *root, &namespaces);
        members.sort_by_key(|finding| finding.start);
        findings.extend(members);
    }
    findings
}

/// The STC0030 findings of `root`: each reference to one of `namespaces`
/// that reads it, or one of its members, as a value ([`misuse`]).
fn member_misuses(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    namespaces: &[&Resolved<'_>],
) -> Vec<Finding> {
    let names: BTreeSet<&str> = namespaces.iter().map(|binding| binding.name).collect();
    let specifiers: BTreeMap<SymbolId, Option<&str>> = namespaces
        .iter()
        .map(|binding| (binding.alias, binding.specifier))
        .collect();
    let mut found = Vec::new();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if node.kind(ast) != SyntaxKind::Identifier
            || !names.contains(text_of(node.text(ast)).as_str())
        {
            continue;
        }
        let parent = node.parent(ast);
        let symbol = if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
            && parent.name(ast) == node
        {
            checker.get_shorthand_assignment_value_symbol(parent)
        } else if is_value_reference(ast, node) {
            checker.get_symbol_at_location(node, true)
        } else {
            continue;
        };
        let Some(specifier) = specifiers.get(&symbol).copied() else {
            continue;
        };
        if let Some(finding) = misuse(ast, root, node, specifier) {
            found.push(finding);
        }
    }
    found
}

/// Whether the identifier `node` reads a value: an expression, but no name
/// of a property access and no part of a type query (`typeof L`).
fn is_value_reference(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    if parent.kind(ast) == SyntaxKind::PropertyAccessExpression && parent.name(ast) == node {
        return false;
    }
    is_expression_node(ast, node) && !is_part_of_type_query(ast, node)
}

/// The outermost of the parentheses and non-null assertions around `node`
/// (or `node`), and its parent: they change neither the value nor its type
/// (`(L).f()`, `(L.f)()`, `L!.f()`, `L.f!()`).
fn outside_transparent(ast: &Ast, node: Node) -> (Node, Node) {
    let mut inner = node;
    let mut outer = node.parent(ast);
    while matches!(
        outer.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        inner = outer;
        outer = outer.parent(ast);
    }
    (inner, outer)
}

/// A member access `access` of `receiver`: a property access (`L.m`,
/// `L?.m`), or an element access of a string literal or a template of no
/// substitution (`L["m"]`, ``L[`m`]``), which TypeScript reads as the
/// member: the member's name.
fn member_of(ast: &Ast, access: Node, receiver: Node) -> Option<String> {
    match access.kind(ast) {
        SyntaxKind::PropertyAccessExpression if access.expression(ast) == receiver => {
            Some(text_of(access.name(ast).text(ast)))
        }
        SyntaxKind::ElementAccessExpression if access.expression(ast) == receiver => {
            let key = access.argument_expression(ast);
            matches!(
                key.kind(ast),
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
            )
            .then(|| literal_text(key.text(ast)))
        }
        _ => None,
    }
}

/// The misuse the reference `namespace` (an identifier naming a namespace)
/// makes, if any: none for a call of a member (`L.f(…)`, `L["f"](…)`,
/// `L?.f()`, `L.f?.()`, parentheses and `!` aside); any other use of a member at the member access
/// (spec: "A namespace member may only appear in call position"); any
/// other use at the namespace's name ("A namespace binding may only appear
/// as the left side of a member access"). `module` is the specifier of the
/// namespace's import, which the helps name (a placeholder for a
/// re-exported namespace).
fn misuse(ast: &Ast, root: Node, namespace: Node, module: Option<&str>) -> Option<Finding> {
    let name = text_of(namespace.text(ast));
    let module = module.unwrap_or("<pkg>");
    let (receiver, access) = outside_transparent(ast, namespace);
    let Some(member) = member_of(ast, access, receiver) else {
        return Some(Finding {
            root,
            start: get_token_pos_of_node(ast, namespace, root, false),
            end: namespace.end(ast),
            message: format!("namespace `{name}` cannot be used as a value"),
            help: vec![format!(
                "access a member via `{name}.<export>(…)`, or use a named import: `import {{ <export> }} from \"{module}\";`"
            )],
        });
    };
    let (callee, call) = outside_transparent(ast, access);
    if call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == callee {
        return None;
    }
    Some(Finding {
        root,
        start: get_token_pos_of_node(ast, access, root, false),
        end: access.end(ast),
        message: format!("namespace member `{name}.{member}` is only valid in call position"),
        help: vec![format!(
            "to bind it as a value, use `import {{ {member} }} from \"{module}\";`"
        )],
    })
}

// ---- prelude-import-noop: a forgiven import is no export ----------------

/// The STC0033 findings of the package module `root`, whose module is
/// `module`: each name of its top-level export lists (no `from`) that a
/// forgiven prelude import binds. The import "binds nothing new" (spec
/// §1.10, row `prelude-import-noop`), so the module declares nothing of the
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

// ---- script-export and ambient-declarations ----------------------------

/// The STC0031 and STC0032 findings of the script `root`, by position.
fn script_rules(ast: &Ast, root: Node) -> Vec<Finding> {
    let mut found = Vec::new();
    // Every export declaration is a list (`export { … }`, `export {}`,
    // with `from` or not) or a re-export of a module (`export * from`,
    // `export * as ns from`): a script has no importer, and the spec
    // rejects the list form.
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ExportDeclaration {
            continue;
        }
        let clause = statement.export_clause(ast);
        let empty = clause.is_some()
            && clause.kind(ast) == SyntaxKind::NamedExports
            && clause.elements(ast).is_empty();
        let help = if empty {
            "an empty export list exports nothing: remove the statement"
        } else {
            "this package has a single module; mark the declaration itself (`export function`, `export const`, …) instead"
        };
        found.push(Finding {
            root,
            start: get_token_pos_of_node(ast, statement, root, false),
            end: statement.end(ast),
            message: "`export { … }` re-exports are only valid in multi-file packages".to_string(),
            help: vec![help.to_string()],
        });
    }
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if node.kind(ast) == SyntaxKind::DeclareKeyword {
            found.push(Finding {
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
