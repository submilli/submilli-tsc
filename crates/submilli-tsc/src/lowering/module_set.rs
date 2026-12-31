//! The modules a lowering walks (INT-007): a script's one, or a package's,
//! in the order JavaScript evaluates them, and the mangled names of their
//! top-level declarations.
//!
//! A script's names are its package's (`mangle::package_symbol`). A
//! package's are upstream's (`mangle_top_symbol` of its front end): a name
//! that a declaration of the root module exports (`export function f`, the
//! form upstream's parser records as an exported declaration) is the
//! package's (`<package>#f`), and every other top-level name of any module
//! is that module's (`mangle::package_module_symbol`, `mod:<package>#<module>#f`),
//! so two modules' names never meet. A name an export list exports (`export
//! { f }`, a re-export) keeps its module's name; the export entry gives it
//! its public one (`exports`).
//!
//! The order of the modules' top-level statements is JavaScript's: a
//! module's imports are evaluated before it, depth first, in the order its
//! import and export declarations name them, each module once, from the
//! root module (ECMAScript's `InnerModuleEvaluation`; a module of a cycle
//! already being evaluated is not entered again). An import or a re-export
//! TypeScript's emit drops evaluates nothing ([`evaluates_its_module`]): one
//! of types alone (`import type`, a list of `type` specifiers, `export
//! type`), which its type eraser drops, and one its import elision drops,
//! whose names no value reads (`import { f }` of an `f` read in types
//! alone, or not at all) or name no value (`export { I } from` of an
//! interface). A
//! module the root's evaluated imports do not reach comes after those they
//! do, in the order of the paths, and is not evaluated (D-716): JavaScript
//! does not evaluate it when the package is loaded, so the lowering checks
//! and lowers its declarations and leaves its top-level statements out of
//! the tree's body (`Module::evaluated`). A test of the package that imports
//! it evaluates it (`evaluations`, INT-151).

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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::source::is_relative_specifier;
use submilli_front_end::{FileId, MangledName, ModulePath, PackageSurface, mangle};

