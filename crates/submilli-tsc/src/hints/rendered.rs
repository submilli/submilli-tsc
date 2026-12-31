//! The names the global scope's renderer makes, where a message of the
//! pin's names one (DIA-006; I-028, I-056, I-649): the pin's text stays as
//! it is (D-013, CD-002), and a `Note` names the declaration the reader
//! wrote or imported.
//!
//! - a hidden declaration (`__submilli_hidden_2_Hidden`: a class of a
//!   type-only package, a type a package exports as a type alone, a key
//!   that is no identifier) is the package's declaration of its own name,
//!   and of an enum another package re-exports, that one's export too
//!   (INT-152);
//! - a placeholder (`__submilli_unresolved_0`) stands for a type no package
//!   of the compilation declares, or an alias that is circular;
//! - a module's program path (`/__submilli_modules/2`, a name the program
//!   cannot read as written, D-135) is the package's module of its
//!   `ModulePath`;
//! - a rendered library file (`submilli:///declarations/test.000.geo`, a
//!   package test's module of its owner, D-150; `package.003.x`, a package
//!   rendered as a module file, D-138) is that module or package.
//!
//! A name of the reserved form the renderer did not make (a caller's own
//! `__submilli_x`, a specifier naming a library path no package has) gets
//! no note: only what the scope records is explained.
//!
//! TS1362 of a name a package exports as a type alone says which package
//! (I-649): the package declaration carries no form of a type-only export
//! (CD-039), so the name imported with `import type` and re-exported is
//! TS1362 here where TypeScript reports TS1361 (D-844).

use std::collections::BTreeSet;

use super::Hinter;
use super::rank::count;
use crate::diagnostic::Help;
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::{HIDDEN_PREFIX, LIBRARY_DIRECTORY, PLACEHOLDER_PREFIX, RESERVED_PREFIX};
use crate::modules::{ENCODED_DIRECTORY, Modules};
use crate::prelude::{Node, SymbolFlags, SyntaxKind};
use crate::sources::text_of;

/// The most names one diagnostic's notes explain.
const NAMES: usize = 8;

