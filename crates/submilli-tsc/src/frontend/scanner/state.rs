//! `Scanner`, its state and token reads, and the character reads the scans use.
//! The token value is a text of `Scanner::names`.

use crate::core::Names;
use crate::flags_macros::go_enum;
use crate::flags_macros::go_flags;
use crate::frontend::prelude::*;

// Go: scanner/scanner.go:21 identifierVariant (ts#63996)
go_enum!(IdentifierVariant, i32 {
    STANDARD = 0; // identifierVariantStandard
    JSX = 1; // identifierVariantJSX
    REG_EXP_GROUP_NAME = 2; // identifierVariantRegExpGroupName
});

go_flags!(EscapeSequenceScanningFlags, i32 {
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
    pub(crate) number_cache: FxHashMap<&'a str, &'a str>,
    // PORT: values (and `hex_number_cache` keys) are texts of `names`, like
    // Go strings, so a cache hit needs no allocation or clone. The
    // `hex_digit_cache` key is looked up by `&str` and owned only on a miss.
    pub(crate) hex_number_cache: FxHashMap<&'a str, &'a str>,
    pub(crate) hex_digit_cache: FxHashMap<Box<str>, &'a str>,

    pub(crate) comment_directives: Vec<CommentDirective>,

    /// True when the caller of `set_text` found no `GO_STRING_MARKER` in
    /// the text (`set_text_has_no_go_string_marker`). Every slice of such a
    /// text is its own value form, so a string token value needs no
    /// `go_value` scan. `set_text` makes it false.
    pub(crate) text_has_no_go_string_marker: bool,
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
        number_cache: FxHashMap::default(),
        hex_number_cache: FxHashMap::default(),
        hex_digit_cache: FxHashMap::default(),
        comment_directives: Vec::new(),
        text_has_no_go_string_marker: false,
    }
}

// Go: scanner/scanner.go:232 NewScanner
pub fn new_scanner(names: &Names) -> Scanner<'_> {
    default_scanner(names)
}

impl<'a> Scanner<'a> {
    // Go: scanner/scanner.go:237 Reset
    pub fn reset(&mut self) {
        let number_cache = cleared(std::mem::take(&mut self.number_cache));
        let hex_number_cache = cleared(std::mem::take(&mut self.hex_number_cache));
        let hex_digit_cache = cleared(std::mem::take(&mut self.hex_digit_cache));
        *self = default_scanner(self.names);
        self.number_cache = number_cache;
        self.hex_number_cache = hex_number_cache;
        self.hex_digit_cache = hex_digit_cache;
    }
}

// Go: scanner/scanner.go:247 cleared
pub(crate) fn cleared<K, V>(mut m: FxHashMap<K, V>) -> FxHashMap<K, V> {
    m.clear();
    m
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
        &self.text[self.scanner_state.token_start as usize..self.scanner_state.pos as usize]
    }

    // Go: scanner/scanner.go:280 TokenValue
    pub fn token_value(&self) -> &'a str {
        self.scanner_state.token_value
    }

    /// Go `s.text[start:end]` as a token value. A slice of the text needs
    /// no interning: like a Go substring, it shares the text.
    #[inline]
    pub(crate) fn text_token_value(&self, start: usize, end: usize) -> &'a str {
        &self.text[start..end]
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
        &self.comment_directives[..self.scanner_state.comment_directives_len]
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
        if pos < 0 {
            panic!("Cannot reset token state to negative position");
        }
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
        if skip {
            self.scanner_state.skip_js_doc_leading_asterisks += 1;
        } else {
            self.scanner_state.skip_js_doc_leading_asterisks += -1;
        }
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
        let mut comment_text: &str = &self.text[comment_start as usize..comment_end as usize];
        loop {
            // Go `strings.IndexByte`: memchr does the same vectorized byte scan.
            let Some(i) = memchr::memchr(b'@', comment_text.as_bytes()) else {
                return;
            };
            comment_text = &comment_text[i + 1..];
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
        if text.len() == tag.len() {
            return true;
        }
        let ch = text.as_bytes()[tag.len()];
        if ch == b' ' || ch == b'\t' || ch == b'\n' || ch == b'\r' || ch == b'}' || ch == b'*' {
            return true;
        }
    }
    false
}