use crate::ast::Ast;
use crate::diagnostic::{Code, Diagnostic, Stc};
use crate::frontend::diagnosticwriter::FileLike;
use crate::modules::ModuleTable;
use crate::prelude::{Checker, ModifierFlags, Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::sources::{Files, literal_text, text_of};

/// The modules of a lowering, in their evaluation order.
pub(crate) struct ModuleSet {
    package: String,
    /// What every public name of the package begins with
    /// ([`mangle::package_symbol`]).
    prefix: MangledName,
    modules: Vec<Module>,
    /// The index in `modules` of each module, by its root.
    by_root: FxHashMap<Node, usize>,
    /// The index in `modules` of each module, by its file.
    by_file: FxHashMap<FileId, usize>,
    /// Of a package, the path of its root module.
    root_module: Option<ModulePath>,
    /// Of a package, the symbol of the declaration each import of its
    /// modules binds by name, by the import's alias symbol
    /// ([`Self::bind_imports`]).
    aliases: FxHashMap<SymbolId, SymbolId>,
    /// The value each of `aliases` names, where its declaration is a type
    /// beside an alias of a value ([`Self::own_value_symbol`]).
    values: FxHashMap<SymbolId, SymbolId>,
    /// What the build exports: of a package compiled for its tests
    /// (`PackageSurface::WithTestModules`), its modules' statics too
    /// (upstream's `test_exports`); a script's is `Public`.
    surface: PackageSurface,
    /// Whether an error of the program names a circle of its modules'
    /// imports ([`Self::note_cycle`]).
    has_reported_cycle: bool,
}

/// One module of a lowering.
pub(crate) struct Module {
    /// The module's source file.
    pub(crate) root: Node,
    /// The caller's id of its file.
    pub(crate) file: FileId,
    /// Of a package's module, its path and whether it is the root module.
    pub(crate) path: Option<(ModulePath, bool)>,
    /// Of a package's root module, the names its declarations export.
    exported: FxHashSet<String>,
    /// Whether the package's load evaluates it: the root module and each
    /// module its evaluated imports reach (a script's one module is).
    pub(crate) evaluated: bool,
    /// Of a module the load does not evaluate, the indexes in the set of the
    /// others its imports evaluate, each once, in the order of the imports.
    unevaluated_imports: Vec<usize>,
}

impl Module {
    /// Whether it is a package's root module.
    pub(crate) fn is_package_root(&self) -> bool {
        matches!(self.path, Some((_, true)))
    }
}

impl ModuleSet {
    /// The one module of a script of `package`.
    pub(crate) fn script(package: &str, root: Node, file: FileId) -> Self {
        let mut by_root = FxHashMap::default();
        by_root.insert(root, 0);
        let mut by_file = FxHashMap::default();
        by_file.insert(file, 0);
        Self {
            package: package.to_string(),
            prefix: mangle::package_symbol(package, ""),
            modules: vec![Module {
                root,
                file,
                path: None,
                exported: FxHashSet::default(),
                evaluated: true,
                unevaluated_imports: Vec::new(),
            }],
            by_root,
            by_file,
            root_module: None,
            aliases: FxHashMap::default(),
            values: FxHashMap::default(),
            surface: PackageSurface::Public,
            has_reported_cycle: false,
        }
    }

    /// The modules of the package `package` whose files are `files` and
    /// whose program paths `table` gives, `root_module` its root, in their
    /// evaluation order (see the module documentation), built for
    /// `surface`. A file of no
    /// module of the table is none of the package's.
    pub(crate) fn package(
        files: &Files<'_>,
        checker: &mut Checker<'_>,
        table: &ModuleTable,
        package: &str,
        root_module: &ModulePath,
        surface: PackageSurface,
    ) -> Self {
        let ast = files.ast();
        // Each file's module, by path; a later file of a path replaces an
        // earlier (the caller keeps the last of each, `infer_modules`).
        let mut found: Vec<(Node, FileId, ModulePath)> = Vec::new();
        let mut by_path: FxHashMap<ModulePath, usize> = FxHashMap::default();
        for root in files.roots() {
            let name = FileLike::Source(root).file_name(ast);
            let (Some(module), Some(file)) = (table.module(&name), files.file_of(root)) else {
                continue;
            };
            match by_path.get(module) {
                Some(&index) => {
                    if let Some(slot) = found.get_mut(index) {
                        *slot = (root, file, module.clone());
                    }
                }
                None => {
                    by_path.insert(module.clone(), found.len());
                    found.push((root, file, module.clone()));
                }
            }
        }
        // The modules each one's imports evaluate, in its order.
        let mut edges: Vec<Vec<usize>> = Vec::with_capacity(found.len());
        for (root, _, _) in &found {
            let name = FileLike::Source(*root).file_name(ast);
            edges.push(
                evaluated_specifiers(ast, checker, *root)
                    .into_iter()
                    .filter_map(|specifier| {
                        let path = table.resolve(&name, &specifier)?;
                        by_path.get(table.module(path)?).copied()
                    })
                    .collect(),
            );
        }
        let mut order: Vec<usize> = Vec::with_capacity(found.len());
        let mut visited = vec![false; found.len()];
        // Depth first from the root, each module after what it imports;
        // then the modules it does not reach, by path.
        if let Some(&root) = by_path.get(root_module) {
            post_order(root, &edges, &mut visited, &mut order);
        }
        let evaluated = order.len();
        let mut rest: Vec<usize> = (0..found.len()).collect();
        rest.sort_by(|left, right| {
            let path = |index: &usize| found.get(*index).map(|(_, _, path)| path.as_str());
            path(left).cmp(&path(right))
        });
        for start in rest {
            post_order(start, &edges, &mut visited, &mut order);
        }
        let root_exports = by_path
            .get(root_module)
            .and_then(|index| found.get(*index))
            .map(|(root, _, _)| exported_declaration_names(ast, *root))
            .unwrap_or_default();
        // Where each file's module is in the evaluation order.
        let mut positions = vec![0usize; found.len()];
        for (position, index) in order.iter().enumerate() {
            if let Some(slot) = positions.get_mut(*index) {
                *slot = position;
            }
        }
        let mut modules = Vec::with_capacity(order.len());
        for (position, index) in order.into_iter().enumerate() {
            let Some((root, file, path)) = found.get(index) else {
                continue;
            };
            let is_root = path == root_module;
            modules.push(Module {
                root: *root,
                file: *file,
                path: Some((path.clone(), is_root)),
                exported: if is_root {
                    root_exports.clone()
                } else {
                    FxHashSet::default()
                },
                evaluated: position < evaluated,
                unevaluated_imports: if position < evaluated {
                    Vec::new()
                } else {
                    unevaluated_imports(edges.get(index), &positions, evaluated)
                },
            });
        }
        let by_root = modules
            .iter()
            .enumerate()
            .map(|(index, module)| (module.root, index))
            .collect();
        let by_file = modules
            .iter()
            .enumerate()
            .map(|(index, module)| (module.file, index))
            .collect();
        Self {
            package: package.to_string(),
            prefix: mangle::package_symbol(package, ""),
            modules,
            by_root,
            by_file,
            root_module: Some(root_module.clone()),
            aliases: FxHashMap::default(),
            values: FxHashMap::default(),
            surface,
            has_reported_cycle: false,
        }
    }

    /// Records, of a package, the declaration each import of a relative
    /// module binds (`import { f } from "./a"`, `import { f as g } from
    /// "./a"`): the symbol TypeScript resolves the alias to
    /// (`resolveAlias`, through every re-export), where it is a
    /// declaration of a module of the package. So is each name a module
    /// re-exports (`export { f } from "./a"`, `export { g as h }`), which a
    /// member of the module's namespace import names (`m.h` of an `import
    /// * as m from "./m"`). The lowering reads a name an import binds as
    /// the declaration it names, which is what TypeScript's alias means:
    /// one binding, live across the modules.
    pub(crate) fn bind_imports(&mut self, ast: &Ast, checker: &mut Checker<'_>) {
        if self.root_module.is_none() {
            return;
        }
        let mut aliases = FxHashMap::default();
        for module in &self.modules {
            for statement in module.root.statements(ast).iter() {
                if statement.kind(ast) == SyntaxKind::ExportDeclaration {
                    let clause = statement.export_clause(ast);
                    if clause.is_some() && clause.kind(ast) == SyntaxKind::NamedExports {
                        for element in clause.elements(ast).iter() {
                            let alias = checker.get_symbol_of_declaration(element);
                            self.bind_alias(ast, checker, alias, &mut aliases);
                        }
                    }
                    continue;
                }
                if statement.kind(ast) != SyntaxKind::ImportDeclaration {
                    continue;
                }
                let specifier = statement.module_specifier(ast);
                if specifier.is_nil()
                    || specifier.kind(ast) != SyntaxKind::StringLiteral
                    || !is_relative_specifier(&literal_text(specifier.text(ast)))
                {
                    continue;
                }
                let clause = statement.import_clause(ast);
                if clause.is_nil() {
                    continue;
                }
                let mut declarations = Vec::new();
                if clause.name(ast).is_some() {
                    declarations.push(clause);
                }
                let named = clause.named_bindings(ast);
                if named.is_some() && named.kind(ast) == SyntaxKind::NamedImports {
                    declarations.extend(named.elements(ast).iter());
                }
                for declaration in declarations {
                    let alias = checker.get_symbol_of_declaration(declaration);
                    self.bind_alias(ast, checker, alias, &mut aliases);
                }
            }
        }
        self.aliases = aliases;
        self.bind_values(checker);
    }

    /// Records the value each alias of `aliases` names where the
    /// declaration it resolves to is a type beside an alias of a value
    /// ([`Self::own_value_symbol`]).
    fn bind_values(&mut self, checker: &mut Checker<'_>) {
        let mut values = FxHashMap::default();
        for (alias, target) in &self.aliases {
            let mut value = *target;
            // (Each step resolves an alias to its end; one that ends at an
            // alias once more is a type merged with it again. The pin gives
            // a circular alias the unknown symbol; `seen` is a defence.)
            let mut seen = FxHashSet::default();
            while seen.insert(value) {
                let flags = checker.sym(value).flags;
                if !flags.intersects(SymbolFlags::ALIAS) || flags.intersects(SymbolFlags::VALUE) {
                    break;
                }
                let next = checker.resolve_alias(value);
                if next.is_nil() || next == checker.unknown_symbol {
                    break;
                }
                value = next;
            }
            if value != *target {
                values.insert(*alias, value);
            }
        }
        self.values = values;
    }

    /// Records the declaration the alias `alias` resolves to where it is
    /// one of a module of the package ([`Self::bind_imports`]).
    fn bind_alias(
        &self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        alias: SymbolId,
        aliases: &mut FxHashMap<SymbolId, SymbolId>,
    ) {
        if alias.is_nil() || !checker.sym(alias).flags.intersects(SymbolFlags::ALIAS) {
            return;
        }
        let target = checker.resolve_alias(alias);
        if target.is_nil() || target == checker.unknown_symbol {
            return;
        }
        let own = checker.sym(target).declarations.iter().any(|declaration| {
            self.by_root
                .contains_key(&crate::ast::get_source_file_of_node(ast, *declaration))
        });
        if own {
            aliases.insert(alias, target);
        }
    }

    /// The declaration's symbol of `symbol`, the name of a value, as
    /// [`Self::own_symbol`] gives a type's: the name may be both, a type
    /// imported beside a value of the module's own (`import type { A }`
    /// beside `const A`), whose value is the module's, or a type exported
    /// beside an alias of a value (`export type A` beside `export { A }` of
    /// a `function A`), whose value the alias names.
    pub(crate) fn own_value_symbol(&self, checker: &Checker<'_>, symbol: SymbolId) -> SymbolId {
        if checker.sym(symbol).flags.intersects(SymbolFlags::VALUE) {
            return symbol;
        }
        self.values
            .get(&symbol)
            .copied()
            .unwrap_or_else(|| self.own_symbol(symbol))
    }

    /// Whether `symbol` is the symbol of a module of the package (its
    /// source file's), which a namespace import of it resolves to.
    pub(crate) fn is_module_symbol(&self, checker: &Checker<'_>, symbol: SymbolId) -> bool {
        symbol.is_some()
            && checker
                .sym(symbol)
                .declarations
                .iter()
                .any(|declaration| self.by_root.contains_key(declaration))
    }

    /// The declaration's symbol of `symbol` where it is the alias of an
    /// import of the package's own declaration ([`Self::bind_imports`]);
    /// otherwise `symbol`.
    pub(crate) fn own_symbol(&self, symbol: SymbolId) -> SymbolId {
        self.aliases.get(&symbol).copied().unwrap_or(symbol)
    }

    /// The lowering's package.
    pub(crate) fn package_name(&self) -> &str {
        &self.package
    }

    /// Whether the package is compiled for its tests, whose build exports
    /// its modules' statics too (upstream's `test_exports`).
    pub(crate) fn is_test_build(&self) -> bool {
        self.surface == PackageSurface::WithTestModules
    }

    /// Of a package, the path of its root module; `None` for a script.
    pub(crate) fn root_module(&self) -> Option<&ModulePath> {
        self.root_module.as_ref()
    }

    /// The source files of the modules `module`, one the package's load
    /// does not evaluate, evaluates before itself that the load does not
    /// either, in the order of its imports.
    pub(crate) fn unevaluated_imports(&self, module: &Module) -> Vec<Node> {
        module
            .unevaluated_imports
            .iter()
            .filter_map(|index| self.modules.get(*index))
            .map(|module| module.root)
            .collect()
    }

    /// The modules, in their evaluation order.
    pub(crate) fn modules(&self) -> &[Module] {
        &self.modules
    }

    /// The script's module, or a package's root module (the first module
    /// for a package that has none); none of a set of no module.
    fn entry_module(&self) -> Option<&Module> {
        self.modules
            .iter()
            .find(|module| module.path.as_ref().is_none_or(|(_, is_root)| *is_root))
            .or_else(|| self.modules.first())
    }

    /// The source file of [`Self::entry_module`].
    pub(crate) fn entry_root(&self) -> Option<Node> {
        self.entry_module().map(|module| module.root)
    }

    /// [`Self::top_symbol`] of `name` in [`Self::entry_module`].
    pub(crate) fn entry_symbol(&self, name: &str) -> MangledName {
        self.top_symbol_of(self.entry_module(), name)
    }

    /// The modules' source files, in their evaluation order.
    pub(crate) fn roots(&self) -> impl Iterator<Item = Node> + '_ {
        self.modules.iter().map(|module| module.root)
    }

    /// Notes which of the errors `reported` before the lowering is row
    /// `import-cycles`' (STC0029), which covers the reads round the circle.
    pub(crate) fn note_cycle(&mut self, reported: &[Diagnostic]) {
        self.has_reported_cycle = reported
            .iter()
            .any(|one| one.code == Code::Stc(Stc::CircularImport));
    }

    /// Whether a value read at the source file `at`, declared in
    /// `declared`, is one of a circle of imports whose error is reported:
    /// none is where the circle is no error's, so the read's own is.
    pub(crate) fn is_across_a_reported_cycle(&self, declared: Node, at: Node) -> bool {
        self.has_reported_cycle && self.is_evaluated_after(declared, at)
    }

    /// Whether `declared` is the source file of a module evaluated after
    /// that of `at`. A module's imports are evaluated before it, so `at`
    /// then imports it round a circle (row `import-cycles`), or by an
    /// import TypeScript elides (types, a constant enum's members), which
    /// orders nothing.
    fn is_evaluated_after(&self, declared: Node, at: Node) -> bool {
        matches!(
            (self.by_root.get(&declared), self.by_root.get(&at)),
            (Some(declared), Some(at)) if declared > at
        )
    }

    /// Whether `node` is the source file of a module of the lowering.
    pub(crate) fn is_root(&self, node: Node) -> bool {
        self.by_root.contains_key(&node)
    }

    /// The module whose source file is `root`.
    pub(crate) fn of_root(&self, root: Node) -> Option<&Module> {
        self.modules.get(*self.by_root.get(&root)?)
    }

    /// The mangled name of the top-level name `name` of the module whose
    /// source file is `root` (see the module documentation); a script's
    /// for a file of no module.
    pub(crate) fn top_symbol(&self, root: Node, name: &str) -> MangledName {
        self.top_symbol_of(self.of_root(root), name)
    }

    /// [`Self::top_symbol`] of the module of the file `file`, which the
    /// validator reads from a declaration's span.
    pub(crate) fn top_symbol_in_file(&self, file: FileId, name: &str) -> MangledName {
        self.top_symbol_of(
            self.by_file
                .get(&file)
                .and_then(|index| self.modules.get(*index)),
            name,
        )
    }

    fn top_symbol_of(&self, module: Option<&Module>, name: &str) -> MangledName {
        match module.and_then(|module| Some((module, module.path.as_ref()?))) {
            Some((module, (path, is_root))) if !(*is_root && module.exported.contains(name)) => {
                mangle::package_module_symbol(&self.package, path.as_str(), name)
            }
            _ => mangle::package_symbol(&self.package, name),
        }
    }

    /// Whether `mangled` is a name of the lowering's package: a script's or
    /// a package's (`<package>#…`), or a module's (`mod:<package>#…`).
    pub(crate) fn is_own(&self, mangled: &str) -> bool {
        let own = |rest: &str| rest.starts_with(self.prefix.as_str());
        own(mangled) || mangled.strip_prefix("mod:").is_some_and(own)
    }
}

