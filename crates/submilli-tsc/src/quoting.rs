//! Source text and names as a message quotes them, shortened (PRF-013:
//! shared by the lowering's refusals and the rules after the check).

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

use crate::prelude::Node;
use crate::sources::text_of;

/// The source text of `node` of the file `root`, from its first token,
/// shortened ([`shortened`]) for a message: what a rule after the check
/// quotes, as the lowering's refusals do.
pub(crate) fn quoted_source(ast: &crate::ast::Ast, root: Node, node: Node) -> String {
    let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
    quoted_range(ast, root, start, node.end(ast))
}

/// The text of `root` from `start` to `end`, shortened for a message.
pub(crate) fn quoted_range(ast: &crate::ast::Ast, root: Node, start: i32, end: i32) -> String {
    let text = crate::frontend::diagnosticwriter::FileLike::Source(root).text(ast);
    usize::try_from(start)
        .ok()
        .zip(usize::try_from(end).ok())
        .and_then(|(start, end)| text.get(start..end))
        .map(|text| shortened(&text_of(text)))
        .unwrap_or_default()
}

/// The most characters of a name or of source text a message quotes.
const MAX_QUOTED_CHARACTERS: usize = 80;

/// `text` as a message quotes it: whole, or its first
/// `MAX_QUOTED_CHARACTERS` characters and `…`. A declaration's name and a
/// member's text are as long as their author made them, and a message
/// repeats them at every refused use.
pub(crate) fn shortened(text: &str) -> String {
    match text.char_indices().nth(MAX_QUOTED_CHARACTERS) {
        Some((end, _)) => {
            let mut short: String = text.get(..end).unwrap_or(text).to_string();
            short.push('…');
            short
        }
        None => text.to_string(),
    }
}
