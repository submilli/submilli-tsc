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
//! default }`, `export * as default from …`), is the operator's rejection
//! (O-74, row `default-exports`, whose rule is PRF-008's): refused with
//! the row's help until that rule reports it.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::typed_ast::{ExportEntry, ExportKind};
use submilli_front_end::{MangledName, Span, TypeKind, TypeSymbol, Visibility, mangle};

use super::module_set::ModuleSet;
use super::script::{Binding, Lowerer, Step, Stop, present};
use crate::prelude::{ModifierFlags, Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::sources::{literal_text, text_of};

/// The construct a default export is (O-74).
const DEFAULT_EXPORT: &str = "a default export (`export default`)";

/// The namespace an exported name takes, as upstream's
/// `ExportNamespace`: TypeScript keeps a type and a value of one name
/// apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Namespace {
    Value,
    Type,
}

impl Lowerer<'_, '_> {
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

    /// The O-74 refusal of the declaration `declaration` where it is a
    /// default export (`export default function f() {}`, `export default
    /// class C {}`).
    pub(super) fn refuse_default_export_of(&mut self, declaration: Node) -> Step<()> {
        if declaration
            .modifier_flags(self.ast)
            .intersects(ModifierFlags::DEFAULT)
        {
            return Err(self.refuse_default_export(declaration));
        }
        Ok(())
    }

    /// The STC0025 error of the default export `node` (a declaration or
    /// an `export default <expression>`), with O-74's help and the repair.
    pub(super) fn refuse_default_export(&mut self, node: Node) -> Stop {
        let note_at = match self.span(node) {
            Ok(span) => span,
            Err(stop) => return stop,
        };
        let help = "Submilli rejects default exports (the operator's O-74, row \
                    `default-exports`): the program must change, as the note says"
            .to_string();
        let note =
            "export the declaration by its name (`export function f`, `export const x = …`); \
                    for a value, declare a `const` that holds it and export the `const`"
                .to_string();
        self.refuse_rejected_syntax(node, DEFAULT_EXPORT, help, (note_at, note))
    }

    /// An `export … =` statement: `export default <expression>`, O-74's
    /// rejection; `export = <expression>`, which the pin rejects in a
    /// module of ECMAScript's (TS1203), its error.
    pub(super) fn lower_export_assignment(&mut self, statement: Node) -> Step<()> {
        if statement.is_export_equals(self.ast) {
            return Err(self.refuse_kind(statement));
        }
        Err(self.refuse_default_export(statement))
    }

    /// An `export { … }`, `export { … } from "…"` or `export * from "…"`
    /// statement: one of the script's own names runs nothing (its entries
    /// are [`Self::collect_exports`]'s); a re-export of a module loads it,
    /// as an import does ([`Self::note_dependency`]).
    pub(super) fn lower_export_declaration(&mut self, statement: Node) -> Step<()> {
        if self.exports_a_default(statement) {
            return Err(self.refuse_default_export(statement));
        }
        let specifier = statement.module_specifier(self.ast);
        if specifier.is_nil() {
            return Ok(());
        }
        if self.modules.root_module().is_some() {
            self.refuse_package_re_export(statement, specifier)?;
        }
        let load = if self.is_type_only_export(statement) {
            Load::Erased
        } else {
            Load::Loads
        };
        self.note_dependency(statement, specifier, load)
    }

