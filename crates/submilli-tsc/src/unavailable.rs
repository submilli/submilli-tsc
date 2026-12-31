//! The names user code cannot use (row `absent-globals`, D-106): the
//! global scope holds a few declarations only for the pin's checker
//! (`global_scope::CHECKER_ONLY`: `Function`, `Symbol`, ...), names the
//! renderer makes for itself (`global_scope::RESERVED_PREFIX`: placeholders,
//! hidden types, module namespaces, encoded names, in any library file),
//! and the checker makes `globalThis` itself. The runtime has none of them. A reference in the caller's
//! sources that resolves to one is an error (STC0027) at the reference,
//! after the check, which only adds it: a name the caller declares itself
//! resolves to the caller's declaration and is not reported, while a
//! global augmentation of a checker-only name is still the checker's.
//!
//! The prelude's `Date` holds `Date.UTC` alone (D-1003): every other
//! reference to it, and every one to its type `DateConstructor`, is
//! STC0027 too, with the note that names `Temporal`. The name as a type or
//! a namespace, which the global scope has none of, is one (the pin's
//! TS2749 and TS2503 follow from it).
//!
//! `find` gives the references; `check` makes them structured diagnostics
//! (`diagnostic`) for the API and the command line (`command_line`, D-129).
//! A pin's error in the use of such a reference (`Symbol("x")`'s TS2349,
//! `Symbol.for`'s TS2339) follows from it: [`relate`] shows the STC0027
//! first and names it in a note of each such error (I-038, D-821).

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

use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::diagnostic::{Diagnostic, Stc};

