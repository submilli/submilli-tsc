//! The side table from the checker's symbols back to the declaration
//! entries they were rendered from (D-009, D-104): each rendered value,
//! type and namespace under its file and its path of names in that file
//! (`Temporal.Duration` in the global file, `File` in the ambient module of
//! `submilli:fs`). A symbol's declaration finds its entry by the same path,
//! read from the syntax tree, so the table holds no node of a program and
//! outlives none.
//!
//! The entry keeps what the checker cannot carry: the package, the mangled
//! name (the runtime's identity of the declaration), the dispatch kind,
//! parameter defaults, `intrinsic` properties, doc comments, spans; the
//! lowering reads them from here (INT-014).

use std::collections::BTreeMap;

use submilli_front_end::{NamespaceSymbol, TypeSymbol, ValueSymbol};

use crate::ast::Ast;
use crate::prelude::{Node, SyntaxKind};

/// A declaration entry a rendered declaration stands for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry<'d> {
    /// The package that declares it.
    pub(crate) package: &'d str,
    pub(crate) symbol: Symbol<'d>,
    /// Whether the declaration's name is one its module keeps to itself: a
    /// class or an enum exported under other names only (`export { C as D
    /// }`), whose entries by those names no declaration binds, or a value
    /// exported as a type alone (`export type { f }`).
    pub(crate) local: bool,
}

/// The entry's symbol in its declaration.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Symbol<'d> {
    Value(&'d ValueSymbol),
    Type(&'d TypeSymbol),
    Namespace(&'d NamespaceSymbol),
}

/// Which of a name's meanings a declaration declares: a value and a type
/// of one name (`Map` and its constructor binding `Map`) are two entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Meaning {
    /// A variable or a function.
    Value,
    /// An interface, a class, an alias or an enum.
    Type,
    /// A namespace.
    Namespace,
}

impl Symbol<'_> {
    /// The meaning the entry's declaration has.
    pub(crate) fn meaning(&self) -> Meaning {
        match self {
            Self::Value(_) => Meaning::Value,
            Self::Type(_) => Meaning::Type,
            Self::Namespace(_) => Meaning::Namespace,
        }
    }
}

/// Where an entry is rendered: its file, its path of names, its meaning.
pub(crate) type Key = (usize, Vec<String>, Meaning);

/// The entries of one compile's rendered files, by file and meaning, then
/// by path, so that a lookup by a borrowed path allocates nothing.
#[derive(Debug, Default)]
pub(crate) struct Entries<'d> {
    by_key: BTreeMap<(usize, Meaning), BTreeMap<Vec<String>, Entry<'d>>>,
}

impl<'d> Entries<'d> {
    pub(super) fn insert(
        &mut self,
        file: usize,
        path: Vec<String>,
        package: &'d str,
        symbol: Symbol<'d>,
    ) {
        self.by_key
            .entry((file, symbol.meaning()))
            .or_default()
            .insert(
                path,
                Entry {
                    package,
                    symbol,
                    local: false,
                },
            );
    }

    /// [`Self::insert`] of a declaration whose name its module does not
    /// export ([`Entry::local`]).
    pub(super) fn insert_local(
        &mut self,
        file: usize,
        path: Vec<String>,
        package: &'d str,
        symbol: Symbol<'d>,
    ) {
        self.by_key
            .entry((file, symbol.meaning()))
            .or_default()
            .insert(
                path,
                Entry {
                    package,
                    symbol,
                    local: true,
                },
            );
    }

    /// The entry rendered at `path` of `file` with `meaning`.
    pub(crate) fn at(&self, file: usize, path: &[String], meaning: Meaning) -> Option<&Entry<'d>> {
        self.by_key.get(&(file, meaning))?.get(path)
    }

    /// Every entry, by its key.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Key, &Entry<'d>)> {
        self.by_key.iter().flat_map(|((file, meaning), by_path)| {
            by_path
                .iter()
                .map(move |(path, entry)| ((*file, path.clone(), *meaning), entry))
        })
    }

    /// Every entry, in the order of the files, meanings and paths.
    pub(crate) fn values(&self) -> impl Iterator<Item = &Entry<'d>> {
        self.by_key.values().flat_map(BTreeMap::values)
    }

    /// The number of entries.
    pub(crate) fn len(&self) -> usize {
        self.by_key
            .values()
            .fold(0, |count, by_path| count.saturating_add(by_path.len()))
    }

    /// Whether no entry was rendered.
    pub(crate) fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

/// The path of names of `declaration` in its file and its meaning: the
/// names of the namespaces around it and its own; the name of an ambient
/// module (`declare module "submilli:fs"`) is its file's, not part of the
/// path. `None` for a node that declares no named entry.
pub(crate) fn path_of(ast: &Ast, declaration: Node) -> Option<(Vec<String>, Meaning)> {
    let (name, meaning) = declared_name(ast, declaration)?;
    let mut path = vec![name];
    let mut node = declaration.parent(ast);
    while node.is_some() {
        match node.kind(ast) {
            SyntaxKind::ModuleDeclaration => {
                let name = node.name(ast);
                if name.kind(ast) == SyntaxKind::Identifier {
                    path.push(name.text(ast).to_string());
                }
            }
            SyntaxKind::SourceFile => break,
            _ => {}
        }
        node = node.parent(ast);
    }
    path.reverse();
    Some((path, meaning))
}

/// The name a rendered declaration binds and its meaning: of a variable, a
/// function, an interface, a class, an alias, an enum or a namespace.
fn declared_name(ast: &Ast, declaration: Node) -> Option<(String, Meaning)> {
    let meaning = match declaration.kind(ast) {
        SyntaxKind::VariableDeclaration | SyntaxKind::FunctionDeclaration => Meaning::Value,
        SyntaxKind::InterfaceDeclaration
        | SyntaxKind::ClassDeclaration
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::EnumDeclaration => Meaning::Type,
        SyntaxKind::ModuleDeclaration => Meaning::Namespace,
        _ => return None,
    };
    let name = declaration.name(ast);
    (name.kind(ast) == SyntaxKind::Identifier).then(|| (name.text(ast).to_string(), meaning))
}
