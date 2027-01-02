//! `Scanner`, its state and token reads, and the character reads the scans use.
//! The token value is a text of `Scanner::names`.

use crate::core::Names;
use crate::frontend::prelude::*;
use submilli_tsc_core::budget::{Bound, Counter};
use submilli_tsc_core::failure::InternalError;
use submilli_tsc_core::flag_set;
use submilli_tsc_core::hashing::KeyedHashMap;
use submilli_tsc_core::int_enum;

// Go: scanner/scanner.go:21 identifierVariant (ts#63996)
int_enum!(IdentifierVariant, i32 {
    STANDARD = 0; // identifierVariantStandard
    JSX = 1; // identifierVariantJSX
    REG_EXP_GROUP_NAME = 2; // identifierVariantRegExpGroupName
});

flag_set!(EscapeSequenceScanningFlags, i32 {
    STRING = 1 << 0; // EscapeSequenceScanningFlagsString
    REPORT_ERRORS = 1 << 1; // EscapeSequenceScanningFlagsReportErrors
    REGULAR_EXPRESSION = 1 << 2; // EscapeSequenceScanningFlagsRegularExpression
    ANNEX_B = 1 << 3; // EscapeSequenceScanningFlagsAnnexB
    ANY_UNICODE_MODE = 1 << 4; // EscapeSequenceScanningFlagsAnyUnicodeMode
    ATOM_ESCAPE = 1 << 5; // EscapeSequenceScanningFlagsAtomEscape
    REPORT_INVALID_ESCAPE_ERRORS = (1 << 2) | (1 << 1); // EscapeSequenceScanningFlagsReportInvalidEscapeErrors
    ALLOW_EXTENDED_UNICODE_ESCAPE = (1 << 0) | (1 << 4); // EscapeSequenceScanningFlagsAllowExtendedUnicodeEscape
});

/// Go `ErrorCallback func(diagnostic *diagnostics.Message, start, length int, args ...any)`.
pub type ErrorCallback =
    Box<dyn FnMut(&'static crate::diagnostics::Message, i32, i32, Vec<String>)>;

// ---------------------------------------------------------------------------
// Scanner
// ---------------------------------------------------------------------------

/// Go `scanner.ScannerState`.
// PORT: `commentDirectives` is a Go slice header. Go `Rewind` restores its
// length, and later appends overwrite the shared backing array after that
// length. Here the backing array is `Scanner.comment_directives` and the
// state keeps only the length (`comment_directives_len`). Go `SetText` starts
// a nil slice, which shares no array with a state saved before it; `set_text`
// keeps the `Vec`, so a caller that rewinds to such a state saves the `Vec`
// too (`parse_js_doc_comment`, issue #49). `tokenValue` is a
// slice of the scanned text or a text of the scanner's `Names`, so the state
// is `Copy`.
#[derive(Clone, Copy, Debug)]
pub struct ScannerState<'a> {
    /// Current position in text (and ending position of current token)
    pub pos: i32,
    /// Starting position of current token including preceding whitespace
    pub full_start_pos: i32,
    /// Starting position of non-whitespace part of current token
    pub token_start: i32,
    /// Kind of current token
    pub token: SyntaxKind,
    /// Parsed value of current token
    pub token_value: &'a str,
    /// Flags for current token
    pub token_flags: TokenFlags,
    pub comment_directives_len: usize,
    /// Leading asterisks to skip when scanning types inside JSDoc. Should be 0 outside JSDoc
    pub skip_js_doc_leading_asterisks: i32,
}

impl Default for ScannerState<'_> {
    fn default() -> Self {
        ScannerState {
            pos: 0,
            full_start_pos: 0,
            token_start: 0,
            token: SyntaxKind::Unknown,
            token_value: "",
            token_flags: TokenFlags::NONE,
            comment_directives_len: 0,
            skip_js_doc_leading_asterisks: 0,
        }
    }
}