use crate::ast::{
    Ast, get_source_file_of_node, is_declaration_name, is_js_doc_node, node_is_missing,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::global_scope::{
    CHECKER_ONLY, DATE, DATE_CONSTRUCTOR, GLOBALS_FILE, GlobalScope, INTERNAL_FILE,
    LIBRARY_DIRECTORY, RESERVED_PREFIX,
};
use crate::name_place::{Reading, reading_of, reads_utc};
use crate::prelude::{Node, NodeFlags, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::{self, CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};

/// The use of a reference ([`Reference::use_end`]): its span, and its
/// holes, whose own errors are not of the use (at most two: the object of
/// the access a member name is of, and the argument of an element access
/// the name's expression is the object of).
#[derive(Clone, Debug)]
pub(crate) struct Use {
    pub(crate) span: Span,
    pub(crate) holes: Vec<Span>,
}

/// The STC0027 errors of the caller's sources, in the caller's order and
/// by position in each, each with the reference's use.
///
/// # Errors
///
/// An internal failure when a reference's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
) -> Result<Vec<(Diagnostic, Use)>, CompilerFailure> {
    find(program, pool, files.roots(), scope)
        .into_iter()
        .map(|reference| {
            let holes = reference
                .holes
                .iter()
                .map(|&(start, end)| files.span(reference.root, start, end))
                .collect::<Result<Vec<Span>, CompilerFailure>>()?;
            Ok((
                reference.diagnostic(files)?,
                Use {
                    span: files.span(reference.root, reference.use_start, reference.use_end)?,
                    holes,
                },
            ))
        })
        .collect()
}

/// Adds the STC0027 errors `found` (each with the span of its reference's
/// use) to `reported`, the pin's diagnostics (I-038, D-821): each of the
/// pin's errors that lies in a use (starts in it and ends by its end)
/// follows from the innermost such use's reference, and gains a note that
/// says so (an error that lies in a use's hole follows from none); an STC0027 is placed before
/// the first error that follows from it, and one that none follows from
/// after them all, in `found`'s order. The pin's diagnostics keep their
/// order and text. A use is a node's span, so two uses nest or are apart,
/// and one sweep of each file finds every error's innermost use: the work
/// is the sort of the errors and the uses, whatever their number.
pub(crate) fn relate(reported: &mut Vec<Diagnostic>, found: Vec<(Diagnostic, Use)>) {
    // The uses, by file and start, the outer first where two start
    // together; an empty use holds its start. A hole is a use of no cause,
    // inside its own; a use of the same span as a hole (a name that is the
    // argument) sorts above it (`None` first), so it is the innermost.
    let mut uses: Vec<(Option<usize>, Span)> = found
        .iter()
        .enumerate()
        .flat_map(|(cause, (_, used))| {
            let end = used.span.end.max(used.span.start.saturating_add(1));
            std::iter::once((Some(cause), Span { end, ..used.span }))
                .chain(used.holes.iter().map(|hole| (None, *hole)))
        })
        .collect();
    uses.sort_by_key(|(cause, used)| (used.file, used.start, std::cmp::Reverse(used.end), *cause));
    // The pin's errors, by file and start.
    let mut errors: Vec<(usize, Span)> = reported
        .iter()
        .enumerate()
        .filter(|(_, effect)| effect.is_error() && effect.code.ts().is_some())
        .map(|(index, effect)| (index, effect.span))
        .collect();
    errors.sort_by_key(|(index, span)| (span.file, span.start, *index));
    // The cause each error follows from.
    let mut cause_of: Vec<Option<usize>> = vec![None; reported.len()];
    let mut open: Vec<(Option<usize>, Span)> = Vec::new();
    let mut next_use = uses.iter().peekable();
    for (index, span) in errors {
        while let Some((cause, used)) =
            next_use.next_if(|(_, used)| (used.file, used.start) <= (span.file, span.start))
        {
            close_before(&mut open, used);
            open.push((*cause, *used));
        }
        close_before(&mut open, &span);
        // The open uses nest, so their ends fall from the bottom up: those
        // that hold the error's end are a prefix, its last the innermost.
        let holding = open.partition_point(|(_, used)| used.end >= span.end);
        let innermost = holding.checked_sub(1).and_then(|top| open.get(top));
        if let (Some(slot), Some((cause, _))) = (cause_of.get_mut(index), innermost) {
            *slot = *cause;
        }
    }
    // The first error of each cause; the notes.
    let mut first: Vec<Option<usize>> = vec![None; found.len()];
    for (index, cause) in cause_of.iter().enumerate() {
        let Some(cause) = *cause else { continue };
        if let Some(slot) = first.get_mut(cause) {
            slot.get_or_insert(index);
        }
        if let (Some(effect), Some((stc, _))) = (reported.get_mut(index), found.get(cause)) {
            // (What notes alone say to do of the error itself is no repair of
            // the name that is missing.)
            if crate::hints::are_notes(&effect.help) {
                effect.help.clear();
            }
            effect.help.push(crate::diagnostic::Help::Note {
                text: format!(
                    "this error follows from {}, reported before it (STC0027)",
                    stc.message
                ),
            });
        }
    }
    // Each cause before its first error, in one pass.
    let mut before: Vec<Vec<Diagnostic>> = Vec::new();
    before.resize_with(reported.len(), Vec::new);
    let mut alone = Vec::new();
    for ((stc, _), first) in found.into_iter().zip(first) {
        match first.and_then(|index| before.get_mut(index)) {
            Some(list) => list.push(stc),
            None => alone.push(stc),
        }
    }
    let pin = std::mem::take(reported);
    for (causes, effect) in before.into_iter().zip(pin) {
        reported.extend(causes);
        reported.push(effect);
    }
    reported.extend(alone);
}

/// Closes the uses of `open` that end before `at` starts (or are of
/// another file): uses nest, so each open use holds the one above it, and
/// those that end are on top.
fn close_before(open: &mut Vec<(Option<usize>, Span)>, at: &Span) {
    while open
        .last()
        .is_some_and(|(_, outer)| outer.file != at.file || outer.end <= at.start)
    {
        open.pop();
    }
}

/// A reference that resolves to a name only the checker may use.
pub(crate) struct Reference {
    /// The file of the reference.
    pub(crate) root: Node,
    /// The program's range of the name, from its token's start.
    pub(crate) start: i32,
    pub(crate) end: i32,
    /// The name, decoded from the port form (`sources::text_of`).
    pub(crate) name: String,
    /// The end of the reference's use: of its expression (the name, or the
    /// access it is the member name of), or of the property or element
    /// access that expression is the object of. The pin's errors that lie in its use
    /// follow from it.
    pub(crate) use_end: i32,
    /// The start of the use: of the node it is, from its token, so two
    /// uses are two nodes' spans, which nest or are apart.
    pub(crate) use_start: i32,
    /// The program's ranges of the use's holes ([`Use`]): the object of
    /// the access a member name is of (`(a, globalThis).Symbol`), and the
    /// argument of the element access that is the use
    /// (`globalThis[k]`).
    pub(crate) holes: Vec<(i32, i32)>,
    /// Whether the use is `[Symbol.iterator]`, a member's name, which a method's
    /// own name replaces ([`USE_ITERATOR`]).
    pub(crate) is_iterator: bool,
}

impl Reference {
    /// The STC0027 message.
    pub(crate) fn message(&self) -> String {
        let except = if self.name == DATE {
            ", except `Date.UTC`"
        } else {
            ""
        };
        format!("`{}` is not available in Submilli{except}", self.name)
    }

    /// The STC0027 error of the reference, in the caller's file.
    pub(crate) fn diagnostic(&self, files: &Files<'_>) -> Result<Diagnostic, CompilerFailure> {
        Ok(Diagnostic::stc(
            Stc::CheckerOnlyName,
            files.span(self.root, self.start, self.end)?,
            self.message(),
        )
        .with_note(if is_date(&self.name) {
            USE_TEMPORAL
        } else if self.is_iterator {
            USE_ITERATOR
        } else {
            HELP
        }))
    }
}

/// The STC0027 help.
pub(crate) const HELP: &str =
    "the runtime has no such global; the type checker declares it for its own use only";

/// The help of `Symbol.iterator`: the method that `for…of` calls in its place
/// (row `named-iterator-protocol`).
pub(crate) const USE_ITERATOR: &str = "Submilli has no symbols: `for…of` calls the method `iterator()` of a value, so declare `iterator(): Iterator<T> { … }` in the place of `[Symbol.iterator]`";

/// The help of a use of `Date` that is not `Date.UTC`: the runtime's
/// replacement of it.
pub(crate) const USE_TEMPORAL: &str = "Submilli has no `Date` but `Date.UTC`: use `Temporal.Now.instant()` for wall-clock time, or `Temporal.ZonedDateTime` and `Temporal.Instant` for time values (immutable and timezone-aware)";

/// Whether `name` is `Date` or its value's type.
fn is_date(name: &str) -> bool {
    name == DATE || name == DATE_CONSTRUCTOR
}

/// The references of `roots` to names only the checker may use, in the
/// order of `roots` and by position in each.
pub(crate) fn find(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    roots: impl IntoIterator<Item = Node>,
    scope: &GlobalScope<'_>,
) -> Vec<Reference> {
    let ast = program.ast();
    let internal =
        program::get_source_file(program, &format!("{LIBRARY_DIRECTORY}/{INTERNAL_FILE}"));
    let library: BTreeSet<Node> = scope
        .files()
        .iter()
        .map(|file| {
            program::get_source_file(program, &format!("{LIBRARY_DIRECTORY}/{}", file.name))
        })
        .collect();
    let checker = pool.checker();
    let mut found = Vec::new();
    // The prelude's `Date` and `DateConstructor`, not ones only a caller's
    // `declare global` declares.
    let globals = program::get_source_file(program, &format!("{LIBRARY_DIRECTORY}/{GLOBALS_FILE}"));
    let [date, date_constructor] = [
        (DATE, SymbolFlags::VALUE),
        (DATE_CONSTRUCTOR, SymbolFlags::TYPE),
    ]
    .map(|(name, meaning)| {
        let symbol = checker.get_global_symbol(name, meaning, None);
        if symbol.is_nil() {
            return None;
        }
        let symbol = checker.get_merged_symbol(symbol);
        checker
            .sym(symbol)
            .declarations
            .iter()
            .any(|declaration| get_source_file_of_node(ast, *declaration) == globals)
            .then_some(symbol)
    });
    // Per symbol, whether the internal file declares it and whether a
    // library file does: a symbol merged from many declarations is read
    // once.
    let mut verdicts: BTreeMap<SymbolId, (bool, bool)> = BTreeMap::new();
    for root in roots {
        let first = found.len();
        let mut token_starts = TokenStarts::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            // A name, or a string naming a member by element access
            // (`Math["__submilli_name_…"]`).
            let named = match node.kind(ast) {
                SyntaxKind::Identifier => true,
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                    node.parent(ast).kind(ast) == SyntaxKind::ElementAccessExpression
                }
                _ => false,
            };
            if !named {
                continue;
            }
            let name = text_of(&node.text(ast));
            let names_date = is_date(&name);
            if !names_date
                && !name.starts_with(RESERVED_PREFIX)
                && !CHECKER_ONLY.contains(&name.as_str())
            {
                continue;
            }
            let parent = node.parent(ast);
            // (A member of the name is the prelude's only of `globalThis`,
            // which is a finding itself; asking it of each name of
            // `Date.Date.Date` resolves all before it again.)
            if names_date && names_member(ast, parent, node) {
                continue;
            }
            // `{ Symbol }` names the property and reads the value.
            let mut symbol = if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment {
                checker.get_shorthand_assignment_value_symbol(parent)
            } else {
                checker.get_symbol_at_location(node, true)
            };
            // `let d: Date` finds no type: what the name is of any meaning.
            let read_as = if name == DATE {
                match reading_of(ast, node) {
                    Reading::Value => None,
                    Reading::Type => Some(SymbolFlags::TYPE),
                    Reading::Namespace => Some(SymbolFlags::NAMESPACE),
                }
            } else {
                None
            };
            // (The name a declaration of the caller's gives is no use; that
            // of `export { Date }` or `{ Date }` reads the value too.)
            if name == DATE
                && is_declaration_name(ast, node)
                && !matches!(
                    parent.kind(ast),
                    SyntaxKind::ExportSpecifier | SyntaxKind::ShorthandPropertyAssignment
                )
            {
                continue;
            }
            if read_as.is_some() {
                let any = SymbolFlags::VALUE
                    | SymbolFlags::TYPE
                    | SymbolFlags::NAMESPACE
                    | SymbolFlags::ALIAS;
                symbol = checker.resolve_name(node, DATE, any, None, false, false);
            }
            if symbol.is_nil() {
                continue;
            }
            // `export { Symbol }` is an alias of what it names.
            if checker.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
                symbol = checker.resolve_alias(symbol);
            }
            // A declaration of the internal file makes it the checker's,
            // even merged with a global augmentation of the caller's; so
            // does one of any library file under a name the renderer made
            // (`Temporal.__submilli_name_…` of a namespace member whose key
            // is no identifier), but not a caller's export spelled with the
            // prefix, which is declared under its encoding, nor a caller's
            // member.
            let merged = checker.get_merged_symbol(symbol);
            let (in_internal, in_library) = *verdicts.entry(merged).or_insert_with(|| {
                let declarations = &checker.sym(merged).declarations;
                let files = || {
                    declarations
                        .iter()
                        .map(|declaration| get_source_file_of_node(ast, *declaration))
                };
                (
                    files().any(|file| file == internal),
                    files().any(|file| library.contains(&file)),
                )
            });
            // A member is named by the caller's own name, written as is
            // (the renderer's one member is keyed by a unique symbol).
            let merged_symbol = checker.sym(merged);
            let renderers_name = in_library
                && name.starts_with(RESERVED_PREFIX)
                && !merged_symbol
                    .flags
                    .intersects(SymbolFlags::CLASS_MEMBER | SymbolFlags::ENUM_MEMBER)
                && ast.names.text(&merged_symbol.name) == name;
            // (A type or namespace `Date` of the caller's `declare global` is
            // the caller's.)
            let absent_date = Some(merged) == date_constructor
                || (Some(merged) == date
                    && match read_as {
                        Some(meaning) => !merged_symbol.flags.intersects(meaning),
                        None => !reads_utc(ast, node),
                    });
            let checker_only = symbol == checker.global_this_symbol
                || in_internal
                || renderers_name
                || absent_date;
            if checker_only {
                // The pin reports what follows from the name at the name
                // (a call's or `new`'s `invocationError`, an element
                // access's), or at the member it reads (`x.p`'s name): the
                // use is the name's expression (the name, or the access it
                // is the member name of, `globalThis.Symbol`), or the
                // property or element access that expression is the object
                // of. A
                // call's arguments are not of the use, so their own errors
                // take no note.
                // (A string key names a member; an identifier argument,
                // `globalThis[Symbol]`, is a value of its own.)
                let is_key = matches!(
                    node.kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                );
                let expression = match parent.kind(ast) {
                    SyntaxKind::PropertyAccessExpression if parent.name(ast) == node => parent,
                    SyntaxKind::ElementAccessExpression
                        if is_key && parent.expression(ast) != node =>
                    {
                        parent
                    }
                    _ => node,
                };
                // A member name's use holds its access's object, whose own
                // errors are a hole in it. An element access's error
                // (TS7053) spans the access, its argument too, whose own
                // errors are a hole in the use. Holes are node spans, so
                // they nest with the uses.
                let mut holes = Vec::new();
                if expression != node {
                    let object = expression.expression(ast);
                    holes.push((token_starts.of(ast, object, root), object.end(ast)));
                }
                let outer = expression.parent(ast);
                let is_object =
                    |kind| outer.kind(ast) == kind && outer.expression(ast) == expression;
                // (`typeof Date.now` in a type is a qualified name.)
                let used = if is_object(SyntaxKind::PropertyAccessExpression)
                    || (outer.kind(ast) == SyntaxKind::QualifiedName
                        && outer.left(ast) == expression)
                {
                    outer
                } else if is_object(SyntaxKind::ElementAccessExpression) {
                    let argument = outer.argument_expression(ast);
                    if !argument.is_nil() {
                        holes.push((token_starts.of(ast, argument, root), argument.end(ast)));
                    }
                    outer
                } else if outer.kind(ast) == SyntaxKind::VariableDeclaration
                    && outer.initializer(ast) == expression
                    && outer.type_(ast).is_nil()
                    && matches!(
                        outer.name(ast).kind(ast),
                        SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
                    )
                {
                    // `const { now } = Date;`: what the pattern reads is the
                    // name's.
                    for part in own_parts(ast, outer.name(ast)) {
                        holes.push((token_starts.of(ast, part, root), part.end(ast)));
                    }
                    outer
                } else {
                    expression
                };
                let is_iterator = name == "Symbol"
                    && used.kind(ast) == SyntaxKind::PropertyAccessExpression
                    && used.expression(ast) == expression
                    && used.name(ast).text(ast) == "iterator"
                    // (The name of a member; a call of one has another repair.)
                    && used.parent(ast).kind(ast) == SyntaxKind::ComputedPropertyName;
                found.push(Reference {
                    root,
                    is_iterator,
                    start: token_starts.of(ast, node, root),
                    end: node.end(ast),
                    name,
                    use_start: token_starts.of(ast, used, root),
                    use_end: used.end(ast),
                    holes,
                });
            }
        }
        if let Some(of_root) = found.get_mut(first..) {
            of_root.sort_by_key(|reference| reference.start);
        }
    }
    found
}

