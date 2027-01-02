//! Scans identifiers, strings, templates, escapes and numbers.

use crate::frontend::prelude::*;
use crate::frontend::scanner::EscapeSequenceScanningFlags;
use crate::frontend::scanner::IdentifierVariant;
use crate::frontend::scanner::RUNE_SELF;
use crate::frontend::scanner::Scanner;
use crate::frontend::scanner::rune_to_char;
use crate::frontend::scanner::rune_to_string;
use crate::frontend::scanner::state::{text_index, text_position};
use crate::frontend::scanner::utf8_decode_rune_in_string;
use crate::scanner_util::push_js_string_rune;
use std::borrow::Cow;

/// Go `strconv.ParseInt(s, base, bitSize)` with the error ignored, as the
/// scanner does. The input holds only digits of `base`.
// PORT: on overflow Go returns the largest value for `bit_size` (and an
// error the scanner drops). This keeps that value. An empty or invalid input
// returns 0, as Go does.
fn parse_int_ignoring_error(s: &str, base: u32, bit_size: u32) -> i64 {
    // `2^(bit_size - 1) - 1` for a `bit_size` below 64.
    let max: i64 = i64::MAX
        .checked_shr(64u32.saturating_sub(bit_size))
        .unwrap_or(0);
    if s.is_empty() {
        return 0;
    }
    let mut value: i64 = 0;
    for c in s.chars() {
        let Some(digit) = digit_value(c, base) else {
            return 0;
        };
        value = match value
            .checked_mul(i64::from(base))
            .and_then(|v| v.checked_add(i64::from(digit)))
        {
            Some(v) if v <= max => v,
            _ => return max,
        };
    }
    value
}

/// `char::to_digit(c, base)` for any `base` (std's panics above 36): the
/// value of an ASCII digit or letter, if it is below `base`.
fn digit_value(c: char, base: u32) -> Option<u32> {
    let code = u32::from(c);
    let value = match c {
        '0'..='9' => code.checked_sub(u32::from('0')),
        'a'..='z' => code
            .checked_sub(u32::from('a'))
            .and_then(|v| v.checked_add(10)),
        'A'..='Z' => code
            .checked_sub(u32::from('A'))
            .and_then(|v| v.checked_add(10)),
        _ => None,
    };
    value.filter(|&digit| digit < base)
}

/// Go `jsnum.FromString(text).String()`.
fn js_number_string(text: &str) -> String {
    crate::jsnum::Number::from_string(text).to_string()
}

/// Whether `js_number_string(text) == text` is known without parsing: a
/// decimal integer with no leading zero and at most 15 digits. Every such
/// integer is below 2^53, so it prints as its own digits.
fn is_canonical_js_integer(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 15
        && (bytes.first() != Some(&b'0') || bytes.len() == 1)
        && bytes.iter().all(u8::is_ascii_digit)
}

/// A numeric fragment from `scan_number_fragment`: `prefix` followed by
/// `text[start..end]`. `prefix` holds the digits before the last separator
/// and stays empty (no allocation) when there is no separator.
pub(crate) struct NumberFragment {
    prefix: String,
    start: i32,
    end: i32,
}

impl NumberFragment {
    fn is_empty(&self) -> bool {
        self.prefix.is_empty() && self.start == self.end
    }

    /// Appends the fragment value to `out`.
    fn push_to(&self, text: &str, out: &mut String) {
        out.push_str(&self.prefix);
        // A fragment is a range of the text the scan read.
        out.push_str(
            text.get(text_index(self.start)..text_index(self.end))
                .unwrap_or_default(),
        );
    }
}

impl<'a> Scanner<'a> {
    /// Go `scanIdentifier(0, identifierVariantStandard)` when it takes its
    /// ASCII fast path, then Go `GetIdentifierToken` of the token value: the
    /// token kind, with `pos` and the token value set as Go sets them.
    /// `None`, with nothing changed, when the fast path does not apply (the
    /// first byte is no ASCII letter, `_` or `$`, the name ends at a
    /// non-ASCII byte or `\`) or when fewer than 16 bytes are left before
    /// `end`. The caller then calls `scan_identifier`.
    // PERF: scanintern1 C1. `scan` inlines this. The first 16 bytes come from
    // one window with no end test per byte, and the work needs no saved
    // registers. Out of line, `scan_identifier` paid 92 instructions per call
    // besides its loop (VS Code load: 9.6 M calls).
    #[inline(always)]
    pub(crate) fn scan_ascii_identifier(&mut self) -> Option<SyntaxKind> {
        let start = usize::try_from(self.scanner_state.pos).ok()?;
        let end = usize::try_from(self.end).ok()?;
        let bytes = self.text.as_bytes().get(..end)?;
        let window: &[u8; IDENT_WINDOW] = bytes.get(start..)?.first_chunk()?;
        let (&first, tail) = window.split_first()?;
        if !is_ascii_ident_start(first) {
            return None;
        }
        // At most the window, and then at most the text, long.
        let mut len = tail
            .iter()
            .position(|&b| !is_ascii_ident_part(b))
            .map_or(IDENT_WINDOW, |i| i.saturating_add(1));
        // Go `s.char()` after the run: the byte there, or -1 at `end`.
        let next = if len < IDENT_WINDOW {
            window.get(len).copied()
        } else {
            let rest = bytes
                .get(start.saturating_add(IDENT_WINDOW)..)
                .unwrap_or_default();
            let more = rest
                .iter()
                .position(|&b| !is_ascii_ident_part(b))
                .unwrap_or(rest.len());
            len = len.saturating_add(more);
            rest.get(more).copied()
        };
        // Go: `ch < utf8.RuneSelf && ch != '\\'`.
        if next.is_some_and(|b| b >= 0x80 || b == b'\\') {
            return None;
        }
        let value = self.text_token_value(start, start.saturating_add(len));
        self.advance(text_position(len));
        self.scanner_state.token_value = value;
        Some(window_identifier_token(window, len))
    }