/// The places in the evaluation order (`positions`, by file) of the modules
/// `imports` (by file) evaluates that are at `evaluated` or after, those the
/// package's load does not evaluate: each once, in order.
fn unevaluated_imports(
    imports: Option<&Vec<usize>>,
    positions: &[usize],
    evaluated: usize,
) -> Vec<usize> {
    let mut seen = FxHashSet::default();
    imports
        .into_iter()
        .flatten()
        .filter_map(|index| positions.get(*index).copied())
        .filter(|position| *position >= evaluated && seen.insert(*position))
        .collect()
}

/// The module specifiers of `root`'s top-level imports and re-exports that
/// evaluate their module ([`evaluates_its_module`]), in order.
fn evaluated_specifiers(ast: &Ast, checker: &mut Checker<'_>, root: Node) -> Vec<String> {
    let mut specifiers = Vec::new();
    for statement in root.statements(ast).iter() {
        if !matches!(
            statement.kind(ast),
            SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration
        ) || !evaluates_its_module(ast, checker, statement)
        {
            continue;
        }
        let specifier = statement.module_specifier(ast);
        if specifier.is_nil() || specifier.kind(ast) != SyntaxKind::StringLiteral {
            continue;
        }
        let text = literal_text(specifier.text(ast));
        if is_relative_specifier(&text) {
            specifiers.push(text);
        }
    }
    specifiers
}

