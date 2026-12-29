//! The hints of an unknown export (TS2305, TS2724, TS2614 and TS2459 of
//! an import or a re-export, TS2460, TS2694 of a namespace's member named
//! in a type, an enum member as a type): the runtime's unknown-export
//! family (F3 of `docs/diagnostics-parity.tsv`, DIA-006).
//!
//! The module is the one the declaration's specifier names, which the
//! check resolved; the namespace the one the qualified name's left names.
//! Their exports are listed as the members are (`Candidates { Exports }`,
//! ranked and capped), of a type's meaning for a name in a type; the near
//! miss is the runtime's `submilli:fs` equivalent of a Node.js name
//! (`readFile` → `readText`), else the pin's suggestion (TS2724) or the
//! name the module exports the local as (TS2460), else the runtime's near
//! miss; the closest export's declaration follows. The runtime's repairs:
//! its namespace-import hint (`import { fs } from "submilli:fs"` names the
//! module itself), the `export` to add of a name the module declares but
//! does not export (TS2459, a rewrite where the declaration is the
//! caller's), TS2614's default import, which binds a package's namespace
//! in `submilli` mode (row `default-import-namespace`, I-066), and a
//! dependency's type its root module does not export (row
//! `entry-visibility`).

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::source::is_relative_specifier;

use super::rank::{COMPARED_BYTES, count};
use super::{CANDIDATES, Hinter, candidates, is_name_like, shown_name};
use crate::diagnostic::{CandidateKind, Help};
use crate::global_scope::RESERVED_PREFIX;
use crate::prelude::{
    ModifierFlags, Node, NodeFlags, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeId,
};
use crate::sources::text_of;

/// The runtime's `submilli:fs` name of a Node.js `fs` function
/// (upstream's `node_fs_equivalent`), by the name without `Sync`.
const FS_EQUIVALENTS: &[(&str, &str)] = &[
    ("readFile", "readText"),
    ("writeFile", "writeText"),
    ("appendFile", "appendText"),
    ("readdir", "list"),
    ("readDir", "list"),
    ("listDir", "list"),
    ("ls", "list"),
    ("rm", "remove"),
    ("rmdir", "remove"),
    ("unlink", "remove"),
    ("rename", "move"),
    ("copyFile", "copy"),
    ("cp", "copy"),
    ("lstat", "stat"),
    ("stat", "stat"),
    ("exists", "exists"),
    ("mkdir", "mkdir"),
    ("createWriteStream", "writer"),
    ("createReadStream", "lines"),
];

/// The runtime's file-system package.
pub(super) const FS_PACKAGE: &str = "submilli:fs";

/// The most signatures a lifted function's declaration writes.
const SIGNATURES: usize = 8;

/// The most members a lifted enum's declaration writes.
const ENUM_MEMBERS: usize = 20;

