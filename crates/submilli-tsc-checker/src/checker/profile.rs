//! The profile hooks of `submilli` mode (`AGENTS.md`, "Two modes";
//! `docs/refactor-rules.md` §6): one named site per row of
//! `docs/divergences.md` that changes what the checker computes, each
//! inert in `pin` mode (`CompilerOptions::profile`). The hook table of
//! `docs/divergences.md` lists them. The import rows, both `relax`, are
//! the operator's decisions (D-173):
//!
//! - `hook_default_import_namespace` (row `default-import-namespace`,
//!   O-74, a package only, D-176): a default import of a package binds its
//!   namespace, as `import * as` does: a package has no default export. A
//!   default import of a relative module, a TypeScript module of the
//!   package, is TypeScript's (TS1192 without an `export default`).
//! - `hook_prelude_import_noop` (row `prelude-import-noop`, O-110): an
//!   import of prelude namespaces under their own names from a specifier
//!   that resolves to nothing is a no-op: each of its names is the global
//!   of its name, and its specifier is resolved by nobody.
//!
//! What a hook decides it decides from the syntax and the profile's
//! scope ([`SubmilliScope`]); the checker's algorithms around it are the
//! pin's.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; each hook's call site in the pin's code is
//! marked and listed in `docs/interventions.md`; Go: none.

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

impl Checker<'_> {
    /// Row `default-import-namespace` (O-74, D-176): whether the module
    /// that the alias declaration `node` (an import clause, or an import or
    /// export specifier of `default`) names by `specifier`, whose file is
    /// `module_file` (none for an ambient module), has a synthetic
    /// default, where `pin` is the pin's answer.
    ///
    /// In `submilli` mode a default import (an import clause) of a package
    /// binds the package's namespace, whatever it exports, and `{ default
    /// as d }` names an export `default` only (with none, the pin's
    /// TS2305): the pin gives every declaration file a synthetic default,
    /// assuming a CommonJS module, and a package is a declaration file only
    /// as the global scope renders it (D-171). A relative specifier names a
    /// TypeScript module of the package, which has TypeScript's answer:
    /// the pin's for a source file, and none for a package test's module,
    /// which is rendered as a declaration of the source module it stands
    /// for (row `test-visibility`). (A relative specifier names a file: an
    /// ambient module of a relative name is the pin's error, TS2436, so
    /// "none" for no file is a defence.)
    pub(crate) fn hook_default_import_namespace(
        &self,
        node: Node,
        specifier: Node,
        module_file: Option<Node>,
        pin: bool,
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return pin;
        }
        if is_relative_specifier(self.ast, specifier) {
            let source_module = module_file.is_some_and(|file| {
                !with_source_file_info(self.ast, file, |info| info.is_declaration_file)
            });
            return pin && source_module;
        }
        is_import_clause(self.ast, node)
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

/// Whether the module specifier `specifier` is a string literal naming a
/// relative module (`./x`, `../x`): a module of the package, never a
/// package. The specifier's own text is asked, not its literal text
/// (`literal_text`), which is a copy of the whole specifier and begins as
/// it does: the literal text changes no `.` or `/` and makes none.
fn is_relative_specifier(ast: &Ast, specifier: Node) -> bool {
    specifier.kind(ast) == SyntaxKind::StringLiteral && is_relative_module_name(specifier.text(ast))
}

/// Whether `module` is a relative module name.
fn is_relative_module_name(module: &str) -> bool {
    module.starts_with("./") || module.starts_with("../")
}

/// Whether the import declaration `declaration` is a forgiven import of
/// prelude namespaces (row `prelude-import-noop`: the operator's O-110,
/// upstream's behavior as D-170 narrows it to the rule upstream documents,
/// "Importing a prelude namespace under its own name (…, any unresolved
/// specifier) is accepted as a no-op"):
///
/// - its specifier resolves to nothing: it names no package of the compile
///   (`scope.packages`, the type-only ones included) and is not relative,
///   as a relative specifier names a module of the package (a script has
///   none), which the pin resolves or reports (TS2307);
/// - and every name it binds is a prelude namespace's under its own name:
///   each named import unaliased (`{ Temporal }`, `{ Temporal as
///   Temporal }`), or the namespace import's or default import's local
///   name. Any other import from an unresolved specifier is the pin's
///   TS2307.
///
/// An import of both a default and named bindings, a side-effect import
/// or an empty list binds no prelude namespace under its own name alone,
/// so it is not forgiven: the pin's TS2307.
pub fn is_prelude_import_noop(ast: &Ast, declaration: Node, scope: &SubmilliScope) -> bool {
    if declaration.kind(ast) != SyntaxKind::ImportDeclaration {
        return false;
    }
    let specifier = declaration.module_specifier(ast);
    if specifier.is_nil() || specifier.kind(ast) != SyntaxKind::StringLiteral {
        return false;
    }
    let module = literal_text(specifier.text(ast));
    if is_relative_module_name(&module) || scope.packages.contains(&module) {
        return false;
    }
    let clause = declaration.import_clause(ast);
    if clause.is_nil() {
        return false;
    }
    let names = &scope.prelude_namespaces;
    let default_name = clause.name(ast);
    let bindings = clause.named_bindings(ast);
    match (default_name.is_some(), bindings.is_some()) {
        (true, true) | (false, false) => false,
        (true, false) => names.contains(default_name.text(ast)),
        (false, true) if is_namespace_import(ast, bindings) => {
            names.contains(bindings.name(ast).text(ast))
        }
        (false, true) => {
            let elements = bindings.elements(ast);
            !elements.is_empty()
                && elements.iter().all(|element| {
                    let property = element.property_name(ast);
                    let local = element.name(ast).text(ast);
                    let imported = if property.is_nil() {
                        local.to_string()
                    } else {
                        literal_text(property.text(ast))
                    };
                    imported == local && names.contains(local)
                })
        }
    }
}
