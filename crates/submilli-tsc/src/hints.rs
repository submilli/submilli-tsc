//! Member and name hints (DIA-002, `docs/diagnostics.md`, "Hint
//! catalog"; parity rows of the runtime's unknown-member and unknown-name
//! families, `docs/diagnostics-parity.tsv`): typed help added to the
//! pin's diagnostics of an unknown member (TS2339, TS2551, TS2550,
//! TS2812, TS2576, TS7053) and of an unknown name (TS2304, TS2552, TS2503, TS2833 and the pin's
//! `lib` and `@types` advice codes) in `submilli` mode. The pin's code,
//! message and span are unchanged (D-013, CD-002); the help is the
//! model's (`diagnostic::Help`), which the renderers and the projection
//! show.
//!
//! The facts are captured where the diagnostic is made (principle 7,
//! D-830): right after the check, while the checker that reported it
//! holds its records, from the pin's diagnostic itself (its code, its
//! node, its message arguments: the pin's own suggestion), the types the
//! check recorded at the node's receiver, and checker queries of them. A
//! renderer never calls the checker.
//!
//! - **Members** (`members`): the receiver's members, ranked by their
//!   similarity to the missing name and capped at [`CANDIDATES`] with the
//!   total, methods first; the near miss (`DidYouMean`): the pin's, else
//!   an equivalent the receiver has (`add` → `set` of a `Map`), else the
//!   runtime's; the receiver's declaration lifted with its members and
//!   their doc summaries (`lift`); the runtime's repairs where they apply
//!   (a union receiver to narrow, `X.new` to construct, an instance
//!   member read on its class, a static read through an instance, the
//!   pin's `lib` advice).
//! - **Names** (`names`): the names in scope of the reference's meaning,
//!   ranked and capped the same way, without the names only the checker
//!   may use (`global_scope::CHECKER_ONLY`, the renderer's reserved
//!   names); the near miss; the runtime's import suggestions (a loaded
//!   package that exports the name) as rewrites; the runtime's
//!   replacement of a global it lacks (`Date` → `Temporal`) and the pin's
//!   `lib` and `@types` advice answered.
//!
//! All the hints of one program share one budget of work ([`WORK`],
//! `rank::Work`, D-830): a program that spends it gets no more hints.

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

mod lift;
mod members;
mod names;
mod rank;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests;

use std::collections::BTreeMap;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{FileId, Span};

use crate::ast::Ast;
use crate::diagnostic::{CandidateKind, Diagnostic, Help};
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::GlobalScope;
use crate::prelude::{Checker, Node, SymbolFlags, SymbolId, SyntaxKind, TypeId};
use crate::program::{CheckerPool, Program};
use crate::sources::{Files, text_of};

use rank::{Work, count};

/// The most candidates a list names (`docs/diagnostics.md`, "Hint
/// catalog"); the help names the total beside them.
const CANDIDATES: usize = 20;

/// The work all the hints of one program may do (D-830): about a tenth
/// of a second.
const WORK: u64 = 40_000_000;

/// The codes of an unknown member: TS2339, TS2551 (with the pin's
/// suggestion), TS2550 and TS2812 (with the pin's `lib` advice), TS2576
/// (a static read through an instance), TS7053 (an element access by a
/// literal key the receiver has not, under `noImplicitAny`).
const MEMBER_CODES: [i32; 6] = [2339, 2551, 2550, 2812, 2576, 7053];

/// The codes of an unknown name: TS2304, TS2552 (with the pin's
/// suggestion), TS2503 and TS2833 (a namespace, the second with the pin's
/// suggestion), and the pin's advice to change the `lib` option or
/// install `@types` packages. The pin advises `@types` by TS2580, TS2581,
/// TS2582 and TS2867 only under a wildcard `types` option
/// (`getCannotFindNameDiagnosticForName`), which `submilli` mode never
/// sets (`front_end::submilli_options`): it gives TS2591, TS2592, TS2593
/// and TS2868 instead, so those four are not listed.
const NAME_CODES: [i32; 10] = [2304, 2552, 2503, 2833, 2583, 2584, 2591, 2592, 2593, 2868];