/// Whether the import or re-export `statement` is kept by TypeScript's
/// emit, so JavaScript evaluates the module it names: neither its type
/// eraser drops it (`import type`, `export type`, a `type` specifier) nor
/// its import elision (`importelision.go`'s `visit`, in a compile of no
/// `verbatimModuleSyntax`, as Submilli's): an import of no clause is kept
/// (`import "./m"`); one with a clause is kept where its default name, its
/// namespace import or one of its specifiers is a referenced alias
/// ([`is_referenced_alias_declaration`]); `export *` and `export * as ns`
/// are kept; an export list is kept where one of its specifiers is a value
/// alias ([`is_value_alias_declaration`]). (An empty list, `import {}` or
/// `export {} from`, is dropped as one left empty.)
pub(super) fn evaluates_its_module(ast: &Ast, checker: &mut Checker<'_>, statement: Node) -> bool {
    match statement.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            let clause = statement.import_clause(ast);
            if clause.is_nil() {
                return true;
            }
            if clause.is_type_only(ast) {
                return false;
            }
            if clause.name(ast).is_some() && is_referenced_alias_declaration(ast, checker, clause) {
                return true;
            }
            let named = clause.named_bindings(ast);
            if named.is_nil() {
                return false;
            }
            match named.kind(ast) {
                SyntaxKind::NamespaceImport => is_referenced_alias_declaration(ast, checker, named),
                SyntaxKind::NamedImports => named.elements(ast).iter().any(|element| {
                    !element.is_type_only(ast)
                        && is_referenced_alias_declaration(ast, checker, element)
                }),
                _ => false,
            }
        }
        SyntaxKind::ExportDeclaration => {
            if statement.is_type_only(ast) {
                return false;
            }
            let clause = statement.export_clause(ast);
            if clause.is_nil() || clause.kind(ast) != SyntaxKind::NamedExports {
                return true;
            }
            clause.elements(ast).iter().any(|element| {
                !element.is_type_only(ast) && is_value_alias_declaration(ast, checker, element)
            })
        }
        _ => false,
    }
}