/// Go `scanner.Scanner`.
// PORT: the Go embedded `ScannerState` is the field `scanner_state`.
// `comment_directives` is the backing array of the Go `commentDirectives`
// slice (see `ScannerState`). The scanner borrows its text (`'a`): a parse
// borrows the file text for the parse (textleak1).
pub struct Scanner<'a> {
    /// Where a token value that is no slice of the text lives (Go strings
    /// are shared immutable values, so `Mark`/`Rewind` copy them for free).
    pub(crate) names: &'a Names,
    pub(crate) text: &'a str,
    pub(crate) end: i32,
    pub(crate) on_error: Option<ErrorCallback>,
    pub(crate) skip_trivia: bool,
    pub(crate) scanner_state: ScannerState<'a>,

    // PORT: maps a token value to its interned `jsnum` string, so a hit
    // needs no second intern lookup.
    // Keyed (D-069, I-016): the keys of these caches are texts of the
    // source, which can choose colliding ones; nothing walks them.
    pub(crate) number_cache: KeyedHashMap<&'a str, &'a str>,
    // PORT: values (and `hex_number_cache` keys) are texts of `names`, like
    // Go strings, so a cache hit needs no allocation or clone. The
    // `hex_digit_cache` key is looked up by `&str` and owned only on a miss.
    pub(crate) hex_number_cache: KeyedHashMap<&'a str, &'a str>,
    pub(crate) hex_digit_cache: KeyedHashMap<Box<str>, &'a str>,

    pub(crate) comment_directives: Vec<CommentDirective>,

    /// True when the caller of `set_text` found no `UNIT_MARKER` in
    /// the text (`scan_text_for_unit_markers`, kept by `set_prefix_text` and
    /// `restore_text`). Every slice of such a
    /// text is its own value form, so a string token value needs no
    /// `value_form` scan. `set_text` makes it false.
    pub(crate) text_has_no_unit_marker: bool,
}

// Go: scanner/scanner.go:225 defaultScanner
pub(crate) fn default_scanner(names: &Names) -> Scanner<'_> {
    // Using a function rather than a global is intentional; this function is
    // inlined as pure code (zeroing + moves), whereas a global requires write
    // barriers since the memory is mutable.
    Scanner {
        names,
        text: "",
        end: 0,
        on_error: None,
        skip_trivia: true,
        scanner_state: ScannerState::default(),
        number_cache: KeyedHashMap::with_hasher(names.keys().clone()),
        hex_number_cache: KeyedHashMap::with_hasher(names.keys().clone()),
        hex_digit_cache: KeyedHashMap::with_hasher(names.keys().clone()),
        comment_directives: Vec::new(),
        text_has_no_unit_marker: false,
    }
}

// Go: scanner/scanner.go:232 NewScanner
pub fn new_scanner(names: &Names) -> Scanner<'_> {
    default_scanner(names)
}

impl<'a> Scanner<'a> {
    // Go: scanner/scanner.go:237 Reset
    pub fn reset(&mut self) {
        let mut fresh = default_scanner(self.names);
        // Go `cleared`: the caches keep their capacity.
        std::mem::swap(&mut fresh.number_cache, &mut self.number_cache);
        std::mem::swap(&mut fresh.hex_number_cache, &mut self.hex_number_cache);
        std::mem::swap(&mut fresh.hex_digit_cache, &mut self.hex_digit_cache);
        fresh.number_cache.clear();
        fresh.hex_number_cache.clear();
        fresh.hex_digit_cache.clear();
        *self = fresh;
    }
}