impl Hinter<'_, '_, '_, '_> {
    /// The notes of the names the renderer makes that `texts` (a message
    /// and its chain) name, each once, in the order they first appear.
    pub(super) fn rendered_names<'t>(&mut self, texts: impl Iterator<Item = &'t str>) -> Vec<Help> {
        let mut seen = BTreeSet::new();
        let mut helps = Vec::new();
        for text in texts {
            self.work.spend(count(text.len()));
            for token in tokens(text) {
                if helps.len() >= NAMES {
                    return helps;
                }
                self.work.spend(count(token.len()));
                if seen.insert(token.to_string())
                    && !self.caller_writes(token)
                    && let Some(note) = self.explain(token)
                {
                    self.work.spend(count(note.len()));
                    helps.push(Help::Note { text: note });
                }
            }
        }
        helps
    }

    /// Whether a caller's file writes `token` itself (`interface
    /// __submilli_hidden_0_A {}`): the message may name the caller's, not
    /// the renderer's. The caller's files are read once.
    fn caller_writes(&mut self, token: &str) -> bool {
        if self.caller_tokens.is_none() {
            let ast = self.ast;
            let mut written = BTreeSet::new();
            for root in self.files.roots() {
                let text = FileLike::Source(root).text(ast);
                self.work.spend(count(text.len()));
                for found in tokens(&text) {
                    self.work.spend(count(found.len()));
                    written.insert(found.to_string());
                }
            }
            self.caller_tokens = Some(written);
        }
        self.caller_tokens
            .as_ref()
            .is_some_and(|written| written.contains(token))
    }

    /// What the renderer's name `token` stands for.
    fn explain(&mut self, token: &str) -> Option<String> {
        let scope = self.scope;
        if let Some(number) = token
            .strip_prefix(ENCODED_DIRECTORY)
            .and_then(|rest| rest.strip_prefix('/'))
        {
            let Modules::Package(table) = self.resolution.modules() else {
                return None;
            };
            let module = table.module(&format!("{ENCODED_DIRECTORY}/{number}.ts"))?;
            return Some(format!(
                "`{token}` is the compiler's path of this package's module `{}`",
                module.as_str()
            ));
        }
        if let Some(file) = token.strip_prefix(LIBRARY_DIRECTORY) {
            let file = file.trim_start_matches('/');
            let path = format!("{LIBRARY_DIRECTORY}/{file}.d.ts");
            self.work.spend(count(scope.test_module_files().len()));
            self.work.spend(count(scope.package_files().len()));
            if let Some((module, _)) = scope
                .test_module_files()
                .iter()
                .find(|(_, program)| **program == path)
            {
                let owner = scope.test_owner().unwrap_or("the package under test");
                return Some(format!(
                    "`{token}` is the compiler's file of the module `src/{}` of `{owner}`, the package under test",
                    module.as_str()
                ));
            }
            return scope
                .package_files()
                .iter()
                .find(|(_, program)| **program == path)
                .map(|(package, _)| {
                    format!("`{token}` is the compiler's file of the package `{package}`")
                });
        }
        if token.starts_with(HIDDEN_PREFIX)
            && let Some(hidden) = scope.hidden(token)
        {
            let how = if hidden.type_only {
                ", which exports it as a type only"
            } else {
                ""
            };
            let mut note = format!(
                "`{token}` is the compiler's name for `{}`, declared by the package `{}`{how}",
                hidden.name, hidden.package
            );
            if let Some((package, key)) = &hidden.re_exported {
                note.push_str("; the package `");
                note.push_str(package);
                note.push_str("` exports it as `");
                note.push_str(key);
                note.push('`');
            }
            return Some(note);
        }
        if token.starts_with(PLACEHOLDER_PREFIX) {
            if let Some(mangled) = scope.unsupplied(token) {
                return Some(format!(
                    "`{token}` stands for {}, a type no package of this compilation declares",
                    shown_mangled(mangled)
                ));
            }
            if let Some(mangled) = scope.circular(token) {
                return Some(format!(
                    "`{token}` stands for the alias {}, whose definition is circular (TypeScript reads it as `any`)",
                    shown_mangled(mangled)
                ));
            }
        }
        None
    }

    /// The note of TS1362 at `node`, a name whose value a package exports
    /// as a type alone (I-649): which package, and the repair.
    pub(super) fn type_only_export(&mut self, node: Node) -> Option<Help> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        self.checker.begin_query();
        let symbol = self.checker.get_resolved_symbol(node);
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::ALIAS)
        {
            return None;
        }
        let declaration = self
            .checker
            .get_type_only_alias_declaration_exported(symbol);
        if declaration.is_nil() {
            return None;
        }
        let package = self.declaring_package(declaration)?;
        let name = text_of(node.text(ast));
        // A function or a variable is no type itself: its type is `typeof`
        // it.
        let target = self.checker.resolve_alias(symbol);
        let is_type = [symbol, target].into_iter().any(|symbol| {
            !symbol.is_nil() && self.checker.sym(symbol).flags.intersects(SymbolFlags::TYPE)
        });
        let operator = if is_type { "" } else { "typeof " };
        Some(Help::Note {
            text: format!(
                "`{package}` exports `{name}` as a type only, so its value is not available: use `{operator}{name}` in types, or import the value from a package that exports it"
            ),
        })
    }

    /// The package whose rendered declaration holds `node`: the ambient
    /// module around it, or the package file it is in; none for a
    /// caller's file.
    fn declaring_package(&mut self, node: Node) -> Option<String> {
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, node);
        if root.is_nil() || self.files.is_source(root) {
            return None;
        }
        let mut at = node.parent(ast);
        while !at.is_nil() {
            self.work.spend(1);
            if at.kind(ast) == SyntaxKind::ModuleDeclaration {
                let name = at.name(ast);
                if name.kind(ast) == SyntaxKind::StringLiteral {
                    return Some(text_of(name.text(ast)));
                }
            }
            at = at.parent(ast);
        }
        let file_name = crate::frontend::diagnosticwriter::FileLike::Source(root)
            .file_name(ast)
            .to_string();
        self.work.spend(count(self.scope.package_files().len()));
        self.scope
            .package_files()
            .iter()
            .find(|(_, program)| **program == file_name)
            .map(|(package, _)| package.clone())
    }
}

/// A mangled name as a help shows it: `` `Point` of `@acme/geo` `` for
/// `@acme/geo#Point`, each as the source writes it (`mangle` escapes a
/// segment).
fn shown_mangled(mangled: &str) -> String {
    use submilli_front_end::mangle;
    // A module's type is `mod:<package>#<module>#<name>`.
    let unprefixed = mangled.strip_prefix("mod:").unwrap_or(mangled);
    match (
        unprefixed.split_once(mangle::SEP),
        unprefixed.rsplit_once(mangle::SEP),
    ) {
        (Some((package, _)), Some((_, name))) => format!(
            "`{}` of `{}`",
            mangle::unescape_segment(name),
            mangle::unescape_segment(package)
        ),
        _ => format!("`{mangled}`"),
    }
}

