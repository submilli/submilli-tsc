//! Documentation comments (INT-118, D-664): the `doc` the contract carries
//! on a script's declarations and members, read as upstream's front end
//! reads it, and parsed by the contract's own `parse_doc_comment` (its
//! summary, its tags, their spans).
//!
//! - **Which comment.** Upstream's lexer keeps the last documentation
//!   comment (`/** … */`, not `/**/`) among the comments before a token,
//!   and its parser takes it at the token where a declaration or a member
//!   begins (`take_leading_doc`): the trivia before the first token of
//!   the declaration, its modifiers included ([`Lowerer::doc_of`]). A
//!   declaration after `export` takes the comment before its next token,
//!   or else the one before `export` (`parse_export`). A `/**` inside
//!   another comment is none, and a comment anywhere else (before a
//!   modifier past the first, a parameter, an expression) is no
//!   declaration's.
//! - **Which node.** Each lowering site gives the doc to the tree's node
//!   of the declaration: a function, a global, a local, a type and its
//!   members. Of a `let` or `const` statement only the first name of its
//!   first declarator has it ([`Lowerer::binding_doc`]), as upstream's
//!   parser gives it to the first declarator and, of a pattern, to the
//!   first name the pattern binds. A node of the tree that declares no
//!   name of the source (a temporary, a copy) has none.
//!
//! What it does not own: which declarations reach the tree, and the
//! package declaration's docs (INT-007).

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::doc_comment::{DocComment, RawDoc, parse_doc_comment};

use super::script::{Lowerer, Step};
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{Node, SyntaxKind};
use crate::scanner_util::is_white_space_like;
use crate::sources::text_of;

impl Lowerer<'_, '_> {
    /// The documentation comment of the declaration or member
    /// `declaration` (see the module documentation): the last one before
    /// its first token, or, of one whose first token is `export`, the
    /// last one between `export` and its next token if there is one.
    pub(super) fn doc_of(&self, declaration: Node) -> Step<Option<DocComment>> {
        let ast = self.ast;
        let root = self.root_of(declaration);
        let text = FileLike::Source(root).text(ast);
        let text: &str = &text;
        let start = self.token_start(declaration);
        // A first modifier is the declaration's first token (a decorator
        // is one of the list too).
        let after_export = declaration
            .modifiers(ast)
            .nodes(ast)
            .iter()
            .next()
            .filter(|modifier| modifier.kind(ast) == SyntaxKind::ExportKeyword)
            .map(|modifier| offset(modifier.end(ast)))
            .transpose()?;
        let found = match after_export {
            Some(end) => {
                let trivia = text.get(end..).ok_or_else(outside)?;
                last_doc_comment(trivia).map(|range| shifted(range, end))
            }
            None => None,
        };
        let found = match found {
            Some(found) => Some(found),
            None => {
                let pos = offset(declaration.pos(ast))?;
                let trivia = text.get(pos..offset(start)?).ok_or_else(outside)?;
                // The pin's scanner skips a hashbang at the start as trivia.
                let skipped = if pos == 0 {
                    trivia.len().saturating_sub(skip_hashbang(trivia).len())
                } else {
                    0
                };
                let trivia = trivia.get(skipped..).ok_or_else(outside)?;
                last_doc_comment(trivia).map(|range| shifted(range, pos.saturating_add(skipped)))
            }
        };
        let Some((from, to)) = found else {
            return Ok(None);
        };
        let raw = RawDoc {
            text: text_of(text.get(from..to).ok_or_else(outside)?),
            span: self.files().span(root, position(from)?, position(to)?)?,
        };
        parse_doc_comment(&raw)
            .map(Some)
            .map_err(|error| error.into_compiler_failure(CompilerStage::Infer).into())
    }

    /// The doc of a declaration merged of `declarations` (an interface's
    /// or an enum's parts, in source order): the first one's that has
    /// one. (Upstream merges none; TypeScript shows every part's.)
    pub(super) fn merged_doc(
        &self,
        declarations: impl IntoIterator<Item = Node>,
    ) -> Step<Option<DocComment>> {
        for declaration in declarations {
            if let Some(doc) = self.doc_of(declaration)? {
                return Ok(Some(doc));
            }
        }
        Ok(None)
    }