    // Go: scanner/scanner.go:1484 scanIdentifier
    pub(crate) fn scan_identifier(
        &mut self,
        prefix_length: i32,
        variant: IdentifierVariant,
    ) -> bool {
        let start = self.scanner_state.pos;
        self.advance(prefix_length);
        let identifier_start = self.scanner_state.pos;
        let ch = self.char();
        // Fast path for simple ASCII identifiers
        if variant != IdentifierVariant::JSX
            && (is_ascii_letter(rune_to_char(ch)) || ch == '_' as i32 || ch == '$' as i32)
        {
            self.advance(1);
            let rest = self
                .text
                .as_bytes()
                .get(text_index(self.scanner_state.pos)..text_index(self.end))
                .unwrap_or_default();
            let len = rest
                .iter()
                .position(|&b| !is_ascii_ident_part(b))
                .unwrap_or(rest.len());
            self.advance(text_position(len));
            let ch = self.char();
            if ch < RUNE_SELF && ch != '\\' as i32 {
                self.scanner_state.token_value =
                    self.text_token_value(text_index(start), text_index(self.scanner_state.pos));
                return true;
            }
            self.scanner_state.pos = identifier_start;
        }
        let (mut ch, mut size) = self.char_and_size();
        if is_identifier_start(rune_to_char(ch)) {
            let mut language_variant = LanguageVariant::STANDARD;
            if variant == IdentifierVariant::JSX {
                language_variant = LanguageVariant::JSX;
            }
            loop {
                self.advance(size);
                (ch, size) = self.char_and_size();
                if !is_identifier_part_ex(rune_to_char(ch), language_variant) {
                    break;
                }
            }
            let mut value = self.text_between(start, self.scanner_state.pos).to_string();
            if ch == '\\' as i32 {
                let parts = self.scan_identifier_parts(variant);
                value.push_str(&parts);
            }
            self.set_token_value(&value);
            return true;
        }
        if ch == '\\' as i32
            && let Some(escaped) = self.scan_identifier_escape(
                |ch| is_identifier_start(rune_to_char(ch)),
                variant == IdentifierVariant::REG_EXP_GROUP_NAME,
            )
        {
            let mut value = self.text_between(start, identifier_start).to_string();
            value.push_str(&rune_to_string(escaped));
            let parts = self.scan_identifier_parts(variant);
            value.push_str(&parts);
            self.set_token_value(&value);
            return true;
        }
        false
    }

    // Go: scanner/scanner.go:1530 scanIdentifierParts
    pub(crate) fn scan_identifier_parts(&mut self, variant: IdentifierVariant) -> String {
        let mut sb = String::new();
        let mut start = self.scanner_state.pos;
        let mut language_variant = LanguageVariant::STANDARD;
        if variant == IdentifierVariant::JSX {
            language_variant = LanguageVariant::JSX;
        }
        loop {
            let (ch, size) = self.char_and_size();
            if is_identifier_part_ex(rune_to_char(ch), language_variant) {
                self.advance(size);
                continue;
            }
            if ch == '\\' as i32 {
                let escape_start = self.scanner_state.pos;
                if let Some(escaped) = self.scan_identifier_escape(
                    |ch| is_identifier_part_ex(rune_to_char(ch), language_variant),
                    variant == IdentifierVariant::REG_EXP_GROUP_NAME,
                ) {
                    sb.push_str(self.text_between(start, escape_start));
                    sb.push_str(&rune_to_string(escaped));
                    start = self.scanner_state.pos;
                    continue;
                }
            }
            break;
        }
        sb.push_str(self.text_between(start, self.scanner_state.pos));
        sb
    }

    // Go: scanner/scanner.go:1560 scanIdentifierEscape (ts#63996)
    // PORT: `(rune, bool)` returns `Option<i32>`.
    fn scan_identifier_escape(
        &mut self,
        is_valid: impl Fn(i32) -> bool,
        allow_surrogate_pair_escape: bool,
    ) -> Option<i32> {
        let escaped = self.peek_unicode_escape();
        if escaped >= 0 && is_valid(escaped) {
            return Some(self.scan_unicode_escape(true));
        }
        if allow_surrogate_pair_escape
            && self.char_at(2) != '{' as i32
            && is_high_surrogate(escaped.cast_unsigned())
        {
            // Unlike normal identifiers, group names in regular expressions, whether in Unicode mode or not,
            // accept \u HexLeadSurrogate \u HexTrailSurrogate as part of RegExpIdentifierName.
            // See https://github.com/tc39/ecma262/pull/1869 for the change.
            let saved_pos = self.scanner_state.pos;
            let saved_token_flags = self.scanner_state.token_flags;
            self.scan_unicode_escape(false);
            // scanLowSurrogateEscape also accepts the braced form used in string literals,
            // but RegExpIdentifierName does not allow it.
            if self.char_at(2) != '{' as i32
                && let Some(code_point) = self.scan_low_surrogate_escape(escaped)
                && is_valid(code_point)
            {
                return Some(code_point);
            }
            self.scanner_state.pos = saved_pos;
            self.scanner_state.token_flags = saved_token_flags;
        }
        None
    }

