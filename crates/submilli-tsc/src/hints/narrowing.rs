//! The note of a narrowing that a row refused (PRF-005, D-954): rows
//! `narrowing-across-calls` (O-127, with `captured-reassignment`, O-36)
//! and `narrowing-across-own-calls` (O-132) give a read the declared type
//! where TypeScript's narrowing may not hold at run time, so a read that
//! needed it is an error of the pin's code (a member the declared type
//! lacks, a value that may be `null`, an assignment). The checker records
//! each refused read with its cause (`Checker::refused_narrowings`); a
//! diagnostic in the statement of such a read gets a note per variable:
//! why its narrowing does not hold, and the rows' repair, to read the
//! value into a `const` and narrow that, with the location of the cause
//! (the other function's write, the call) as a related one.

use submilli_front_end::compiler_error::CompilerFailure;

use rustc_hash::{FxHashMap, FxHashSet};

use super::Hinter;
use super::rank::count;
use crate::ast::Ast;
use crate::diagnostic::{Help, Related};
use crate::prelude::{Node, RefusedNarrowing, SyntaxKind, is_function_like_kind, is_statement};
use crate::sources::text_of;

/// The refused reads of a program, by the statement that holds each.
pub(super) struct Refused {
    by_statement: FxHashMap<Node, Vec<(Node, RefusedNarrowing)>>,
    /// The source files that hold one.
    files: FxHashSet<Node>,
}

/// The innermost statement that holds `node` in its function, or the
/// field declaration or arrow function's expression body that does (`None`
/// if none: a read in a parameter's default).
fn statement_of(ast: &Ast, node: Node) -> Option<Node> {
    let mut at = node;
    while at.is_some() {
        if is_statement(ast, at) || at.kind(ast) == SyntaxKind::PropertyDeclaration {
            return Some(at);
        }
        let parent = at.parent(ast);
        if parent.kind(ast) == SyntaxKind::ArrowFunction && parent.body(ast) == at {
            return Some(at);
        }
        if is_function_like_kind(at.kind(ast)) {
            return None;
        }
        at = parent;
    }
    None
}

impl Refused {
    pub(super) fn new(ast: &Ast, refused: &FxHashMap<Node, RefusedNarrowing>) -> Refused {
        let mut by_statement: FxHashMap<Node, Vec<(Node, RefusedNarrowing)>> = FxHashMap::default();
        let mut files = FxHashSet::default();
        for (&read, &cause) in refused {
            if let Some(statement) = statement_of(ast, read) {
                files.insert(crate::ast::get_source_file_of_node(ast, read));
                by_statement
                    .entry(statement)
                    .or_default()
                    .push((read, cause));
            }
        }
        // (The first read of each variable in its statement: a note is of
        // a variable, so a diagnostic walks no read twice for one.)
        for reads in by_statement.values_mut() {
            reads.sort_unstable_by_key(|&(read, _)| read.pos(ast));
            let mut seen: FxHashSet<&str> = FxHashSet::default();
            reads.retain(|&(read, _)| seen.insert(read.text(ast)));
        }
        Refused {
            by_statement,
            files,
        }
    }

    /// Whether the source file `root` holds a refused read.
    pub(super) fn holds(&self, root: Node) -> bool {
        self.files.contains(&root)
    }
}

impl Hinter<'_, '_, '_, '_> {
    /// The notes of the refused reads in the statement of `node`, a
    /// diagnostic's node, one per variable, and the related location of
    /// each one's cause.
    pub(super) fn refused_narrowings(
        &mut self,
        refused: &Refused,
        node: Node,
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some(reads) =
            statement_of(ast, node).and_then(|statement| refused.by_statement.get(&statement))
        else {
            return Ok(Vec::new());
        };
        let mut named = FxHashSet::default();
        let mut helps = Vec::new();
        for &(read, cause) in reads {
            let name = text_of(read.text(ast));
            if !named.insert(name.clone()) {
                continue;
            }
            let repair = format!("read `{name}` into a `const` and narrow that");
            let (text, cause_at) = match cause {
                RefusedNarrowing::AssignedElsewhere { at } => (
                    format!(
                        "`{name}` holds no narrowing here: another function assigns it, and any call may run that function, so a test or an assignment of `{name}` does not hold after it (row `narrowing-across-calls`); {repair}"
                    ),
                    Some((
                        at,
                        format!("`{name}` is assigned here, in another function"),
                    )),
                ),
                RefusedNarrowing::Ambient => (
                    format!(
                        "`{name}` holds no narrowing: it is a mutable variable of a declaration, which code the program does not show may assign (row `narrowing-across-calls`); {repair}"
                    ),
                    None,
                ),
                RefusedNarrowing::NamespaceExport => (
                    format!(
                        "`{name}` holds no narrowing: it is a mutable export of a namespace, which any code that reaches the namespace's object may assign (row `narrowing-across-calls`); {repair}"
                    ),
                    None,
                ),
                RefusedNarrowing::UndoneByCall { call } => (
                    format!(
                        "`{name}` holds no narrowing past a call that may run this function again, which assigns `{name}` (row `narrowing-across-own-calls`); {repair} before the call, and read the `const`, not `{name}`, after it"
                    ),
                    Some((
                        call,
                        format!("this call may run the function that assigns `{name}`"),
                    )),
                ),
            };
            // (Charged to the hints' shared budget: a statement of many
            // refused reads notes each at each of its diagnostics.)
            self.work.spend(count(text.len()));
            helps.push(Help::Note { text });
            if let Some((at, message)) = cause_at
                && let Some(span) = self.span_of(at)?
            {
                related.push(Related { span, message });
            }
        }
        Ok(helps)
    }
}