    /// The refusal of a package's re-export `statement` of `specifier`
    /// that its declaration has no form for: of another package's names
    /// (`export { x } from "pkg"`, `export * from "pkg"`, planned, INT-128),
    /// which a package's declaration would have to hold as its own; and of
    /// a module's namespace (`export * as ns from …`), a module namespace
    /// object (EXT-001, D-411).
    fn refuse_package_re_export(&mut self, statement: Node, specifier: Node) -> Step<()> {
        let ast = self.ast;
        let relative = specifier.kind(ast) == SyntaxKind::StringLiteral
            && submilli_front_end::source::is_relative_specifier(&literal_text(
                specifier.text(ast),
            ));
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
        if !relative {
            return Err(self.refuse_with_note(
                statement,
                "a re-export of another package's names from a package",
                "a package exports the declarations of its own modules; the export of another \
                 package's names has no form in its declaration yet (owner INT-128): import \
                 them from that package where they are used"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Whether the export statement `statement` exports types only (`export
    /// type { … } from`, `export type * from`, or a list of `type`
    /// specifiers alone, `export {} from` too), which TypeScript erases
    /// (its import elision drops a list left empty): it loads no module.
    fn is_type_only_export(&self, statement: Node) -> bool {
        let ast = self.ast;
        if statement.is_type_only(ast) {
            return true;
        }
        present(statement.export_clause(ast)).is_some_and(|clause| {
            clause.kind(ast) == SyntaxKind::NamedExports && {
                clause
                    .elements(ast)
                    .iter()
                    .all(|element| element.is_type_only(ast))
            }
        })
    }

    /// Whether the export statement `statement` exports a name `default`
    /// (`export { a as default }`, `export { a as "default" }`, `export *
    /// as default from …`, `export { default } from …`): a default export
    /// as `export default` is one, O-74's rejection.
    fn exports_a_default(&self, statement: Node) -> bool {
        let ast = self.ast;
        let Some(clause) = present(statement.export_clause(ast)) else {
            return false;
        };
        match clause.kind(ast) {
            SyntaxKind::NamespaceExport => export_name(ast, clause.name(ast)) == "default",
            SyntaxKind::NamedExports => clause
                .elements(ast)
                .iter()
                .any(|specifier| export_name(ast, specifier.name(ast)) == "default"),
            _ => false,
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
            // order (`module_set`); a script's is a test's owner's
            // (INT-128).
            if self.modules.root_module().is_some() {
                return Ok(());
            }
            return Err(self.refuse_syntax(statement, "an import of a relative module"));
        }
        if load == Load::Loads {
            // A module no package of the compile is: the pin's TS2307, at
            // the specifier, covers the refusal; under a suppression
            // directive that hides it, the refusal is planned until PRF-002
            // reports the hidden error (row `suppression-directives`, O-10;
            // I-384).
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
                    "no package of the compile is `{package}`: TypeScript reports it (TS2307), and a suppression directive hides that error, which Submilli reports once PRF-002 builds row `suppression-directives` (the operator's O-10)"
                );
                return Err(self.refuse_with_note(statement, &construct, note));
            }
        }
        Ok(())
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
        let values = if package {
            super::package_declaration::tree_values(&self.typed_ast)
        } else {
            std::collections::BTreeMap::new()
        };
        let statics = super::package_declaration::statics_by_class(&values);
        for root in roots {
            let exported = self.exported_names(root, package)?;
            let entry = !package
                || self
                    .modules
                    .of_root(root)
                    .is_some_and(super::module_set::Module::is_package_root);
            if entry {
                self.typed_ast.exports = self.entries_of(&exported);
            }
            if package {
                let surface = self.surface_of(root, &exported, &values, &statics);
                self.surfaces.push(surface);
            }
        }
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
            let relative = present(specifier).is_some_and(|specifier| {
                specifier.kind(ast) == SyntaxKind::StringLiteral
                    && submilli_front_end::source::is_relative_specifier(&literal_text(
                        specifier.text(ast),
                    ))
            });
            // A script's re-export of a package gives no entry (the module
            // documentation); a package's is refused where it is lowered
            // (`lower_export_declaration`).
            if specifier.is_some() && !(package && relative) {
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
                            || self
                                .checker
                                .get_type_only_alias_declaration(alias)
                                .is_some()
                        {
                            Exports::TypeOnly
                        } else {
                            Exports::TypeAndValue
                        };
                        if package && what == Exports::TypeOnly && self.has_class_value(symbol) {
                            let stop = self.refuse_type_only_class_export(element, &public);
                            go_on(stop)?;
                            continue;
                        }
                        self.push_exported(&mut names, &mut seen, (symbol, public), at, what);
                    }
                }
                // `export * as ns from` is refused where it is lowered.
                Some(_) => {}
                None if package && relative => {
                    let at = self.span(*statement)?;
                    let what = if statement.is_type_only(ast) {
                        Exports::TypeOnly
                    } else {
                        Exports::TypeAndValue
                    };
                    for (public, symbol) in self.star_exports(root, *statement, &mut own_exports) {
                        if what == Exports::TypeOnly && self.has_class_value(symbol) {
                            let stop = self.refuse_type_only_class_export(*statement, &public);
                            go_on(stop)?;
                            continue;
                        }
                        self.push_exported(&mut names, &mut seen, (symbol, public), at, what);
                    }
                }
                None => {}
            }
        }
        // Of every module of a package, not of its root alone: a module's
        // exports are its surface in the declaration's `internal_modules`,
        // which a test of the package reads (INT-128) as a consumer reads
        // the root's (D-725).
        if package {
            self.refuse_exported_surface_forms(root, &names)?;
            self.refuse_exported_class_bases(root, &names)?;
            self.refuse_exported_static_accessors(root, &names)?;
            if self
                .modules
                .of_root(root)
                .is_some_and(super::module_set::Module::is_package_root)
            {
                self.refuse_runtime_exports(&names)?;
                self.refuse_exported_hidden_statics(&names)?;
            }
        }
        Ok(names)
    }

