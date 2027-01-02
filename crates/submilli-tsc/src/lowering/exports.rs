//! A script's module forms (INT-025, D-447): `export` on its declarations,
//! `export { … }`, re-exports (`export { … } from`, `export *`) and
//! side-effect imports.
//!
//! A script is the module that runs; no module imports it, so what it
//! exports changes nothing it does. Each export-marked declaration of the
//! top level is lowered as the declaration and gives the tree's `exports`
//! the entry upstream's front end gives it (`infer/exports.rs`, Form 1):
//! its mangled name as both the public name and the target, of its kind,
//! at the `export` keyword, a class's public statics' entries before the
//! class's own. An `export { a as b }` of the script's own names gives the
//! entries upstream's package inference gives a specifier of its root
//! module (`export_value`, `export_type`): a value under the public name
//! `<package>#b`, a type under its own mangled name (a type is never
//! rebranded), each name and namespace once; and each entry's public name
//! is one entry's (a class exported under two names has its entries
//! once).
//!
//! A re-export of a package (`export { x } from "pkg"`, `export * from
//! "pkg"`, `export * as ns from "pkg"`) and a side-effect import (`import
//! "pkg"`) load the package, as an import does: an ordinary dependency
//! edge of the tree (`imported_packages`, CD-011 closed by D-300). Such a
//! re-export gives no entry: upstream's front end gives none for a
//! package's names (`resolve_package_export_statements` skips a
//! specifier of no relative module), and codegen exports only functions
//! and globals of the tree. A relative module is a package's (INT-007),
//! refused as a relative import is.
//!
//! `export default`, and an export of a name `default` (`export { a as
//! default }`, `export * as default from …`), is row `default-exports`'
//! error (O-74, `module_rules`), which covers its refusal here.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::typed_ast::{ExportEntry, ExportKind};
use submilli_front_end::{
    MangledName, Span, TypeKind, TypeSymbol, ValueKind, ValueSymbol, Visibility, mangle,
};