    /// The doc of the binding `declaration` (a declarator of a name, or a
    /// pattern's element of one): its `let` or `const` statement's, or its
    /// `for` head's, when it is the first name the first declarator
    /// binds; none for any other, and for a binding of a `for…of` or
    /// `for…in` head, a parameter or a `catch` clause, which have no doc.
    pub(super) fn binding_doc(&mut self, declaration: Node) -> Step<Option<DocComment>> {
        let ast = self.ast;
        // The declarator, past the patterns the binding nests in (no
        // deeper than the tree's height, which the pattern's own lowering
        // bounds).
        let mut declarator = declaration;
        while declarator.kind(ast) == SyntaxKind::BindingElement {
            declarator = declarator.parent(ast).parent(ast);
        }
        if declarator.kind(ast) != SyntaxKind::VariableDeclaration {
            return Ok(None);
        }
        let list = declarator.parent(ast);
        let statement = list.parent(ast);
        // A statement's doc is before its first token; a `for` head's,
        // before the head's `let` or `const` (upstream's `parse_for` reads
        // it with `parse_let_or_const`; a `for…of` or `for…in` head has
        // none).
        let documented = match statement.kind(ast) {
            SyntaxKind::VariableStatement => statement,
            SyntaxKind::ForStatement if statement.initializer(ast) == list => list,
            _ => return Ok(None),
        };
        if list.declarations(ast).nodes(ast).iter().next() != Some(declarator) {
            return Ok(None);
        }
        let first = match self.first_bindings.get(&declarator) {
            Some(first) => *first,
            None => {
                let first = super::patterns::first_named(ast, declarator);
                self.first_bindings.insert(declarator, first);
                first
            }
        };
        if first != Some(declaration) {
            return Ok(None);
        }
        self.doc_of(documented)
    }
}

/// The byte range, within `trivia` (whitespace and comments, then
/// anything), of the last documentation comment before the first
/// character that is no trivia: `/**` not followed by `/`, to its `*/`.
fn last_doc_comment(trivia: &str) -> Option<(usize, usize)> {
    let mut last = None;
    let mut at = 0;
    loop {
        let rest = trivia.get(at..)?;
        // The pin's whitespace, which holds the byte-order mark.
        let skipped = rest.trim_start_matches(is_white_space_like);
        at = trivia.len().saturating_sub(skipped.len());
        if let Some(after) = skipped.strip_prefix("//") {
            let line = after
                .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                .unwrap_or(after.len());
            at = at.saturating_add(2).saturating_add(line);
        } else if let Some(after) = skipped.strip_prefix("/*") {
            // Unterminated, it would be the file's last trivia, before no
            // token.
            let close = after.find("*/")?;
            let end = at.saturating_add(2).saturating_add(close).saturating_add(2);
            if after.starts_with('*') && !after.starts_with("*/") {
                last = Some((at, end));
            }
            at = end;
        } else {
            return last;
        }
    }
}

/// The range `(from, to)` of a text that starts at `start` of the
/// program's text, as a range of the program's text.
fn shifted((from, to): (usize, usize), start: usize) -> (usize, usize) {
    (start.saturating_add(from), start.saturating_add(to))
}

/// `trivia`, the start of a file, past a hashbang line (`#!…`) when it has
/// one (the pin reads one only at the very start).
fn skip_hashbang(trivia: &str) -> &str {
    match trivia.strip_prefix("#!") {
        Some(line) => line
            .find(['\n', '\r', '\u{2028}', '\u{2029}'])
            .map_or("", |end| line.get(end..).unwrap_or("")),
        None => trivia,
    }
}

/// The program's offset `pos` as an index of its text.
fn offset(pos: i32) -> Result<usize, CompilerFailure> {
    usize::try_from(pos).map_err(|_| outside())
}

/// The index `at` of the program's text as an offset.
fn position(at: usize) -> Result<i32, CompilerFailure> {
    i32::try_from(at).map_err(|_| outside())
}

fn outside() -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: "lowering: a declaration's leading trivia is outside its file's text".to_string(),
    }
}
