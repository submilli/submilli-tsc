//! The hints of an unknown name (TS2304, TS2552, TS2503, TS2833 and the pin's
//! `lib` and `@types` advice codes): the runtime's unknown-name family (F2
//! of `docs/diagnostics-parity.tsv`).
//!
//! The candidates are the names in scope at the reference of the meaning
//! it is read in (`getSymbolsInScope`: a value, a type, a namespace),
//! with the type keywords for a type, but the names only the checker may
//! use (`CHECKER_ONLY`, the renderer's reserved names: STC0027) and the
//! checker's internal ones. The pin's own suggestion is kept unless it is
//! such a name (I-028), which a note says; the runtime's near miss stands
//! in for it. A module's name read as its namespace gets its import alone,
//! as the runtime gives it. The runtime's import suggestions (`named_import_help`,
//! `namespace_import_help`) are rewrites at the file's start, in
//! TypeScript's form; its replacements for the globals it lacks are notes.

use std::collections::{BTreeMap, BTreeSet};

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Span, TypeKind};

use super::rank::{COMPARED_BYTES, count};
use super::{CANDIDATES, Hinter, advises_lib, candidates, shown_name};
use crate::diagnostic::{CandidateKind, Help};
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::{CHECKER_ONLY, Meaning, RESERVED_PREFIX, Symbol};
use crate::prelude::{Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::sources::text_of;

/// The work of an entry the names-in-scope query copies.
const SCOPE_ENTRY: u64 = 4;

/// The type keywords a type's name may be: upstream's `closest_type_name`
/// list and TypeScript's other keywords of a type Submilli has.
const TYPE_KEYWORDS: [&str; 10] = [
    "number",
    "string",
    "boolean",
    "void",
    "never",
    "bigint",
    "unknown",
    "undefined",
    "null",
    "object",
];

/// The runtime's replacements of the globals it lacks (its
/// `` `Date` is not supported `` family, F2-05 to F2-07): the name and the
/// note.
const REPLACEMENTS: [(&str, &str); 4] = [
    (
        "Date",
        "Submilli has no `Date`: use `Temporal.Now.instant()` for wall-clock time, or `Temporal.ZonedDateTime` and `Temporal.Instant` for time values (immutable and timezone-aware)",
    ),
    (
        "WeakMap",
        "Submilli has no weak references: use `Map<K, V>`, which a `WeakMap` would behave as",
    ),
    (
        "WeakSet",
        "Submilli has no weak references: use `Set<T>`, which a `WeakSet` would behave as",
    ),
    (
        "Promise",
        "Submilli's calls return their value directly: call them one after another and use the results, and write `T` where `Promise<T>` was",
    ),
];

/// What a package exports by a name: a value, a type, or both.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Exported {
    value: bool,
    ty: bool,
}

/// The packages a program may import (the caller's packages and the
/// runtime's standard library, `submilli:` and `@` names, as upstream's
/// `add_package` takes them): those that export each name, and those of
/// each last segment (`uuid` of `submilli:uuid`), each in name order.
#[derive(Debug, Default)]
pub(super) struct Exporters {
    names: BTreeMap<String, BTreeMap<String, Exported>>,
    segments: BTreeMap<String, BTreeSet<String>>,
}