/// Whether the alias declaration `node` (an import's clause, namespace
/// import or specifier) is referenced as a value the emit keeps: the
/// checker marked it referenced while it checked the program
/// (`markAliasReferenced`), or it is exported and resolves to a value.
/// (The emit marks references once more before it elides,
/// `MarkLinkedReferencesRecursively`, of the forms the check leaves
/// unmarked: decorators' metadata and JSX, which a Submilli program does
/// not reach; that walk is not ported.)
// Go: checker/emitresolver.go:387 IsReferencedAliasDeclaration
fn is_referenced_alias_declaration(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    if !checker.can_collect_symbol_alias_accessibility_data {
        return true;
    }
    if crate::ast::is_alias_symbol_declaration(ast, node) {
        let symbol = checker.get_symbol_of_declaration(node);
        if symbol.is_some() {
            let links = checker.alias_symbol_links.get(symbol);
            if links.referenced {
                return true;
            }
            let target = links.alias_target;
            if target.is_some()
                && node.modifier_flags(ast).intersects(ModifierFlags::EXPORT)
                && checker
                    .get_symbol_flags(target)
                    .intersects(SymbolFlags::VALUE)
                && (checker.compiler_options.should_preserve_const_enums()
                    || !checker.is_const_enum_or_const_enum_only_module(target))
            {
                return true;
            }
        }
    }
    false
}

