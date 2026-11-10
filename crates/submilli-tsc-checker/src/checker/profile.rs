//! The profile hooks of `submilli` mode (`AGENTS.md`, "Two modes";
//! `docs/refactor-rules.md` §6): one named site per row of
//! `docs/divergences.md` that changes what the checker computes, each
//! inert in `pin` mode (`CompilerOptions::profile`). The hook table of
//! `docs/divergences.md` lists them. INT-013's rows, all `relax`:
//!
//! - `hook_default_import_namespace` (row `default-import-namespace`): a
//!   default import binds the module's namespace, as `import * as` does,
//!   whatever the module exports: upstream has no default exports, and
//!   its parser reads `import x from "m"` as a namespace import.
//! - `hook_type_only_import` (row `type-only-import`): no import or
//!   export of a caller's source is type-only, so a name `import type` or
//!   `export type` brings in is a value too, as upstream's parser takes
//!   `type` for a synonym.
//! - `hook_prelude_import_noop` (row `prelude-import-noop`): an import
//!   that upstream's `populate_imports` forgives as naming a prelude
//!   namespace binds nothing of a module: each of its names is the global
//!   of its name, and its specifier is resolved by nobody.
//!
//! What a hook decides it decides from the syntax and the profile's
//! scope ([`SubmilliScope`]); the checker's algorithms around it are the
//! pin's.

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

use crate::prelude::*;
use submilli_tsc_core::literal_text::literal_text;
use submilli_tsc_core::options::SubmilliScope;

/// The package of the session's application tools (upstream's
/// `runtime::TOOLS_PACKAGE`), which `populate_imports` reports before it
/// looks for a prelude namespace. A copy of the contract crate's, which
/// the checker does not depend on.
const TOOLS_PACKAGE: &str = "@tools";

/// The prefix of an MCP server's package (`populate_imports`).
const MCP_PREFIX: &str = "@mcp/";

impl Checker<'_> {
    /// Row `default-import-namespace`: whether the module of the alias
    /// declaration `node` (an import clause, or an import or export
    /// specifier of `default`) has a synthetic default, where `pin` is the
    /// pin's answer: in `submilli` mode a default import binds its
    /// module's namespace, whatever the module exports, and
    /// `{ default as d }` names an export `default` only, as upstream's
    /// named import does (with none, the pin's TS2305).
    pub(crate) fn hook_default_import_namespace(&self, node: Node, pin: bool) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return pin;
        }
        is_import_clause(self.ast, node)
    }

    /// Row `type-only-import`: whether the alias declaration `node` is no
    /// type-only import or export although it may be written as one, in
    /// `submilli` mode: so that no alias of a caller's source is marked
    /// type-only and no use of one as a value is an error (TS1361,
    /// TS1362). The grammar errors of a type-only declaration stay (TS1363,
    /// TS2206, TS2207). A declaration file is the global scope's rendering
    /// (no source of a caller's is one), whose `export type` keeps a
    /// type-only package's classes and enums from being values.
    pub(crate) fn hook_type_only_import(&self, node: Node) -> bool {
        self.compiler_options.submilli_scope().is_some()
            && !with_source_file_info(self.ast, get_source_file_of_node(self.ast, node), |info| {
                info.is_declaration_file
            })
    }

    /// Row `prelude-import-noop`: the global symbol that the alias
    /// declaration `node` (an import clause, namespace import or import
    /// specifier) of a forgiven prelude import binds: the global of its
    /// local name, which [`is_prelude_import_noop`] makes a prelude
    /// namespace's. `None` for any other declaration, and in `pin` mode.
    pub(crate) fn hook_prelude_import_noop_target(&mut self, node: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let declaration = match node.kind(ast) {
            SyntaxKind::ImportClause => node.parent(ast),
            SyntaxKind::NamespaceImport => node.parent(ast).parent(ast),
            SyntaxKind::ImportSpecifier => node.parent(ast).parent(ast).parent(ast),
            _ => return None,
        };
        if !self.hook_prelude_import_noop(declaration) {
            return None;
        }
        let name = node.name(ast);
        if name.is_nil() {
            return None;
        }
        // A prelude namespace of no global (a caller's declaration whose
        // key no identifier spells) binds nothing: the unknown symbol, as an
        // alias of nothing resolves.
        let global = self
            .symbols
            .get_text(&self.ast.names, self.globals, name.text(ast));
        Some(if global.is_nil() {
            self.unknown_symbol
        } else {
            global
        })
    }

    /// Row `prelude-import-noop`: whether the import declaration
    /// `declaration` is forgiven ([`is_prelude_import_noop`]), in
    /// `submilli` mode; decided once per declaration, as each of its names
    /// asks.
    pub(crate) fn hook_prelude_import_noop(&mut self, declaration: Node) -> bool {
        let Some(scope) = self.compiler_options.submilli_scope() else {
            return false;
        };
        if let Some(noop) = self.prelude_import_noops.get(&declaration) {
            return *noop;
        }
        let noop = is_prelude_import_noop(self.ast, declaration, scope);
        self.prelude_import_noops.insert(declaration, noop);
        noop
    }
}