/// The meaning a name is read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Value,
    Type,
    Namespace,
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the unknown name `diagnostic` reports at `node`.
    pub(super) fn name(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return Ok(Vec::new());
        }
        let name = text_of(node.text(ast));
        let reading = reading(ast, node, diagnostic.code);
        self.checker.begin_query();
        let meaning = match reading {
            Reading::Value => SymbolFlags::VALUE,
            Reading::Type => SymbolFlags::TYPE,
            Reading::Namespace => SymbolFlags::NAMESPACE,
        };
        // The query copies every table of every scope around the
        // reference: spent before it runs.
        let walked = self.scope_size(node);
        if !self.work.charge_each(walked, SCOPE_ENTRY) {
            return Ok(Vec::new());
        }
        // An import is an alias, of the meaning of what it imports.
        let symbols = self
            .checker
            .get_symbols_in_scope(node, meaning | SymbolFlags::ALIAS);
        if !self.work.charge_each(symbols.len(), 64) {
            return Ok(Vec::new());
        }
        let mut names: BTreeSet<String> = BTreeSet::new();
        for symbol in symbols {
            let data = self.checker.sym(symbol);
            if data.name.is_internal() {
                continue;
            }
            let text = text_of(ast.names.text(&data.name));
            // A name past the compared length is no near miss and no
            // list's.
            self.work.spend(count(text.len()));
            if text.len() > COMPARED_BYTES || !usable(&text) || text == name {
                continue;
            }
            let flags = data.flags;
            if flags.intersects(SymbolFlags::ALIAS) && !flags.intersects(meaning) {
                let target = self.checker.resolve_alias(symbol);
                if target.is_nil() || !self.checker.sym(target).flags.intersects(meaning) {
                    continue;
                }
            }
            if reading == Reading::Value && self.initialized_around(symbol, node) {
                continue;
            }
            names.insert(text);
        }
        if reading == Reading::Type {
            names.extend(TYPE_KEYWORDS.iter().map(|keyword| (*keyword).to_string()));
        }
        // The pin's suggestion, unless the checker's own.
        let pins = matches!(diagnostic.code, 2552 | 2833)
            .then(|| diagnostic.message_args.get(1).cloned())
            .flatten();
        let mut near = None;
        let mut unavailable = None;
        if let Some(suggested) = pins.filter(|suggested| suggested != "arguments") {
            if usable(&suggested) {
                near = Some(suggested);
            } else {
                unavailable = Some(Help::Note {
                    text: format!(
                        "`{suggested}` is not available in Submilli: the runtime has no such global; the type checker declares it for its own use only"
                    ),
                });
            }
        }
        let replacement = REPLACEMENTS.iter().find(|(lacking, _)| *lacking == name);
        // The runtime's import suggestions.
        let (imports, module) = self.imports(root, node, &name, reading)?;
        // A global the runtime lacks has its replacement, and a module's
        // name read as its namespace its import, not a near miss (the
        // runtime gives the import alone; the pin's message keeps its
        // own suggestion).
        if module {
            near = None;
        } else if near.is_none() && replacement.is_none() {
            near =
                super::rank::closest_match(&name, names.iter().map(String::as_str), &mut self.work)
                    .map(str::to_string);
        }
        // The near miss first, then why the pin's is none.
        let mut helps: Vec<Help> = near
            .map(|name| Help::DidYouMean { name })
            .into_iter()
            .chain(unavailable)
            .collect();
        helps.extend(imports);
        if advises_lib(diagnostic.code) {
            helps.push(Help::Note {
                text: format!(
                    "Submilli has no `lib` option and no `@types` packages: its globals are the runtime's declarations, which do not declare `{name}`"
                ),
            });
        }
        if let Some((_, note)) = replacement {
            helps.push(Help::Note {
                text: (*note).to_string(),
            });
        }
        let total = names.len();
        let ranked = super::rank::ranked(
            &name,
            names.into_iter().collect(),
            |name| name,
            &mut self.work,
        );
        let items = ranked
            .into_iter()
            .take(CANDIDATES)
            .map(|name| shown_name(&name))
            .collect();
        helps.extend(candidates(CandidateKind::Names, items, total));
        Ok(helps)
    }

    /// The runtime's import suggestions of `name` at `node`: of a name
    /// read as a module's namespace (`uuid.v4()`), `import * as uuid from
    /// "submilli:uuid";` of the package whose last segment it is; of any
    /// other, `import { v4 } from "submilli:uuid";` of each package that
    /// exports it in the meaning it is read in. Each a rewrite at the
    /// file's start (after a `#!` line), in package order; with whether
    /// they import the module itself.
    fn imports(
        &mut self,
        root: Node,
        node: Node,
        name: &str,
        reading: Reading,
    ) -> Result<(Vec<Help>, bool), CompilerFailure> {
        let ast = self.ast;
        let parent = node.parent(ast);
        // `uuid.v4()`, `let id: uuid.Uuid`, `typeof uuid.v4`.
        let as_namespace = match parent.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                reading == Reading::Value && parent.expression(ast) == node
            }
            SyntaxKind::QualifiedName => parent.left(ast) == node,
            _ => false,
        };
        let exporters = self.exporters();
        let mut found: Vec<(String, String)> = Vec::new();
        if as_namespace && let Some(packages) = exporters.segments.get(name) {
            for package in packages {
                found.push((
                    format!("`{name}` is a module: import it first"),
                    format!("import * as {name} from {package:?};\n"),
                ));
            }
        }
        let module = !found.is_empty();
        if found.is_empty()
            && let Some(packages) = exporters.names.get(name)
        {
            for (package, exported) in packages {
                let fits = match reading {
                    Reading::Value => exported.value,
                    Reading::Type => exported.ty,
                    Reading::Namespace => false,
                };
                if fits {
                    found.push((
                        format!("`{name}` is exported by `{package}`: import it"),
                        format!("import {{ {name} }} from {package:?};\n"),
                    ));
                }
            }
        }
        if found.is_empty() {
            return Ok((Vec::new(), false));
        }
        // One rewrite a package, each written per diagnostic: spent.
        let bytes = found.iter().fold(0_usize, |bytes, (label, replacement)| {
            bytes
                .saturating_add(label.len())
                .saturating_add(replacement.len())
        });
        self.work.spend(count(bytes));
        let at = match self.starts.get(&root) {
            Some(at) => *at,
            None => {
                let at = file_start(ast, root);
                self.work.spend(u64::try_from(at).unwrap_or(u64::MAX));
                self.starts.insert(root, at);
                at
            }
        };
        let span: Span = self.files.span(root, at, at)?;
        let helps = found
            .into_iter()
            .map(|(label, replacement)| Help::Rewrite {
                span,
                replacement,
                label,
            })
            .collect();
        Ok((helps, module))
    }

    /// The entries the names-in-scope query at `node` walks: the locals
    /// of each scope around it, a module's or an enum's exports (a
    /// module's each declaration too), a
    /// class's or an interface's members, and the globals; and a step a
    /// scope.
    fn scope_size(&mut self, node: Node) -> usize {
        let ast = self.ast;
        let mut size: usize = 0;
        let mut at = node;
        while !at.is_nil() {
            let table = match at.kind(ast) {
                SyntaxKind::SourceFile
                | SyntaxKind::ModuleDeclaration
                | SyntaxKind::EnumDeclaration => {
                    let symbol = self.checker.get_symbol_of_declaration_exported(at);
                    (!symbol.is_nil()).then(|| self.checker.sym(symbol).exports)
                }
                SyntaxKind::ClassExpression
                | SyntaxKind::ClassDeclaration
                | SyntaxKind::InterfaceDeclaration => {
                    let symbol = self.checker.get_symbol_of_declaration_exported(at);
                    (!symbol.is_nil()).then(|| self.checker.get_members_of_symbol(symbol))
                }
                _ => None,
            };
            // A module's exports are each read through their declarations
            // (`copyLocallyVisibleExportSymbols`): counted once a scope.
            if let Some(exports) = table
                && matches!(
                    at.kind(ast),
                    SyntaxKind::SourceFile | SyntaxKind::ModuleDeclaration
                )
            {
                let declarations = match self.export_declarations.get(&at) {
                    Some(&declarations) => declarations,
                    None => {
                        let declarations =
                            self.checker
                                .symbols
                                .iter(exports)
                                .fold(0_usize, |sum, (_, symbol)| {
                                    sum.saturating_add(self.checker.sym(symbol).declarations.len())
                                });
                        self.export_declarations.insert(at, declarations);
                        declarations
                    }
                };
                size = size.saturating_add(declarations);
            }
            let tables = [Some(at.locals(ast)), table];
            for table in tables.into_iter().flatten() {
                size = size.saturating_add(self.checker.symbols.len(table));
            }
            size = size.saturating_add(1);
            at = at.parent(ast);
        }
        size.saturating_add(self.checker.symbols.len(self.checker.globals))
    }

    /// Whether `symbol` is a `let`, a `const` or a class whose own
    /// declaration holds the reference `node` where it runs as the
    /// declaration does (no function between them): read there, it is
    /// not yet initialized (`const id = v4();` is no place for `id`). A
    /// class's binding is initialized before its members' initializers
    /// run: only its heritage and computed names read it too early.
    fn initialized_around(&mut self, symbol: SymbolId, node: Node) -> bool {
        let ast = self.ast;
        // An exported binding's local is its export's (`export const`).
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        let data = self.checker.sym(symbol);
        let class = data.flags.intersects(SymbolFlags::CLASS);
        if !class && !data.flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE) {
            return false;
        }
        let declaration = data.value_declaration;
        if declaration.is_nil() {
            return false;
        }
        // A `for (const x of …)` binding is not initialized in the loop's
        // iterable either, which its declaration does not hold.
        let list = declaration.parent(ast);
        let statement = list.parent(ast);
        let holder = if !statement.is_nil()
            && matches!(
                statement.kind(ast),
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
            )
            && statement.initializer(ast) == list
            && statement.expression(ast).pos(ast) <= node.pos(ast)
            && node.end(ast) <= statement.expression(ast).end(ast)
        {
            statement.expression(ast)
        } else {
            declaration
        };
        if holder.pos(ast) > node.pos(ast) || holder.end(ast) < node.end(ast) {
            return false;
        }
        let mut early = false;
        // (From the reference itself: the iterable may be it.)
        let mut at = node;
        // (The walk is as deep as the reference, which the check walked.)
        while !at.is_nil() {
            self.work.spend(1);
            if class
                && matches!(
                    at.kind(ast),
                    SyntaxKind::HeritageClause | SyntaxKind::ComputedPropertyName
                )
            {
                early = true;
            }
            if at == holder {
                return !class || early;
            }
            if crate::ast::is_function_like_or_class_static_block_declaration(ast, at) {
                return false;
            }
            at = at.parent(ast);
        }
        false
    }

    /// The exporters of each name, read once from the global scope's
    /// entries.
    fn exporters(&mut self) -> &Exporters {
        let scope = self.scope;
        self.exporters.get_or_insert_with(|| {
            let mut exporters = Exporters::default();
            let files = scope.files();
            for ((file, path, meaning), entry) in scope.entries().iter() {
                let [name] = path.as_slice() else {
                    continue;
                };
                let Some(rendered) = files.get(file) else {
                    continue;
                };
                if entry.local
                    || !scope.is_package_file(file)
                    || scope.test_module_owner(&rendered.name).is_some()
                    || !(entry.package.starts_with("submilli:") || entry.package.starts_with('@'))
                    || name == "finalizer"
                {
                    continue;
                }
                if let Some(last) = entry.package.rsplit(['/', ':']).next() {
                    exporters
                        .segments
                        .entry(last.to_string())
                        .or_default()
                        .insert(entry.package.to_string());
                }
                let exported = exporters
                    .names
                    .entry(name.clone())
                    .or_default()
                    .entry(entry.package.to_string())
                    .or_default();
                match (meaning, entry.symbol) {
                    (Meaning::Value, _) => exported.value = true,
                    (Meaning::Type, Symbol::Type(symbol)) => {
                        exported.ty = true;
                        // A class's and an enum's name is a value too.
                        if matches!(
                            symbol.kind,
                            TypeKind::Class { .. }
                                | TypeKind::NumberEnum { .. }
                                | TypeKind::StringEnum { .. }
                        ) {
                            exported.value = true;
                        }
                    }
                    (Meaning::Type, _) => exported.ty = true,
                    (Meaning::Namespace, _) => {}
                }
            }
            exporters
        })
    }
}