/// Whether `node`, a child of `parent`, names a member of what is before it.
fn names_member(ast: &Ast, parent: Node, node: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::QualifiedName => parent.right(ast) == node,
        SyntaxKind::PropertyAccessExpression => parent.name(ast) == node,
        SyntaxKind::ElementAccessExpression => {
            node.kind(ast) != SyntaxKind::Identifier && parent.expression(ast) != node
        }
        _ => false,
    }
}

/// The expressions a binding pattern holds of its own, the defaults and the
/// computed names of its elements: no reads of what it binds.
fn own_parts(ast: &Ast, pattern: Node) -> Vec<Node> {
    let is_pattern = |name: Node| {
        matches!(
            name.kind(ast),
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
        )
    };
    let mut parts = Vec::new();
    let mut patterns = vec![pattern];
    while let Some(pattern) = patterns.pop() {
        for element in pattern.elements(ast).iter() {
            if element.kind(ast) != SyntaxKind::BindingElement {
                continue;
            }
            let (name, key) = (element.name(ast), element.property_name(ast));
            if !key.is_nil() && key.kind(ast) == SyntaxKind::ComputedPropertyName {
                parts.push(key);
            }
            if !element.initializer(ast).is_nil() {
                parts.push(element.initializer(ast));
            }
            if !name.is_nil() && is_pattern(name) {
                patterns.push(name);
            }
        }
    }
    parts
}