/// Where an export is missing from.
enum Holder {
    /// A module, which the specifier `specifier` (its text) of the import
    /// or export declaration `declaration` names, through the element
    /// `element`.
    Module {
        symbol: SymbolId,
        specifier: String,
        declaration: Node,
        element: Node,
    },
    /// A namespace (an enum, a module's namespace) named by a qualified
    /// name, whose missing member the check looked up with `meaning`.
    Namespace {
        symbol: SymbolId,
        meaning: SymbolFlags,
    },
    /// A value's type, whose missing property `typeof import("./m").o.x`
    /// names (the check reads each name of such a qualifier as a property
    /// of the type of the one before it).
    Properties { receiver: TypeId },
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the unknown export `diagnostic` reports at `node`.
    pub(super) fn export(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        if !is_name_like(ast, node) {
            return Ok(Vec::new());
        }
        self.checker.begin_query();
        let Some(holder) = self.holder(node) else {
            return Ok(Vec::new());
        };
        let missing = text_of(node.text(ast));
        self.work.spend(count(missing.len()));
        // (The holder's specifier is copied per diagnostic.)
        if let Holder::Module { specifier, .. } = &holder {
            self.work.spend(count(specifier.len()));
        }
        let exports = match &holder {
            Holder::Module { symbol, .. } => self.exports_of(*symbol, None, &missing),
            Holder::Namespace { symbol, meaning } => {
                self.exports_of(*symbol, Some(*meaning), &missing)
            }
            Holder::Properties { receiver } => self.properties_of(*receiver, &missing),
        };
        let package = match &holder {
            Holder::Module { specifier, .. } if !is_relative_specifier(specifier) => {
                Some(specifier.as_str())
            }
            Holder::Module { .. } | Holder::Namespace { .. } | Holder::Properties { .. } => None,
        };
        // The near miss: the runtime's `submilli:fs` equivalent, the
        // pin's suggestion (or the name the local is exported as), the
        // runtime's.
        let equivalent = (package == Some(FS_PACKAGE))
            .then(|| fs_equivalent(&missing))
            .flatten()
            .filter(|name| exports.iter().any(|(export, _)| export.as_str() == *name))
            .map(str::to_string);
        let pins = matches!(diagnostic.code, 2724 | 2460)
            .then(|| diagnostic.message_args.get(2).cloned())
            .flatten()
            .map(|name| {
                // (The pin writes a name that is no identifier quoted.)
                if !name.starts_with('"') {
                    return name;
                }
                self.work.spend(count(exports.len()));
                exports
                    .iter()
                    .find(|(export, _)| shown_name(export) == name)
                    .map_or(name, |(export, _)| export.clone())
            });
        let near = match equivalent.or(pins) {
            Some(name) => Some(name),
            // The name is the module's (TS2459): the repair is its export.
            None if diagnostic.code == 2459 => None,
            None => super::rank::closest_match(
                &missing,
                exports.iter().map(|(name, _)| name.as_str()),
                &mut self.work,
            )
            .map(str::to_string),
        };
        let mut helps = Vec::new();
        if let Some(name) = &near {
            helps.push(Help::DidYouMean {
                name: shown_name(name),
            });
        }
        // The runtime's repairs.
        if let Holder::Module {
            symbol,
            specifier,
            declaration,
            element,
        } = &holder
        {
            match diagnostic.code {
                2459 => helps.extend(self.export_to_add(*symbol, &missing, specifier)?),
                2614 if package.is_some() => helps.push(Help::Note {
                    text: format!(
                        "in Submilli, `import {missing} from {specifier:?}` binds the package's namespace, not a default export (a package has none): import one of its exports by name, or the namespace and read `{missing}.<export>`"
                    ),
                }),
                _ => {}
            }
            if let Some(package) = package
                && last_segment(package) == missing
            {
                helps.push(self.namespace_import(*declaration, *element, package, &missing)?);
            }
            if diagnostic.code == 2305
                && let Some(help) = self.test_unexported(specifier, &missing)
            {
                helps.push(help);
            }
            // A dependency's type it does not export (`entry-visibility`).
            if diagnostic.code == 2305
                && let Some(package) = package
                && self.scope.hides(package, &missing)
            {
                helps.push(Help::Note {
                    text: format!(
                        "`{package}` declares the type `{missing}` but does not export it: a package's API is what its root module exports (`src/lib.ts`); reach it through the exports that use it, or export it from the package's root module"
                    ),
                });
            }
        }
        if let Holder::Namespace { symbol, meaning } = &holder
            && let Some(text) = self.of_another_meaning(*symbol, *meaning, &missing, node)
        {
            helps.push(Help::Note { text });
        }
        // The exports, then the near miss's declaration.
        let total = exports.len();
        let ranked = super::rank::ranked(&missing, exports, |(name, _)| name, &mut self.work);
        let closest = near
            .as_deref()
            .and_then(|near| ranked.iter().find(|(name, _)| name == near));
        let items: Vec<String> = ranked
            .iter()
            .take(CANDIDATES)
            .map(|(name, _)| shown_name(name))
            .collect();
        helps.extend(candidates(CandidateKind::Exports, items, total));
        if let Some((name, symbol)) = closest
            && let Some(help) = self.export_declaration(name, *symbol)?
        {
            helps.push(help);
        }
        Ok(helps)
    }

