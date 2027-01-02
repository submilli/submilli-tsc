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

use crate::byte_text::{UNIT_MARKER, decode_js_string_rune_with_byte_len, push_js_string_rune};

/// Upstream's escape of a lone surrogate in literal text (its
/// `literal_units`): the marker, then the code point naming the surrogate.
pub const LITERAL_MARKER: char = '\u{10FFFE}';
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
    if is_plain(port) {
        return port.to_string();
    }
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

/// The port form of upstream's literal text `literal`, the inverse of
/// [`literal_text`] (INT-142): each [`LITERAL_MARKER`] with the code point
/// naming a surrogate becomes that lone surrogate unit, a doubled marker one
/// genuine marker, and each other char itself in the port form. The lowering
/// writes names in upstream's encoding and asks the checker by the port
/// form. A pair of halves that [`literal_text`] joined stays one char: a
/// string value the checker computes has that form (`byte_text::
/// value_form`), but a property name it joins from two lone halves (a
/// computed key `` `${"\ud83d"}${"\ude00"}` ``) holds the halves apart, and
/// the joined char's port form finds no such name (I-709).
pub fn port_text(literal: &str) -> String {
    if is_plain(literal) {
        return literal.to_string();
    }
    let mut out = String::with_capacity(literal.len());
    let mut chars = literal.chars();
    while let Some(c) = chars.next() {
        if c != LITERAL_MARKER {
            push_js_string_rune(&mut out, u32::from(c));
            continue;
        }
        match chars.next() {
            Some(LITERAL_MARKER) => push_js_string_rune(&mut out, u32::from(LITERAL_MARKER)),
            Some(named) => match named_surrogate(named) {
                Some(unit) => push_js_string_rune(&mut out, u32::from(unit)),
                // Not upstream's encoding: keep both chars as they are.
                None => {
                    push_js_string_rune(&mut out, u32::from(LITERAL_MARKER));
                    push_js_string_rune(&mut out, u32::from(named));
                }
            },
            None => push_js_string_rune(&mut out, u32::from(LITERAL_MARKER)),
        }
    }
    out
}

/// Whether `text` holds no marker, of the port's units or of upstream's, so that
/// both forms of it are its own text. The lowering asks at each use of a
/// key, which may be a long one (HRD-002).
fn is_plain(text: &str) -> bool {
    !text.contains(UNIT_MARKER) && !text.contains(LITERAL_MARKER)
}

/// Upstream's literal text `literal` as a message shows it (I-712,
/// DIA-001): each [`LITERAL_MARKER`] with the code point naming a surrogate
/// as the escape TypeScript writes (`\uD800`), a doubled marker as one
/// marker, and every other char itself. A message names a name in the
/// literal encoding, which no reader can read.
pub fn readable_text(literal: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(literal.len());
    let mut chars = literal.chars();
    while let Some(c) = chars.next() {
        if c != LITERAL_MARKER {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(LITERAL_MARKER) | None => out.push(LITERAL_MARKER),
            Some(named) => match named_surrogate(named) {
                Some(unit) => {
                    let _ = write!(out, "\\u{unit:04X}");
                }
                None => {
                    out.push(LITERAL_MARKER);
                    out.push(named);
                }
            },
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
    fn readable_text_writes_a_lone_surrogate_as_its_escape() {
        assert_eq!(readable_text("a\u{10FFFE}\u{100000}b"), "a\\uD800b");
        assert_eq!(readable_text("\u{10FFFE}\u{1007FF}"), "\\uDFFF");
        // A genuine marker, doubled, is one; a marker naming no surrogate,
        // or at the end, is kept as it is.
        assert_eq!(readable_text("\u{10FFFE}\u{10FFFE}x"), "\u{10FFFE}x");
        assert_eq!(readable_text("\u{10FFFE}y"), "\u{10FFFE}y");
        assert_eq!(readable_text("z\u{10FFFE}"), "z\u{10FFFE}");
        assert_eq!(readable_text("plain é"), "plain é");
        // What `literal_text` writes of a lone surrogate reads as its escape.
        let lone = crate::byte_text::encode_js_string_rune(0xDBFF);
        assert_eq!(readable_text(&literal_text(&lone)), "\\uDBFF");
    }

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

    #[test]
    fn port_text_inverts_literal_text() {
        let lone = format!("{}x", crate::byte_text::encode_js_string_rune(0xD800));
        let low = crate::byte_text::encode_js_string_rune(0xDFFF);
        let marker = port_form_from_utf8("a\u{FDD0}b".to_string());
        for port in [
            lone.as_str(),
            low.as_str(),
            "a\u{10FFFE}",
            marker.as_str(),
            "submilli:fs",
            "",
            "\u{1F600}",
        ] {
            assert_eq!(port_text(&literal_text(port)), port);
        }
        // Not upstream's encoding: a marker before a char that names no
        // surrogate, and a marker at the end, are kept.
        assert_eq!(port_text("\u{10FFFE}a"), "\u{10FFFE}a");
        assert_eq!(port_text("a\u{10FFFE}"), "a\u{10FFFE}");
    }
}