/// The token starts of one file's nodes, by what decides one: a node's
/// `pos` and the three cases of `get_token_pos_of_node`. The nodes of a
/// chain (`globalThis.globalThis.nope`) share their `pos` and its
/// trivia, which is so skipped once, not once per name: nodes of
/// distinct `pos` start at distinct tokens, whose trivia are apart.
#[derive(Default)]
pub(crate) struct TokenStarts(BTreeMap<(i32, bool, bool, bool), i32>);

impl TokenStarts {
    pub(crate) fn of(&mut self, ast: &Ast, node: Node, root: Node) -> i32 {
        let key = (
            node.pos(ast),
            node_is_missing(ast, node),
            is_js_doc_node(ast, node),
            node.flags(ast).intersects(NodeFlags::JS_DOC),
        );
        *self
            .0
            .entry(key)
            .or_insert_with(|| get_token_pos_of_node(ast, node, root, false))
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]
mod tests {
    use submilli_front_end::{FileId, Severity};

    use super::*;
    use crate::diagnostic::{Code, Help};

    fn at(file: u32, start: u32, end: u32) -> Span {
        Span::new(FileId(file), start, end).unwrap()
    }

    fn pin(code: i32, span: Span) -> Diagnostic {
        Diagnostic {
            code: Code::Ts(code),
            ..Diagnostic::stc(Stc::NotLowered, span, format!("TS{code}"))
        }
    }