impl<'a> Scanner<'a> {
    // Go: scanner/scanner.go:396 SetText
    pub fn set_text(&mut self, text: &'a str) {
        self.text = text;
        self.end = self.text.len() as i32;
        self.scanner_state = ScannerState::default();
        self.text_has_no_go_string_marker = false;
    }

    /// Tells the scanner that the text of the last `set_text` holds no
    /// `GO_STRING_MARKER` (`contains_go_string_marker`), so its string
    /// token values are slices of the text with no `go_value` scan.
    // PERF: parsefast2. Go uses the slice as is. The parser checks its
    // whole text once; other scanners keep the scan of each value.
    pub fn set_text_has_no_go_string_marker(&mut self, value: bool) {
        debug_assert!(!value || !crate::scanner_util::contains_go_string_marker(self.text));
        self.text_has_no_go_string_marker = value;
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
            && let Some(&b) = self.text.as_bytes().get(self.scanner_state.pos as usize)
        {
            return i32::from(b);
        }
        -1
    }

    // Go: scanner/scanner.go:442 charAt
    // NOTE: this returns a rune, but only decodes the byte at the offset.
    #[inline]
    pub(crate) fn char_at(&self, offset: i32) -> i32 {
        let i = self.scanner_state.pos + offset;
        if i < self.end
            && let Some(&b) = self.text.as_bytes().get(i as usize)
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
        if self.scanner_state.pos < self.end {
            let b = self.text.as_bytes()[self.scanner_state.pos as usize];
            if i32::from(b) < RUNE_SELF {
                return (i32::from(b), 1);
            }
        }
        utf8_decode_rune_in_string(&self.text, self.scanner_state.pos as usize)
    }

    /// The position of the first `*/` at or after `pos`, and the position
    /// after the last line break before it, when the text up to it is
    /// ASCII. `None` sends the multi-line comment scan to its byte loop.
    pub(crate) fn ascii_comment_end(&self) -> Option<(i32, Option<i32>)> {
        let start = self.scanner_state.pos as usize;
        let bytes = &self.text.as_bytes()[start..self.end as usize];
        let close = memchr::memmem::find(bytes, b"*/")?;
        let body = &bytes[..close];
        if !body.is_ascii() {
            return None;
        }
        let line_start = memchr::memrchr2(b'\n', b'\r', body).map(|i| (start + i + 1) as i32);
        Some(((start + close) as i32, line_start))
    }

    /// The length of the single-line comment body at `pos`, up to the next
    /// `\n` or `\r` or the end, when that body is ASCII. `None` sends the
    /// single-line comment scan to its byte loop.
    pub(crate) fn ascii_line_comment_len(&self) -> Option<i32> {
        let rest = &self.text.as_bytes()[self.scanner_state.pos as usize..self.end as usize];
        let body = &rest[..memchr::memchr2(b'\n', b'\r', rest).unwrap_or(rest.len())];
        body.is_ascii().then_some(body.len() as i32)
    }

    // Go: scanner/scanner.go:464 scanASCIIWhile
    // scanASCIIWhile advances s.pos over the longest run of ASCII bytes for which
    // pred returns true. It stops at end-of-text, the first non-ASCII byte, or the
    // first byte where pred is false.
    pub(crate) fn scan_ascii_while(&mut self, pred: impl Fn(u8) -> bool) {
        let text = &self.text.as_bytes()[self.scanner_state.pos as usize..self.end as usize];
        let mut i = 0usize;
        while i < text.len() {
            let b = text[i];
            if i32::from(b) >= RUNE_SELF || !pred(b) {
                break;
            }
            i += 1;
        }
        self.scanner_state.pos += i as i32;
    }
}