/// Whether the export specifier `node` names a value the emit keeps.
// Go: checker/emitresolver.go:413 IsValueAliasDeclaration (its
// `isValueAliasDeclarationWorker`'s `ExportSpecifier` arm)
fn is_value_alias_declaration(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    if !checker.can_collect_symbol_alias_accessibility_data {
        return true;
    }
    let symbol = checker.get_symbol_of_declaration(node);
    symbol.is_some() && is_alias_resolved_to_value(ast, checker, symbol)
}

/// Whether the alias `symbol` resolves to a value the emit keeps, type-only
/// values excluded (`excludeTypeOnlyValues`): a const enum is none.
// Go: checker/emitresolver.go:454 isAliasResolvedToValue (of
// `excludeTypeOnlyValues` true)
fn is_alias_resolved_to_value(ast: &Ast, checker: &mut Checker<'_>, symbol: SymbolId) -> bool {
    let value_declaration = checker.sym(symbol).value_declaration;
    if value_declaration.is_some() {
        let container = crate::ast::get_source_file_of_node(ast, value_declaration);
        if container.is_some() {
            let file_symbol = checker.get_symbol_of_declaration(container);
            checker.resolve_external_module_symbol(file_symbol, false);
        }
    }
    let resolved = checker.resolve_alias(symbol);
    let target = checker.get_export_symbol_of_value_symbol_if_exported(resolved);
    if target == checker.unknown_symbol {
        return checker.get_type_only_alias_declaration(symbol).is_nil();
    }
    checker
        .get_symbol_flags_ex(symbol, true, true)
        .intersects(SymbolFlags::VALUE)
        && (checker.compiler_options.should_preserve_const_enums()
            || !checker.is_const_enum_or_const_enum_only_module(target))
}

