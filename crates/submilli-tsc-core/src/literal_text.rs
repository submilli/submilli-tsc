//! The literal text of a string literal as upstream's lexer writes it
//! (`literal_text`): the value of a specifier or a string, which the
//! product compares with the names of upstream's declarations (package
//! names, keys). The facade's front end, module resolution and the
//! checker's profile hooks share it. Moved from the facade's `sources`
//! (INT-013), unchanged.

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

use crate::byte_text::decode_js_string_rune_with_byte_len;

/// Upstream's escape of a lone surrogate in literal text (its
/// `literal_units`): the marker, then the code point naming the surrogate.
const LITERAL_MARKER: char = '\u{10FFFE}';
/// The code point after [`LITERAL_MARKER`] that names U+D800.
const LITERAL_SURROGATE_BASE: u32 = 0x10_0000;
const SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDFFF;
const HIGH_SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDBFF;
const LOW_SURROGATES: std::ops::RangeInclusive<u32> = 0xDC00..=0xDFFF;

/// The value of a string literal, given in the port form, as upstream's
/// lexer writes literal text: each lone surrogate as [`LITERAL_MARKER`] and
/// the code point naming it, a low half after a lone high half joined into
/// one character, and a genuine [`LITERAL_MARKER`] written twice (upstream's
/// `push_lone_surrogate` and `push_literal_char`). An import specifier is
/// this text, so the facade classifies imports as upstream does.
pub fn literal_text(port: &str) -> String {
    let mut out = String::with_capacity(port.len());
    let mut rest = port;
    while !rest.is_empty() {
        let (rune, size, _) = decode_js_string_rune_with_byte_len(rest);
        let Some(after) = rest.get(size..).filter(|_| size > 0) else {
            break;
        };
        rest = after;
        if SURROGATES.contains(&rune) {
            push_lone_surrogate(&mut out, rune);
        } else {
            push_literal_char(
                &mut out,
                char::from_u32(rune).unwrap_or(char::REPLACEMENT_CHARACTER),
            );
        }
    }
    out
}

/// Upstream's `push_lone_surrogate` for the surrogate `unit`.
fn push_lone_surrogate(out: &mut String, unit: u32) {
    let named = unit
        .checked_sub(0xD800)
        .and_then(|offset| LITERAL_SURROGATE_BASE.checked_add(offset))
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER);
    if LOW_SURROGATES.contains(&unit)
        && let Some(high) = trailing_high_surrogate(out)
        && let Ok(low) = u16::try_from(unit)
        && let Some(Ok(pair)) = char::decode_utf16([high, low]).next()
    {
        // Drop the marker and the name the high half was written as.
        out.pop();
        out.pop();
        push_literal_char(out, pair);
        return;
    }
    out.push(LITERAL_MARKER);
    out.push(named);
}

/// Upstream's `trailing_high_surrogate`: the lone high surrogate that ends
/// `out`, named after an odd run of markers.
fn trailing_high_surrogate(out: &str) -> Option<u16> {
    let mut tail = out.chars().rev();
    let high = tail.next().and_then(named_surrogate)?;
    if !HIGH_SURROGATES.contains(&u32::from(high)) {
        return None;
    }
    let markers = tail.take_while(|c| *c == LITERAL_MARKER).count();
    (markers & 1 == 1).then_some(high)
}

/// Upstream's `push_literal_char`: `c`, with [`LITERAL_MARKER`] escaped.
fn push_literal_char(out: &mut String, c: char) {
    out.push(c);
    if c == LITERAL_MARKER {
        out.push(LITERAL_MARKER);
    }
}

/// Upstream's `named_surrogate`: the surrogate a code point after
/// [`LITERAL_MARKER`] names.
fn named_surrogate(named: char) -> Option<u16> {
    u32::from(named)
        .checked_sub(LITERAL_SURROGATE_BASE)
        .and_then(|offset| offset.checked_add(0xD800))
        .filter(|unit| SURROGATES.contains(unit))
        .and_then(|unit| u16::try_from(unit).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byte_text::port_form_from_utf8;

    #[test]
    fn literal_text_is_upstreams() {
        // Upstream's lexer: `"\uD800x"` is the marker, the name of U+D800
        // and `x`; a genuine marker is doubled; halves join.
        let lone = format!("{}x", crate::byte_text::encode_js_string_rune(0xD800));
        assert_eq!(literal_text(&lone), "\u{10FFFE}\u{100000}x");
        let low = crate::byte_text::encode_js_string_rune(0xDFFF);
        assert_eq!(literal_text(&low), "\u{10FFFE}\u{1007FF}");
        let halves = format!(
            "{}{}",
            crate::byte_text::encode_js_string_rune(0xD83D),
            crate::byte_text::encode_js_string_rune(0xDE00)
        );
        assert_eq!(literal_text(&halves), "\u{1F600}");
        assert_eq!(literal_text("a\u{10FFFE}"), "a\u{10FFFE}\u{10FFFE}");
        assert_eq!(
            literal_text(&port_form_from_utf8("\u{FDD0}".to_string())),
            "\u{FDD0}"
        );
        assert_eq!(literal_text("submilli:fs"), "submilli:fs");
        assert_eq!(literal_text(""), "");
    }
}