/// The names the renderer makes in `text`, as they appear: an identifier
/// that starts with [`RESERVED_PREFIX`], a module path of
/// [`ENCODED_DIRECTORY`] with its number, a library file's path (to the
/// quote that ends it).
fn tokens(text: &str) -> Vec<&str> {
    // The next place of `pattern` at or after `from`. Each pattern's next
    // place is searched again only once the walk has passed it, so each
    // search starts past the last one's find: one pass per pattern.
    let next = |pattern: &str, from: usize| {
        text.get(from..)
            .and_then(|rest| rest.find(pattern))
            .map(|at| from.saturating_add(at))
    };
    // [`ENCODED_DIRECTORY`] below the root's `/`, as a message holds it
    // after the `/`.
    let modules_segment = ENCODED_DIRECTORY.trim_start_matches('/');
    let mut found = Vec::new();
    let mut offset = 0_usize;
    let mut reserved = next(RESERVED_PREFIX, 0);
    let mut library = next(LIBRARY_DIRECTORY, 0);
    loop {
        if reserved.is_some_and(|at| at < offset) {
            reserved = next(RESERVED_PREFIX, offset);
        }
        if library.is_some_and(|at| at < offset) {
            library = next(LIBRARY_DIRECTORY, offset);
        }
        let (start, is_library) = match (reserved, library) {
            (Some(r), Some(l)) if l < r => (l, true),
            (Some(r), _) => (r, false),
            (None, Some(l)) => (l, true),
            (None, None) => return found,
        };
        let Some(tail) = text.get(start..) else {
            return found;
        };
        let length = if is_library {
            tail.find(['"', '\'', ' ', '`', ')']).unwrap_or(tail.len())
        } else if start > 0
            && text.get(start.saturating_sub(1)..start) == Some("/")
            && tail
                .strip_prefix(modules_segment)
                .is_some_and(|rest| rest.starts_with('/'))
        {
            // `/__submilli_modules/<n>`, with its `/`.
            let segment = modules_segment.len().saturating_add(1);
            let digits = tail.get(segment..).map_or(0, |after| {
                after.bytes().take_while(u8::is_ascii_digit).count()
            });
            let end = start.saturating_add(segment).saturating_add(digits);
            if let Some(token) = text.get(start.saturating_sub(1)..end) {
                found.push(token);
            }
            offset = end;
            continue;
        } else {
            tail.bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'$')
                .count()
        };
        if let Some(token) = tail.get(..length) {
            found.push(token);
        }
        offset = start.saturating_add(length.max(1));
    }
}

#[cfg(test)]
mod tests {
    use super::tokens;

    #[test]
    fn the_renderers_names_are_found_in_a_message() {
        assert_eq!(
            tokens("Type '__submilli_hidden_2_Hidden' is not assignable to type 'number'."),
            ["__submilli_hidden_2_Hidden"]
        );
        assert_eq!(
            tokens("Type 'typeof import(\"/__submilli_modules/2\")' is not assignable."),
            ["/__submilli_modules/2"]
        );
        assert_eq!(
            tokens(
                "Type 'typeof import(\"submilli:///declarations/test.000.geo\")' is not assignable to '__submilli_unresolved_0'."
            ),
            [
                "submilli:///declarations/test.000.geo",
                "__submilli_unresolved_0"
            ]
        );
        assert!(tokens("Type 'string' is not assignable to type 'number'.").is_empty());
        // A `/` before a reserved name that is no module path: the name;
        // a module path of no number: the directory alone.
        assert_eq!(tokens("Type '\"/__submilli_q\"'"), ["__submilli_q"]);
        assert_eq!(
            tokens("Type '\"/__submilli_modules/x\"'"),
            ["/__submilli_modules/"]
        );
        // Interleaved, each found once in order.
        assert_eq!(
            tokens(
                "a __submilli_x b 'submilli:///declarations/p.1' c __submilli_y /__submilli_modules/7)"
            ),
            [
                "__submilli_x",
                "submilli:///declarations/p.1",
                "__submilli_y",
                "/__submilli_modules/7"
            ]
        );
    }

    #[test]
    fn a_long_message_is_scanned_once_per_pattern() {
        // 200,000 reserved names before one library path: each search
        // starts past the last find (a search of the library path from
        // each name would read the text 200,000 times).
        let mut text = "__submilli_a ".repeat(200_000);
        text.push_str("submilli:///declarations/p.1'");
        let started = std::time::Instant::now();
        let found = tokens(&text);
        assert_eq!(found.len(), 200_001);
        assert_eq!(found.last(), Some(&"submilli:///declarations/p.1"));
        assert!(started.elapsed().as_secs() < 2, "{:?}", started.elapsed());
    }
}