/// The codes whose message advises a `lib` option or an `@types` package,
/// which Submilli has not (I-028).
const ADVICE_CODES: [i32; 8] = [2550, 2812, 2583, 2584, 2591, 2592, 2593, 2868];

/// Which family of hints a code takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Member,
    Name,
}

impl Family {
    fn of(code: i32) -> Option<Self> {
        if MEMBER_CODES.contains(&code) {
            Some(Self::Member)
        } else if NAME_CODES.contains(&code) {
            Some(Self::Name)
        } else {
            None
        }
    }
}

/// Whether the pin's message of `code` advises a `lib` option or an
/// `@types` package.
fn advises_lib(code: i32) -> bool {
    ADVICE_CODES.contains(&code)
}

/// Adds the hints of each of `reported` (the pin's diagnostics, in the
/// order the front end projected them) to its projection in `projected`,
/// the same index of it. Each is located at its node in the caller's
/// file; one of no file of the caller's, or of a node it has no hint for,
/// is left as it is.
///
/// # Errors
///
/// An internal failure when a span of a hint is outside its file.
pub(crate) fn attach(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    reported: &[crate::prelude::Diagnostic],
    projected: &mut [Diagnostic],
) -> Result<(), CompilerFailure> {
    let ast = program.ast();
    // The diagnostics of each file to hint, by index.
    let mut by_file: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    for (index, diagnostic) in reported.iter().enumerate() {
        if Family::of(diagnostic.code).is_some() && files.is_source(diagnostic.file) {
            by_file.entry(diagnostic.file).or_default().push(index);
        }
    }
    if by_file.is_empty() {
        return Ok(());
    }
    let mut hinter = Hinter {
        checker: pool.checker(),
        ast,
        files,
        scope,
        work: Work::new(WORK),
        members: FxHashMap::default(),
        lifted: FxHashMap::default(),
        starts: FxHashMap::default(),
        library_files: FxHashMap::default(),
        base_walks: FxHashMap::default(),
        export_declarations: FxHashMap::default(),
        exporters: None,
    };
    for (root, indexes) in by_file {
        let nodes = locate(ast, root, reported, &indexes);
        for index in indexes {
            if hinter.work.spent() {
                return Ok(());
            }
            let (Some(diagnostic), Some(&node)) = (reported.get(index), nodes.get(&index)) else {
                continue;
            };
            let helps = match Family::of(diagnostic.code) {
                Some(Family::Member) => hinter.member(diagnostic, root, node)?,
                Some(Family::Name) => hinter.name(diagnostic, root, node)?,
                None => Vec::new(),
            };
            // A diagnostic whose hints the budget cut off gets none.
            if hinter.work.spent() {
                return Ok(());
            }
            if let Some(target) = projected.get_mut(index) {
                target.help.extend(helps);
            }
        }
    }
    Ok(())
}

