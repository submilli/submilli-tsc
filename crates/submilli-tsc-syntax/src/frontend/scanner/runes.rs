//! Go runes over bytes.
//!
//! Go `rune` ports to `i32` (Go `char()` returns -1 at the end of the text).
//! The Go `stringutil` predicates take `char`; `rune_to_char` maps a rune to
//! a `char` (invalid values become U+FFFD, which none of them accept).
//!
//! Go indexes strings by byte. This port reads `text.as_bytes()` and decodes
//! runes with `utf8_decode_rune_in_string`, which follows Go
//! `utf8.DecodeRuneInString` also at a non-boundary position.

use crate::frontend::prelude::*;

// ---------------------------------------------------------------------------
// Go `unicode/utf8` helpers.
// ---------------------------------------------------------------------------

/// Go `utf8.RuneError`.
pub const RUNE_ERROR: i32 = 0xFFFD;
/// Go `utf8.RuneSelf`.
pub const RUNE_SELF: i32 = 0x80;

/// Go `utf8.DecodeRuneInString(text[pos:])`. Returns `(RuneError, 0)` at the
/// end and `(RuneError, 1)` for an invalid sequence (for example `pos` inside
/// a multi-byte character).
// PORT: `text` is the port form of the Go text (see
// `scanner_util::GO_STRING_MARKER`). A unit decodes as one rune with its
// size in `text`: a real U+FDD0 as `(0xFDD0, 6)`, an invalid byte as
// `(RuneError, 7)` where Go gives `(RuneError, 1)`, and a lone surrogate
// (only in values, never in source text) as `(RuneError, 7)`.
pub fn utf8_decode_rune_in_string(text: &str, pos: usize) -> (i32, i32) {
    let bytes = text.as_bytes();
    if pos >= bytes.len() {
        return (RUNE_ERROR, 0);
    }
    let b = bytes[pos];
    if i32::from(b) < RUNE_SELF {
        return (i32::from(b), 1);
    }
    if b == GO_STRING_MARKER_LEAD {
        return go_unit_rune(go_unit_at(text, pos));
    }
    decode_rune_in_bytes(&bytes[pos..])
}

/// Go `utf8.DecodeLastRuneInString(text[:end])`.
// PORT: a unit of the port form decodes as in `utf8_decode_rune_in_string`.
pub fn utf8_decode_last_rune_in_string(text: &str, end: usize) -> (i32, i32) {
    let bytes = text.as_bytes();
    if end == 0 {
        return (RUNE_ERROR, 0);
    }
    let b = bytes[end - 1];
    if i32::from(b) < RUNE_SELF {
        return (i32::from(b), 1);
    }
    if text.is_char_boundary(end) {
        return go_unit_rune(go_unit_before(text, end));
    }
    let lim = end.saturating_sub(4);
    let mut start = end - 1;
    while start > lim && bytes[start] & 0xC0 == 0x80 {
        start -= 1;
    }
    // Decode only inside text[:end].
    let (r, size) = decode_rune_in_bytes(&bytes[start..end]);
    if start + size as usize != end {
        return (RUNE_ERROR, 1);
    }
    (r, size)
}

/// First UTF-8 byte of `GO_STRING_MARKER` (U+FDD0 is EF B7 90).
const GO_STRING_MARKER_LEAD: u8 = 0xEF;

/// The Go rune of a port form unit and its size in the text (see
/// `utf8_decode_rune_in_string`).
fn go_unit_rune((unit, size): (GoUnit, usize)) -> (i32, i32) {
    match unit {
        GoUnit::Char(ch) => (ch as i32, size as i32),
        GoUnit::Surrogate(_) | GoUnit::InvalidByte(_) => (RUNE_ERROR, size as i32),
    }
}

/// Go `utf8.DecodeRune(b)` on a byte slice.
fn decode_rune_in_bytes(bytes: &[u8]) -> (i32, i32) {
    if bytes.is_empty() {
        return (RUNE_ERROR, 0);
    }
    let b = bytes[0];
    if i32::from(b) < RUNE_SELF {
        return (i32::from(b), 1);
    }
    let width = if b & 0xE0 == 0xC0 {
        2
    } else if b & 0xF0 == 0xE0 {
        3
    } else if b & 0xF8 == 0xF0 {
        4
    } else {
        return (RUNE_ERROR, 1);
    };
    if width > bytes.len() {
        return (RUNE_ERROR, 1);
    }
    match std::str::from_utf8(&bytes[..width])
        .ok()
        .and_then(|s| s.chars().next())
    {
        Some(ch) => (ch as i32, width as i32),
        None => (RUNE_ERROR, 1),
    }
}

/// Go `utf8.DecodeRuneInString(s)`.
pub(crate) fn utf8_decode_rune(s: &str) -> (i32, i32) {
    utf8_decode_rune_in_string(s, 0)
}

/// Go `utf8.DecodeLastRuneInString(s)`.
pub(crate) fn utf8_decode_last_rune(s: &str) -> (i32, i32) {
    utf8_decode_last_rune_in_string(s, s.len())
}

/// Maps a Go rune to a `char` for the `stringutil` predicates.
// PORT: Go passes the rune through. A value that is not a Unicode scalar
// (-1, a surrogate) becomes U+FFFD, which no predicate accepts, as Go.
pub fn rune_to_char(r: i32) -> char {
    u32::try_from(r)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Go `string(r)` for a rune: invalid runes become "�".
pub(crate) fn rune_to_string(r: i32) -> String {
    rune_to_char(r).to_string()
}