impl<'a> Scanner<'a> {
    // Go: scanner/scanner.go:252 Text
    pub fn text(&self) -> &'a str {
        self.text
    }

    // Go: scanner/scanner.go:256 Token
    pub fn token(&self) -> SyntaxKind {
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:260 TokenFlags
    pub fn token_flags(&self) -> TokenFlags {
        self.scanner_state.token_flags
    }

    // Go: scanner/scanner.go:264 TokenFullStart
    pub fn token_full_start(&self) -> i32 {
        self.scanner_state.full_start_pos
    }

    // Go: scanner/scanner.go:268 TokenStart
    pub fn token_start(&self) -> i32 {
        self.scanner_state.token_start
    }

    // Go: scanner/scanner.go:272 TokenEnd
    pub fn token_end(&self) -> i32 {
        self.scanner_state.pos
    }

    // Go: scanner/scanner.go:276 TokenText
    // PORT: a slice of the text (`'a`), like the Go substring, so a caller
    // can keep it after the next scan.
    pub fn token_text(&self) -> &'a str {
        self.text_between(self.scanner_state.token_start, self.scanner_state.pos)
    }

    // Go: scanner/scanner.go:280 TokenValue
    pub fn token_value(&self) -> &'a str {
        self.scanner_state.token_value
    }

    /// Go `s.text[start:end]` as a token value. A slice of the text needs
    /// no interning: like a Go substring, it shares the text.
    #[inline]
    pub(crate) fn text_token_value(&self, start: usize, end: usize) -> &'a str {
        self.text_slice(start, end)
    }

    /// Go `s.text[start:end]`. The scans keep their positions on char
    /// boundaries within the text, so the slice exists; a range that does
    /// not is a broken invariant (Go would panic), latched as an internal
    /// error, and reads as "".
    #[inline]
    pub(crate) fn text_slice(&self, start: usize, end: usize) -> &'a str {
        match self.text.get(start..end) {
            Some(text) => text,
            None => self.text_slice_failed(start, end),
        }
    }

    /// `text_slice` with the positions of the scan.
    #[inline]
    pub(crate) fn text_between(&self, start: i32, end: i32) -> &'a str {
        self.text_slice(text_index(start), text_index(end))
    }

    #[cold]
    #[inline(never)]
    fn text_slice_failed(&self, start: usize, end: usize) -> &'a str {
        let _ = self.names.budget().fail(InternalError::new(format!(
            "scanner: text range {start}..{end} is not in its text of {} bytes",
            self.text.len()
        )));
        ""
    }

    /// Go `s.pos += n`. A text is at most `i32::MAX` bytes (`set_text`)
    /// and a scan moves at most past its end by a few bytes, so the sum
    /// never saturates in a scan; if it did, the position would stay past
    /// the end, where every read gives the end of the text.
    #[inline]
    pub(crate) fn advance(&mut self, n: i32) {
        self.scanner_state.pos = self.scanner_state.pos.saturating_add(n);
    }

    /// Go `s.tokenValue = value`.
    // PORT: interns the value in `names`.
    pub(crate) fn set_token_value(&mut self, value: &str) {
        self.scanner_state.token_value = self.names.stored_text(value);
    }

    // Go: scanner/scanner.go:284 TokenRange
    pub fn token_range(&self) -> TextRange {
        TextRange::new(self.scanner_state.token_start, self.scanner_state.pos)
    }

    // Go: scanner/scanner.go:288 CommentDirectives
    pub fn comment_directives(&self) -> &[CommentDirective] {
        // The length is one the `Vec` had: `process_comment_directive` sets
        // it after a push, and a rewind restores an earlier one.
        self.comment_directives
            .get(..self.scanner_state.comment_directives_len)
            .unwrap_or_default()
    }

    // Go: scanner/scanner.go:292 Mark
    pub fn mark(&self) -> ScannerState<'a> {
        self.scanner_state
    }

    // Go: scanner/scanner.go:296 Rewind
    pub fn rewind(&mut self, state: ScannerState<'a>) {
        self.scanner_state = state;
    }

    // Go: scanner/scanner.go:300 ResetPos
    pub fn reset_pos(&mut self, pos: i32) {
        // Go panics: a caller passed no position. The scan goes on at the
        // end of the text.
        let pos = if pos < 0 {
            let _ = self.names.budget().fail(InternalError::new(
                "Cannot reset token state to negative position",
            ));
            self.end
        } else {
            pos
        };
        self.scanner_state.pos = pos;
        self.scanner_state.full_start_pos = pos;
        self.scanner_state.token_start = pos;
    }

    // Go: scanner/scanner.go:309 ResetTokenState
    pub fn reset_token_state(&mut self, pos: i32) {
        self.reset_pos(pos);
        self.scanner_state.token = SyntaxKind::Unknown;
        self.scanner_state.token_value = "";
        self.scanner_state.token_flags = TokenFlags::NONE;
    }

    // Go: scanner/scanner.go:316 SetSkipJSDocLeadingAsterisks
    pub fn set_skip_js_doc_leading_asterisks(&mut self, skip: bool) {
        // A count of nested JSDoc type scans, far from either end of `i32`.
        let count = &mut self.scanner_state.skip_js_doc_leading_asterisks;
        *count = if skip {
            count.saturating_add(1)
        } else {
            count.saturating_sub(1)
        };
    }

    // Go: scanner/scanner.go:324 SetSkipTrivia
    pub fn set_skip_trivia(&mut self, skip: bool) {
        self.skip_trivia = skip;
    }

    // Go: scanner/scanner.go:328 HasUnicodeEscape
    pub fn has_unicode_escape(&self) -> bool {
        self.scanner_state
            .token_flags
            .intersects(TokenFlags::UNICODE_ESCAPE)
    }

    // Go: scanner/scanner.go:332 HasExtendedUnicodeEscape
    pub fn has_extended_unicode_escape(&self) -> bool {
        self.scanner_state
            .token_flags
            .intersects(TokenFlags::EXTENDED_UNICODE_ESCAPE)
    }

    // Go: scanner/scanner.go:336 HasPrecedingLineBreak
    pub fn has_preceding_line_break(&self) -> bool {
        self.scanner_state
            .token_flags
            .intersects(TokenFlags::PRECEDING_LINE_BREAK)
    }

    // Go: scanner/scanner.go:340 HasPrecedingJSDocComment
    pub fn has_preceding_js_doc_comment(&self) -> bool {
        self.scanner_state
            .token_flags
            .intersects(TokenFlags::PRECEDING_JS_DOC_COMMENT)
    }

    // Go: scanner/scanner.go:344 HasPrecedingJSDocLeadingAsterisks
    pub fn has_preceding_js_doc_leading_asterisks(&self) -> bool {
        self.scanner_state
            .token_flags
            .intersects(TokenFlags::PRECEDING_JS_DOC_LEADING_ASTERISKS)
    }

    // Go: scanner/scanner.go:348 HasPrecedingJSDocWithDeprecatedTag
    pub fn has_preceding_js_doc_with_deprecated_tag(&self) -> bool {
        self.scanner_state
            .token_flags
            .intersects(TokenFlags::PRECEDING_JS_DOC_WITH_DEPRECATED)
    }

    // Go: scanner/scanner.go:352 HasPrecedingJSDocWithSeeOrLink
    pub fn has_preceding_js_doc_with_see_or_link(&self) -> bool {
        self.scanner_state
            .token_flags
            .intersects(TokenFlags::PRECEDING_JS_DOC_WITH_SEE_OR_LINK)
    }

    // Go: scanner/scanner.go:358 scanJSDocCommentForTags
    // scanJSDocCommentForTags scans a JSDoc comment for @deprecated, @see, and @link tags,
    // setting the appropriate token flags. Called during scanning when a JSDoc comment is detected.
    // PORT: Go takes `commentText string` (a slice of `s.text`). This takes the
    // slice bounds so the text can be read while the flags change.
    pub(crate) fn scan_js_doc_comment_for_tags(&mut self, comment_start: i32, comment_end: i32) {
        let mut comment_text: &str = self.text_between(comment_start, comment_end);
        loop {
            // Go `strings.IndexByte`: memchr does the same vectorized byte scan.
            // An ASCII `@` is a char of its own, so the rest after it is a
            // `str`.
            let Some((_, rest)) = memchr::memchr(b'@', comment_text.as_bytes())
                .and_then(|i| comment_text.split_at_checked(i.saturating_add(1)))
            else {
                return;
            };
            comment_text = rest;
            let flags = &mut self.scanner_state.token_flags;
            if !flags.intersects(TokenFlags::PRECEDING_JS_DOC_WITH_DEPRECATED)
                && has_js_doc_tag(comment_text, &["deprecated"])
            {
                *flags |= TokenFlags::PRECEDING_JS_DOC_WITH_DEPRECATED;
            }
            if !flags.intersects(TokenFlags::PRECEDING_JS_DOC_WITH_SEE_OR_LINK)
                && has_js_doc_tag(comment_text, &["see", "link", "linkcode", "linkplain"])
            {
                *flags |= TokenFlags::PRECEDING_JS_DOC_WITH_SEE_OR_LINK;
            }
            if (*flags
                & (TokenFlags::PRECEDING_JS_DOC_WITH_DEPRECATED
                    | TokenFlags::PRECEDING_JS_DOC_WITH_SEE_OR_LINK))
                == (TokenFlags::PRECEDING_JS_DOC_WITH_DEPRECATED
                    | TokenFlags::PRECEDING_JS_DOC_WITH_SEE_OR_LINK)
            {
                return;
            }
        }
    }
}