    /// Why the name `node`, which `symbol` exports with another meaning than
    /// the `meaning` the check looked it up with, is no such name (I-742):
    /// a class before a `.` in a type, a value where a type is.
    fn of_another_meaning(
        &mut self,
        symbol: SymbolId,
        meaning: SymbolFlags,
        missing: &str,
        node: Node,
    ) -> Option<String> {
        let ast = self.ast;
        self.work.spend(1);
        let name = ast.names.find(missing)?;
        let data = self.checker.sym(symbol);
        let table = if data.flags.intersects(SymbolFlags::MODULE)
            && !data.flags.intersects(SymbolFlags::ENUM)
        {
            self.checker.get_exports_of_module(symbol)
        } else {
            self.checker.get_exports_of_symbol(symbol)
        };
        let any = SymbolFlags::TYPE
            .union(SymbolFlags::VALUE)
            .union(SymbolFlags::NAMESPACE);
        let found = self.checker.get_symbol(table, &name, any);
        if found.is_nil() {
            return None;
        }
        let flags = self.checker.get_symbol_flags(found);
        if flags.intersects(meaning) {
            return None;
        }
        // (An enum is both a type and a namespace.)
        if meaning.intersects(SymbolFlags::CLASS) {
            return flags.intersects(SymbolFlags::VALUE).then(|| {
                format!("`{missing}` is exported as a value, not as a type: write `typeof` before the name for the type of the value")
            });
        }
        if !flags.intersects(SymbolFlags::TYPE) {
            return Some(format!(
                "`{missing}` is exported as a value, not as a namespace: write `typeof` before the name for the type of a member of the value"
            ));
        }
        // The member the program reads through it.
        let parent = node.parent(ast);
        let outer = if parent.kind(ast) == SyntaxKind::QualifiedName && parent.right(ast) == node {
            parent.parent(ast)
        } else {
            parent
        };
        let member = (outer.kind(ast) == SyntaxKind::QualifiedName)
            .then(|| text_of(outer.right(ast).text(ast)))
            .filter(|member| member.len() <= COMPARED_BYTES)
            .unwrap_or_else(|| "member".to_string());
        Some(format!(
            "`{missing}` is exported as a type, not as a namespace, so no `.` reads a member of it in a type: write `{missing}[{member:?}]` for the type of its member `{member}`"
        ))
    }

