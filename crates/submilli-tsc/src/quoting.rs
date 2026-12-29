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

use crate::prelude::{Node, SyntaxKind};
use crate::sources::text_of;

/// The source text of `node` of the file `root`, from its first token,
/// shortened ([`shortened`]) for a message: what a rule after the check
/// quotes, as the lowering's refusals do.
pub(crate) fn quoted_source(ast: &crate::ast::Ast, root: Node, node: Node) -> String {
    let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
    quoted_range(ast, root, start, node.end(ast))
}

/// `text`, a quote of the source or a printed type, in the literal encoding
/// of the names a lowering's refusal writes beside it (D-786): each marker
/// of the encoding that the text itself holds is doubled, so the refusal's
/// one decoding (`lowering::readable`) gives the text back as written.
pub(crate) fn as_literal(text: String) -> String {
    use submilli_tsc_core::literal_text::LITERAL_MARKER;
    if !text.contains(LITERAL_MARKER) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        out.push(c);
        if c == LITERAL_MARKER {
            out.push(c);
        }
    }
    out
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

/// The modifiers of the declaration `node` of the file `root` as written,
/// one space between, without its decorators, `export` and `default`.
pub(crate) fn keywords(ast: &crate::ast::Ast, root: Node, node: Node) -> String {
    let keywords: Vec<String> = node
        .modifiers(ast)
        .nodes(ast)
        .iter()
        .filter(|modifier| {
            !matches!(
                modifier.kind(ast),
                SyntaxKind::Decorator | SyntaxKind::ExportKeyword | SyntaxKind::DefaultKeyword
            )
        })
        .map(|modifier| quoted_source(ast, root, modifier))
        .collect();
    keywords.join(" ")
}

/// The type `ty` of the file `root` as written ([`quoted_source`]), in a
/// union with `undefined`: in parentheses where `| undefined` would join a
/// part of it (a function, a constructor or a conditional type).
pub(crate) fn quoted_or_undefined(ast: &crate::ast::Ast, root: Node, ty: Node) -> String {
    let written = quoted_source(ast, root, ty);
    if matches!(
        ty.kind(ast),
        SyntaxKind::FunctionType | SyntaxKind::ConstructorType | SyntaxKind::ConditionalType
    ) {
        format!("({written}) | undefined")
    } else {
        format!("{written} | undefined")
    }
}

/// `text` as a code span of a help (I-746): between backticks, and where it
/// holds some itself (a template literal's type), between one more of them
/// than its longest run, with a space inside each end, as Markdown reads it.
pub(crate) fn code(text: impl AsRef<str>) -> String {
    let text = text.as_ref();
    let mut longest = 0_usize;
    let mut run = 0_usize;
    for c in text.chars() {
        run = if c == '`' { run.saturating_add(1) } else { 0 };
        longest = longest.max(run);
    }
    if longest == 0 {
        return format!("`{text}`");
    }
    let fence: String = std::iter::repeat_n('`', longest.saturating_add(1)).collect();
    format!("{fence} {text} {fence}")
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

/// `mangled`, a part of a mangled name, as a message quotes it: each
/// segment as the source writes it, joined by `.`, and [`shortened`]. What
/// is rewritten is bounded: an escaped character is at most three, so the
/// characters read hold all that are quoted, an escape cut at their end
/// past them.
pub(crate) fn shortened_name(mangled: &str) -> String {
    use submilli_front_end::mangle;
    let end = mangled
        .char_indices()
        .nth(MAX_QUOTED_CHARACTERS.saturating_mul(4))
        .map_or(mangled.len(), |(end, _)| end);
    let name: Vec<_> = mangled
        .get(..end)
        .unwrap_or(mangled)
        .split(mangle::SEP)
        .map(mangle::unescape_segment)
        .collect();
    shortened(&name.join("."))
}

#[cfg(test)]
mod tests {
    use super::{MAX_QUOTED_CHARACTERS, code, shortened, shortened_name};
    use submilli_front_end::mangle;

    #[test]
    fn a_code_span_has_a_longer_fence_than_the_backticks_it_holds() {
        assert_eq!(code("a.b"), "`a.b`");
        assert_eq!(code(""), "``");
        assert_eq!(code("`data-${string}`"), "`` `data-${string}` ``");
        assert_eq!(code("a``b`c"), "``` a``b`c ```");
    }

    #[test]
    fn a_name_is_cut_by_its_source_characters_and_never_inside_an_escape() {
        for source in [
            "#".repeat(MAX_QUOTED_CHARACTERS),
            "%".repeat(MAX_QUOTED_CHARACTERS + 1),
            format!("{}#b", "a".repeat(MAX_QUOTED_CHARACTERS - 1)),
            format!("{}{}", "a".repeat(40), "#%".repeat(400)),
        ] {
            let name = mangle::package_symbol("p", &source);
            let own = name.as_str().strip_prefix("p#").unwrap_or_default();
            assert_eq!(shortened_name(own), shortened(&source));
        }
        assert_eq!(shortened_name("ns#Box"), "ns.Box");
    }
}
