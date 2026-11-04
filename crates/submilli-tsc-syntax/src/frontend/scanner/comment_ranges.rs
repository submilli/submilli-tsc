//! Iteration over the comment ranges of a text (Go `scanner.go`).

use crate::frontend::prelude::*;
use crate::frontend::scanner::state::{text_index, text_position};
use crate::scanner_util::{is_shebang_trivia, scan_shebang_trivia};

use crate::frontend::scanner::{rune_to_char, utf8_decode_rune_in_string};

// Go: scanner/scanner.go:2799 GetLeadingCommentRanges
// PORT: `for_each_comment_range` is Go's `iter.Seq`; these functions collect it into a Vec.
pub fn get_leading_comment_ranges(f: &NodeFactory, text: &str, pos: i32) -> Vec<CommentRange> {
    iterate_comment_ranges(f, text, pos, false)
}

// Go: scanner/scanner.go:2803 GetTrailingCommentRanges
pub fn get_trailing_comment_ranges(f: &NodeFactory, text: &str, pos: i32) -> Vec<CommentRange> {
    iterate_comment_ranges(f, text, pos, true)
}

/// The offset of the first "*/" in `bytes`, which ends a block comment.
// PORT: Go uses strings.Index. This finds each `*` with memchr and tests the
// byte after it, which gives the same first offset with no searcher to set
// up (a shared one would be a process global).
fn block_comment_end(bytes: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = bytes
        .get(from..)
        .and_then(|rest| memchr::memchr(b'*', rest))
    {
        let star = from.saturating_add(i);
        if bytes.get(star.saturating_add(1)) == Some(&b'/') {
            return Some(star);
        }
        from = star.saturating_add(1);
    }
    None
}

// Go: scanner/scanner.go:2814 iterateCommentRanges (the iter.Seq body).
// PORT: Go returns an iter.Seq. This calls `yield_` for each range and stops when it returns false.
// PERF: callers in the printer use this so that no Vec is returned by value (effectemit1).
#[inline]
pub fn for_each_comment_range(
    f: &NodeFactory,
    text: &str,
    pos: i32,
    trailing: bool,
    mut yield_: impl FnMut(CommentRange) -> bool,
) {
    let bytes = text.as_bytes();
    // Positions are `i32`; a longer text reads to `i32::MAX`.
    let len = text_position(bytes.len());
    let byte_at = |at: i32| bytes.get(text_index(at)).copied();
    let mut pos = pos;
    let mut pending_pos = 0;
    let mut pending_end = 0;
    let mut pending_kind = SyntaxKind::Unknown;
    let mut pending_has_trailing_new_line = false;
    let mut has_pending_comment_range = false;
    let mut collecting = trailing;
    if pos == 0 {
        collecting = true;
        if is_shebang_trivia(text) {
            pos = text_position(scan_shebang_trivia(text));
        }
    }
    'scan: while pos >= 0 && pos < len {
        let (ch, size) = utf8_decode_rune_in_string(text, text_index(pos));
        match ch {
            // PORT: Go `case '\r': ...; fallthrough` into `case '\n'`.
            0x0D | 0x0A => {
                if ch == 0x0D
                    && pos.saturating_add(1) < len
                    && byte_at(pos.saturating_add(1)) == Some(b'\n')
                {
                    pos = pos.saturating_add(1);
                }
                pos = pos.saturating_add(1);
                if trailing {
                    break 'scan;
                }
                collecting = true;
                if has_pending_comment_range {
                    pending_has_trailing_new_line = true;
                }
                continue;
            }
            0x09 | 0x0B | 0x0C | 0x20 => {
                pos = pos.saturating_add(1);
                continue;
            }
            0x2F => {
                let next_char = if pos.saturating_add(1) < len {
                    byte_at(pos.saturating_add(1)).unwrap_or(0)
                } else {
                    0
                };
                let mut has_trailing_new_line = false;
                if next_char == b'/' || next_char == b'*' {
                    let kind = if next_char == b'/' {
                        SyntaxKind::SingleLineCommentTrivia
                    } else {
                        SyntaxKind::MultiLineCommentTrivia
                    };
                    let start_pos = pos;
                    pos = pos.saturating_add(2);
                    if next_char == b'/' {
                        while pos < len {
                            let (c, s) = utf8_decode_rune_in_string(text, text_index(pos));
                            if is_line_break(rune_to_char(c)) {
                                has_trailing_new_line = true;
                                break;
                            }
                            pos = pos.saturating_add(s);
                        }
                    } else if let Some(i) = bytes.get(text_index(pos)..).and_then(block_comment_end)
                    {
                        pos = pos.saturating_add(text_position(i)).saturating_add(2);
                    } else {
                        pos = len;
                    }
                    if collecting {
                        if has_pending_comment_range {
                            if !yield_(f.new_comment_range(
                                pending_kind,
                                pending_pos,
                                pending_end,
                                pending_has_trailing_new_line,
                            )) {
                                return;
                            }
                        }
                        pending_pos = start_pos;
                        pending_end = pos;
                        pending_kind = kind;
                        pending_has_trailing_new_line = has_trailing_new_line;
                        has_pending_comment_range = true;
                    }
                    continue;
                }
                break 'scan;
            }
            _ => {
                if ch > 0x7F && is_white_space_like(rune_to_char(ch)) {
                    if has_pending_comment_range && is_line_break(rune_to_char(ch)) {
                        pending_has_trailing_new_line = true;
                    }
                    pos = pos.saturating_add(size);
                    continue;
                }
                break 'scan;
            }
        }
    }
    if has_pending_comment_range {
        yield_(f.new_comment_range(
            pending_kind,
            pending_pos,
            pending_end,
            pending_has_trailing_new_line,
        ));
    }
}

// Go: scanner/scanner.go:2813 iterateCommentRanges
fn iterate_comment_ranges(
    f: &NodeFactory,
    text: &str,
    pos: i32,
    trailing: bool,
) -> Vec<CommentRange> {
    let mut out = Vec::new();
    for_each_comment_range(f, text, pos, trailing, |c| {
        out.push(c);
        true
    });
    out
}