    // Go: scanner/scanner.go:1585 scanString
    // PORT: returns the token value. A plain string is a slice of the source
    // text (see `text_token_value`), so it needs no copy or intern. The
    // source text is in the port form (see `scanner_util::UNIT_MARKER`),
    // and the value is in the value form (`string_token_value`,
    // `scanner_util::value_form`): Go joins the bytes of the parts around an
    // escape, so the invalid bytes before and after a line continuation can
    // form one char.
    pub(crate) fn scan_string(&mut self) -> &'a str {
        let quote = self.char();
        if quote == '\'' as i32 {
            self.scanner_state.token_flags |= TokenFlags::SINGLE_QUOTE;
        }
        self.advance(1);
        // Fast path for simple strings without escape sequences.
        // `quote` is `"` or `'` here, so it fits in a byte.
        let quote_byte = u8::try_from(quote).unwrap_or(b'"');
        let from = text_index(self.scanner_state.pos);
        let rest = self.text.as_bytes().get(from..).unwrap_or_default();
        let str_len = memchr::memchr(quote_byte, rest);
        if str_len == Some(0) {
            self.advance(1);
            return "";
        }
        if let Some(len) = str_len
            && let Some(body) = rest.get(..len)
            && memchr::memchr3(b'\\', b'\r', b'\n', body).is_none()
        {
            self.advance(text_position(len).saturating_add(1));
            return self.string_token_value(from, from.saturating_add(len));
        }
        let mut sb = String::new();
        let mut start = self.scanner_state.pos;
        loop {
            let ch = self.char();
            if ch < 0 {
                sb.push_str(self.text_between(start, self.scanner_state.pos));
                self.scanner_state.token_flags |= TokenFlags::UNTERMINATED;
                self.error(diag::Unterminated_string_literal);
                break;
            }
            if ch == quote {
                sb.push_str(self.text_between(start, self.scanner_state.pos));
                self.advance(1);
                break;
            }
            if ch == '\\' as i32 {
                sb.push_str(self.text_between(start, self.scanner_state.pos));
                self.scan_escape_sequence_into(
                    EscapeSequenceScanningFlags::STRING
                        | EscapeSequenceScanningFlags::REPORT_ERRORS,
                    &mut sb,
                );
                start = self.scanner_state.pos;
                continue;
            }
            if ch == '\n' as i32 || ch == '\r' as i32 {
                sb.push_str(self.text_between(start, self.scanner_state.pos));
                self.scanner_state.token_flags |= TokenFlags::UNTERMINATED;
                self.error(diag::Unterminated_string_literal);
                break;
            }
            self.advance(1);
        }
        self.names.stored_text(&value_form(&sb))
    }

    /// The string value `text[from..to]`: the source slice in the value form,
    /// with the bytes of each WTF-8 surrogate fused into one unit (see
    /// `scanner_util::value_form`).
    // PORT: Go uses the slice as is. It holds the same Go bytes.
    fn string_token_value(&self, from: usize, to: usize) -> &'a str {
        if self.text_has_no_unit_marker {
            return self.text_token_value(from, to);
        }
        match value_form(self.text_slice(from, to)) {
            Cow::Borrowed(_) => self.text_token_value(from, to),
            Cow::Owned(value) => self.names.stored_text(&value),
        }
    }

    // Go: scanner/scanner.go:1637 scanTemplateAndSetTokenValue
    pub(crate) fn scan_template_and_set_token_value(
        &mut self,
        should_emit_invalid_escape_error: bool,
    ) -> SyntaxKind {
        let started_with_backtick = self.char() == '`' as i32;
        self.advance(1);
        let mut start = self.scanner_state.pos;
        // PORT: Go collects `parts` and joins them. This keeps one `String` of
        // the parts before `start`. When it stays empty (no escape and no
        // `\r`), the value is the source slice `text[start..value_end]`.
        let mut sb = String::new();
        let value_end;
        let token;
        loop {
            self.scan_ascii_while(|b: u8| b != b'`' && b != b'$' && b != b'\\' && b != b'\r');
            let ch = self.char();
            if ch < 0 || ch == '`' as i32 {
                value_end = self.scanner_state.pos;
                if ch == '`' as i32 {
                    self.advance(1);
                } else {
                    self.scanner_state.token_flags |= TokenFlags::UNTERMINATED;
                    self.error(diag::Unterminated_template_literal);
                }
                token = if started_with_backtick {
                    SyntaxKind::NoSubstitutionTemplateLiteral
                } else {
                    SyntaxKind::TemplateTail
                };
                break;
            }
            if ch == '$' as i32 && self.char_at(1) == '{' as i32 {
                value_end = self.scanner_state.pos;
                self.advance(2);
                token = if started_with_backtick {
                    SyntaxKind::TemplateHead
                } else {
                    SyntaxKind::TemplateMiddle
                };
                break;
            }
            if ch == '\\' as i32 {
                sb.push_str(self.text_between(start, self.scanner_state.pos));
                let flags = EscapeSequenceScanningFlags::STRING
                    | if should_emit_invalid_escape_error {
                        EscapeSequenceScanningFlags::REPORT_ERRORS
                    } else {
                        EscapeSequenceScanningFlags::default()
                    };
                self.scan_escape_sequence_into(flags, &mut sb);
                start = self.scanner_state.pos;
                continue;
            }
            // Speculated ECMAScript 6 Spec 11.8.6.1:
            // <CR><LF> and <CR> LineTerminatorSequences are normalized to <LF> for Template Values
            if ch == '\r' as i32 {
                sb.push_str(self.text_between(start, self.scanner_state.pos));
                self.advance(1);
                if self.char() == '\n' as i32 {
                    self.advance(1);
                }
                sb.push('\n');
                start = self.scanner_state.pos;
                continue;
            }
            self.advance(1);
        }
        if sb.is_empty() {
            self.scanner_state.token_value =
                self.string_token_value(text_index(start), text_index(value_end));
        } else {
            sb.push_str(self.text_between(start, value_end));
            self.set_token_value(&value_form(&sb));
        }
        token
    }

    // Go: scanner/scanner.go:1689 scanEscapeSequence
    // PORT: the `String` form of `scan_escape_sequence_into`, for regexp.rs.
    // The string and template scanners call `scan_escape_sequence_into`.
    pub(crate) fn scan_escape_sequence(&mut self, flags: EscapeSequenceScanningFlags) -> String {
        let mut out = String::new();
        self.scan_escape_sequence_into(flags, &mut out);
        out
    }

    // Go: scanner/scanner.go:1689 scanEscapeSequence
    // PORT: Go returns strings that can hold a CESU-8 lone surrogate
    // (`EncodeJSStringRune`). A Rust `String` cannot; `push_js_string_rune`
    // writes a valid-UTF-8 escape form instead (see
    // `scanner_util::UNIT_MARKER`).
    // PERF: appends the Go return value to `out` (the caller's builder) so a
    // common escape such as `\n` does not allocate a `String`.
    pub(crate) fn scan_escape_sequence_into(
        &mut self,
        flags: EscapeSequenceScanningFlags,
        out: &mut String,
    ) {
        let start = self.scanner_state.pos;
        self.advance(1);
        let ch = self.char();
        if ch < 0 {
            self.error(diag::Unexpected_end_of_text);
            return;
        }
        self.advance(1);
        // PORT: the Go `switch` with `fallthrough` from '0' to '1'..'3' to
        // '4'..'7' becomes one arm with the same checks in order.
        let c = rune_to_char(ch);
        match c {
            '0'..='7' => {
                // Although '0' preceding any digit is treated as LegacyOctalEscapeSequence,
                // '\08' should separately be interpreted as '\0' + '8'.
                if c == '0' && !is_digit(rune_to_char(self.char())) {
                    out.push('\x00');
                    return;
                }
                // '\01', '\011'
                if c <= '3' {
                    // '\1', '\17', '\177'
                    if is_octal_digit(rune_to_char(self.char())) {
                        self.advance(1);
                    }
                    // '\17', '\177'
                }
                // '\4', '\47' but not '\477'
                if is_octal_digit(rune_to_char(self.char())) {
                    self.advance(1);
                }
                // '\47'
                self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_ESCAPE;
                if flags.intersects(EscapeSequenceScanningFlags::REPORT_INVALID_ESCAPE_ERRORS) {
                    let code = parse_int_ignoring_error(
                        self.text_between(start.saturating_add(1), self.scanner_state.pos),
                        8,
                        32,
                    );
                    if flags.intersects(EscapeSequenceScanningFlags::REGULAR_EXPRESSION)
                        && !flags.intersects(EscapeSequenceScanningFlags::ATOM_ESCAPE)
                        && c != '0'
                    {
                        self.error_at(diag::Octal_escape_sequences_and_backreferences_are_not_allowed_in_a_character_class_If_this_was_intended_as_an_escape_sequence_use_the_syntax_0_instead, start, self.scanner_state.pos.saturating_sub(start), args![format!("\\x{:02x}", code)]);
                    } else {
                        self.error_at(
                            diag::Octal_escape_sequences_are_not_allowed_Use_the_syntax_0,
                            start,
                            self.scanner_state.pos.saturating_sub(start),
                            args![format!("\\x{:02x}", code)],
                        );
                    }
                    out.push(rune_to_char(i32::try_from(code).unwrap_or(-1)));
                    return;
                }
                out.push_str(self.text_between(start, self.scanner_state.pos));
            }
            '8' | '9' => {
                // the invalid '\8' and '\9'
                self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_ESCAPE;
                if flags.intersects(EscapeSequenceScanningFlags::REPORT_INVALID_ESCAPE_ERRORS) {
                    if flags.intersects(EscapeSequenceScanningFlags::REGULAR_EXPRESSION)
                        && !flags.intersects(EscapeSequenceScanningFlags::ATOM_ESCAPE)
                    {
                        self.error_at(
                            diag::Decimal_escape_sequences_and_backreferences_are_not_allowed_in_a_character_class,
                            start,
                            self.scanner_state.pos.saturating_sub(start),
                            Vec::new(),
                        );
                    } else {
                        self.error_at(
                            diag::Escape_sequence_0_is_not_allowed,
                            start,
                            self.scanner_state.pos.saturating_sub(start),
                            args![self.text_between(start, self.scanner_state.pos)],
                        );
                    }
                    out.push(c);
                    return;
                }
                out.push_str(self.text_between(start, self.scanner_state.pos));
            }
            'b' => out.push('\u{0008}'),
            't' => out.push('\t'),
            'n' => out.push('\n'),
            'v' => out.push('\u{000B}'),
            'f' => out.push('\u{000C}'),
            'r' => out.push('\r'),
            '\'' => out.push('\''),
            '"' => out.push('"'),
            'u' => {
                // '\uDDDD' and '\u{DDDDDD}'
                let extended = self.char() == '{' as i32;
                self.scanner_state.pos = self.scanner_state.pos.saturating_sub(2);
                let code_point = self.scan_unicode_escape(
                    flags.intersects(EscapeSequenceScanningFlags::REPORT_INVALID_ESCAPE_ERRORS),
                );
                if extended {
                    if !flags.intersects(EscapeSequenceScanningFlags::ALLOW_EXTENDED_UNICODE_ESCAPE)
                    {
                        self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_ESCAPE;
                        if flags
                            .intersects(EscapeSequenceScanningFlags::REPORT_INVALID_ESCAPE_ERRORS)
                        {
                            self.error_at(diag::Unicode_escape_sequences_are_only_available_when_the_Unicode_u_flag_or_the_Unicode_Sets_v_flag_is_set, start, self.scanner_state.pos.saturating_sub(start), Vec::new());
                        }
                    }
                    if code_point < 0 {
                        out.push_str(self.text_between(start, self.scanner_state.pos));
                        return;
                    }
                    // In string literals, a high surrogate \u{...} followed by a low
                    // surrogate escape forms a single code point, exactly as adjacent
                    // UTF-16 code units would in a JavaScript string.
                    if !flags.intersects(EscapeSequenceScanningFlags::REGULAR_EXPRESSION)
                        && is_high_surrogate(code_point.cast_unsigned())
                    {
                        if let Some(combined) = self.scan_low_surrogate_escape(code_point) {
                            out.push(rune_to_char(combined));
                            return;
                        }
                    }
                    push_js_string_rune(out, code_point.cast_unsigned());
                    return;
                }
                if code_point < 0 {
                    out.push_str(self.text_between(start, self.scanner_state.pos));
                    return;
                } else if is_high_surrogate(code_point.cast_unsigned()) {
                    if !flags.intersects(EscapeSequenceScanningFlags::REGULAR_EXPRESSION) {
                        // Combine \uHigh followed by any low surrogate escape (\uLow or
                        // \u{Low}) into a single code point in string literals, matching
                        // how adjacent UTF-16 code units pair in a JavaScript string.
                        if let Some(combined) = self.scan_low_surrogate_escape(code_point) {
                            out.push(rune_to_char(combined));
                            return;
                        }
                    } else if flags.intersects(EscapeSequenceScanningFlags::ANY_UNICODE_MODE)
                        && self.char() == '\\' as i32
                        && self.char_at(1) == 'u' as i32
                        && self.char_at(2) != '{' as i32
                    {
                        // In regex AnyUnicodeMode, combine \uHigh\uLow so scanClassRanges
                        // can compare the pair numerically. In non-unicode regex mode they
                        // are separate atoms, and extended \u{...} escapes never combine.
                        let saved_pos = self.scanner_state.pos;
                        let next_code_point =
                            self.scan_unicode_escape(flags.intersects(
                                EscapeSequenceScanningFlags::REPORT_INVALID_ESCAPE_ERRORS,
                            ));
                        if next_code_point >= 0 && is_low_surrogate(next_code_point.cast_unsigned())
                        {
                            out.push(rune_to_char(
                                surrogate_pair_to_code_point(
                                    code_point.cast_unsigned(),
                                    next_code_point.cast_unsigned(),
                                )
                                .cast_signed(),
                            ));
                            return;
                        }
                        self.scanner_state.pos = saved_pos;
                    }
                }
                // Lone surrogate: encode as CESU-8 so it survives losslessly. In a
                // non-unicode regex this also lets scanClassRanges compare it numerically.
                push_js_string_rune(out, code_point.cast_unsigned());
            }
            'x' => {
                // '\xDD'
                while self.scanner_state.pos < start.saturating_add(4) {
                    if !is_hex_digit(rune_to_char(self.char())) {
                        self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_ESCAPE;
                        if flags
                            .intersects(EscapeSequenceScanningFlags::REPORT_INVALID_ESCAPE_ERRORS)
                        {
                            self.error(diag::Hexadecimal_digit_expected);
                        }
                        out.push_str(self.text_between(start, self.scanner_state.pos));
                        return;
                    }
                    self.advance(1);
                }
                self.scanner_state.token_flags |= TokenFlags::HEX_ESCAPE;
                let escaped_value = parse_int_ignoring_error(
                    self.text_between(start.saturating_add(2), self.scanner_state.pos),
                    16,
                    32,
                );
                out.push(rune_to_char(i32::try_from(escaped_value).unwrap_or(-1)));
            }
            '\r' | '\n' => {
                // when encountering a LineContinuation (i.e. a backslash and a line terminator sequence),
                // the line terminator is interpreted to be "the empty code unit sequence".
                if c == '\r' && self.char() == '\n' as i32 {
                    self.advance(1);
                }
                // Go: `case '\r'` falls through to `case '\n'` and returns "".
            }
            _ => {
                // ch was read as a single byte; for multi-byte UTF-8 characters,
                // we need to decode the full rune and advance past all its bytes.
                let mut c = c;
                if ch >= RUNE_SELF {
                    self.scanner_state.pos = self.scanner_state.pos.saturating_sub(1); // back up past the single-byte advance
                    let (r, size) =
                        utf8_decode_rune_in_string(self.text, text_index(self.scanner_state.pos));
                    c = rune_to_char(r);
                    self.advance(size);
                }
                // LineContinuation: a backslash followed by a line terminator is "the empty code unit sequence".
                if c == '\u{2028}' || c == '\u{2029}' {
                    return;
                }
                if flags.intersects(EscapeSequenceScanningFlags::ANY_UNICODE_MODE)
                    || flags.intersects(EscapeSequenceScanningFlags::REGULAR_EXPRESSION)
                        && !flags.intersects(EscapeSequenceScanningFlags::ANNEX_B)
                        && is_identifier_part(c)
                {
                    self.error_at(
                        diag::This_character_cannot_be_escaped_in_a_regular_expression,
                        start,
                        self.scanner_state.pos.saturating_sub(start),
                        Vec::new(),
                    );
                }
                // PORT: writes the port form of the rune (see
                // `scanner_util::UNIT_MARKER`). An invalid source byte
                // decodes as RuneError, and Go returns "�" too.
                push_js_string_rune(out, c as u32);
            }
        }
    }

    // Go: scanner/scanner.go:1854 scanUnicodeEscape
    // Known to be at \u
    pub(crate) fn scan_unicode_escape(&mut self, should_emit_invalid_escape_error: bool) -> i32 {
        self.advance(2);
        let start = self.scanner_state.pos;
        let extended = self.char() == '{' as i32;
        let hex_digits;
        if extended {
            self.advance(1);
            hex_digits = self.scan_hex_digits(1, true, false);
        } else {
            self.scanner_state.token_flags |= TokenFlags::UNICODE_ESCAPE;
            hex_digits = self.scan_hex_digits(4, false, false);
        }
        if hex_digits.is_empty() {
            self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_ESCAPE;
            if should_emit_invalid_escape_error {
                self.error(diag::Hexadecimal_digit_expected);
            }
            return -1;
        }
        let hex_value = parse_int_ignoring_error(&hex_digits, 16, 32);
        if extended {
            let mut is_invalid_extended_escape = false;
            if hex_value > 0x10FFFF {
                if should_emit_invalid_escape_error {
                    self.error_at(
                        diag::An_extended_Unicode_escape_value_must_be_between_0x0_and_0x10FFFF_inclusive,
                        start.saturating_add(1),
                        self.scanner_state.pos.saturating_sub(start).saturating_sub(1),
                        Vec::new(),
                    );
                }
                is_invalid_extended_escape = true;
            }
            if self.scanner_state.pos >= self.end {
                if should_emit_invalid_escape_error {
                    self.error(diag::Unexpected_end_of_text);
                }
                is_invalid_extended_escape = true;
            } else if self.char() == '}' as i32 {
                self.advance(1);
            } else {
                if should_emit_invalid_escape_error {
                    self.error(diag::Unterminated_Unicode_escape_sequence);
                }
                is_invalid_extended_escape = true;
            }
            if is_invalid_extended_escape {
                self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_ESCAPE;
                return -1;
            }
            self.scanner_state.token_flags |= TokenFlags::EXTENDED_UNICODE_ESCAPE;
        }
        // A 32-bit parse: at most `i32::MAX`.
        i32::try_from(hex_value).unwrap_or(i32::MAX)
    }

    // Go: scanner/scanner.go:1911 scanLowSurrogateEscape
    // scanLowSurrogateEscape attempts to consume a low-surrogate Unicode escape
    // (either '\uLow' or '\u{Low}') immediately following an already-scanned high
    // surrogate and combine them into a single supplementary code point. This
    // mirrors how adjacent UTF-16 code units form a surrogate pair in a JavaScript
    // string, regardless of which escape syntax produced each half. On success it
    // returns the combined code point and true; otherwise it restores the scanner
    // position and returns false.
    // PORT: `(rune, bool)` returns `Option<i32>`.
    pub(crate) fn scan_low_surrogate_escape(&mut self, high: i32) -> Option<i32> {
        if self.char() != '\\' as i32 || self.char_at(1) != 'u' as i32 {
            return None;
        }
        let saved_pos = self.scanner_state.pos;
        let saved_token_flags = self.scanner_state.token_flags;
        // Speculatively scan the escape with diagnostics suppressed: if it isn't a
        // low surrogate we rewind below, and the caller re-scans the same escape and
        // reports any error then, so reporting here would duplicate diagnostics.
        let low = self.scan_unicode_escape(false);
        if low >= 0 && is_low_surrogate(low.cast_unsigned()) {
            return Some(
                surrogate_pair_to_code_point(high.cast_unsigned(), low.cast_unsigned())
                    .cast_signed(),
            );
        }
        self.scanner_state.pos = saved_pos;
        self.scanner_state.token_flags = saved_token_flags;
        None
    }

    // Go: scanner/scanner.go:1931 peekUnicodeEscape
    // Current character is known to be a backslash. Check for Unicode escape of the form '\uXXXX'
    // or '\u{XXXXXX}' and return code point value if valid Unicode escape is found. Otherwise return -1.
    pub(crate) fn peek_unicode_escape(&mut self) -> i32 {
        if self.char_at(1) == 'u' as i32 {
            let save_pos = self.scanner_state.pos;
            let save_token_flags = self.scanner_state.token_flags;
            let code_point = self.scan_unicode_escape(false);
            self.scanner_state.pos = save_pos;
            self.scanner_state.token_flags = save_token_flags;
            return code_point;
        }
        -1
    }

    // Go: scanner/scanner.go:1943 scanNumber
    pub(crate) fn scan_number(&mut self) -> SyntaxKind {
        let mut start = self.scanner_state.pos;
        let fixed_part;
        if self.char() == '0' as i32 {
            self.advance(1);
            if self.char() == '_' as i32 {
                self.scanner_state.token_flags |=
                    TokenFlags::CONTAINS_SEPARATOR | TokenFlags::CONTAINS_INVALID_SEPARATOR;
                self.error_at(
                    diag::Numeric_separators_are_not_allowed_here,
                    self.scanner_state.pos,
                    1,
                    Vec::new(),
                );
                self.scanner_state.pos = start;
                fixed_part = self.scan_number_fragment();
            } else {
                let (digits, is_octal) = self.scan_digits();
                if digits.is_empty() {
                    // The "0" at `start`.
                    fixed_part = NumberFragment {
                        prefix: String::new(),
                        start,
                        end: start.saturating_add(1),
                    };
                } else if !is_octal {
                    self.scanner_state.token_flags |= TokenFlags::CONTAINS_LEADING_ZERO;
                    fixed_part = NumberFragment {
                        prefix: digits,
                        start,
                        end: start,
                    };
                } else {
                    let val = parse_int_ignoring_error(&digits, 8, 64);
                    self.set_token_value(&val.to_string());
                    self.scanner_state.token_flags |= TokenFlags::OCTAL;
                    let with_minus = self.scanner_state.token == SyntaxKind::MinusToken;
                    let literal = format!("{}0o{:o}", if with_minus { "-" } else { "" }, val);
                    if with_minus {
                        start = start.saturating_sub(1);
                    }
                    self.error_at(
                        diag::Octal_literals_are_not_allowed_Use_the_syntax_0,
                        start,
                        self.scanner_state.pos.saturating_sub(start),
                        args![literal],
                    );
                    return SyntaxKind::NumericLiteral;
                }
            }
        } else {
            fixed_part = self.scan_number_fragment();
        }
        let fixed_part_end = self.scanner_state.pos;
        let mut fractional_part = None;
        let mut exponent_preamble = (0, 0);
        let mut exponent_part = None;
        if self.char() == '.' as i32 {
            self.advance(1);
            fractional_part = Some(self.scan_number_fragment());
        }
        let mut end = self.scanner_state.pos;
        if self.char() == 'E' as i32 || self.char() == 'e' as i32 {
            self.advance(1);
            self.scanner_state.token_flags |= TokenFlags::SCIENTIFIC;
            if self.char() == '+' as i32 || self.char() == '-' as i32 {
                self.advance(1);
            }
            let start_numeric_part = self.scanner_state.pos;
            let part = self.scan_number_fragment();
            if part.is_empty() {
                self.error(diag::Digit_expected);
            } else {
                exponent_preamble = (text_index(end), text_index(start_numeric_part));
                end = self.scanner_state.pos;
                exponent_part = Some(part);
            }
        }
        if self
            .scanner_state
            .token_flags
            .intersects(TokenFlags::CONTAINS_SEPARATOR)
        {
            let mut value = String::new();
            fixed_part.push_to(&self.text, &mut value);
            if let Some(part) = fractional_part.filter(|part| !part.is_empty()) {
                value.push('.');
                part.push_to(&self.text, &mut value);
            }
            if let Some(part) = exponent_part {
                value.push_str(self.text_slice(exponent_preamble.0, exponent_preamble.1));
                part.push_to(&self.text, &mut value);
            }
            self.set_token_value(&value);
        } else {
            self.scanner_state.token_value =
                self.text_token_value(text_index(start), text_index(end));
        }
        if self
            .scanner_state
            .token_flags
            .intersects(TokenFlags::CONTAINS_LEADING_ZERO)
        {
            self.error_at(
                diag::Decimals_with_leading_zeros_are_not_allowed,
                start,
                self.scanner_state.pos.saturating_sub(start),
                Vec::new(),
            );
            self.set_token_value(&js_number_string(self.scanner_state.token_value));
            return SyntaxKind::NumericLiteral;
        }
        let result;
        if fixed_part_end == self.scanner_state.pos {
            result = self.scan_big_int_suffix();
        } else {
            self.set_token_value(&js_number_string(self.scanner_state.token_value));
            result = SyntaxKind::NumericLiteral;
        }
        let (ch, _) = self.char_and_size();
        if is_identifier_start(rune_to_char(ch)) {
            let id_start = self.scanner_state.pos;
            let id = self.scan_identifier_parts(IdentifierVariant::STANDARD);
            if result != SyntaxKind::BigIntLiteral
                && id.len() == 1
                && self.text.as_bytes().get(text_index(id_start)) == Some(&b'n')
            {
                if self
                    .scanner_state
                    .token_flags
                    .intersects(TokenFlags::SCIENTIFIC)
                {
                    self.error_at(
                        diag::A_bigint_literal_cannot_use_exponential_notation,
                        start,
                        self.scanner_state.pos.saturating_sub(start),
                        Vec::new(),
                    );
                    return result;
                }
                if fixed_part_end < id_start {
                    self.error_at(
                        diag::A_bigint_literal_must_be_an_integer,
                        start,
                        self.scanner_state.pos.saturating_sub(start),
                        Vec::new(),
                    );
                    return result;
                }
            }
            self.error_at(
                diag::An_identifier_or_keyword_cannot_immediately_follow_a_numeric_literal,
                id_start,
                self.scanner_state.pos.saturating_sub(id_start),
                Vec::new(),
            );
            self.scanner_state.pos = id_start;
        }
        result
    }

    // Go: scanner/scanner.go:2043 scanNumberFragment
    // PORT: returns a `NumberFragment` so a fragment without separators
    // needs no `String`.
    pub(crate) fn scan_number_fragment(&mut self) -> NumberFragment {
        let mut start = self.scanner_state.pos;
        let mut allow_separator = false;
        let mut is_previous_token_separator = false;
        let mut result = String::new();
        loop {
            let before = self.scanner_state.pos;
            self.scan_ascii_while(|b: u8| b.is_ascii_digit());
            if self.scanner_state.pos > before {
                allow_separator = true;
                is_previous_token_separator = false;
            }
            let ch = self.char();
            if ch == '_' as i32 {
                self.scanner_state.token_flags |= TokenFlags::CONTAINS_SEPARATOR;
                if allow_separator {
                    allow_separator = false;
                    is_previous_token_separator = true;
                    result.push_str(self.text_between(start, self.scanner_state.pos));
                } else {
                    self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_SEPARATOR;
                    if is_previous_token_separator {
                        self.error_at(
                            diag::Multiple_consecutive_numeric_separators_are_not_permitted,
                            self.scanner_state.pos,
                            1,
                            Vec::new(),
                        );
                    } else {
                        self.error_at(
                            diag::Numeric_separators_are_not_allowed_here,
                            self.scanner_state.pos,
                            1,
                            Vec::new(),
                        );
                    }
                }
                self.advance(1);
                start = self.scanner_state.pos;
                continue;
            }
            break;
        }
        if is_previous_token_separator {
            self.scanner_state.token_flags |= TokenFlags::CONTAINS_INVALID_SEPARATOR;
            self.error_at(
                diag::Numeric_separators_are_not_allowed_here,
                self.scanner_state.pos.saturating_sub(1),
                1,
                Vec::new(),
            );
        }
        NumberFragment {
            prefix: result,
            start,
            end: self.scanner_state.pos,
        }
    }

    // Go: scanner/scanner.go:2089 scanDigits
    // PORT: returns an owned `String` (Go returns a substring of the text).
    pub(crate) fn scan_digits(&mut self) -> (String, bool) {
        let start = self.scanner_state.pos;
        let mut is_octal = true;
        while is_digit(rune_to_char(self.char())) {
            if !is_octal_digit(rune_to_char(self.char())) {
                is_octal = false;
            }
            self.advance(1);
        }
        (
            self.text_between(start, self.scanner_state.pos).to_string(),
            is_octal,
        )
    }

    // Go: scanner/scanner.go:2101 scanHexDigits
    pub(crate) fn scan_hex_digits(
        &mut self,
        min_count: i32,
        scan_as_many_as_possible: bool,
        can_have_separators: bool,
    ) -> &'a str {
        let mut digit_count = 0;
        let start = self.scanner_state.pos;
        let mut allow_separator = false;
        let mut is_previous_token_separator = false;
        while digit_count < min_count || scan_as_many_as_possible {
            let ch = self.char();
            if is_hex_digit(rune_to_char(ch)) {
                allow_separator = can_have_separators;
                is_previous_token_separator = false;
                digit_count = digit_count.saturating_add(1);
            } else if can_have_separators && ch == '_' as i32 {
                self.scanner_state.token_flags |= TokenFlags::CONTAINS_SEPARATOR;
                if allow_separator {
                    allow_separator = false;
                    is_previous_token_separator = true;
                } else if is_previous_token_separator {
                    self.error_at(
                        diag::Multiple_consecutive_numeric_separators_are_not_permitted,
                        self.scanner_state.pos,
                        1,
                        Vec::new(),
                    );
                } else {
                    self.error_at(
                        diag::Numeric_separators_are_not_allowed_here,
                        self.scanner_state.pos,
                        1,
                        Vec::new(),
                    );
                }
            } else {
                break;
            }
            self.advance(1);
        }
        if is_previous_token_separator {
            self.error_at(
                diag::Numeric_separators_are_not_allowed_here,
                self.scanner_state.pos.saturating_sub(1),
                1,
                Vec::new(),
            );
        }
        if digit_count < min_count {
            return "";
        }
        let original = self.text_between(start, self.scanner_state.pos);
        // PORT: Go allocates `hexDigitCache` on first use; the Rust map is
        // always allocated. The lookup borrows the text; the key is copied
        // and the digits interned only on a miss.
        if let Some(&cached) = self.hex_digit_cache.get(original) {
            cached
        } else {
            let mut digits = original.to_string();
            if self
                .scanner_state
                .token_flags
                .intersects(TokenFlags::CONTAINS_SEPARATOR)
            {
                digits = digits.replace('_', "");
            }
            digits = digits.to_ascii_lowercase(); // standardize hex literals to lowercase
            let digits = self.names.stored_text(&digits);
            self.hex_digit_cache.insert(original.into(), digits);
            digits
        }
    }

    // Go: scanner/scanner.go:2150 scanBinaryOrOctalDigits
    pub(crate) fn scan_binary_or_octal_digits(&mut self, base: i32) -> String {
        let mut sb = String::new();
        let mut allow_separator = false;
        let mut is_previous_token_separator = false;
        loop {
            let ch = self.char();
            if is_digit(rune_to_char(ch)) && ch.saturating_sub('0' as i32) < base {
                sb.push(rune_to_char(ch));
                allow_separator = true;
                is_previous_token_separator = false;
            } else if ch == '_' as i32 {
                self.scanner_state.token_flags |= TokenFlags::CONTAINS_SEPARATOR;
                if allow_separator {
                    allow_separator = false;
                    is_previous_token_separator = true;
                } else if is_previous_token_separator {
                    self.error_at(
                        diag::Multiple_consecutive_numeric_separators_are_not_permitted,
                        self.scanner_state.pos,
                        1,
                        Vec::new(),
                    );
                } else {
                    self.error_at(
                        diag::Numeric_separators_are_not_allowed_here,
                        self.scanner_state.pos,
                        1,
                        Vec::new(),
                    );
                }
            } else {
                break;
            }
            self.advance(1);
        }
        if is_previous_token_separator {
            self.error_at(
                diag::Numeric_separators_are_not_allowed_here,
                self.scanner_state.pos.saturating_sub(1),
                1,
                Vec::new(),
            );
        }
        sb
    }

    // Go: scanner/scanner.go:2181 scanBigIntSuffix
    pub(crate) fn scan_big_int_suffix(&mut self) -> SyntaxKind {
        if self.char() == 'n' as i32 {
            let mut value = format!("{}n", self.scanner_state.token_value);
            if self
                .scanner_state
                .token_flags
                .intersects(TokenFlags::BINARY_OR_OCTAL_SPECIFIER)
            {
                // PORT: `crate::jsnum::parse_pseudo_big_int` strips the trailing
                // `n` that Go `ParsePseudoBigInt` also ignores.
                value = if self.charge(crate::jsnum::steps_of_big_int(&value)) {
                    crate::jsnum::parse_pseudo_big_int(&value) + "n"
                } else {
                    "0n".to_string()
                };
            }
            self.set_token_value(&value);
            self.advance(1);
            return SyntaxKind::BigIntLiteral;
        }
        // PORT: a canonical integer keeps its token value, as Go's
        // `jsnum` round trip would give the same text.
        let token_value = self.scanner_state.token_value;
        if is_canonical_js_integer(token_value) {
            return SyntaxKind::NumericLiteral;
        }
        // PORT: Go allocates `numberCache` on first use; the Rust map is
        // always allocated.
        if let Some(&cached) = self.number_cache.get(token_value) {
            self.scanner_state.token_value = cached;
        } else {
            // Go: `if tokenValue == s.tokenValue { tokenValue = s.tokenValue }`
            // only shares the string memory; the value is the same.
            let value = self.names.stored_text(&js_number_string(token_value));
            self.number_cache.insert(token_value, value);
            self.scanner_state.token_value = value;
        }
        SyntaxKind::NumericLiteral
    }

    // Go: scanner/scanner.go:2206 scanInvalidCharacter
    pub(crate) fn scan_invalid_character(&mut self) {
        let (_, size) = self.char_and_size();
        self.error_at(
            diag::Invalid_character,
            self.scanner_state.pos,
            size,
            Vec::new(),
        );
        self.advance(size);
        self.scanner_state.token = SyntaxKind::Unknown;
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::{is_canonical_js_integer, js_number_string};
    use crate::frontend::scanner::{IdentifierVariant, new_scanner};
    use crate::scanner_util::get_identifier_token;

    /// scanintern1: where `scan_ascii_identifier` takes a name, it gives what
    /// `scan_identifier` and `get_identifier_token` give from the same state
    /// (kind, end and token value). Names of 1 to 40 bytes (keywords too),
    /// each byte kind before each kind of stop, at offsets that put the name
    /// across the 16-byte window, with the scan end at, after and before the
    /// name's end.
    #[test]
    fn ascii_identifier_fast_path_matches_scan_identifier() {
        let mut names: Vec<String> = ["as", "if", "of", "type", "async", "constructor", "x"]
            .map(String::from)
            .to_vec();
        for len in 1..=40 {
            let name: String = (0..len)
                .map(|i| char::from(b"aZ_$9qB0zA"[(i * 7 + len) % 10]))
                .collect();
            if name.as_bytes()[0].is_ascii_digit() {
                continue;
            }
            names.push(name);
        }
        // Every keyword and its near misses (longer, shorter, other case,
        // other last byte, 12 bytes): `window_identifier_token`.
        for &(keyword, _) in crate::frontend::scanner::TEXT_TO_KEYWORD {
            let last = keyword.len() - 1;
            names.push(keyword.to_string());
            names.push(format!("{keyword}s"));
            names.push(keyword[..last].to_string());
            names.push(keyword.to_uppercase());
            names.push(format!("{}z", &keyword[..last]));
            names.push(format!("{keyword:a<12}"));
        }
        names.push("instanceof1".to_string());
        names.push("\u{e9}t\u{e9}".to_string());
        names.push("9lives".to_string());
        let stops = ["", " ", "(", "\\u0061", "\u{e9}", "\u{2028}", "-x", "#"];
        let interner = crate::core::Names::for_tests();
        let mut taken = 0;
        for name in &names {
            for stop in stops {
                for pad in 0..18 {
                    let text = format!("{}{name}{stop} tail of the text", " ".repeat(pad));
                    let pad = i32::try_from(pad).unwrap();
                    let name_end = pad + i32::try_from(name.len()).unwrap();
                    let text_end = i32::try_from(text.len()).unwrap();
                    for end in [text_end, name_end + 1, name_end, name_end - 1] {
                        if end < pad {
                            continue;
                        }
                        let mut fast = new_scanner(&interner);
                        fast.set_text(&text);
                        fast.end = end;
                        fast.scanner_state.pos = pad;
                        let Some(kind) = fast.scan_ascii_identifier() else {
                            assert_eq!(fast.scanner_state.pos, pad, "{text:?} {end}");
                            continue;
                        };
                        taken += 1;
                        let mut slow = new_scanner(&interner);
                        slow.set_text(&text);
                        slow.end = end;
                        slow.scanner_state.pos = pad;
                        assert!(slow.scan_identifier(0, IdentifierVariant::STANDARD));
                        let want = get_identifier_token(slow.scanner_state.token_value);
                        assert_eq!(kind, want, "{text:?} {end}");
                        assert_eq!(
                            fast.scanner_state.pos, slow.scanner_state.pos,
                            "{text:?} {end}"
                        );
                        assert_eq!(
                            fast.scanner_state.token_value, slow.scanner_state.token_value,
                            "{text:?} {end}"
                        );
                    }
                }
            }
        }
        assert!(taken > 1000, "{taken}");
    }

    #[test]
    fn canonical_integers_round_trip() {
        let samples = (0..1_000_000u64)
            .chain((0..1000u64).map(|i| 999_999_999_999_999 - i * 7_919_007_919))
            .map(|n| n.to_string())
            .chain(["00", "01", "1e3", "0x10", "", "1234567890123456"].map(String::from));
        for text in samples {
            if is_canonical_js_integer(&text) {
                assert_eq!(js_number_string(&text), text);
            }
        }
        assert!(!is_canonical_js_integer("01"));
        assert!(!is_canonical_js_integer("1234567890123456"));
    }
}