/// The node each of the diagnostics `indexes` of `reported` (all in the
/// file `root`) is reported at: the deepest node that holds its start
/// and ends at its end. One walk of the file's nodes, an explicit stack.
fn locate(
    ast: &Ast,
    root: Node,
    reported: &[crate::prelude::Diagnostic],
    indexes: &[usize],
) -> FxHashMap<usize, Node> {
    let mut by_end: FxHashMap<i32, Vec<(usize, i32)>> = FxHashMap::default();
    for &index in indexes {
        if let Some(diagnostic) = reported.get(index) {
            by_end
                .entry(diagnostic.end)
                .or_default()
                .push((index, diagnostic.pos));
        }
    }
    let mut found = FxHashMap::default();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node != root
            && let Some(targets) = by_end.get(&node.end(ast))
        {
            let pos = node.pos(ast);
            for &(index, start) in targets {
                // A parent is met before its children: the last is the
                // deepest.
                if pos <= start {
                    found.insert(index, node);
                }
            }
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    found
}

/// The state of the hints of one program.
struct Hinter<'h, 'c, 'p, 'd> {
    checker: &'h mut Checker<'c>,
    ast: &'p Ast,
    files: &'h Files<'p>,
    scope: &'h GlobalScope<'d>,
    work: Work,
    /// The members of each receiver type, read once (`members`).
    members: FxHashMap<TypeId, Rc<[members::Member]>>,
    /// The lifted declaration of each declaration and side, made once
    /// (`lift`).
    lifted: FxHashMap<(SymbolId, lift::Shape), Option<Rc<lift::Lifted>>>,
    /// Where an import goes in each file, found once (`names`).
    starts: FxHashMap<Node, i32>,
    /// The index of each runtime declaration file among the rendered
    /// ones, found once (`lift`).
    library_files: FxHashMap<Node, Option<usize>>,
    /// The steps of the checker's walk of each class's or interface's
    /// bases, counted once (`members`).
    base_walks: FxHashMap<TypeId, u64>,
    /// The declarations of each module's exports, counted once
    /// (`names`).
    export_declarations: FxHashMap<Node, usize>,
    /// The packages that export each name, read once (`names`).
    exporters: Option<names::Exporters>,
}

impl Hinter<'_, '_, '_, '_> {
    /// Whether `symbol` is a class of no name a program may write (an
    /// `export default class {}`'s is `default`).
    fn nameless_class(&self, symbol: SymbolId) -> bool {
        let data = self.checker.sym(symbol);
        if data.name.is_internal() {
            return true;
        }
        if !data.flags.intersects(SymbolFlags::CLASS) {
            return false;
        }
        let declaration = data.value_declaration;
        !declaration.is_nil()
            && matches!(
                declaration.kind(self.ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
            && declaration.name(self.ast).is_nil()
    }

    /// The caller's text of `node` when it is short enough to quote in a
    /// help: one line of at most 60 bytes (upstream's `short_source`).
    /// Its bytes and trivia are spent from the budget: a receiver many
    /// diagnostics share (a binding pattern) is read for each.
    fn short_source(&mut self, root: Node, node: Node) -> Option<String> {
        let ast = self.ast;
        let pos = usize::try_from(node.pos(ast)).ok()?;
        let end = usize::try_from(node.end(ast)).ok()?;
        self.work.spend(count(end.saturating_sub(pos)));
        let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
        let start = usize::try_from(start).ok()?;
        if end.saturating_sub(start) > 60 {
            return None;
        }
        let text = FileLike::Source(root).text(ast);
        let source = text_of(text.get(start..end)?);
        (!source.is_empty() && !source.contains(['\n', '\r'])).then_some(source)
    }

    /// The span of `node` (from its first token), or `None` when it is in
    /// no file the caller's spans name.
    fn span_of(&self, node: Node) -> Result<Option<Span>, CompilerFailure> {
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, node);
        if root.is_nil() {
            return Ok(None);
        }
        let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
        let span = self.files.span(root, start, node.end(ast))?;
        Ok((span.file != FileId::COMPILER).then_some(span))
    }
}

/// The candidates help of `names`, ranked, of which the first
/// [`CANDIDATES`] are named with the total.
fn candidates(kind: CandidateKind, items: Vec<String>, total: usize) -> Option<Help> {
    (!items.is_empty()).then_some(Help::Candidates { kind, items, total })
}

/// A name as a list or a help shows it: as written when it is an
/// identifier, else quoted as a string literal.
fn shown_name(name: &str) -> String {
    if crate::scanner_util::is_identifier_text(name, crate::prelude::LanguageVariant::STANDARD) {
        name.to_string()
    } else {
        format!("{name:?}")
    }
}

/// Whether `node` is of the kinds a name or a member is reported at.
fn is_name_like(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Identifier
            | SyntaxKind::PrivateIdentifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    )
}
