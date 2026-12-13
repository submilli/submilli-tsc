//! The hints of a cast of no overlap (DIA-007): TS2352, the runtime's
//! "cannot cast … : no assignable direction between these types"
//! (`docs/diagnostics-parity.tsv`).
//!
//! The pin's message names both types and the repair ("convert the
//! expression to 'unknown' first"); the hints carry the runtime's two
//! repairs: re-check the target, in words, and the cast through
//! `unknown` as a rewrite, which Submilli allows (O-41, row
//! `unsound-assertion`) and checks at run time (row `checked-as`: a
//! `TypeError` where the value is not of the target type): ` as unknown`
//! inserted after an `as` cast's operand, `<unknown>` before a `<T>`
//! assertion's.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use crate::diagnostic::Help;
use crate::prelude::{Node, SyntaxKind};

impl Hinter<'_, '_, '_, '_> {
    /// The hints of TS2352 at `node`, the cast.
    pub(super) fn cast(&mut self, root: Node, node: Node) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let (at, replacement) = match node.kind(ast) {
            SyntaxKind::AsExpression => (node.expression(ast).end(ast), " as unknown"),
            SyntaxKind::TypeAssertionExpression => {
                let operand = node.expression(ast);
                let start = crate::scanner_util::get_token_pos_of_node(ast, operand, root, false);
                (start, "<unknown>")
            }
            _ => return Ok(Vec::new()),
        };
        let span = self.files.span(root, at, at)?;
        Ok(vec![
            Help::Note {
                text: "re-check the target type: a value of a type is usually used as it is, with no cast".to_string(),
            },
            Help::Rewrite {
                span,
                replacement: replacement.to_string(),
                label: "for a deliberate reinterpretation, cast through `unknown` (checked: a `TypeError` at run time where the value is not of the target type)".to_string(),
            },
        ])
    }
}