/// Whether upstream's `populate_imports` forgives the import declaration
/// `declaration` as naming a prelude namespace and binds nothing for it
/// (row `prelude-import-noop`): its specifier names no package of the
/// compile (`scope.packages`), no MCP server and not `@tools`, and is not
/// relative (`populate_relative_import` takes those), and
///
/// - the specifier is a prelude namespace's name in any ASCII case
///   (`"temporal"`), or a named import imports a prelude namespace by its
///   name (`prelude_namespace_import`);
/// - and every name the import binds is a prelude namespace's: each named
///   import unaliased (`{ Temporal }`, `{ Temporal as Temporal }`), or the
///   namespace import's or default import's local name
///   (`prelude_import_is_noop`).
///
/// An import of both a default and named bindings, or of an empty list,
/// which upstream's parser rejects, is not forgiven; nor is a side-effect
/// import, which has no clause.
pub fn is_prelude_import_noop(ast: &Ast, declaration: Node, scope: &SubmilliScope) -> bool {
    if declaration.kind(ast) != SyntaxKind::ImportDeclaration {
        return false;
    }
    let specifier = declaration.module_specifier(ast);
    if specifier.is_nil() || specifier.kind(ast) != SyntaxKind::StringLiteral {
        return false;
    }
    let module = literal_text(specifier.text(ast));
    let relative = module.starts_with("./") || module.starts_with("../");
    if relative
        || scope.packages.contains(&module)
        || module.starts_with(MCP_PREFIX)
        || module == TOOLS_PACKAGE
    {
        return false;
    }
    let clause = declaration.import_clause(ast);
    if clause.is_nil() {
        return false;
    }
    let names = &scope.prelude_namespaces;
    let named_by_module = names.iter().any(|name| name.eq_ignore_ascii_case(&module));
    let default_name = clause.name(ast);
    let bindings = clause.named_bindings(ast);
    match (default_name.is_some(), bindings.is_some()) {
        (true, true) | (false, false) => false,
        // `import Temporal from "temporal"`: upstream's namespace import.
        (true, false) => named_by_module && names.contains(default_name.text(ast)),
        (false, true) if is_namespace_import(ast, bindings) => {
            named_by_module && names.contains(bindings.name(ast).text(ast))
        }
        (false, true) => {
            let elements = bindings.elements(ast);
            // `import {} from "temporal"`: upstream's parser rejects an
            // empty list before it would forgive it (I-060).
            if elements.is_empty() {
                return false;
            }
            let imported = |element: Node| {
                let property = element.property_name(ast);
                if property.is_nil() {
                    element.name(ast).text(ast).to_string()
                } else {
                    literal_text(property.text(ast))
                }
            };
            let names_one = elements
                .iter()
                .any(|element| names.contains(&imported(element)));
            (named_by_module || names_one)
                && elements.iter().all(|element| {
                    let imported = imported(element);
                    imported == element.name(ast).text(ast) && names.contains(&imported)
                })
        }
    }
}