    /// The module or namespace the name `node` is missing from.
    fn holder(&mut self, node: Node) -> Option<Holder> {
        let ast = self.ast;
        let parent = node.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ImportSpecifier | SyntaxKind::ExportSpecifier => {
                let imported = if parent.property_name(ast).is_nil() {
                    parent.name(ast)
                } else {
                    parent.property_name(ast)
                };
                if imported != node {
                    return None;
                }
                // `{ … }`, then the clause of an import, then the
                // declaration.
                let mut declaration = parent.parent(ast).parent(ast);
                if declaration.kind(ast) == SyntaxKind::ImportClause {
                    declaration = declaration.parent(ast);
                }
                if !matches!(
                    declaration.kind(ast),
                    SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration
                ) {
                    return None;
                }
                let specifier = declaration.module_specifier(ast);
                if specifier.is_nil() || specifier.kind(ast) != SyntaxKind::StringLiteral {
                    return None;
                }
                let module = self
                    .checker
                    .resolve_external_module_name_exported(specifier, TypeId::NIL);
                if module.is_nil() {
                    return None;
                }
                let symbol = self.checker.resolve_external_module_symbol_exported(module);
                (!symbol.is_nil()).then(|| Holder::Module {
                    symbol,
                    specifier: text_of(specifier.text(ast)),
                    declaration,
                    element: parent,
                })
            }
            // An import type's qualifier (`import("./m").Zz`): the check
            // reads it from the module, not by its name in scope.
            SyntaxKind::ImportType if parent.qualifier(ast) == node => {
                self.import_type_namespace(parent, &[], true)
            }
            // The first name of an import type's qualifier of more than
            // one (`import("./m").Zz.T`); outside an import type, a first
            // name the scope lacks is TS2304 or TS2503, no export code.
            SyntaxKind::QualifiedName if parent.left(ast) == node => {
                let (import, _) = self.enclosing_import_type(parent)?;
                self.import_type_namespace(import, &[], false)
            }
            SyntaxKind::QualifiedName if parent.right(ast) == node => {
                if let Some((import, top)) = self.enclosing_import_type(parent) {
                    let names = entity_names(ast, parent.left(ast));
                    self.work.spend(count(names.len()));
                    return self.import_type_namespace(import, &names, top == parent);
                }
                let meaning = qualified_meaning(ast, parent);
                let left = parent.left(ast);
                let symbol = self.checker.resolve_entity_name(
                    left,
                    SymbolFlags::NAMESPACE,
                    true,
                    false,
                    parent,
                );
                (!symbol.is_nil()).then_some(Holder::Namespace { symbol, meaning })
            }
            _ => None,
        }
    }

    /// The type of `symbol` as the check reads a name's (the type of its
    /// merged, resolved symbol).
    fn type_of_resolved(&mut self, symbol: SymbolId) -> TypeId {
        let resolved = self.checker.resolve_symbol(symbol);
        let merged = self.checker.get_merged_symbol(resolved);
        self.checker.get_type_of_symbol(merged)
    }

    /// The import type whose qualifier the qualified name `qualified` is
    /// part of, with the qualifier's outermost name.
    fn enclosing_import_type(&mut self, qualified: Node) -> Option<(Node, Node)> {
        let ast = self.ast;
        let mut top = qualified;
        while top.parent(ast).kind(ast) == SyntaxKind::QualifiedName
            && top.parent(ast).left(ast) == top
        {
            self.work.spend(1);
            top = top.parent(ast);
        }
        let import = top.parent(ast);
        (import.kind(ast) == SyntaxKind::ImportType && import.qualifier(ast) == top)
            .then_some((import, top))
    }

    /// What a name of the import type `import`'s qualifier is missing
    /// from, as the check walks it (`getTypeFromImportTypeNode`), from the
    /// module its argument names: under `typeof`, the type each of the
    /// names `before` it reads as a property of the one before; else each
    /// of them among the exports as a namespace, and the name looked up as
    /// a type where it is the `last`, else as a namespace.
    fn import_type_namespace(
        &mut self,
        import: Node,
        before: &[Node],
        last: bool,
    ) -> Option<Holder> {
        let ast = self.ast;
        let argument = import.argument(ast);
        if argument.kind(ast) != SyntaxKind::LiteralType {
            return None;
        }
        let literal = argument.literal(ast);
        if literal.kind(ast) != SyntaxKind::StringLiteral {
            return None;
        }
        let module = self
            .checker
            .resolve_external_module_name_exported(literal, TypeId::NIL);
        if module.is_nil() {
            return None;
        }
        let mut current = self.checker.resolve_external_module_symbol_exported(module);
        // Under `typeof`, each name is a property of the type of the one
        // before it, the module's first.
        if import.is_type_of(ast) {
            for name in before {
                self.work.spend(1);
                let name = ast.names.find(&text_of(name.text(ast)))?;
                let receiver = self.type_of_resolved(current);
                current = self
                    .checker
                    .get_property_of_type_ex(receiver, &name, false, true);
                if current.is_nil() {
                    return None;
                }
            }
            let receiver = self.type_of_resolved(current);
            return Some(Holder::Properties { receiver });
        }
        for name in before {
            self.work.spend(1);
            let resolved = self.checker.resolve_symbol(current);
            let merged = self.checker.get_merged_symbol(resolved);
            let table = self.checker.get_exports_of_symbol(merged);
            let name = ast.names.find(&text_of(name.text(ast)))?;
            current = self
                .checker
                .get_symbol(table, &name, SymbolFlags::NAMESPACE);
            if current.is_nil() {
                return None;
            }
        }
        let resolved = self.checker.resolve_symbol(current);
        let symbol = self.checker.get_merged_symbol(resolved);
        let meaning = if last {
            SymbolFlags::TYPE
        } else {
            SymbolFlags::NAMESPACE
        };
        (!symbol.is_nil()).then_some(Holder::Namespace { symbol, meaning })
    }

    /// The exports of `symbol` a program may name, each with its symbol:
    /// of the `meaning` the check looked the name up with, where it is a
    /// qualified name's; never `default`, the checker's internal names, the
    /// renderer's reserved ones, or one past the compared length; in name
    /// order.
    fn exports_of(
        &mut self,
        symbol: SymbolId,
        meaning: Option<SymbolFlags>,
        missing: &str,
    ) -> Vec<(String, SymbolId)> {
        let ast = self.ast;
        let data = self.checker.sym(symbol);
        let table = if data.flags.intersects(SymbolFlags::MODULE)
            && !data.flags.intersects(SymbolFlags::ENUM)
        {
            self.checker.get_exports_of_module(symbol)
        } else {
            self.checker.get_exports_of_symbol(symbol)
        };
        let entries: Vec<SymbolId> = self
            .checker
            .symbols
            .iter(table)
            .map(|(_, symbol)| symbol)
            .collect();
        self.listed(entries, meaning, missing, false)
    }

    /// The properties of `receiver` a program may name, as the check
    /// looks one up (`getPropertyOfTypeEx` of its reduced apparent type),
    /// each with its symbol, filtered as [`Self::listed`].
    fn properties_of(&mut self, receiver: TypeId, missing: &str) -> Vec<(String, SymbolId)> {
        let apparent = self.checker.get_reduced_apparent_type(receiver);
        let entries = self.checker.get_properties_of_type(apparent).to_vec();
        self.listed(entries, None, missing, true)
    }

    /// The symbols of `entries` a program may name, with their names: of
    /// `meaning` where one is given; never the checker's internal names,
    /// the renderer's reserved ones, the missing name itself, one past the
    /// compared length, or `default` unless `with_default` (a property's
    /// name, not an import's); in name order.
    fn listed(
        &mut self,
        entries: Vec<SymbolId>,
        meaning: Option<SymbolFlags>,
        missing: &str,
        with_default: bool,
    ) -> Vec<(String, SymbolId)> {
        let ast = self.ast;
        if !self.work.charge_each(entries.len(), 64) {
            return Vec::new();
        }
        let mut exports = Vec::new();
        for export in entries {
            let data = self.checker.sym(export);
            if data.name.is_internal() {
                continue;
            }
            let name = text_of(ast.names.text(&data.name));
            self.work.spend(count(name.len()));
            if name.len() > COMPARED_BYTES
                || (name == "default" && !with_default)
                || name == missing
                || name.starts_with(RESERVED_PREFIX)
            {
                continue;
            }
            if let Some(meaning) = meaning {
                let flags = if data.flags.intersects(SymbolFlags::ALIAS) {
                    self.checker.get_symbol_flags(export)
                } else {
                    data.flags
                };
                if !flags.intersects(meaning) {
                    continue;
                }
            }
            exports.push((name, export));
        }
        exports.sort_by(|a, b| a.0.cmp(&b.0));
        exports
    }

    /// TS2459's repair: the `export` to add to the declaration of
    /// `missing` in the module `module` (named by `specifier`): a rewrite
    /// at the start of a declaration statement of the caller's that
    /// declares the name alone and is not exported; a note otherwise.
    fn export_to_add(
        &mut self,
        module: SymbolId,
        missing: &str,
        specifier: &str,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let label = format!(
            "`{missing}` is declared in `{specifier}` but not exported: insert at the start of its declaration"
        );
        let note = || {
            vec![Help::Note {
                text: format!("add `export` to `{missing}` in `{specifier}` to make it importable"),
            }]
        };
        let file = self.checker.sym(module).value_declaration;
        if file.is_nil() || file.kind(ast) != SyntaxKind::SourceFile {
            return Ok(note());
        }
        // A name no program interned is no local of the module.
        let Some(name) = ast.names.find(missing) else {
            return Ok(note());
        };
        let local = self.checker.symbols.get(file.locals(ast), &name);
        if local.is_nil() {
            return Ok(note());
        }
        let declarations = self.checker.sym(local).declarations.clone();
        let [declaration] = declarations[..] else {
            return Ok(note());
        };
        let statement = match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration => {
                // A statement's one declaration, not a `for` head's
                // (`export for (…)` is no statement).
                let list = declaration.parent(ast);
                let statement = list.parent(ast);
                if list.kind(ast) != SyntaxKind::VariableDeclarationList
                    || list.declarations(ast).nodes(ast).len() != 1
                    || statement.kind(ast) != SyntaxKind::VariableStatement
                {
                    return Ok(note());
                }
                statement
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => declaration,
            _ => return Ok(note()),
        };
        if statement.parent(ast) != file
            || crate::ast::get_combined_modifier_flags(ast, statement)
                .intersects(ModifierFlags::EXPORT | ModifierFlags::DEFAULT)
        {
            return Ok(note());
        }
        // A function's overloads are one statement each: none here (one
        // declaration).
        let start = crate::scanner_util::get_token_pos_of_node(ast, statement, file, false);
        let span = self.files.span(file, start, start)?;
        if span.file == submilli_front_end::FileId::COMPILER {
            return Ok(note());
        }
        Ok(vec![Help::Rewrite {
            span,
            replacement: "export ".to_string(),
            label,
        }])
    }

    /// The runtime's namespace-import hint: `import { fs } from
    /// "submilli:fs"` names the module itself. A rewrite of the import's
    /// `{ fs }` to `* as fs` where it imports that name alone, by no
    /// default import and no `type`; a note otherwise.
    fn namespace_import(
        &mut self,
        declaration: Node,
        element: Node,
        package: &str,
        missing: &str,
    ) -> Result<Help, CompilerFailure> {
        let ast = self.ast;
        let label = format!("`{package}` is a module: import it as a namespace");
        let bindings = element.parent(ast);
        let clause = bindings.parent(ast);
        let alone = declaration.kind(ast) == SyntaxKind::ImportDeclaration
            && bindings.kind(ast) == SyntaxKind::NamedImports
            && bindings.elements(ast).len() == 1
            && clause.kind(ast) == SyntaxKind::ImportClause
            && clause.name(ast).is_nil()
            && !clause.is_type_only(ast)
            && !element.is_type_only(ast)
            && element.property_name(ast).is_nil();
        if alone && let Some(span) = self.span_of(bindings)? {
            return Ok(Help::Rewrite {
                span,
                replacement: format!("* as {missing}"),
                label,
            });
        }
        // The declaration's own form: the name it binds (`{ uuid as U }`
        // binds `U`), `type` where it imports or exports a type alone,
        // and an export's `export * as`.
        // A string literal's name (`export { fs as "x-y" }`) stays quoted.
        let name = element.name(ast);
        let local = text_of(name.text(ast));
        self.work.spend(count(local.len()));
        let local = if name.kind(ast) == SyntaxKind::StringLiteral {
            format!("{local:?}")
        } else {
            local
        };
        let type_only = element.is_type_only(ast)
            || (clause.kind(ast) == SyntaxKind::ImportClause && clause.is_type_only(ast))
            || (declaration.kind(ast) == SyntaxKind::ExportDeclaration
                && declaration.is_type_only(ast));
        let keyword = if declaration.kind(ast) == SyntaxKind::ExportDeclaration {
            "export"
        } else {
            "import"
        };
        let kind = if type_only { " type" } else { "" };
        Ok(Help::Note {
            text: format!("{label}: `{keyword}{kind} * as {local} from {package:?};`"),
        })
    }

    /// Upstream's help of a package test's import of a name its owner's
    /// module declares without exporting (P-0568): the `export` to add.
    fn test_unexported(&mut self, specifier: &str, missing: &str) -> Option<Help> {
        let crate::modules::Modules::Test(table) = self.resolution.modules() else {
            return None;
        };
        let facts = table.facts();
        self.work.spend(count(facts.importer.as_str().len()));
        let resolved = facts.importer.resolve_relative(specifier).ok()?;
        let module = resolved.as_str().strip_prefix("src/")?;
        let unexported = facts
            .unexported
            .get(&submilli_front_end::ModulePath::from(module))?;
        unexported.contains(missing).then(|| Help::Note {
            text: format!(
                "`{missing}` is not exported from `{specifier}`: add `export` to `{missing}` in `src/{module}`; non-entry exports reach only this package's tests, never programs or `submilli docs`"
            ),
        })
    }

    /// The declaration of the export `symbol`, exported as `exported` (the
    /// name shown where the scope declares it by one of its own, as an
    /// export under no identifier is), as a program would write
    /// it: a function's signatures (`function readText(path: string):
    /// string;`), a variable with its type, an enum's members, a class's,
    /// an interface's or an alias's lifted declaration (`lift`); with its
    /// span where it is the caller's.
    pub(super) fn export_declaration(
        &mut self,
        exported: &str,
        symbol: SymbolId,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let symbol = if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        };
        if symbol.is_nil() {
            return Ok(None);
        }
        let data = self.checker.sym(symbol);
        let flags = data.flags;
        let mut name = text_of(ast.names.text(&data.name));
        if name.starts_with(RESERVED_PREFIX) {
            name = exported.to_string();
        }
        let declaration = data
            .value_declaration
            .is_nil()
            .then(|| data.declarations.first().copied())
            .flatten()
            .unwrap_or(data.value_declaration);
        let before = self.made();
        let text = if flags.intersects(SymbolFlags::FUNCTION) {
            let ty = self.checker.get_type_of_symbol(symbol);
            let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
            if !self.work.charge_each(signatures.len().min(SIGNATURES), 64) {
                return Ok(None);
            }
            let lines: Vec<String> = signatures
                .iter()
                .take(SIGNATURES)
                .map(|&signature| {
                    format!(
                        "function {}{};",
                        shown_name(&name),
                        self.checker.signature_to_string(signature)
                    )
                })
                .collect();
            lines.join("\n")
        } else if flags.intersects(SymbolFlags::ENUM) {
            let exports = self.checker.get_exports_of_symbol(symbol);
            let members: Vec<String> = self
                .checker
                .symbols
                .iter(exports)
                .take(ENUM_MEMBERS)
                .map(|(member, _)| shown_name(&text_of(ast.names.text(&member))))
                .collect();
            let total = self.checker.symbols.len(exports);
            let more = if total > members.len() { ", …" } else { "" };
            format!(
                "enum {} {{ {}{more} }}",
                shown_name(&name),
                members.join(", ")
            )
        } else if flags
            .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE | SymbolFlags::TYPE_ALIAS)
        {
            let ty = self.checker.get_declared_type_of_symbol(symbol);
            let lifted = self.lifted_help(ty)?;
            return Ok(lifted);
        } else if flags.intersects(SymbolFlags::VARIABLE) {
            let keyword = if !declaration.is_nil()
                && declaration.parent(ast).kind(ast) == SyntaxKind::VariableDeclarationList
                && declaration
                    .parent(ast)
                    .flags(ast)
                    .intersects(NodeFlags::CONST)
            {
                "const"
            } else {
                "let"
            };
            let ty = self.checker.get_type_of_symbol(symbol);
            format!(
                "{keyword} {}: {};",
                shown_name(&name),
                self.checker.type_to_string(ty)
            )
        } else {
            return Ok(None);
        };
        self.spend_made(48, before);
        self.work.spend(count(text.len()));
        let span = if declaration.is_nil() {
            None
        } else {
            self.span_of(declaration)?
        };
        Ok(Some(Help::Declaration { text, span }))
    }
}