use super::module_set::ModuleSet;
use super::script::{Binding, Lowerer, Step, Stop, present};
use crate::prelude::{ModifierFlags, Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::sources::{literal_text, text_of};

/// The namespace an exported name takes, as upstream's
/// `ExportNamespace`: TypeScript keeps a type and a value of one name
/// apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Namespace {
    Value,
    Type,
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the modifiers of the declaration `declaration` are none, or
    /// `export` alone on a declaration of the script's top level (a
    /// script's module form; `export default` is O-74's,
    /// [`Self::refuse_default_export_of`]).
    pub(super) fn only_exported(&self, declaration: Node) -> bool {
        let ast = self.ast;
        let flags = declaration.modifier_flags(ast);
        if flags.is_empty() {
            return true;
        }
        flags == ModifierFlags::EXPORT && self.modules.is_root(declaration.parent(ast))
    }

    /// The refusal of the statement `statement` where it makes a default
    /// export (`module_rules::default_exports`): row `default-exports`'
    /// error at it covers it (O-74).
    pub(super) fn refuse_default_export_of(&mut self, statement: Node) -> Step<()> {
        let exports = crate::module_rules::default_exports(self.ast, statement);
        let Some(&export) = exports.first() else {
            return Ok(());
        };
        if self.is_reported_at_node(export)? {
            return Err(Stop::Covered);
        }
        // (At the statement's own keywords, or a defence: the rule reports
        // each.)
        Err(self.refuse_syntax(statement, "a default export"))
    }

    /// Whether the name `name` is a default import of a module of the
    /// caller's (`import f from "./b"`, `import { default as f }`), whose
    /// every default export row `default-exports` rejects: that error, or the pin's of a module of
    /// none (TS1192), is the read's (O-74).
    pub(super) fn is_default_import(&mut self, name: Node) -> bool {
        if !self.has_errors() || name.kind(self.ast) != SyntaxKind::Identifier {
            return false;
        }
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(name);
        symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .any(|declaration| {
                    let import = match declaration.kind(ast) {
                        SyntaxKind::ImportClause => declaration.parent(ast),
                        // (`import { default as f }`: its list, its clause.)
                        SyntaxKind::ImportSpecifier
                            if crate::module_rules::is_default(
                                ast,
                                declaration.property_name_or_name(ast),
                            ) =>
                        {
                            declaration.parent(ast).parent(ast).parent(ast)
                        }
                        _ => return false,
                    };
                    is_relative_import(ast, import)
                })
    }

    /// Whether `symbol`, which the lowering binds to nothing, is a name of
    /// the script declared by a form a row rejects wherever it is written,
    /// so that the form's error is the read's: a script's `declare` (row
    /// `ambient-declarations`, O-86), which a read before its statement
    /// finds not refused yet, an `import a = …` (row `import-equals`) and
    /// the namespace import of a module of an `export = …` (row
    /// `export-equals`, both O-79); or a member of a `namespace` of it (row
    /// `namespaces`).
    pub(super) fn is_declared_by_a_rejected_form(&mut self, symbol: SymbolId) -> bool {
        if !self.has_errors() {
            return false;
        }
        let ast = self.ast;
        let declarations = self.checker.sym(symbol).declarations.to_vec();
        declarations.into_iter().any(|declaration| {
            if !self.is_script_declaration(declaration) {
                return false;
            }
            match declaration.kind(ast) {
                SyntaxKind::ImportEqualsDeclaration => true,
                SyntaxKind::NamespaceImport => {
                    let import = declaration.parent(ast).parent(ast);
                    let module = self
                        .checker
                        .get_symbol_at_location(import.module_specifier(ast), true);
                    if module.is_nil() {
                        return false;
                    }
                    let exports = self.checker.sym(module).exports;
                    self.checker
                        .symbols
                        .get(exports, &crate::prelude::Name::EXPORT_EQUALS)
                        .is_some()
                }
                _ => {
                    self.modules.root_module().is_none()
                        && declaration
                            .flags(ast)
                            .intersects(crate::prelude::NodeFlags::AMBIENT)
                        || is_within_namespace(ast, declaration)
                }
            }
        })
    }

    /// Whether the name `name` is a namespace import of a module of the
    /// caller's whose default export alone it is read for (`ns.default`,
    /// `(ns)["default"]`, `const { default: f } = ns`): the read's error is
    /// [`Self::is_default_import`]'s.
    pub(super) fn is_default_receiver(&mut self, name: Node) -> bool {
        if !self.has_errors() || name.kind(self.ast) != SyntaxKind::Identifier {
            return false;
        }
        let ast = self.ast;
        let mut read = name;
        let mut access = name.parent(ast);
        while access.kind(ast) == SyntaxKind::ParenthesizedExpression {
            (read, access) = (access, access.parent(ast));
        }
        let of_default = match access.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                access.expression(ast) == read
                    && crate::module_rules::is_default(ast, access.name(ast))
            }
            SyntaxKind::ElementAccessExpression => {
                let member = access.argument_expression(ast);
                access.expression(ast) == read
                    && matches!(
                        member.kind(ast),
                        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                    )
                    && crate::module_rules::is_default(ast, member)
            }
            SyntaxKind::VariableDeclaration => {
                let pattern = access.name(ast);
                access.initializer(ast) == read
                    && pattern.kind(ast) == SyntaxKind::ObjectBindingPattern
                    && pattern.elements(ast).iter().next().is_some()
                    && pattern.elements(ast).iter().all(|element| {
                        let property = element.property_name(ast);
                        property.is_some()
                            && matches!(
                                property.kind(ast),
                                SyntaxKind::Identifier | SyntaxKind::StringLiteral
                            )
                            && crate::module_rules::is_default(ast, property)
                    })
            }
            _ => false,
        };
        if !of_default {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .any(|declaration| {
                    // (Its clause, its import.)
                    declaration.kind(ast) == SyntaxKind::NamespaceImport
                        && is_relative_import(ast, declaration.parent(ast).parent(ast))
                })
    }

    /// An `export … =` statement: `export default <expression>`, O-74's
    /// rejection; `export = <expression>`, which the pin rejects in a
    /// module of ECMAScript's (TS1203), its error.
    pub(super) fn lower_export_assignment(&mut self, statement: Node) -> Step<()> {
        if statement.is_export_equals(self.ast) {
            return Err(self.refuse_kind(statement));
        }
        self.refuse_default_export_of(statement)
    }

    /// An `export { … }`, `export { … } from "…"` or `export * from "…"`
    /// statement: one of the script's own names runs nothing (its entries
    /// are [`Self::collect_exports`]'s); a re-export of a module loads it,
    /// as an import does ([`Self::note_dependency`]).
    pub(super) fn lower_export_declaration(&mut self, statement: Node) -> Step<()> {
        self.refuse_default_export_of(statement)?;
        let specifier = statement.module_specifier(self.ast);
        if specifier.is_nil() {
            return Ok(());
        }
        if self.modules.root_module().is_some() {
            self.refuse_package_re_export(statement)?;
        }
        let load = self.load_of(statement);
        self.note_dependency(statement, specifier, load)
    }

    /// The refusal of a package's re-export `statement` that its
    /// declaration has no form for: of a module's namespace (`export * as
    /// ns from …`), a module namespace object (EXT-001, D-411). (Another
    /// package's names are held by its declaration as that package declares
    /// them, I-055, CD-041.)
    fn refuse_package_re_export(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        if let Some(clause) = present(statement.export_clause(ast))
            && clause.kind(ast) == SyntaxKind::NamespaceExport
        {
            return Err(self.refuse_with_note(
                statement,
                "a re-export of a module's namespace (`export * as ns from …`) from a package",
                "a package's declaration has no form for a module namespace object, which \
                 stays refused while `NamespaceObject` is parked (D-411, owner EXT-001): \
                 export the names one by one (`export { a, b } from …`)"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Whether the import or re-export `statement` loads its module:
    /// where TypeScript's emit keeps it (`module_set`'s
    /// `evaluates_its_module`: neither its type eraser nor its import
    /// elision drops it), as JavaScript then evaluates the module; one it
    /// drops (`import type`, an `export type`, a list of `type` specifiers
    /// or of names no value reads, `export { I } from` of an interface)
    /// loads nothing (I-385).
    pub(super) fn load_of(&mut self, statement: Node) -> Load {
        if super::module_set::evaluates_its_module(self.ast, self.checker, statement) {
            Load::Loads
        } else {
            Load::Erased
        }
    }

    /// The dependency an import or a re-export `statement` of the module
    /// `specifier` makes: a package of the global scope is loaded with the
    /// script (`imported_packages`) where the statement loads it (`load`:
    /// one of types only, which TypeScript erases, does not); a relative
    /// module is a package's (INT-007), refused either way.
    pub(super) fn note_dependency(
        &mut self,
        statement: Node,
        specifier: Node,
        load: Load,
    ) -> Step<()> {
        let ast = self.ast;
        // A defence: the pin reports import attributes (TS2823) and a
        // specifier that is no string (TS1141).
        if statement.attributes(ast).is_some() || specifier.kind(ast) != SyntaxKind::StringLiteral {
            return Err(self.refuse_kind(statement));
        }
        let package = literal_text(specifier.text(ast));
        if submilli_front_end::source::is_relative_specifier(&package) {
            // A package's module is one of the tree's, evaluated in its
            // order (`module_set`).
            if self.modules.root_module().is_some() {
                return Ok(());
            }
            // A test's is one of its owner's modules: its names are read
            // through their declarations, as a package's are, and the
            // package under test is loaded with the test (upstream's
            // `populate_test_module_import`) where the import loads it.
            if let Some((file, owner)) = self.test_module_of(specifier) {
                if load == Load::Loads {
                    self.typed_ast.imported_packages.insert(owner);
                    // One the package's load does not evaluate, the import
                    // does.
                    if let Some(evaluation) = self.library.test_module_evaluation(file) {
                        let span = self.span(statement)?;
                        self.note_import_evaluation(evaluation, span);
                    }
                }
                return Ok(());
            }
            // Any other is no module of the compile: the pin's TS2307 at
            // the specifier covers the refusal (no suppression directive
            // hides it, row `suppression-directives`), as of a package of
            // no name below.
            let construct = match statement.kind(ast) {
                SyntaxKind::ExportDeclaration => {
                    format!("a re-export of the relative module `{package}`")
                }
                _ => format!("an import of the relative module `{package}`"),
            };
            return Err(self.refuse_with_note(
                specifier,
                &construct,
                format!(
                    "no module of the compile is `{package}`: TypeScript reports it (TS2307), which covers this refusal (no suppression directive hides it, row `suppression-directives`)"
                ),
            ));
        }
        if load == Load::Loads {
            // A module no package of the compile is: the pin's TS2307, at
            // the specifier, covers the refusal (no suppression directive
            // hides it, row `suppression-directives`, O-10; I-384).
            if self.library.is_package(&package) {
                self.typed_ast.imported_packages.insert(package);
            } else if !self.library.is_prelude_import_noop(ast, statement) {
                let construct = match statement.kind(ast) {
                    SyntaxKind::ExportDeclaration => {
                        format!("a re-export of the module `{package}` of no package")
                    }
                    _ => format!("an import of the module `{package}` of no package"),
                };
                let note = format!(
                    "no package of the compile is `{package}`: TypeScript reports it (TS2307), which covers this refusal (no suppression directive hides it, row `suppression-directives`)"
                );
                return Err(self.refuse_with_note(statement, &construct, note));
            }
        }
        Ok(())
    }

    /// The rendered file of the module the module specifier `specifier` of
    /// a package test names, with the package under test (the module the
    /// checker resolved it to: one of the owner's modules the global scope
    /// rendered); `None` for any other.
    fn test_module_of(&mut self, specifier: Node) -> Option<(Node, String)> {
        let module = self.checker.get_symbol_at_location(specifier, true);
        if module.is_nil() {
            return None;
        }
        let file = self.checker.sym(module).value_declaration;
        if file.is_nil() || file.kind(self.ast) != SyntaxKind::SourceFile {
            return None;
        }
        let owner = self.library.test_module_owner(file)?;
        Some((file, owner.to_string()))
    }

    /// The tree's `exports`: the entries of the names the script, or a
    /// package's root module, exports (the module documentation), and of
    /// a package each module's surface (`surfaces`, read by
    /// `package_declaration`). An entry whose target the tree does not
    /// hold (its declaration refused) is left out: such a program has an
    /// error and is never run.
    pub(super) fn collect_exports(&mut self) -> Step<()> {
        let roots: Vec<Node> = self.modules.roots().collect();
        let package = self.modules.root_module().is_some();
        self.check_budget()?;
        let values = if package {
            super::package_declaration::tree_values(&self.typed_ast)
        } else {
            std::collections::BTreeMap::new()
        };
        for value in values.values() {
            self.charge_bytes(super::kept_memory::bytes_of_value(value));
        }
        let statics = super::package_declaration::statics_by_class(&values);
        // Of a build for the package's tests, the entries of the statics
        // its other modules' classes list (`inherited_statics`) that
        // another function or global holds: upstream's `test_exports`
        // exports each static of a module's surface under its own name,
        // which holds none of them.
        let mut test_entries: Vec<ExportEntry> = Vec::new();
        for root in roots {
            self.check_budget()?;
            let exported = self.exported_names(root, package)?;
            let entry = !package
                || self
                    .modules
                    .of_root(root)
                    .is_some_and(super::module_set::Module::is_package_root);
            if entry {
                self.typed_ast.exports = self.entries_of(&exported);
            } else if self.modules.is_test_build() {
                for name in &exported {
                    if name.namespace == Namespace::Type
                        && name.what == Exports::TypeAndValue
                        && let Some(class) = self.script_type(name.symbol)
                    {
                        test_entries.extend(
                            self.inherited_static_entries(&class.mangled_name, name.at)
                                .into_iter()
                                .filter(|entry| entry.public_name != entry.target),
                        );
                    }
                }
            }
            if entry && package {
                self.record_runtime_entries(&exported, &values)?;
            }
            if package {
                let mut surface = self.surface_of(root, &exported, &values, &statics);
                // (A module's own surface is read by the package's tests.)
                if entry || self.modules.is_test_build() {
                    self.refuse_published_ruled_values(&exported, &mut surface)?;
                }
                self.surfaces.push(surface);
            }
        }
        let mut public: FxHashSet<MangledName> = self
            .typed_ast
            .exports
            .iter()
            .map(|entry| entry.public_name.clone())
            .collect();
        test_entries.retain(|entry| public.insert(entry.public_name.clone()));
        self.typed_ast.exports.extend(test_entries);
        Ok(())
    }

    /// The names the module `root` exports, in order: its export-marked
    /// declarations', in the source's order, then those of each `export {
    /// … }` of its own names, and of a package each re-export of its
    /// relative modules (`export { … } from`, `export * from`), each name
    /// and namespace once. The refusals of what a package cannot export
    /// are reported here, each its own (the walk goes on).
    fn exported_names(&mut self, root: Node, package: bool) -> Step<Vec<Exported>> {
        let ast = self.ast;
        let mut names: Vec<Exported> = Vec::new();
        let mut seen: FxHashSet<(Namespace, String)> = FxHashSet::default();
        let statements: Vec<Node> = root.statements(ast).iter().collect();
        for statement in &statements {
            let flags = statement.modifier_flags(ast);
            if !flags.intersects(ModifierFlags::EXPORT) || flags.intersects(ModifierFlags::DEFAULT)
            {
                continue;
            }
            let Some(at) = self.export_keyword_span(*statement)? else {
                continue;
            };
            for (symbol, name, namespace) in self.declared_names(*statement) {
                // (An interface's later part exports its name again.)
                if seen.insert((namespace, name.clone())) {
                    names.push(Exported {
                        symbol,
                        public: name,
                        namespace,
                        at,
                        node: *statement,
                        what: Exports::TypeAndValue,
                    });
                }
            }
        }
        // (The module's exports by name, read once for its stars.)
        let mut own_exports: Option<FxHashMap<String, SymbolId>> = None;
        for statement in &statements {
            if statement.kind(ast) != SyntaxKind::ExportDeclaration {
                continue;
            }
            let specifier = statement.module_specifier(ast);
            // A script's re-export of a package gives no entry (the module
            // documentation); a package's gives its names, its own modules'
            // and another package's (I-055).
            if specifier.is_some() && !package {
                continue;
            }
            match present(statement.export_clause(ast)) {
                Some(clause) if clause.kind(ast) == SyntaxKind::NamedExports => {
                    for element in clause.elements(ast).iter() {
                        // At the name it exports, before any `as` (upstream's
                        // `imported_name`).
                        let named = present(element.property_name(ast))
                            .unwrap_or_else(|| element.name(ast));
                        let at = self.span(named)?;
                        let public = export_name(ast, element.name(ast));
                        let alias = self.checker.get_symbol_of_declaration(element);
                        let Some(symbol) = self.own_export_target(element, alias)? else {
                            continue;
                        };
                        if package && self.modules.is_module_symbol(self.checker, symbol) {
                            let stop = self.refuse_namespace_import_export(element, &public);
                            go_on(stop)?;
                            continue;
                        }
                        // A `type` export (`export type { f }`, `export {
                        // type f }`, or of a `type` import) exports what the
                        // name names as a type only.
                        let what = if statement.is_type_only(ast)
                            || element.is_type_only(ast)
                            || self.names_value_by_type(alias)
                        {
                            Exports::TypeOnly
                        } else {
                            Exports::TypeAndValue
                        };
                        self.push_exported(
                            &mut names,
                            &mut seen,
                            (symbol, public),
                            (at, element),
                            what,
                        );
                    }
                }
                // `export * as ns from` is refused where it is lowered.
                Some(_) => {}
                None if package => {
                    let at = self.span(*statement)?;
                    for star in self.star_exports(root, *statement, &mut own_exports)? {
                        self.push_exported(
                            &mut names,
                            &mut seen,
                            (star.symbol, star.public),
                            (at, *statement),
                            star.what,
                        );
                    }
                }
                None => {}
            }
        }
        // Of every module of a package, not of its root alone: a module's
        // exports are its surface in the declaration's `internal_modules`,
        // which a test of the package reads (INT-134) as a consumer reads
        // the root's (D-725).
        if package {
            self.refuse_exported_class_bases(root, &names)?;
        }
        Ok(names)
    }

    /// The refusal at the export specifier `element` of a package's export
    /// of its module's namespace import `public` (`import * as m from
    /// "./m"; export { m }`): a module namespace object, which a package's
    /// declaration has no form for, as `export * as ns from` (EXT-001,
    /// D-411).
    fn refuse_namespace_import_export(&mut self, element: Node, public: &str) -> Stop {
        self.refuse_with_note(
            element,
            &format!("the export of `{public}`, a module's namespace import, from a package"),
            "a package's declaration has no form for a module namespace object, which \
             stays refused while `NamespaceObject` is parked (D-411, owner EXT-001): \
             export the names one by one (`export { a, b } from …`)"
                .to_string(),
        )
    }

    /// Whether a `type` import or export on the way from the alias `symbol`
    /// to the value it names makes it no value (TS1361, TS1362), as the pin
    /// asks of a name read as a value (`getTypeOnlyAliasDeclarationEx`): an
    /// alias merged with a declaration (`import type { v as V } from …;
    /// interface V { … }`) is followed to its value, one beside a value of
    /// its own names that value. Each alias is asked once: the pin asks only
    /// where there is a value, and two modules' merged aliases can name each
    /// other.
    fn names_value_by_type(&mut self, symbol: SymbolId) -> bool {
        let mut symbol = symbol;
        let mut asked: FxHashSet<SymbolId> = FxHashSet::default();
        while !symbol.is_nil() && asked.insert(symbol) {
            let flags = self.checker.sym(symbol).flags;
            if !flags.intersects(SymbolFlags::ALIAS) || flags.intersects(SymbolFlags::VALUE) {
                return false;
            }
            if self
                .checker
                .get_type_only_alias_declaration(symbol)
                .is_some()
            {
                return true;
            }
            symbol = self.resolved_alias(symbol);
        }
        false
    }

    /// Adds to `names` each namespace of the name `public` exporting
    /// `symbol` (at `at`, of the export `node`) that `seen` lacks, a
    /// `type` export's as `what` says.
    fn push_exported(
        &mut self,
        names: &mut Vec<Exported>,
        seen: &mut FxHashSet<(Namespace, String)>,
        (symbol, public): (SymbolId, String),
        (at, node): (Span, Node),
        what: Exports,
    ) {
        // A name can be an alias of a type beside a value of its own
        // (`import type { T } from …; const T: T = …; export { T };`, or as
        // the rendered module of a package holds a type under a name that is
        // no identifier), or of a value beside a type (`import { v as T }
        // from …; interface T { … } export { T };`): the alias stays
        // unresolved for its own half's sake, and its target is the other.
        let aliased = self.resolved_alias(symbol);
        let mut halves: Vec<(SymbolId, Namespace)> = Vec::new();
        for namespace in self.namespaces_of(symbol) {
            halves.push((symbol, namespace));
        }
        if aliased != symbol && !aliased.is_nil() {
            let of_target = self.namespaces_of(aliased);
            for namespace in of_target {
                if !halves.iter().any(|(_, own)| *own == namespace) {
                    halves.push((aliased, namespace));
                }
            }
        }
        for (symbol, namespace) in halves {
            if seen.insert((namespace, public.clone())) {
                names.push(Exported {
                    symbol,
                    public: public.clone(),
                    namespace,
                    at,
                    node,
                    what,
                });
            }
        }
    }

    /// The declaration the export specifier `element`, of the alias
    /// `alias`, exports, its aliases resolved (an import's, a re-export's):
    /// a declaration of the lowering's modules or, in a package, another
    /// package's. `None` for a name of no declaration (the pin reports it)
    /// and, in a script, of a package (a script's re-export gives no entry).
    fn own_export_target(&mut self, element: Node, alias: SymbolId) -> Step<Option<SymbolId>> {
        if alias.is_nil() {
            return Ok(None);
        }
        let target = self.resolved_alias(alias);
        if target.is_nil() || target == self.checker.unknown_symbol {
            return Ok(None);
        }
        match self.export_origin(target) {
            Origin::Own => Ok(Some(target)),
            // A script's re-export gives no entry.
            Origin::Global if self.modules.root_module().is_none() => Ok(None),
            Origin::Global => {
                let public = export_name(self.ast, element.name(self.ast));
                if self.is_namespace(target) {
                    // Refused, and the walk goes on to the next name (each
                    // its own).
                    let stop = self.refuse_namespace_import_export(element, &public);
                    return go_on(stop).map(|()| None);
                }
                Ok(Some(target))
            }
            // A global of the prelude, of no package, or a name no
            // module declares (`undefined`): TypeScript's TS2661 ("only
            // local declarations can be exported from a module") covers
            // the refusal (no suppression directive hides it, row
            // `suppression-directives`).
            origin @ (Origin::Prelude | Origin::Unknown)
                if self.modules.root_module().is_some() =>
            {
                let public = export_name(self.ast, element.name(self.ast));
                let what = if origin == Origin::Prelude {
                    "a global of the prelude"
                } else {
                    "a name no module declares"
                };
                let stop = self.refuse_with_note(
                    element,
                    &format!("the export of `{public}`, {what}, from a package"),
                    "a package exports its own modules' declarations and other packages'; \
                     a global of the prelude, or a name no module declares, is no \
                     module's: TypeScript reports it (TS2661), which covers this refusal (no \
                     suppression directive hides it, row `suppression-directives`)"
                        .to_string(),
                );
                go_on(stop).map(|()| None)
            }
            Origin::Prelude | Origin::Unknown => Ok(None),
        }
    }

    /// Where the declaration `target` an export names is: one of the
    /// lowering's modules, the global scope (another package's, I-055),
    /// or neither (a name the pin reports).
    pub(super) fn export_origin(&self, target: SymbolId) -> Origin {
        let ast = self.ast;
        let declarations = &self.checker.sym(target).declarations;
        if declarations.iter().any(|declaration| {
            self.modules
                .is_root(crate::ast::get_source_file_of_node(ast, *declaration))
        }) {
            Origin::Own
        } else if let Some((declaration, file)) = declarations
            .first()
            .and_then(|declaration| Some((*declaration, self.library_file(*declaration)?)))
        {
            // A package's declarations are of its own rendered file, or
            // hidden in the internal one (`export { T as "a#b" }`); the
            // prelude's globals of the scope's global files.
            if self.library.is_package_file(file)
                || self.library.is_hidden_package_type(ast, declaration)
            {
                Origin::Global
            } else {
                Origin::Prelude
            }
        } else {
            Origin::Unknown
        }
    }

    /// Whether `target`, another package's, is the package itself: its
    /// namespace import (`import * as ns from "@t/base"; export { ns }`), a
    /// module namespace object as a module's is (EXT-001).
    fn is_namespace(&self, target: SymbolId) -> bool {
        self.checker
            .sym(target)
            .flags
            .intersects(SymbolFlags::VALUE_MODULE)
    }

    /// The names the star re-export `statement` (`export * from "./m"`) of
    /// the module `root` gives it, by TypeScript's resolution of the
    /// module's exports (`getExportsOfModule`): each name the module `m`
    /// exports that `root`'s exports resolve to the same declaration (a
    /// name of `root`'s own, or one two stars give, is not the star's),
    /// with the declaration, in the order of `m`'s exports, and as a type
    /// alone where the module exports it so (by type-only stars alone, at
    /// any depth, or where `m` does by name). `own` holds
    /// `root`'s exports by name once one star has read them (each star of
    /// `root` reads the same).
    fn star_exports(
        &mut self,
        root: Node,
        statement: Node,
        own: &mut Option<FxHashMap<String, SymbolId>>,
    ) -> Step<Vec<StarExport>> {
        let ast = self.ast;
        let module = self.checker.get_symbol_of_declaration(root);
        let source = present(statement.module_specifier(ast))
            .map(|specifier| self.symbol_at(specifier))
            .unwrap_or(SymbolId::NIL);
        if module.is_nil() || source.is_nil() {
            return Ok(Vec::new());
        }
        let own = match own {
            Some(own) => own,
            None => {
                let exports = self.checker.get_exports_of_module(module);
                own.insert(
                    self.checker
                        .symbols
                        .entries(exports)
                        .into_iter()
                        .map(|(name, symbol)| (literal_text(ast.names.text(&name)), symbol))
                        .collect(),
                )
            }
        };
        let given = self.checker.get_exports_of_module(source);
        let mut exported = Vec::new();
        for (id, symbol) in self.checker.symbols.entries(given) {
            let name = literal_text(ast.names.text(&id));
            if name == "default" || own.get(&name) != Some(&symbol) {
                continue;
            }
            let target = self.resolved_alias(symbol);
            if target.is_nil() {
                continue;
            }
            match self.export_origin(target) {
                Origin::Global if self.is_namespace(target) => {
                    let stop = self.refuse_namespace_import_export(statement, &name);
                    go_on(stop)?;
                }
                Origin::Own | Origin::Global => {
                    let type_only = self
                        .checker
                        .module_symbol_links
                        .get(module)
                        .type_only_export_star_map
                        .contains_key(ast.names.text(&id))
                        || self.names_value_by_type(symbol);
                    // (An alias beside a declaration of its name is both,
                    // which `push_exported` reads.)
                    let is_alias_alone = self.namespaces_of(symbol).is_empty();
                    exported.push(StarExport {
                        public: name,
                        symbol: if is_alias_alone { target } else { symbol },
                        what: if type_only {
                            Exports::TypeOnly
                        } else {
                            Exports::TypeAndValue
                        },
                    });
                }
                Origin::Prelude | Origin::Unknown => {}
            }
        }
        Ok(exported)
    }

    /// The `exports` entries of the names `exported` of the script, or of
    /// a package's root module: a value's of the function or global the
    /// tree binds it to, under its own mangled name where its declaration
    /// exports it and `<package>#<public>` otherwise; a type's under its
    /// own mangled name, a class's public statics' entries first. Each
    /// public name once, the first entry's: codegen exports a function's
    /// and a global's entry by its public name, one name of the module
    /// each (a class exported under two names gives its statics' and its
    /// own entries twice, as upstream's `export_type` would), and a type's
    /// entry is its own name.
    fn entries_of(&self, exported: &[Exported]) -> Vec<ExportEntry> {
        let mut entries: Vec<ExportEntry> = Vec::new();
        let mut types = ExportedTypes::default();
        for name in exported {
            self.push_entries(&mut entries, &mut types, name);
        }
        let held = Held::of(&self.typed_ast, self.modules);
        let mut public: FxHashSet<(bool, MangledName)> = FxHashSet::default();
        entries.retain(|entry| {
            held.holds(entry)
                && public.insert((entry.kind == ExportKind::Type, entry.public_name.clone()))
        });
        entries
    }

    /// The value of another package's declaration `symbol` (I-055), as its
    /// package declares it.
    pub(super) fn global_value(&mut self, symbol: SymbolId) -> Option<&'l ValueSymbol> {
        if self.export_origin(symbol) != Origin::Global {
            return None;
        }
        self.declared_value(symbol)
    }

    /// The type of another package's declaration `symbol` (I-055), as its
    /// package declares it.
    pub(super) fn global_type(&mut self, symbol: SymbolId) -> Option<TypeSymbol> {
        if self.export_origin(symbol) != Origin::Global {
            return None;
        }
        match self.type_declaration(symbol) {
            super::declared::TypeDeclaration::Declared(entry, _) => {
                Some(self.library.entry_as_declared(entry))
            }
            _ => None,
        }
    }

    /// The span of the `export` keyword of the declaration `statement`.
    fn export_keyword_span(&self, statement: Node) -> Step<Option<Span>> {
        let ast = self.ast;
        let keyword = statement
            .modifiers(ast)
            .nodes(ast)
            .iter()
            .find(|modifier| modifier.kind(ast) == SyntaxKind::ExportKeyword);
        keyword.map(|keyword| self.span(keyword)).transpose()
    }

    /// The names the export-marked declaration `statement` declares, each
    /// with its symbol and the namespace its `export` exports it into
    /// (upstream's `exported_decl_namespace`: a class and an enum are
    /// types, their values ride on the type's entry).
    pub(super) fn declared_names(&mut self, statement: Node) -> Vec<(SymbolId, String, Namespace)> {
        let ast = self.ast;
        let namespace = match statement.kind(ast) {
            SyntaxKind::FunctionDeclaration | SyntaxKind::VariableStatement => Namespace::Value,
            SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => Namespace::Type,
            _ => return Vec::new(),
        };
        let mut names = Vec::new();
        if statement.kind(ast) == SyntaxKind::VariableStatement {
            let declarators: Vec<Node> = statement
                .declaration_list(ast)
                .declarations(ast)
                .nodes(ast)
                .iter()
                .collect();
            for declarator in declarators {
                let mut pending = vec![declarator.name(ast)];
                // A pattern's names, in the source's order: a stack bounded
                // by the pattern's size.
                while let Some(name) = pending.pop() {
                    match name.kind(ast) {
                        SyntaxKind::Identifier => {
                            let symbol = self.checker.get_symbol_of_declaration(name.parent(ast));
                            names.push((symbol, literal_text(name.text(ast)), namespace));
                        }
                        SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                            let elements: Vec<Node> = name.elements(ast).iter().collect();
                            for element in elements.into_iter().rev() {
                                // (A hole of an array pattern binds nothing.)
                                if element.kind(ast) == SyntaxKind::BindingElement
                                    && let Some(inner) = present(element.name(ast))
                                {
                                    pending.push(inner);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            return names;
        }
        let Some(name) = present(statement.name(ast)) else {
            return names;
        };
        let symbol = self.checker.get_symbol_of_declaration(statement);
        names.push((symbol, literal_text(name.text(ast)), namespace));
        names
    }

    /// The namespaces the script's name `symbol` has, which an export
    /// specifier exports both of: a function's or a global's value, a
    /// type's (a class and an enum are types, as upstream's).
    fn namespaces_of(&self, symbol: SymbolId) -> Vec<Namespace> {
        let flags = self.checker.sym(symbol).flags;
        let mut namespaces = Vec::new();
        if flags.intersects(
            SymbolFlags::FUNCTION
                | SymbolFlags::BLOCK_SCOPED_VARIABLE
                | SymbolFlags::FUNCTION_SCOPED_VARIABLE,
        ) {
            namespaces.push(Namespace::Value);
        }
        if flags.intersects(
            SymbolFlags::CLASS
                | SymbolFlags::INTERFACE
                | SymbolFlags::TYPE_ALIAS
                | SymbolFlags::ENUM,
        ) {
            namespaces.push(Namespace::Type);
        }
        namespaces
    }

    /// Adds to `entries` the entries of the exported name `name`: a
    /// value's entry, of the function or global the tree binds it to,
    /// under the declaration's own mangled name where its public name is
    /// the declared one of an export-marked declaration (`<package>#<name>`
    /// itself), `<package>#<public>` otherwise; a type's under its own
    /// mangled name, a class's public statics' entries first (upstream's
    /// `static_export_entries`) where a value is exported too, each type's
    /// once (`exported`).
    fn push_entries(
        &self,
        entries: &mut Vec<ExportEntry>,
        exported: &mut ExportedTypes,
        name: &Exported,
    ) {
        match name.namespace {
            // (A `type` export gives no value to import, CD-103.)
            Namespace::Value if name.what == Exports::TypeOnly => {}
            Namespace::Value => {
                let (target, kind) = match self.binding(name.symbol) {
                    Some(Binding::Function(mangled)) => (mangled.clone(), ExportKind::Function),
                    Some(Binding::Global(mangled, _)) => (mangled.clone(), ExportKind::Global),
                    // (Another package's value has no entry: a consumer
                    // imports it from the package that declares it, CD-041.)
                    Some(Binding::Local(..)) | None => return,
                };
                entries.push(ExportEntry {
                    public_name: mangle::package_symbol(self.package_name(), &name.public),
                    target,
                    kind,
                    span: name.at,
                });
            }
            Namespace::Type => {
                let Some(entry) = self.script_type(name.symbol) else {
                    return;
                };
                // A type's entries are under its own name whatever it is
                // exported as: each once (`exported`), its statics' only
                // where a value is exported too (not by a `type`
                // specifier, which exports no value).
                if name.what == Exports::TypeAndValue && exported.statics.insert(name.symbol) {
                    entries.extend(static_entries(entry, name.at));
                    entries.extend(self.inherited_static_entries(&entry.mangled_name, name.at));
                }
                if exported.types.insert(name.symbol) {
                    entries.push(ExportEntry {
                        public_name: entry.mangled_name.clone(),
                        target: entry.mangled_name.clone(),
                        kind: ExportKind::Type,
                        span: name.at,
                    });
                }
            }
        }
    }

    /// The declaration of the script's type `symbol`, where it is built.
    pub(super) fn script_type(&self, symbol: SymbolId) -> Option<&TypeSymbol> {
        self.library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .and_then(|script_type| script_type.built())
    }
}

/// One name a module exports: the declaration it names (its aliases
/// resolved), its public name and namespace, where, and whether a value of
/// the name is exported too.
pub(super) struct Exported {
    pub(super) symbol: SymbolId,
    pub(super) public: String,
    pub(super) namespace: Namespace,
    pub(super) at: Span,
    /// The export: the declaration's statement, the specifier, or the star
    /// export that gives the name.
    pub(super) node: Node,
    pub(super) what: Exports,
}

/// A name a star re-export gives its module: its public name, the
/// declaration it names, and whether a value is exported too.
struct StarExport {
    public: String,
    symbol: SymbolId,
    what: Exports,
}

/// Where the declaration an export names is ([`Lowerer::export_origin`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    /// A module of the lowering.
    Own,
    /// The global scope: another package's (I-055).
    Global,
    /// The global scope's prelude: a global of no package.
    Prelude,
    /// Neither: a name of no declaration, which the pin reports.
    Unknown,
}

/// Whether an import or a re-export loads its module (TypeScript's emit
/// drops one its type eraser or its import elision leaves nothing of,
/// [`Lowerer::load_of`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Load {
    Loads,
    Erased,
}

/// What an export exports of a name: its type alone (a `type` export,
/// which exports no value), or whatever it names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Exports {
    TypeOnly,
    TypeAndValue,
}

/// The types whose entries [`Lowerer::push_entries`] gave: a type's own
/// entry and its statics' are under its own names whatever it is exported
/// as, so each is given once.
#[derive(Default)]
struct ExportedTypes {
    types: FxHashSet<SymbolId>,
    statics: FxHashSet<SymbolId>,
}

/// One entry per public static of the class `entry`, keyed by
/// `<class>#static#<name>`: a static method's a function's, a static
/// field's a global's, then a static accessor's half's its function's
/// (upstream's `static_export_entries`).
fn static_entries(entry: &TypeSymbol, at: Span) -> Vec<ExportEntry> {
    let TypeKind::Class {
        statics,
        static_visibility,
        static_fields,
        static_accessors,
        ..
    } = &entry.kind
    else {
        return Vec::new();
    };
    let class = &entry.mangled_name;
    let methods = statics
        .keys()
        .filter(|name| static_visibility.get(*name) != Some(&Visibility::Private))
        .map(|name| (mangle::static_member(class, name), ExportKind::Function));
    let fields = static_fields
        .iter()
        .filter(|(_, field)| field.visibility != Visibility::Private)
        .map(|(name, _)| (mangle::static_member(class, name), ExportKind::Global));
    // A static accessor's halves, each its function (CD-038).
    let accessors = static_accessors
        .iter()
        .filter(|half| !half.accessor.private_name() && half.visibility != Visibility::Private)
        .map(|half| (half.function.clone(), ExportKind::Function));
    methods
        .chain(fields)
        .chain(accessors)
        .map(|(key, kind)| ExportEntry {
            public_name: key.clone(),
            target: key,
            kind,
            span: at,
        })
        .collect()
}

/// The name an export specifier's `name` node exports: an identifier's
/// text, or a string's (`export { a as "b c" }`).
fn export_name(ast: &crate::ast::Ast, name: Node) -> String {
    match name.kind(ast) {
        SyntaxKind::StringLiteral => literal_text(name.text(ast)),
        _ => literal_text(name.text(ast)),
    }
}

/// The functions, globals and types the tree holds, by mangled name, which
/// an entry's target must be one of (codegen exports a function's and a
/// global's).
struct Held<'t> {
    functions: FxHashSet<&'t MangledName>,
    globals: FxHashSet<&'t MangledName>,
    types: FxHashSet<MangledName>,
}

impl<'t> Held<'t> {
    fn of(typed_ast: &'t submilli_front_end::TypedAst, modules: &ModuleSet) -> Self {
        Self {
            functions: typed_ast
                .functions
                .iter()
                .map(|function| &function.mangled_name)
                .collect(),
            globals: typed_ast
                .globals
                .iter()
                .map(|global| &global.mangled_name)
                .collect(),
            types: typed_ast
                .types
                .iter()
                .map(|declaration| super::validate::declared_name(modules, declaration))
                .collect(),
        }
    }

    fn holds(&self, entry: &ExportEntry) -> bool {
        match entry.kind {
            ExportKind::Function => self.functions.contains(&entry.target),
            ExportKind::Global => self.globals.contains(&entry.target),
            ExportKind::Type => self.types.contains(&entry.target),
        }
    }
}

/// Goes on past the refusal `stop` (each export its own): an internal
/// failure stops the walk.
pub(super) fn go_on(stop: Stop) -> Step<()> {
    match stop {
        Stop::Failed(failure) => Err(Stop::Failed(failure)),
        Stop::Refused | Stop::Covered => Ok(()),
    }
}

/// Whether `import` is an import declaration of a relative specifier, a
/// module of the caller's.
fn is_relative_import(ast: &crate::ast::Ast, import: Node) -> bool {
    import.kind(ast) == SyntaxKind::ImportDeclaration
        && crate::frontend::tspath::is_external_module_name_relative(&literal_text(
            import.module_specifier(ast).text(ast),
        ))
}

/// Whether `declaration` is written inside a `namespace` (or a `declare
/// module`) of its file.
fn is_within_namespace(ast: &crate::ast::Ast, declaration: Node) -> bool {
    let mut around = declaration.parent(ast);
    while around.is_some() {
        if around.kind(ast) == SyntaxKind::ModuleDeclaration {
            return true;
        }
        around = around.parent(ast);
    }
    false
}