/// Whether a program may name `name`: not a name only the checker may
/// use (STC0027), nor `arguments` (O-59 rejects it), nor an ambient
/// module's quoted name.
fn usable(name: &str) -> bool {
    !CHECKER_ONLY.contains(&name)
        && name != "arguments"
        && !name.starts_with(RESERVED_PREFIX)
        && !name.starts_with('"')
}

/// The meaning the identifier `node` is read in, for the pin's `code`:
/// a namespace for TS2503, TS2833 and the left of a qualified name, a type in a
/// type reference or an interface's or an `implements` heritage, a value
/// elsewhere (a `typeof` query reads a value).
fn reading(ast: &crate::ast::Ast, node: Node, code: i32) -> Reading {
    if matches!(code, 2503 | 2833) {
        return Reading::Namespace;
    }
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::TypeReference => Reading::Type,
        // The left of a `typeof` query's name is a value (`typeof
        // config.port`), of any other qualified name a namespace.
        SyntaxKind::QualifiedName if parent.left(ast) == node => {
            let mut root = parent;
            while root.parent(ast).kind(ast) == SyntaxKind::QualifiedName {
                root = root.parent(ast);
            }
            if root.parent(ast).kind(ast) == SyntaxKind::TypeQuery {
                Reading::Value
            } else {
                Reading::Namespace
            }
        }
        SyntaxKind::ExpressionWithTypeArguments => {
            let heritage = parent.parent(ast);
            let implements = heritage.kind(ast) == SyntaxKind::HeritageClause
                && (heritage.token(ast) == SyntaxKind::ImplementsKeyword
                    || heritage.parent(ast).kind(ast) == SyntaxKind::InterfaceDeclaration);
            if implements {
                Reading::Type
            } else {
                Reading::Value
            }
        }
        _ => Reading::Value,
    }
}

/// Where an import goes in the file `root`: its start, or after its
/// `#!` line.
fn file_start(ast: &crate::ast::Ast, root: Node) -> i32 {
    let text = FileLike::Source(root).text(ast);
    if !text.starts_with("#!") {
        return 0;
    }
    // The pin's shebang ends at a line terminator: `\n`, `\r` (a
    // `\r\n` taken whole), U+2028 or U+2029.
    let Some(line_end) = text.find(['\n', '\r', '\u{2028}', '\u{2029}']) else {
        return i32::try_from(text.len()).unwrap_or(0);
    };
    let rest = text.get(line_end..).unwrap_or("");
    let terminator = if rest.starts_with("\r\n") {
        2
    } else {
        rest.chars().next().map_or(0, char::len_utf8)
    };
    i32::try_from(line_end.saturating_add(terminator)).unwrap_or(0)
}
