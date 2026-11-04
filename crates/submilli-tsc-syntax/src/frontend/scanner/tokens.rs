//! `scan`, comment directives, the rescans, and JSDoc tokens.

use super::regexp::RegExpParser;
use super::regexp::RegularExpressionFlags;
use super::regexp::char_code_to_reg_exp_flag;
use crate::frontend::prelude::*;
use crate::frontend::scanner::IdentifierVariant;
use crate::frontend::scanner::Scanner;
use crate::frontend::scanner::rune_to_char;
use crate::frontend::scanner::state::{text_index, text_position};
use crate::frontend::scanner::utf8_decode_last_rune_in_string;
use crate::frontend::scanner::utf8_decode_rune_in_string;
use submilli_tsc_core::failure::InternalError;
use submilli_tsc_core::hashing::KeyedHashMap;

impl<'a> Scanner<'a> {
    /// Go `s.errorAt` passed as the `reportError` callback of
    /// `scanConflictMarkerTrivia`.
    // PORT: split borrow of `text` and `on_error`, so the Go method value can
    // be passed while the text is read.
    pub(crate) fn scan_conflict_marker_trivia_at_pos(&mut self) -> i32 {
        let text: &str = &self.text;
        let on_error = &mut self.on_error;
        let mut report =
            |diagnostic: &'static crate::diagnostics::Message, pos: i32, length: i32| {
                if let Some(on_error) = on_error.as_mut() {
                    on_error(diagnostic, pos, length, Vec::new());
                }
            };
        let end = scan_conflict_marker_trivia(
            text,
            text_index(self.scanner_state.pos),
            Some(&mut report),
        );
        text_position(end)
    }

    // Go: scanner/scanner.go:477 Scan
    pub fn scan(&mut self) -> SyntaxKind {
        if self.stopped() {
            return self.stop_at_end();
        }
        self.scanner_state.full_start_pos = self.scanner_state.pos;
        self.scanner_state.token_flags = TokenFlags::NONE;
        // PORT: label for `continue` through the `'sw` block.
        'scan: loop {
            let ch = self.char();
            self.scanner_state.token_start = self.scanner_state.pos;

            // PORT: Go `switch ch` with `break` leaving the switch is the
            // labeled block `'sw`. `char()` returns a byte or -1, so the
            // cases match on `u8`; -1 goes to the default case.
            'sw: {
                match u8::try_from(ch).ok() {
                    Some(b'\t' | 0x0B | 0x0C | b' ') => {
                        self.advance(1);
                        if self.skip_trivia {
                            // PORT: skips the rest of the run here instead of
                            // one byte per `'scan` pass; the result is the same.
                            self.scan_ascii_while(|b| matches!(b, b'\t' | 0x0B | 0x0C | b' '));
                            continue 'scan;
                        }
                        loop {
                            let (ch, size) = self.char_and_size();
                            if !is_white_space_single_line(rune_to_char(ch)) {
                                break;
                            }
                            self.advance(size);
                        }
                        self.scanner_state.token = SyntaxKind::WhitespaceTrivia;
                    }
                    Some(b'\n' | b'\r') => {
                        self.scanner_state.token_flags |= TokenFlags::PRECEDING_LINE_BREAK;
                        if self.skip_trivia {
                            self.advance(1);
                            self.scan_ascii_while(|b| b == b' ' || (b'\t'..=b'\r').contains(&b));
                            continue 'scan;
                        }
                        if ch == i32::from(b'\r') && self.char_at(1) == i32::from(b'\n') {
                            self.advance(2);
                        } else {
                            self.advance(1);
                        }
                        self.scanner_state.token = SyntaxKind::NewLineTrivia;
                    }
                    Some(b'!') => {
                        if self.char_at(1) == i32::from(b'=') {
                            if self.char_at(2) == i32::from(b'=') {
                                self.advance(3);
                                self.scanner_state.token = SyntaxKind::ExclamationEqualsEqualsToken;
                            } else {
                                self.advance(2);
                                self.scanner_state.token = SyntaxKind::ExclamationEqualsToken;
                            }
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::ExclamationToken;
                        }
                    }
                    Some(b'"' | b'\'') => {
                        self.scanner_state.token_value = self.scan_string();
                        self.scanner_state.token = SyntaxKind::StringLiteral;
                    }
                    Some(b'`') => {
                        self.scanner_state.token = self.scan_template_and_set_token_value(
                            false, /*shouldEmitInvalidEscapeError*/
                        );
                    }
                    Some(b'%') => {
                        if self.char_at(1) == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::PercentEqualsToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::PercentToken;
                        }
                    }
                    Some(b'&') => {
                        let next = self.char_at(1);
                        if next == i32::from(b'&') {
                            if self.char_at(2) == i32::from(b'=') {
                                self.advance(3);
                                self.scanner_state.token =
                                    SyntaxKind::AmpersandAmpersandEqualsToken;
                            } else {
                                self.advance(2);
                                self.scanner_state.token = SyntaxKind::AmpersandAmpersandToken;
                            }
                        } else if next == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::AmpersandEqualsToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::AmpersandToken;
                        }
                    }
                    Some(b'(') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::OpenParenToken;
                    }
                    Some(b')') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::CloseParenToken;
                    }
                    Some(b'*') => {
                        let next = self.char_at(1);
                        if next == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::AsteriskEqualsToken;
                        } else if next == i32::from(b'*') {
                            if self.char_at(2) == i32::from(b'=') {
                                self.advance(3);
                                self.scanner_state.token = SyntaxKind::AsteriskAsteriskEqualsToken;
                            } else {
                                self.advance(2);
                                self.scanner_state.token = SyntaxKind::AsteriskAsteriskToken;
                            }
                        } else {
                            self.advance(1);
                            if self.scanner_state.skip_js_doc_leading_asterisks != 0
                                && !self
                                    .scanner_state
                                    .token_flags
                                    .intersects(TokenFlags::PRECEDING_JS_DOC_LEADING_ASTERISKS)
                                && self
                                    .scanner_state
                                    .token_flags
                                    .intersects(TokenFlags::PRECEDING_LINE_BREAK)
                            {
                                self.scanner_state.token_flags |=
                                    TokenFlags::PRECEDING_JS_DOC_LEADING_ASTERISKS;
                                continue 'scan;
                            }
                            self.scanner_state.token = SyntaxKind::AsteriskToken;
                        }
                    }
                    Some(b'+') => {
                        let next = self.char_at(1);
                        if next == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::PlusEqualsToken;
                        } else if next == i32::from(b'+') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::PlusPlusToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::PlusToken;
                        }
                    }
                    Some(b',') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::CommaToken;
                    }
                    Some(b'-') => {
                        let next = self.char_at(1);
                        if next == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::MinusEqualsToken;
                        } else if next == i32::from(b'-') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::MinusMinusToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::MinusToken;
                        }
                    }
                    Some(b'.') => {
                        let next = self.char_at(1);
                        if is_digit(rune_to_char(next)) {
                            self.scanner_state.token = self.scan_number();
                        } else if next == i32::from(b'.') && self.char_at(2) == i32::from(b'.') {
                            self.advance(3);
                            self.scanner_state.token = SyntaxKind::DotDotDotToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::DotToken;
                        }
                    }
                    Some(b'/') => {
                        // Single-line comment
                        if self.char_at(1) == i32::from(b'/') {
                            self.advance(2);

                            // PORT: fast path for an ASCII comment; the loop
                            // below gives the same result byte by byte.
                            if let Some(len) = self.ascii_line_comment_len() {
                                self.advance(len);
                            }
                            loop {
                                self.scan_ascii_while(|b| b != b'\n' && b != b'\r');
                                let (ch1, size) = self.char_and_size();
                                if size == 0 || is_line_break(rune_to_char(ch1)) {
                                    break;
                                }
                                self.advance(size);
                            }

                            self.process_comment_directive(
                                self.scanner_state.token_start,
                                self.scanner_state.pos,
                                false,
                            );

                            if self.skip_trivia {
                                continue 'scan;
                            }
                            self.scanner_state.token = SyntaxKind::SingleLineCommentTrivia;
                            return self.scanner_state.token;
                        }
                        // Multi-line comment
                        if self.char_at(1) == i32::from(b'*') {
                            self.advance(2);
                            let is_js_doc = self.char() == i32::from(b'*')
                                && self.char_at(1) != i32::from(b'/');

                            let mut comment_closed = false;
                            let mut last_line_start = self.scanner_state.token_start;
                            // PORT: fast path for an ASCII comment; the loop
                            // below gives the same result byte by byte.
                            if let Some((close, line_start)) = self.ascii_comment_end() {
                                if let Some(line_start) = line_start {
                                    last_line_start = line_start;
                                    self.scanner_state.token_flags |=
                                        TokenFlags::PRECEDING_LINE_BREAK;
                                }
                                self.scanner_state.pos = close.saturating_add(2);
                                comment_closed = true;
                            }
                            while !comment_closed {
                                self.scan_ascii_while(|b| b != b'*' && b != b'\n' && b != b'\r');
                                let (ch1, size) = self.char_and_size();
                                if size == 0 {
                                    break;
                                }

                                if ch1 == i32::from(b'*') && self.char_at(1) == i32::from(b'/') {
                                    self.advance(2);
                                    comment_closed = true;
                                    break;
                                }

                                self.advance(size);

                                if is_line_break(rune_to_char(ch1)) {
                                    last_line_start = self.scanner_state.pos;
                                    self.scanner_state.token_flags |=
                                        TokenFlags::PRECEDING_LINE_BREAK;
                                }
                            }

                            if is_js_doc {
                                self.scanner_state.token_flags |=
                                    TokenFlags::PRECEDING_JS_DOC_COMMENT;
                                self.scan_js_doc_comment_for_tags(
                                    self.scanner_state.token_start,
                                    self.scanner_state.pos,
                                );
                            }

                            self.process_comment_directive(
                                last_line_start,
                                self.scanner_state.pos,
                                true,
                            );

                            if !comment_closed {
                                self.error(diag::Asterisk_Slash_expected);
                            }

                            if self.skip_trivia {
                                continue 'scan;
                            }

                            if !comment_closed {
                                self.scanner_state.token_flags |= TokenFlags::UNTERMINATED;
                            }
                            self.scanner_state.token = SyntaxKind::MultiLineCommentTrivia;
                            return self.scanner_state.token;
                        }
                        if self.char_at(1) == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::SlashEqualsToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::SlashToken;
                        }
                    }
                    Some(b'0'..=b'9') => {
                        if ch == i32::from(b'0') {
                            if self.char_at(1) == i32::from(b'X')
                                || self.char_at(1) == i32::from(b'x')
                            {
                                let start = self.scanner_state.pos;
                                self.advance(2);
                                let mut digits = self.scan_hex_digits(1, true, true);
                                if digits.is_empty() {
                                    self.error(diag::Hexadecimal_digit_expected);
                                    digits = "0";
                                }
                                if let Some(&cached_value) = self.hex_number_cache.get(digits) {
                                    self.scanner_state.token_value = cached_value;
                                } else {
                                    let (start, end) =
                                        (text_index(start), text_index(self.scanner_state.pos));
                                    let raw_text = self.text_slice(start, end);
                                    let value = if raw_text.strip_prefix("0x") == Some(digits) {
                                        // Go `s.tokenValue = rawText` shares the text.
                                        self.text_token_value(start, end)
                                    } else {
                                        self.names.stored_text(&format!("0x{digits}"))
                                    };
                                    self.scanner_state.token_value = value;
                                    self.hex_number_cache.insert(digits, value);
                                }
                                self.scanner_state.token_flags |= TokenFlags::HEX_SPECIFIER;
                                self.scanner_state.token = self.scan_big_int_suffix();
                                break 'sw;
                            }
                            if self.char_at(1) == i32::from(b'B')
                                || self.char_at(1) == i32::from(b'b')
                            {
                                self.advance(2);
                                let mut digits = self.scan_binary_or_octal_digits(2);
                                if digits.is_empty() {
                                    self.error(diag::Binary_digit_expected);
                                    digits = "0".to_string();
                                }
                                self.set_token_value(&format!("0b{digits}"));
                                self.scanner_state.token_flags |= TokenFlags::BINARY_SPECIFIER;
                                self.scanner_state.token = self.scan_big_int_suffix();
                                break 'sw;
                            }
                            if self.char_at(1) == i32::from(b'O')
                                || self.char_at(1) == i32::from(b'o')
                            {
                                self.advance(2);
                                let mut digits = self.scan_binary_or_octal_digits(8);
                                if digits.is_empty() {
                                    self.error(diag::Octal_digit_expected);
                                    digits = "0".to_string();
                                }
                                self.set_token_value(&format!("0o{digits}"));
                                self.scanner_state.token_flags |= TokenFlags::OCTAL_SPECIFIER;
                                self.scanner_state.token = self.scan_big_int_suffix();
                                break 'sw;
                            }
                            // Go: fallthrough
                        }
                        self.scanner_state.token = self.scan_number();
                    }
                    Some(b':') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::ColonToken;
                    }
                    Some(b';') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::SemicolonToken;
                    }
                    Some(b'<') => {
                        if self.char_at(1) == i32::from(b'<')
                            && is_conflict_marker_trivia(
                                self.text,
                                text_index(self.scanner_state.pos),
                            )
                        {
                            self.scanner_state.pos = self.scan_conflict_marker_trivia_at_pos();
                            if self.skip_trivia {
                                continue 'scan;
                            } else {
                                self.scanner_state.token = SyntaxKind::ConflictMarkerTrivia;
                                return self.scanner_state.token;
                            }
                        }
                        if self.char_at(1) == i32::from(b'<') {
                            if self.char_at(2) == i32::from(b'=') {
                                self.advance(3);
                                self.scanner_state.token = SyntaxKind::LessThanLessThanEqualsToken;
                            } else {
                                self.advance(2);
                                self.scanner_state.token = SyntaxKind::LessThanLessThanToken;
                            }
                        } else if self.char_at(1) == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::LessThanEqualsToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::LessThanToken;
                        }
                    }
                    Some(b'=') => {
                        if self.char_at(1) == i32::from(b'=')
                            && is_conflict_marker_trivia(
                                self.text,
                                text_index(self.scanner_state.pos),
                            )
                        {
                            self.scanner_state.pos = self.scan_conflict_marker_trivia_at_pos();
                            if self.skip_trivia {
                                continue 'scan;
                            } else {
                                self.scanner_state.token = SyntaxKind::ConflictMarkerTrivia;
                                return self.scanner_state.token;
                            }
                        }
                        if self.char_at(1) == i32::from(b'=') {
                            if self.char_at(2) == i32::from(b'=') {
                                self.advance(3);
                                self.scanner_state.token = SyntaxKind::EqualsEqualsEqualsToken;
                            } else {
                                self.advance(2);
                                self.scanner_state.token = SyntaxKind::EqualsEqualsToken;
                            }
                        } else if self.char_at(1) == i32::from(b'>') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::EqualsGreaterThanToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::EqualsToken;
                        }
                    }
                    Some(b'>') => {
                        if self.char_at(1) == i32::from(b'>')
                            && is_conflict_marker_trivia(
                                self.text,
                                text_index(self.scanner_state.pos),
                            )
                        {
                            self.scanner_state.pos = self.scan_conflict_marker_trivia_at_pos();
                            if self.skip_trivia {
                                continue 'scan;
                            } else {
                                self.scanner_state.token = SyntaxKind::ConflictMarkerTrivia;
                                return self.scanner_state.token;
                            }
                        }
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::GreaterThanToken;
                    }
                    Some(b'?') => {
                        if self.char_at(1) == i32::from(b'.')
                            && !is_digit(rune_to_char(self.char_at(2)))
                        {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::QuestionDotToken;
                        } else if self.char_at(1) == i32::from(b'?') {
                            if self.char_at(2) == i32::from(b'=') {
                                self.advance(3);
                                self.scanner_state.token = SyntaxKind::QuestionQuestionEqualsToken;
                            } else {
                                self.advance(2);
                                self.scanner_state.token = SyntaxKind::QuestionQuestionToken;
                            }
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::QuestionToken;
                        }
                    }
                    Some(b'[') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::OpenBracketToken;
                    }
                    Some(b']') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::CloseBracketToken;
                    }
                    Some(b'^') => {
                        if self.char_at(1) == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::CaretEqualsToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::CaretToken;
                        }
                    }
                    Some(b'{') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::OpenBraceToken;
                    }
                    Some(b'|') => {
                        if self.char_at(1) == i32::from(b'|')
                            && is_conflict_marker_trivia(
                                self.text,
                                text_index(self.scanner_state.pos),
                            )
                        {
                            self.scanner_state.pos = self.scan_conflict_marker_trivia_at_pos();
                            if self.skip_trivia {
                                continue 'scan;
                            } else {
                                self.scanner_state.token = SyntaxKind::ConflictMarkerTrivia;
                                return self.scanner_state.token;
                            }
                        }
                        if self.char_at(1) == i32::from(b'|') {
                            if self.char_at(2) == i32::from(b'=') {
                                self.advance(3);
                                self.scanner_state.token = SyntaxKind::BarBarEqualsToken;
                            } else {
                                self.advance(2);
                                self.scanner_state.token = SyntaxKind::BarBarToken;
                            }
                        } else if self.char_at(1) == i32::from(b'=') {
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::BarEqualsToken;
                        } else {
                            self.advance(1);
                            self.scanner_state.token = SyntaxKind::BarToken;
                        }
                    }
                    Some(b'}') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::CloseBraceToken;
                    }
                    Some(b'~') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::TildeToken;
                    }
                    Some(b'@') => {
                        self.advance(1);
                        self.scanner_state.token = SyntaxKind::AtToken;
                    }
                    Some(b'\\') => {
                        if self.scan_identifier(0, IdentifierVariant::STANDARD) {
                            self.scanner_state.token =
                                get_identifier_token(self.scanner_state.token_value);
                        } else {
                            self.scan_invalid_character();
                        }
                    }
                    Some(b'#') => {
                        if self.char_at(1) == i32::from(b'!') {
                            if self.scanner_state.pos == 0 {
                                self.advance(2);
                                let (mut ch, mut size) = self.char_and_size();
                                while size > 0 && !is_line_break(rune_to_char(ch)) {
                                    self.advance(size);
                                    (ch, size) = self.char_and_size();
                                }
                                continue 'scan;
                            }
                            self.error_at(
                                diag::X_can_only_be_used_at_the_start_of_a_file,
                                self.scanner_state.pos,
                                2,
                                Vec::new(),
                            );
                            self.advance(2);
                            self.scanner_state.token = SyntaxKind::Unknown;
                            break 'sw;
                        }
                        if !self.scan_identifier(1, IdentifierVariant::STANDARD) {
                            self.error_at(
                                diag::Invalid_character,
                                self.scanner_state.pos.saturating_sub(1),
                                1,
                                Vec::new(),
                            );
                            self.scanner_state.token_value = "#";
                        }
                        self.scanner_state.token = SyntaxKind::PrivateIdentifier;
                    }
                    _ => {
                        if ch < 0 {
                            self.scanner_state.token = SyntaxKind::EndOfFile;
                            break 'sw;
                        }
                        // PERF: scanintern1 C1. The ASCII fast path of the
                        // `scanIdentifier` call below, inline.
                        if let Some(token) = self.scan_ascii_identifier() {
                            self.scanner_state.token = token;
                            break 'sw;
                        }
                        if self.scan_identifier(0, IdentifierVariant::STANDARD) {
                            self.scanner_state.token =
                                get_identifier_token(self.scanner_state.token_value);
                            break 'sw;
                        }
                        let (mut ch, mut size) = self.char_and_size();
                        if ch == RUNE_ERROR {
                            self.error_at(diag::File_appears_to_be_binary, 0, 0, Vec::new());
                            self.scanner_state.pos = text_position(self.text.len());
                            self.scanner_state.token = SyntaxKind::NonTextFileMarkerTrivia;
                            break 'sw;
                        }
                        if is_white_space_single_line(rune_to_char(ch)) {
                            self.advance(size);

                            // If we get here and it's not 0x0085 (nextLine), then we're handling non-ASCII whitespace.
                            // Handle skipTrivia like we do in the space case above.
                            if ch == 0x0085 || self.skip_trivia {
                                continue 'scan;
                            }

                            loop {
                                (ch, size) = self.char_and_size();
                                if !is_white_space_single_line(rune_to_char(ch)) {
                                    break;
                                }
                                self.advance(size);
                            }
                            self.scanner_state.token = SyntaxKind::WhitespaceTrivia;
                            return self.scanner_state.token;
                        }
                        if is_line_break(rune_to_char(ch)) {
                            self.scanner_state.token_flags |= TokenFlags::PRECEDING_LINE_BREAK;
                            self.advance(size);
                            continue 'scan;
                        }
                        self.scan_invalid_character();
                    }
                }
            }
            return self.scanner_state.token;
        }
    }

    // Go: scanner/scanner.go:968 processCommentDirective
    pub(crate) fn process_comment_directive(&mut self, start: i32, end: i32, multiline: bool) {
        // The comment's bytes: `start..end` is a comment the scan just read.
        let comment = self
            .text
            .as_bytes()
            .get(text_index(start)..text_index(end))
            .unwrap_or_default();
        let skip = |from: usize, skipped: fn(u8) -> bool| {
            comment
                .get(from..)
                .and_then(|rest| rest.iter().position(|&b| !skipped(b)))
                .map_or(comment.len().max(from), |run| from.saturating_add(run))
        };
        // Skip starting slashes and whitespace
        let mut pos = 0;
        if multiline {
            // Skip whitespace
            pos = skip(pos, |b| b == b' ' || b == b'\t');
            // Skip combinations of / and *
            pos = skip(pos, |b| b == b'/' || b == b'*');
        } else {
            // Skip opening //
            pos = pos.saturating_add(2);
            // Skip another / if present
            pos = skip(pos, |b| b == b'/');
        }
        // Skip whitespace
        pos = skip(pos, |b| b == b' ' || b == b'\t');
        // Directive must start with '@'
        if comment.get(pos) != Some(&b'@') {
            return;
        }
        // Go reads `text[pos:]` to the end of the text, past the comment.
        let after = self
            .text
            .as_bytes()
            .get(text_index(start).saturating_add(pos).saturating_add(1)..)
            .unwrap_or_default();
        let kind;
        if after.starts_with(b"ts-expect-error") {
            kind = CommentDirectiveKind::EXPECT_ERROR;
        } else if after.starts_with(b"ts-ignore") {
            kind = CommentDirectiveKind::IGNORE;
        } else {
            return;
        }
        // Go: append(s.commentDirectives, ...) on the state's slice header.
        let len = self.scanner_state.comment_directives_len;
        self.comment_directives.truncate(len);
        self.comment_directives.push(CommentDirective {
            loc: TextRange::new(start, end),
            kind,
        });
        self.scanner_state.comment_directives_len = self.comment_directives.len();
    }

    // Go: scanner/scanner.go:1009 ReScanLessThanToken
    pub fn re_scan_less_than_token(&mut self) -> SyntaxKind {
        if self.scanner_state.token == SyntaxKind::LessThanLessThanToken {
            self.scanner_state.pos = self.scanner_state.token_start.saturating_add(1);
            self.scanner_state.token = SyntaxKind::LessThanToken;
        }
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:1017 ReScanGreaterThanToken
    pub fn re_scan_greater_than_token(&mut self) -> SyntaxKind {
        if self.scanner_state.token == SyntaxKind::GreaterThanToken {
            self.re_scan_greater_than_token_inner();
        }
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:1024 reScanGreaterThanTokenInner
    pub(crate) fn re_scan_greater_than_token_inner(&mut self) {
        self.scanner_state.pos = self.scanner_state.token_start.saturating_add(1);
        if self.char() == i32::from(b'>') {
            if self.char_at(1) == i32::from(b'>') {
                if self.char_at(2) == i32::from(b'=') {
                    self.advance(3);
                    self.scanner_state.token =
                        SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken;
                } else {
                    self.advance(2);
                    self.scanner_state.token = SyntaxKind::GreaterThanGreaterThanGreaterThanToken;
                }
            } else if self.char_at(1) == i32::from(b'=') {
                self.advance(2);
                self.scanner_state.token = SyntaxKind::GreaterThanGreaterThanEqualsToken;
            } else {
                self.advance(1);
                self.scanner_state.token = SyntaxKind::GreaterThanGreaterThanToken;
            }
        } else if self.char() == i32::from(b'=') {
            self.advance(1);
            self.scanner_state.token = SyntaxKind::GreaterThanEqualsToken;
        }
    }

    // Go: scanner/scanner.go:1048 ReScanTemplateToken
    pub fn re_scan_template_token(&mut self, is_tagged_template: bool) -> SyntaxKind {
        self.scanner_state.pos = self.scanner_state.token_start;
        self.scanner_state.token = self.scan_template_and_set_token_value(!is_tagged_template);
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:1054 ReScanAsteriskEqualsToken
    pub fn re_scan_asterisk_equals_token(&mut self) -> SyntaxKind {
        if self.scanner_state.token != SyntaxKind::AsteriskEqualsToken {
            // Go panics: the caller checked the token.
            let _ = self.names.budget().fail(InternalError::new(
                "'ReScanAsteriskEqualsToken' should only be called on a '*='",
            ));
            return self.scanner_state.token;
        }
        self.scanner_state.pos = self.scanner_state.token_start.saturating_add(1);
        self.scanner_state.token = SyntaxKind::EqualsToken;
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:1063 ReScanSlashToken
    // PORT: Go takes `reportErrors ...bool` and reads only the first value.
    pub fn re_scan_slash_token(&mut self, report_errors: bool) -> SyntaxKind {
        let should_report_errors = report_errors;
        if self.scanner_state.token == SyntaxKind::SlashToken
            || self.scanner_state.token == SyntaxKind::SlashEqualsToken
        {
            // Quickly get to the end of regex such that we know the flags
            let start_of_reg_exp_body = self.scanner_state.token_start.saturating_add(1);
            let mut p = start_of_reg_exp_body;
            let mut in_escape = false;
            let mut named_capture_groups = false;
            // Although nested character classes are allowed in Unicode Sets mode,
            // an unescaped slash is nevertheless invalid even in a character class in any Unicode mode.
            // This is indicated by Section 12.9.5 Regular Expression Literals of the specification,
            // where nested character classes are not considered at all. (A `[` RegularExpressionClassChar
            // does nothing in a RegularExpressionClass, and a `]` always closes the class.)
            // Additionally, parsing nested character classes will misinterpret regexes like `/[[]/`
            // as unterminated, consuming characters beyond the slash. (This even applies to `/[[]/v`,
            // which should be parsed as a well-terminated regex with an incomplete character class.)
            // Thus we must not handle nested character classes in the first pass.
            let mut in_character_class = false;
            {
                let text = self.text.as_bytes();
                let end = self.end;
                loop {
                    // If we reach the end of a file, or hit a newline, then this is an unterminated
                    // regex. Report error and return what we have so far.
                    // `end` is at most the text's length.
                    let byte_at = |at: i32| text.get(text_index(at)).copied();
                    let Some(ch) = byte_at(p).filter(|_| p < end) else {
                        self.scanner_state.token_flags |= TokenFlags::UNTERMINATED;
                        break;
                    };
                    if is_line_break(char::from(ch)) {
                        self.scanner_state.token_flags |= TokenFlags::UNTERMINATED;
                        break;
                    } else if in_escape {
                        // Parsing an escape character;
                        // reset the flag and just advance to the next char.
                        in_escape = false;
                    } else if ch == b'/' && !in_character_class {
                        // A slash within a character class is permissible,
                        // but in general it signals the end of the regexp literal.
                        break;
                    } else if ch == b'[' {
                        in_character_class = true;
                    } else if ch == b'\\' {
                        in_escape = true;
                    } else if ch == b']' {
                        in_character_class = false;
                    } else if !in_character_class
                        && ch == b'('
                        && p.saturating_add(1) < end
                        && byte_at(p.saturating_add(1)) == Some(b'?')
                        && p.saturating_add(2) < end
                        && byte_at(p.saturating_add(2)) == Some(b'<')
                        && (p.saturating_add(3) >= end
                            || (byte_at(p.saturating_add(3)) != Some(b'=')
                                && byte_at(p.saturating_add(3)) != Some(b'!')))
                    {
                        named_capture_groups = true;
                    }
                    p = p.saturating_add(1);
                }
            }

            let end_of_reg_exp_body = p;
            if self
                .scanner_state
                .token_flags
                .intersects(TokenFlags::UNTERMINATED)
            {
                // Search for the nearest unbalanced bracket for better recovery. Since the expression is
                // invalid anyways, we take nested square brackets into consideration for the best guess.
                p = start_of_reg_exp_body;
                in_escape = false;
                let mut character_class_depth: i32 = 0;
                let mut in_decimal_quantifier = false;
                let mut group_depth: i32 = 0;
                {
                    let text = self.text.as_bytes();
                    // The body is within the text.
                    while p < end_of_reg_exp_body
                        && let Some(&ch) = text.get(text_index(p))
                    {
                        if in_escape {
                            in_escape = false;
                        } else if ch == b'\\' {
                            in_escape = true;
                        } else if ch == b'[' {
                            character_class_depth = character_class_depth.saturating_add(1);
                        } else if ch == b']' && character_class_depth != 0 {
                            character_class_depth = character_class_depth.saturating_sub(1);
                        } else if character_class_depth == 0 {
                            if ch == b'{' {
                                in_decimal_quantifier = true;
                            } else if ch == b'}' && in_decimal_quantifier {
                                in_decimal_quantifier = false;
                            } else if !in_decimal_quantifier {
                                if ch == b'(' {
                                    group_depth = group_depth.saturating_add(1);
                                } else if ch == b')' && group_depth != 0 {
                                    group_depth = group_depth.saturating_sub(1);
                                } else if ch == b')' || ch == b']' || ch == b'}' {
                                    // We encountered an unbalanced bracket outside a character class. Treat this position as the end of regex.
                                    break;
                                }
                            }
                        }
                        p = p.saturating_add(1);
                    }
                }
                // Whitespaces and semicolons at the end are not likely to be part of the regex
                while p > start_of_reg_exp_body {
                    let (ch, size) = utf8_decode_last_rune_in_string(self.text, text_index(p));
                    if is_white_space_like(rune_to_char(ch)) || ch == i32::from(b';') {
                        p = p.saturating_sub(size);
                    } else {
                        break;
                    }
                }
                self.error_at(
                    diag::Unterminated_regular_expression_literal,
                    self.scanner_state.token_start,
                    p.saturating_sub(self.scanner_state.token_start),
                    Vec::new(),
                );
            } else {
                // Consume the slash character
                p = p.saturating_add(1);
                let mut reg_exp_flags = RegularExpressionFlags::NONE;
                while p < self.end {
                    let (ch, size) = utf8_decode_rune_in_string(self.text, text_index(p));
                    if ch == RUNE_ERROR || !is_identifier_part(rune_to_char(ch)) {
                        break;
                    }
                    if should_report_errors {
                        match char_code_to_reg_exp_flag(ch) {
                            None => {
                                self.error_at(
                                    diag::Unknown_regular_expression_flag,
                                    p,
                                    size,
                                    Vec::new(),
                                );
                            }
                            Some(flag) => {
                                if reg_exp_flags.intersects(flag) {
                                    self.error_at(
                                        diag::Duplicate_regular_expression_flag,
                                        p,
                                        size,
                                        Vec::new(),
                                    );
                                } else if (reg_exp_flags | flag)
                                    .contains(RegularExpressionFlags::ANY_UNICODE_MODE)
                                {
                                    self.error_at(
                                        diag::The_Unicode_u_flag_and_the_Unicode_Sets_v_flag_cannot_be_set_simultaneously,
                                        p,
                                        size,
                                        Vec::new(),
                                    );
                                } else {
                                    reg_exp_flags |= flag;
                                }
                            }
                        }
                    }
                    p = p.saturating_add(size);
                }
                if should_report_errors {
                    self.scanner_state.pos = start_of_reg_exp_body;
                    let save_end = self.end;
                    let save_token_pos = self.scanner_state.token_start;
                    let save_token_flags = self.scanner_state.token_flags;
                    self.end = end_of_reg_exp_body;
                    let keys = self.names.keys().clone();
                    let mut parser = RegExpParser {
                        scanner: &mut *self,
                        end: end_of_reg_exp_body,
                        reg_exp_flags,
                        any_unicode_mode: reg_exp_flags
                            .intersects(RegularExpressionFlags::ANY_UNICODE_MODE),
                        unicode_sets_mode: reg_exp_flags
                            .intersects(RegularExpressionFlags::UNICODE_SETS),
                        annex_b: true,
                        any_unicode_mode_or_non_annex_b: false,
                        named_capture_groups,
                        may_contain_strings: false,
                        number_of_capturing_groups: 0,
                        group_specifiers: KeyedHashMap::with_hasher(keys),
                        group_name_references: Vec::new(),
                        decimal_escapes: Vec::new(),
                        named_capturing_groups: Vec::new(),
                        pending_low_surrogate: 0,
                        nesting: 0,
                    };
                    parser.run();
                    self.end = save_end;
                    self.scanner_state.pos = p;
                    self.scanner_state.token_start = save_token_pos;
                    self.scanner_state.token_flags = save_token_flags;
                } else {
                    self.scanner_state.pos = p;
                }
            }

            self.scanner_state.pos = p;
            let value = self.text_token_value(
                text_index(self.scanner_state.token_start),
                text_index(self.scanner_state.pos),
            );
            self.scanner_state.token_value = value;
            self.scanner_state.token = SyntaxKind::RegularExpressionLiteral;
        }
        self.scanner_state.token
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
    use super::*;

    /// Go `textToKeyword[text]` read from the table.
    fn table_keyword(text: &str) -> SyntaxKind {
        TEXT_TO_KEYWORD
            .iter()
            .find(|&&(t, _)| t == text)
            .map_or(SyntaxKind::Unknown, |&(_, kind)| kind)
    }

    // `text_to_keyword` is a hand-written match. Every keyword and some near
    // misses (longer, shorter, other case, other last byte) must give the
    // table result.
    #[test]
    fn text_to_keyword_matches_table() {
        for &(text, kind) in TEXT_TO_KEYWORD {
            assert_eq!(text_to_keyword(text), kind, "{text}");
            let last = text.len() - 1;
            let near = [
                format!("{text}s"),
                text[..last].to_string(),
                text.to_uppercase(),
                format!("{}z", &text[..last]),
            ];
            for miss in &near {
                assert_eq!(text_to_keyword(miss), table_keyword(miss), "{miss}");
            }
        }
        assert_eq!(text_to_keyword(""), SyntaxKind::Unknown);
        assert_eq!(text_to_keyword("{"), SyntaxKind::Unknown);
    }
}

impl<'a> Scanner<'a> {
    // Go: scanner/scanner.go:1228 ReScanHashToken
    pub fn re_scan_hash_token(&mut self) -> SyntaxKind {
        if self.scanner_state.token == SyntaxKind::PrivateIdentifier {
            self.scanner_state.pos = self.scanner_state.token_start.saturating_add(1);
            self.scanner_state.token = SyntaxKind::HashToken;
        }
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:1236 ReScanQuestionToken
    pub fn re_scan_question_token(&mut self) -> SyntaxKind {
        if self.scanner_state.token != SyntaxKind::QuestionQuestionToken {
            // Go panics: the caller checked the token.
            let _ = self.names.budget().fail(InternalError::new(
                "'reScanQuestionToken' should only be called on a '??'",
            ));
            return self.scanner_state.token;
        }
        self.scanner_state.pos = self.scanner_state.token_start.saturating_add(1);
        self.scanner_state.token = SyntaxKind::QuestionToken;
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:1356 ScanJSDocCommentTextToken
    /** In addition to the usual JSDoc ast.Kinds, can also return ast.KindJSDocCommentTextToken */
    pub fn scan_js_doc_comment_text_token(&mut self, in_backticks: bool) -> SyntaxKind {
        if self.stopped() {
            return self.stop_at_end();
        }
        self.scanner_state.full_start_pos = self.scanner_state.pos;
        self.scanner_state.token_flags = TokenFlags::NONE;
        if text_index(self.scanner_state.pos) >= self.text.len() {
            self.scanner_state.token = SyntaxKind::EndOfFile;
            return self.scanner_state.token;
        }
        self.scanner_state.token_start = self.scanner_state.pos;
        let (mut ch, mut size) = self.char_and_size();
        while text_index(self.scanner_state.pos) < self.text.len()
            && !is_line_break(rune_to_char(ch))
            && ch != '`' as i32
        {
            if !in_backticks {
                if ch == '{' as i32 {
                    break;
                } else if ch == '@' as i32 && self.scanner_state.pos >= 0 {
                    // @ doesn't start a new tag inside ``, and elsewhere, only after whitespace and before identifier
                    let (previous, _) = utf8_decode_last_rune_in_string(
                        self.text,
                        text_index(self.scanner_state.pos),
                    );
                    if is_white_space_single_line(rune_to_char(previous)) {
                        let (next, _) = utf8_decode_rune_in_string(
                            &self.text,
                            text_index(self.scanner_state.pos.saturating_add(size)),
                        );
                        if is_identifier_start(rune_to_char(next)) {
                            break;
                        }
                    }
                }
            }
            self.advance(size);
            (ch, size) = self.char_and_size();
        }
        if self.scanner_state.pos == self.scanner_state.token_start {
            return self.scan_js_doc_token();
        }
        self.scanner_state.token_value = self.text_token_value(
            text_index(self.scanner_state.token_start),
            text_index(self.scanner_state.pos),
        );
        self.scanner_state.token = SyntaxKind::JsDocCommentTextToken;
        self.scanner_state.token
    }

    // Go: scanner/scanner.go:1392 CanFollowJSDocAt
    // Peek at the character at the current scanner position (expected to be right after '@')
    // and return true if a JSDoc tag can follow. Identifier starts indicate a tag name.
    // Whitespace, newlines, and EOF are also accepted to support incomplete tags for code completion.
    pub fn can_follow_js_doc_at(&self) -> bool {
        if text_index(self.scanner_state.pos) >= self.text.len() {
            return true;
        }
        let (ch, _) = utf8_decode_rune_in_string(self.text, text_index(self.scanner_state.pos));
        let ch = rune_to_char(ch);
        is_identifier_start(ch) || is_white_space_single_line(ch) || is_line_break(ch)
    }

    // Go: scanner/scanner.go:1400 ScanJSDocToken
    pub fn scan_js_doc_token(&mut self) -> SyntaxKind {
        if self.stopped() {
            return self.stop_at_end();
        }
        self.scanner_state.full_start_pos = self.scanner_state.pos;
        self.scanner_state.token_flags = TokenFlags::NONE;
        if text_index(self.scanner_state.pos) >= self.text.len() {
            self.scanner_state.token = SyntaxKind::EndOfFile;
            return self.scanner_state.token;
        }

        self.scanner_state.token_start = self.scanner_state.pos;
        let (ch, size) = self.char_and_size();
        let ch = rune_to_char(ch);
        self.advance(size);
        match ch {
            '\t' | '\u{000B}' | '\u{000C}' | ' ' => {
                let (mut ch2, mut size2) = self.char_and_size();
                while size2 > 0 && is_white_space_single_line(rune_to_char(ch2)) {
                    self.advance(size2);
                    (ch2, size2) = self.char_and_size();
                }
                self.scanner_state.token = SyntaxKind::WhitespaceTrivia;
                return self.scanner_state.token;
            }
            '@' => {
                self.scanner_state.token = SyntaxKind::AtToken;
                return self.scanner_state.token;
            }
            '\r' | '\n' => {
                if ch == '\r' && self.char() == '\n' as i32 {
                    self.advance(1);
                }
                // Go: `case '\r'` falls through to `case '\n'`.
                self.scanner_state.token_flags |= TokenFlags::PRECEDING_LINE_BREAK;
                self.scanner_state.token = SyntaxKind::NewLineTrivia;
                return self.scanner_state.token;
            }
            '*' => {
                self.scanner_state.token = SyntaxKind::AsteriskToken;
                return self.scanner_state.token;
            }
            '{' => {
                self.scanner_state.token = SyntaxKind::OpenBraceToken;
                return self.scanner_state.token;
            }
            '}' => {
                self.scanner_state.token = SyntaxKind::CloseBraceToken;
                return self.scanner_state.token;
            }
            '[' => {
                self.scanner_state.token = SyntaxKind::OpenBracketToken;
                return self.scanner_state.token;
            }
            ']' => {
                self.scanner_state.token = SyntaxKind::CloseBracketToken;
                return self.scanner_state.token;
            }
            '(' => {
                self.scanner_state.token = SyntaxKind::OpenParenToken;
                return self.scanner_state.token;
            }
            ')' => {
                self.scanner_state.token = SyntaxKind::CloseParenToken;
                return self.scanner_state.token;
            }
            '<' => {
                self.scanner_state.token = SyntaxKind::LessThanToken;
                return self.scanner_state.token;
            }
            '>' => {
                self.scanner_state.token = SyntaxKind::GreaterThanToken;
                return self.scanner_state.token;
            }
            '=' => {
                self.scanner_state.token = SyntaxKind::EqualsToken;
                return self.scanner_state.token;
            }
            ',' => {
                self.scanner_state.token = SyntaxKind::CommaToken;
                return self.scanner_state.token;
            }
            '.' => {
                self.scanner_state.token = SyntaxKind::DotToken;
                return self.scanner_state.token;
            }
            '`' => {
                self.scanner_state.token = SyntaxKind::BacktickToken;
                return self.scanner_state.token;
            }
            '#' => {
                self.scanner_state.token = SyntaxKind::HashToken;
                return self.scanner_state.token;
            }
            _ => {}
        }

        self.scanner_state.pos = self.scanner_state.token_start;
        if self.scan_identifier(0, IdentifierVariant::JSX) {
            self.scanner_state.token = get_identifier_token(self.scanner_state.token_value);
            return self.scanner_state.token;
        }
        self.scanner_state.pos = self.scanner_state.token_start.saturating_add(size);
        self.scanner_state.token = SyntaxKind::Unknown;
        self.scanner_state.token
    }
}