/// The runtime's `submilli:fs` name of the Node.js name `name` (its
/// `Sync` form too).
pub(super) fn fs_equivalent(name: &str) -> Option<&'static str> {
    let base = name.strip_suffix("Sync").unwrap_or(name);
    FS_EQUIVALENTS
        .iter()
        .find(|(node, _)| *node == base)
        .map(|(_, equivalent)| *equivalent)
}

/// The last segment of a package's name: after its last `/` or `:`
/// (`fs` of `submilli:fs` and `node:fs`).
pub(super) fn last_segment(name: &str) -> &str {
    name.rsplit(['/', ':']).next().unwrap_or(name)
}

/// The meaning the check looks the right name of the qualified name
/// `qualified` up with (`resolveEntityName`), outside an import type: a
/// namespace's where it is the left of another; any where it is an
/// `import X = N.v`'s reference
/// (`getSymbolOfPartOfRightHandSideOfImportEquals`); a type's or a
/// namespace's in a type.
fn qualified_meaning(ast: &crate::ast::Ast, qualified: Node) -> SymbolFlags {
    let parent = qualified.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::QualifiedName if parent.left(ast) == qualified => SymbolFlags::NAMESPACE,
        SyntaxKind::ImportEqualsDeclaration if parent.module_reference(ast) == qualified => {
            SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE
        }
        _ => SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
    }
}

/// The identifiers of the entity name `name` (`A.B.C`), left to right.
fn entity_names(ast: &crate::ast::Ast, name: Node) -> Vec<Node> {
    let mut names = Vec::new();
    let mut at = name;
    while at.kind(ast) == SyntaxKind::QualifiedName {
        names.push(at.right(ast));
        at = at.left(ast);
    }
    names.push(at);
    names.reverse();
    names
}