    /// Whether `symbol` declares a class or an enum, whose declaration in a
    /// package's declaration carries its value (a class's constructor and
    /// statics, an enum's members) beside its type.
    fn has_class_value(&self, symbol: SymbolId) -> bool {
        self.checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::CLASS | SymbolFlags::ENUM)
    }

    /// The refusal at `node` of a package's `type` export of the class or
    /// enum `public` (`export type { C }`, `export { type C }`, `export type
    /// * from`, or of a `type` import): TypeScript gives a consumer its type
    /// alone, a use of its value an error (TS1362), and a package's
    /// declaration has no type-only form of a class or an enum, so a
    /// consumer would read its value (CD-039 proposes one, which INT-128
    /// builds once it is approved).
    fn refuse_type_only_class_export(&mut self, node: Node, public: &str) -> Stop {
        self.refuse_with_note(
            node,
            &format!("the `type` export of the class or enum `{public}` from a package"),
            "a package's declaration has no form for a class or an enum exported as a type \
             alone (CD-039 proposes one, which INT-128 builds once it is approved), so a \
             consumer could use its value, where TypeScript reports TS1362: export it with \
             its value (`export { C }`), or export an interface of its instances"
                .to_string(),
        )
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

    /// Adds to `names` each namespace of the name `public` exporting
    /// `symbol` that `seen` lacks: a `type` export's type alone.
    fn push_exported(
        &self,
        names: &mut Vec<Exported>,
        seen: &mut FxHashSet<(Namespace, String)>,
        (symbol, public): (SymbolId, String),
        at: Span,
        what: Exports,
    ) {
        for namespace in self.namespaces_of(symbol) {
            if what == Exports::TypeOnly && namespace == Namespace::Value {
                continue;
            }
            if seen.insert((namespace, public.clone())) {
                names.push(Exported {
                    symbol,
                    public: public.clone(),
                    namespace,
                    at,
                    what,
                });
            }
        }
    }

    /// The declaration the export specifier `element`, of the alias
    /// `alias`, exports, its aliases resolved (an import's, a re-export's):
    /// a declaration of the lowering's modules. `None` for a name of no
    /// declaration (the pin reports it) and, in a script, of a package
    /// (a script's re-export gives no entry); in a package, a name of
    /// another package is refused (a planned refusal, INT-128), `None`
    /// too, the walk going on.
    fn own_export_target(&mut self, element: Node, alias: SymbolId) -> Step<Option<SymbolId>> {
        if alias.is_nil() {
            return Ok(None);
        }
        let target = self.resolved_alias(alias);
        if target.is_nil() || target == self.checker.unknown_symbol {
            return Ok(None);
        }
        let ast = self.ast;
        let own = self
            .checker
            .sym(target)
            .declarations
            .iter()
            .any(|declaration| {
                self.modules
                    .is_root(crate::ast::get_source_file_of_node(ast, *declaration))
            });
        if own {
            return Ok(Some(target));
        }
        if self.modules.root_module().is_none() {
            return Ok(None);
        }
        let name = export_name(ast, element.name(ast));
        // Refused, and the walk goes on to the next name (each its own).
        let stop = self.refuse_with_note(
            element,
            &format!("the export of `{name}`, a name of another package, from a package"),
            "a package exports the declarations of its own modules; the export of another \
             package's name has no form in its declaration yet (I-055, owner INT-128): import \
             it from that package where it is used"
                .to_string(),
        );
        match stop {
            Stop::Failed(failure) => Err(Stop::Failed(failure)),
            Stop::Refused | Stop::Covered => Ok(None),
        }
    }

    /// The names the star re-export `statement` (`export * from "./m"`) of
    /// the module `root` gives it, by TypeScript's resolution of the
    /// module's exports (`getExportsOfModule`): each name the module `m`
    /// exports that `root`'s exports resolve to the same declaration (a
    /// name of `root`'s own, or one two stars give, is not the star's),
    /// with the declaration, in the order of `m`'s exports. `own` holds
    /// `root`'s exports by name once one star has read them (each star of
    /// `root` reads the same).
    fn star_exports(
        &mut self,
        root: Node,
        statement: Node,
        own: &mut Option<FxHashMap<String, SymbolId>>,
    ) -> Vec<(String, SymbolId)> {
        let ast = self.ast;
        let module = self.checker.get_symbol_of_declaration(root);
        let source = present(statement.module_specifier(ast))
            .map(|specifier| self.symbol_at(specifier))
            .unwrap_or(SymbolId::NIL);
        if module.is_nil() || source.is_nil() {
            return Vec::new();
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
                        .map(|(name, symbol)| (text_of(ast.names.text(&name)), symbol))
                        .collect(),
                )
            }
        };
        let given = self.checker.get_exports_of_module(source);
        let mut exported = Vec::new();
        for (name, symbol) in self.checker.symbols.entries(given) {
            let name = text_of(ast.names.text(&name));
            if name == "default" || own.get(&name) != Some(&symbol) {
                continue;
            }
            let target = self.resolved_alias(symbol);
            let is_own = !target.is_nil()
                && self
                    .checker
                    .sym(target)
                    .declarations
                    .iter()
                    .any(|declaration| {
                        self.modules
                            .is_root(crate::ast::get_source_file_of_node(ast, *declaration))
                    });
            if is_own {
                exported.push((name, target));
            }
        }
        exported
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
                            names.push((symbol, text_of(name.text(ast)), namespace));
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
        names.push((symbol, text_of(name.text(ast)), namespace));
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
            Namespace::Value => {
                let (target, kind) = match self.binding(name.symbol) {
                    Some(Binding::Function(mangled)) => (mangled.clone(), ExportKind::Function),
                    Some(Binding::Global(mangled, _)) => (mangled.clone(), ExportKind::Global),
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
    pub(super) what: Exports,
}

/// Whether an import or a re-export loads its module (TypeScript erases
/// one of types only).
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
/// field's a global's (upstream's `static_export_entries`).
fn static_entries(entry: &TypeSymbol, at: Span) -> Vec<ExportEntry> {
    let TypeKind::Class {
        statics,
        static_visibility,
        static_fields,
        ..
    } = &entry.kind
    else {
        return Vec::new();
    };
    let class = &entry.mangled_name;
    let methods = statics
        .keys()
        .filter(|name| static_visibility.get(*name) != Some(&Visibility::Private))
        .map(|name| (name, ExportKind::Function));
    let fields = static_fields
        .iter()
        .filter(|(_, field)| field.visibility != Visibility::Private)
        .map(|(name, _)| (name, ExportKind::Global));
    methods
        .chain(fields)
        .map(|(name, kind)| {
            let key = mangle::static_member(class, name);
            ExportEntry {
                public_name: key.clone(),
                target: key,
                kind,
                span: at,
            }
        })
        .collect()
}

/// The name an export specifier's `name` node exports: an identifier's
/// text, or a string's (`export { a as "b c" }`).
fn export_name(ast: &crate::ast::Ast, name: Node) -> String {
    match name.kind(ast) {
        SyntaxKind::StringLiteral => literal_text(name.text(ast)),
        _ => text_of(name.text(ast)),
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
fn go_on(stop: Stop) -> Step<()> {
    match stop {
        Stop::Failed(failure) => Err(Stop::Failed(failure)),
        Stop::Refused | Stop::Covered => Ok(()),
    }
}