    fn cause(name: &str, used: Span) -> (Diagnostic, Use) {
        let span = Span {
            end: used.start.saturating_add(1),
            ..used
        };
        (
            Diagnostic::stc(Stc::CheckerOnlyName, span, format!("`{name}`")),
            Use {
                span: used,
                holes: Vec::new(),
            },
        )
    }

    fn shown(reported: &[Diagnostic]) -> Vec<(String, Vec<String>)> {
        reported
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.message.clone(),
                    diagnostic.help.iter().map(Help::text).collect(),
                )
            })
            .collect()
    }

    fn follows(name: &str) -> Vec<String> {
        vec![format!(
            "this error follows from `{name}`, reported before it (STC0027)"
        )]
    }

    #[test]
    fn an_error_follows_from_the_innermost_use_it_starts_in() {
        // `a` uses 0..30 and holds `b`'s use 10..20; an error at 12 is
        // `b`'s, one at 25 `a`'s, one at 40 none's, one of another file
        // at 12 none's; a warning and an STC error follow from nothing.
        let mut warning = pin(6385, at(0, 5, 6));
        warning.severity = Severity::Warning;
        let mut reported = vec![
            warning,
            pin(2339, at(0, 12, 13)),
            Diagnostic::stc(Stc::Var, at(0, 14, 15), "var"),
            pin(2349, at(0, 25, 26)),
            pin(2322, at(0, 40, 41)),
            pin(2322, at(1, 12, 13)),
        ];
        let found = vec![cause("a", at(0, 0, 30)), cause("b", at(0, 10, 20))];
        relate(&mut reported, found);
        assert_eq!(
            shown(&reported),
            [
                ("TS6385".to_string(), vec![]),
                ("`b`".to_string(), vec![]),
                ("TS2339".to_string(), follows("b")),
                ("var".to_string(), vec![]),
                ("`a`".to_string(), vec![]),
                ("TS2349".to_string(), follows("a")),
                ("TS2322".to_string(), vec![]),
                ("TS2322".to_string(), vec![]),
            ]
        );
        // The note is the STC0027's help text, a `Note`.
        assert!(matches!(reported[2].help[0], Help::Note { .. }));
    }

    #[test]
    fn an_error_follows_from_the_innermost_use_that_holds_its_end_too() {
        // `a` uses 0..30 and holds `b`'s use 10..20: an error 12..25 ends
        // past `b`'s use, so it is `a`'s; one 5..35 ends past both (an
        // enclosing expression's error that starts at a name), so it
        // follows from neither.
        let mut reported = vec![pin(2365, at(0, 12, 25)), pin(2365, at(0, 5, 35))];
        let found = vec![cause("a", at(0, 0, 30)), cause("b", at(0, 10, 20))];
        relate(&mut reported, found);
        assert_eq!(
            shown(&reported),
            [
                ("`a`".to_string(), vec![]),
                ("TS2365".to_string(), follows("a")),
                ("TS2365".to_string(), vec![]),
                ("`b`".to_string(), vec![]),
            ]
        );
    }

    #[test]
    fn an_error_in_a_uses_hole_follows_from_nothing() {
        // `a` uses 0..20 with its hole 11..19 (an element access's
        // argument): the access's error 0..20 is `a`'s, the argument's
        // own 11..15 none's, and one in a use inside the hole is that
        // use's.
        let mut reported = vec![
            pin(7053, at(0, 0, 20)),
            pin(2304, at(0, 11, 15)),
            pin(2339, at(0, 16, 18)),
        ];
        let (a, mut used) = cause("a", at(0, 0, 20));
        used.holes = vec![at(0, 11, 19)];
        let found = vec![(a, used), cause("b", at(0, 16, 18))];
        relate(&mut reported, found);
        assert_eq!(
            shown(&reported),
            [
                ("`a`".to_string(), vec![]),
                ("TS7053".to_string(), follows("a")),
                ("TS2304".to_string(), vec![]),
                ("`b`".to_string(), vec![]),
                ("TS2339".to_string(), follows("b")),
            ]
        );
        // A use of the hole's own span (a name that is the argument) is
        // above the hole: the argument's error follows from it.
        let mut reported = vec![pin(2538, at(0, 11, 19))];
        let (a, mut used) = cause("a", at(0, 0, 20));
        used.holes = vec![at(0, 11, 19)];
        relate(&mut reported, vec![(a, used), cause("c", at(0, 11, 19))]);
        assert_eq!(
            shown(&reported),
            [
                ("`c`".to_string(), vec![]),
                ("TS2538".to_string(), follows("c")),
                ("`a`".to_string(), vec![]),
            ]
        );
    }

    #[test]
    fn a_use_no_error_starts_in_is_listed_after_the_pins_diagnostics() {
        // An error at a use's end is not in it; an empty use holds its
        // start.
        let mut reported = vec![pin(2322, at(0, 8, 9)), pin(2304, at(0, 20, 21))];
        let found = vec![
            cause("a", at(0, 0, 8)),
            cause("b", at(0, 20, 20)),
            cause("c", at(0, 50, 60)),
        ];
        relate(&mut reported, found);
        assert_eq!(
            shown(&reported),
            [
                ("TS2322".to_string(), vec![]),
                ("`b`".to_string(), vec![]),
                ("TS2304".to_string(), follows("b")),
                ("`a`".to_string(), vec![]),
                ("`c`".to_string(), vec![]),
            ]
        );
        let mut none = Vec::new();
        relate(&mut none, vec![cause("a", at(0, 0, 1))]);
        assert_eq!(shown(&none), [("`a`".to_string(), vec![])]);
    }

    #[test]
    fn many_uses_and_errors_relate_in_time_linear_in_them() {
        // Uses nested 2,000 deep, then 100,000 apart, each with an error:
        // a scan of the errors per use would take 10^10 steps.
        let timed = |count: u32| {
            let mut reported: Vec<Diagnostic> = (0..count)
                .map(|i| pin(2339, at(0, 1_000_000 + i * 10 + 1, 1_000_000 + i * 10 + 2)))
                .collect();
            let mut found: Vec<(Diagnostic, Use)> = (0..2_000)
                .map(|depth| cause("n", at(0, depth, 10_000_000 - depth)))
                .collect();
            found.extend(
                (0..count).map(|i| cause("x", at(0, 1_000_000 + i * 10, 1_000_000 + i * 10 + 5))),
            );
            let started = std::time::Instant::now();
            relate(&mut reported, found);
            assert_eq!(reported.len(), usize::try_from(count).unwrap() * 2 + 2_000);
            started.elapsed()
        };
        let small = timed(25_000);
        let large = timed(100_000);
        assert!(
            large < small * 8 + std::time::Duration::from_secs(1),
            "{small:?} for 25,000, {large:?} for 100,000"
        );
    }
}