/// Appends `start` and every module it reaches through `edges` that is not
/// `visited` to `order`, each after the modules it reaches first. An
/// explicit stack: a chain of imports is as long as the package is.
fn post_order(start: usize, edges: &[Vec<usize>], visited: &mut [bool], order: &mut Vec<usize>) {
    if visited.get(start).copied().unwrap_or(true) {
        return;
    }
    if let Some(mark) = visited.get_mut(start) {
        *mark = true;
    }
    let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
    while let Some((module, next)) = stack.last_mut() {
        let target = edges.get(*module).and_then(|of| of.get(*next)).copied();
        *next = next.saturating_add(1);
        match target {
            Some(target) => {
                if let Some(mark) = visited.get_mut(target)
                    && !*mark
                {
                    *mark = true;
                    stack.push((target, 0));
                }
            }
            None => {
                order.push(*module);
                stack.pop();
            }
        }
    }
}

/// The names the top-level declarations of `root` export by an `export`
/// of their own (upstream's exported declarations: a function, a variable,
/// an interface, a class, an enum, an alias; not a default export).
fn exported_declaration_names(ast: &Ast, root: Node) -> FxHashSet<String> {
    let mut names = FxHashSet::default();
    for statement in root.statements(ast).iter() {
        let flags = statement.modifier_flags(ast);
        if !flags.intersects(ModifierFlags::EXPORT) || flags.intersects(ModifierFlags::DEFAULT) {
            continue;
        }
        match statement.kind(ast) {
            SyntaxKind::VariableStatement => {
                for declaration in statement
                    .declaration_list(ast)
                    .declarations(ast)
                    .nodes(ast)
                    .iter()
                {
                    collect_binding_names(ast, declaration.name(ast), &mut names);
                }
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => {
                let name = statement.name(ast);
                if name.is_some() && name.kind(ast) == SyntaxKind::Identifier {
                    names.insert(literal_text(name.text(ast)));
                }
            }
            _ => {}
        }
    }
    names
}

/// The names the binding name `name` declares (an identifier, or each name
/// of a pattern), into `names`. An explicit stack.
fn collect_binding_names(ast: &Ast, name: Node, names: &mut FxHashSet<String>) {
    let mut pending = vec![name];
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::Identifier => {
                names.insert(literal_text(node.text(ast)));
            }
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                // A hole (`[a, , b]`) is a binding element of no name.
                for element in node.elements(ast).iter() {
                    let name = element.name(ast);
                    if element.kind(ast) == SyntaxKind::BindingElement && name.is_some() {
                        pending.push(name);
                    }
                }
            }
            _ => {}
        }
    }
}
