//! The check of an edit before it is offered (`repairs`): the statement it is
//! in, with the edit made, parses.
//!
//! What a repair writes is right by its own terms; that the text around it
//! takes it (`return+t`, a name that is a reserved word, the code in the
//! string of an `eval`) is asked of the parser. The statement is parsed
//! alone: what it is in (a function, a loop) is a question of the check, not
//! of the parse. A statement that has errors alone without the edit too tells
//! nothing, and the edit stands.

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_core::budget::{Budget, Counter, Limits};
use submilli_tsc_core::hashing::KeyedState;

use super::super::rank::{Work, count};
use super::{Repairs, Site};
use crate::ast::Ast;
use crate::diagnostic::Help;
use crate::frontend::prelude::{Grammar, ScriptKind, SourceFileParseOptions, parse_source_file};
use crate::prelude::{FileText, Node};

/// The bytes the checks of one program may parse: past them, no more edits
/// are offered.
const WORK: u64 = 8_000_000;

/// The steps of a parse (`Counter::ProgramWork`) that are the work of a byte:
/// what most texts take. A text whose parse takes more (one that tries what it
/// then takes back: `s < s < …`, I-2790) pays for its steps.
const STEPS_PER_BYTE: u64 = 32;

/// What the parser says of a text.
#[derive(Clone, Copy, Debug)]
pub(in crate::hints) struct Parsed {
    /// How many errors it has.
    pub(in crate::hints) count: usize,
    /// Where the first of them starts.
    pub(in crate::hints) first: Option<usize>,
}

/// The state of the checks of one program's edits.
pub(in crate::hints) struct Checked {
    keys: KeyedState,
    work: Work,
}

impl Checked {
    /// # Errors
    ///
    /// An internal error when the OS gives no entropy.
    pub(in crate::hints) fn new() -> Result<Self, CompilerFailure> {
        let keys = KeyedState::from_entropy().map_err(|error| CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: error.to_string(),
        })?;
        Ok(Self {
            keys,
            work: Work::new(WORK),
        })
    }

    /// Whether the text of `parts` parses as a file; `None` once the budget is
    /// spent.
    fn parses(&mut self, parts: [&str; 3]) -> Option<bool> {
        Some(self.errors(parts)?.first.is_none())
    }

    /// The errors of the text of `parts`, parsed as a file; `None` once the
    /// budget is spent, which is asked before the text is made, and of a text
    /// the parser gives up on.
    pub(in crate::hints) fn errors(&mut self, parts: [&str; 3]) -> Option<Parsed> {
        let length = parts
            .iter()
            .map(|part| part.len())
            .fold(0, usize::saturating_add);
        // (A parse has a cost of its own, whatever the text.)
        if !self.work.charge(count(length).saturating_add(256)) {
            return None;
        }
        let text = parts.concat();
        let steps = self.work.left().saturating_mul(STEPS_PER_BYTE);
        let limits = Limits::default().with_counter(Counter::ProgramWork, steps);
        let ast = Ast::new(self.keys.clone(), Budget::with_limits(limits));
        let options = SourceFileParseOptions {
            file_name: "/repaired.ts".to_string(),
            grammar: Grammar::Submilli,
            ..SourceFileParseOptions::default()
        };
        let parsed = parse_source_file(&ast, &options, FileText::new(text), ScriptKind::TS);
        let steps = ast.budget().spent(Counter::ProgramWork);
        self.work
            .spend((steps / STEPS_PER_BYTE).saturating_sub(count(length)));
        if ast.budget().failure().is_some() {
            return None;
        }
        Some(Parsed {
            count: parsed.diagnostics.len(),
            first: parsed
                .diagnostics
                .iter()
                .map(|diagnostic| usize::try_from(diagnostic.pos).unwrap_or(0))
                .min(),
        })
    }
}

impl<'p> Repairs<'_, '_, 'p> {
    /// Whether the program parses with the rewrite `help` made, of a
    /// diagnostic at `site`; another help is as it is.
    pub(super) fn parses(&mut self, site: Site<'p>, help: &Help) -> bool {
        let Help::Rewrite {
            span, replacement, ..
        } = help
        else {
            return true;
        };
        if self.checked.work.spent() {
            return false;
        }
        let (Ok(start), Ok(end)) = (usize::try_from(span.start), usize::try_from(span.end)) else {
            return false;
        };
        let ast = self.ast;
        let files = self.files;
        let (text, root, inner) = if span.file == site.file {
            let inner = self.statement_of(site.node, start, end);
            (site.text, site.root, inner)
        } else {
            let Some(root) = files
                .roots()
                .find(|root| files.file_of(*root) == Some(span.file))
            else {
                return false;
            };
            let Some(text) = files.caller_text(span.file) else {
                return false;
            };
            (text, root, None)
        };
        // An edit away from its diagnostic is in a statement of the file.
        let around = inner.or_else(|| {
            let statements = root.statements(ast);
            // The first that ends after it, by halves.
            let (mut low, mut high) = (0, statements.len());
            while low < high {
                let middle = low.midpoint(high);
                if self.end(statements.get(middle)) < end {
                    low = middle.saturating_add(1);
                } else {
                    high = middle;
                }
            }
            let statement = (low < statements.len()).then(|| statements.get(low))?;
            self.holds(statement, start, end).then_some(statement)
        });
        let (from, to) = around.map_or((0, text.len()), |statement| {
            (self.full_start(statement), self.end(statement))
        });
        let (Some(whole), Some(before), Some(after)) =
            (text.get(from..to), text.get(from..start), text.get(end..to))
        else {
            return false;
        };
        match self.checked.parses([before, replacement, after]) {
            Some(true) => true,
            Some(false) => self.checked.parses([whole, "", ""]) == Some(false),
            None => false,
        }
    }

    /// The offset of `node` with the comments before it.
    fn full_start(&self, node: Node) -> usize {
        usize::try_from(node.pos(self.ast)).unwrap_or(0)
    }

    fn holds(&self, node: Node, start: usize, end: usize) -> bool {
        self.full_start(node) <= start && end <= self.end(node)
    }

    /// The innermost statement of a list around `node` that holds the bytes
    /// from `start` to `end`.
    fn statement_of(&mut self, node: Node, start: usize, end: usize) -> Option<Node> {
        let ast = self.ast;
        let mut at = node;
        while at.is_some() && at.parent(ast).is_some() {
            if self.is_listed(at) && self.holds(at, start, end) {
                return Some(at);
            }
            if !self.checked.work.charge(1) {
                return None;
            }
            at = at.parent(ast);
        }
        None
    }
}