// Go: scanner/scanner.go:380 hasJSDocTag
// hasJSDocTag reports whether text starts with one of the given tag names followed
// by a valid JSDoc tag terminator (whitespace, '}', '*', or end-of-string).
pub(crate) fn has_js_doc_tag(text: &str, tags: &[&str]) -> bool {
    for tag in tags {
        if !text.starts_with(tag) {
            continue;
        }
        let Some(&ch) = text.as_bytes().get(tag.len()) else {
            return true;
        };
        if ch == b' ' || ch == b'\t' || ch == b'\n' || ch == b'\r' || ch == b'}' || ch == b'*' {
            return true;
        }
    }
    false
}

impl<'a> Scanner<'a> {
    // Go: scanner/scanner.go:396 SetText
    /// Charges `steps` of a token's scan to the program's work, past those that
    /// every token has (`Parser::charge_token`), and tells whether it goes on
    /// (HRD-002, D-2112).
    pub(super) fn charge(&self, steps: usize) -> bool {
        let steps = u64::try_from(steps).unwrap_or(u64::MAX);
        self.names
            .budget()
            .charge(Counter::ProgramWork, steps)
            .is_ok()
    }

    // PORT: positions are `i32`, so a text longer than `i32::MAX` bytes
    // (Go's `int` holds it) is past the `SourceTextBytes` limit (D-070),
    // which latches; the scanner then reads an empty text, as it does after
    // any failure (`stopped`).
    pub fn set_text(&mut self, text: &'a str) {
        let len = u64::try_from(text.len()).unwrap_or(u64::MAX);
        let admitted = self
            .names
            .budget()
            .check(Bound::SourceTextBytes, len)
            .is_ok();
        let (text, end) = match i32::try_from(text.len()) {
            Ok(end) if admitted => (text, end),
            _ => ("", 0),
        };
        self.text = text;
        self.end = end;
        self.scanner_state = ScannerState::default();
        self.text_has_no_unit_marker = false;
    }

    /// Scans the text of the last `set_text` once for `UNIT_MARKER`
    /// (`contains_unit_marker`); without one, its string token values are
    /// slices of the text with no `value_form` scan.
    // PERF: parsefast2. Go uses the slice as is. The parser checks its
    // whole text once; other scanners keep the scan of each value.
    pub fn scan_text_for_unit_markers(&mut self) {
        self.text_has_no_unit_marker = !crate::scanner_util::contains_unit_marker(self.text);
    }

    /// `set_text` of `text`, which keeps what `scan_text_for_unit_markers`
    /// found when `text` is a prefix of the current text in memory (the
    /// same start, no more bytes): a prefix of a text without markers has
    /// none. The JSDoc parse scans such a cut of the file.
    pub fn set_prefix_text(&mut self, text: &'a str) {
        let is_prefix =
            std::ptr::eq(text.as_ptr(), self.text.as_ptr()) && text.len() <= self.text.len();
        let keep = is_prefix && self.text_has_no_unit_marker;
        self.set_text(text);
        self.text_has_no_unit_marker = keep;
    }

    /// The text and what is known of its unit markers, for
    /// `restore_text`.
    #[must_use]
    pub fn text_state(&self) -> ScannerText<'a> {
        ScannerText {
            text: self.text,
            has_no_unit_marker: self.text_has_no_unit_marker,
        }
    }

    /// `set_text` of a text that `text_state` gave, with what was known of
    /// its unit markers.
    pub fn restore_text(&mut self, saved: ScannerText<'a>) {
        self.set_text(saved.text);
        self.text_has_no_unit_marker = saved.has_no_unit_marker;
    }

    /// True once the program's budget holds a failure, a limit or an
    /// internal error (D-070). Not in Go. From then on a scan gives only the
    /// end of the text (`stop_at_end`), so a parse that met the failure, a
    /// limit of its nesting for one, finishes at once, also where a
    /// speculation rewinds to an earlier token; the program boundary
    /// publishes nothing of it.
    #[inline]
    pub(crate) fn stopped(&self) -> bool {
        self.names.budget().failure().is_some()
    }

    /// The end-of-file token at the end of the text: what a scan gives once
    /// the scanner is `stopped`.
    #[cold]
    pub(crate) fn stop_at_end(&mut self) -> SyntaxKind {
        let end = self.end;
        let state = &mut self.scanner_state;
        state.pos = end;
        state.full_start_pos = end;
        state.token_start = end;
        state.token = SyntaxKind::EndOfFile;
        state.token_value = "";
        state.token_flags = TokenFlags::NONE;
        SyntaxKind::EndOfFile
    }

    // Go: scanner/scanner.go:402 SetOnError
    pub fn set_on_error(&mut self, error_callback: Option<ErrorCallback>) {
        self.on_error = error_callback;
    }

    // Go: scanner/scanner.go:421 error
    pub(crate) fn error(&mut self, diagnostic: &'static crate::diagnostics::Message) {
        self.error_at(diagnostic, self.scanner_state.pos, 0, Vec::new());
    }

    // Go: scanner/scanner.go:425 errorAt
    pub(crate) fn error_at(
        &mut self,
        diagnostic: &'static crate::diagnostics::Message,
        pos: i32,
        length: i32,
        args: Vec<String>,
    ) {
        if let Some(on_error) = self.on_error.as_mut() {
            on_error(diagnostic, pos, length, args);
        }
    }

    // Go: scanner/scanner.go:434 char
    // NOTE: even though this returns a rune, it only decodes the current byte.
    // It must be checked against utf8.RuneSelf to verify that a call to charAndSize
    // is not needed.
    // PORT: `end <= text.len()` always, so `get` fails only where Go would
    // also be past the end; it drops the panic path from the hot loop.
    #[inline]
    pub(crate) fn char(&self) -> i32 {
        if self.scanner_state.pos < self.end
            && let Some(&b) = self.text.as_bytes().get(text_index(self.scanner_state.pos))
        {
            return i32::from(b);
        }
        -1
    }

    // Go: scanner/scanner.go:442 charAt
    // NOTE: this returns a rune, but only decodes the byte at the offset.
    #[inline]
    pub(crate) fn char_at(&self, offset: i32) -> i32 {
        let i = self.scanner_state.pos.saturating_add(offset);
        if i < self.end
            && let Some(&b) = self.text.as_bytes().get(text_index(i))
        {
            return i32::from(b);
        }
        -1
    }

    // Go: scanner/scanner.go:449 charAndSize
    pub(crate) fn char_and_size(&mut self) -> (i32, i32) {
        // Fast path: a single ASCII byte. The vast majority of source bytes are
        // ASCII; handling them here avoids constructing a string slice header and
        // calling the non-inlined utf8.DecodeRuneInString on every byte.
        let pos = text_index(self.scanner_state.pos);
        if self.scanner_state.pos < self.end
            && let Some(&b) = self.text.as_bytes().get(pos)
            && i32::from(b) < RUNE_SELF
        {
            return (i32::from(b), 1);
        }
        utf8_decode_rune_in_string(self.text, pos)
    }

    /// The position of the first `*/` at or after `pos`, and the position
    /// after the last line break before it, when the text up to it is
    /// ASCII. `None` sends the multi-line comment scan to its byte loop.
    pub(super) fn ascii_comment_end(&self) -> Option<(i32, Option<i32>)> {
        let bytes = self.rest_bytes();
        let close = memchr::memmem::find(bytes, b"*/")?;
        let body = bytes.get(..close)?;
        if !body.is_ascii() {
            return None;
        }
        let pos = self.scanner_state.pos;
        // Offsets within the text, which is at most `i32::MAX` bytes.
        let line_start = memchr::memrchr2(b'\n', b'\r', body)
            .map(|i| pos.saturating_add(text_position(i)).saturating_add(1));
        Some((pos.saturating_add(text_position(close)), line_start))
    }

    /// The bytes from the position to the end of the text: empty at or
    /// past the end.
    #[inline]
    fn rest_bytes(&self) -> &'a [u8] {
        self.text
            .as_bytes()
            .get(text_index(self.scanner_state.pos)..text_index(self.end))
            .unwrap_or_default()
    }

    /// The length of the single-line comment body at `pos`, up to the next
    /// `\n` or `\r` or the end, when that body is ASCII. `None` sends the
    /// single-line comment scan to its byte loop.
    pub(super) fn ascii_line_comment_len(&self) -> Option<i32> {
        let rest = self.rest_bytes();
        let body = rest
            .get(..memchr::memchr2(b'\n', b'\r', rest).unwrap_or(rest.len()))
            .unwrap_or(rest);
        body.is_ascii().then_some(text_position(body.len()))
    }

    // Go: scanner/scanner.go:464 scanASCIIWhile
    // scanASCIIWhile advances s.pos over the longest run of ASCII bytes for which
    // pred returns true. It stops at end-of-text, the first non-ASCII byte, or the
    // first byte where pred is false.
    pub(crate) fn scan_ascii_while(&mut self, pred: impl Fn(u8) -> bool) {
        let text = self.rest_bytes();
        let run = text
            .iter()
            .position(|&b| i32::from(b) >= RUNE_SELF || !pred(b))
            .unwrap_or(text.len());
        self.advance(text_position(run));
    }
}

/// A position of the scan as an index into its text. Positions are never
/// negative in a scan; Go's -1 (no position) maps past every text, where
/// `get` finds nothing.
#[inline]
#[must_use]
pub fn text_index(pos: i32) -> usize {
    usize::try_from(pos).unwrap_or(usize::MAX)
}

/// A length or an offset within a scanned text as a position. A text is at
/// most `i32::MAX` bytes (`set_text`), so this does not saturate on one.
#[inline]
#[must_use]
pub fn text_position(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

/// The text of a scanner and whether it is known to hold no unit marker:
/// what `Scanner::restore_text` restores.
#[derive(Clone, Copy, Debug)]
pub struct ScannerText<'a> {
    text: &'a str,
    has_no_unit_marker: bool,
}
