//! Positions of a text (`docs/diagnostics.md`, "Positions"): the 1-based
//! line and the 1-based column in UTF-16 code units of a byte offset, with
//! ECMAScript's line breaks (LF, CR, CRLF, U+2028, U+2029), as the pin
//! counts them (`GetECMALineAndCharacterOfPosition`) and editors show them.
//!
//! A [`LineMap`] is built once per text, in time linear in it; each lookup
//! is a binary search, so the positions of many diagnostics on one long
//! line cost no walk of the line each (I-022's walk is the pin's writer's,
//! which the text and JSON renderers do not use).

/// A 1-based line and a 1-based column in UTF-16 code units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// The line starts and the UTF-16 lengths of a text.
#[derive(Clone, Debug)]
pub struct LineMap<'t> {
    text: &'t str,
    /// The byte offset each line starts at; the first is 0.
    line_starts: Vec<usize>,
    /// For each character of more than one byte, the byte offset after it
    /// and the bytes its encoding has beyond its UTF-16 units, summed over
    /// it and the characters before it.
    excess: Vec<(usize, usize)>,
}

impl<'t> LineMap<'t> {
    /// The map of `text`.
    #[must_use]
    pub fn new(text: &'t str) -> Self {
        let mut line_starts = vec![0];
        let mut excess = Vec::new();
        let mut total_excess = 0usize;
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let after = at.saturating_add(c.len_utf8());
            let extra = c.len_utf8().saturating_sub(c.len_utf16());
            if extra > 0 {
                total_excess = total_excess.saturating_add(extra);
                excess.push((after, total_excess));
            }
            match c {
                '\r' => {
                    if let Some(&(next, '\n')) = chars.peek() {
                        chars.next();
                        line_starts.push(next.saturating_add(1));
                    } else {
                        line_starts.push(after);
                    }
                }
                '\n' | '\u{2028}' | '\u{2029}' => line_starts.push(after),
                _ => {}
            }
        }
        Self {
            text,
            line_starts,
            excess,
        }
    }

    /// The text the map is of.
    #[must_use]
    pub fn text(&self) -> &'t str {
        self.text
    }

    /// The number of lines (one more than the line breaks).
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// The position of the byte offset `offset`: an offset past the end is
    /// the end's, and one inside a character the character's start's.
    #[must_use]
    pub fn position(&self, offset: usize) -> Position {
        let offset = self.boundary(offset);
        let line = self
            .line_starts
            .partition_point(|&start| start <= offset)
            .max(1);
        let start = self.line_start(line);
        let column = self
            .utf16(offset)
            .saturating_sub(self.utf16(start))
            .saturating_add(1);
        Position { line, column }
    }

    /// The byte offset the 1-based `line` starts at (the end of the text
    /// past the last line).
    #[must_use]
    pub fn line_start(&self, line: usize) -> usize {
        line.checked_sub(1)
            .and_then(|index| self.line_starts.get(index))
            .copied()
            .unwrap_or(self.text.len())
    }

    /// The byte range of the 1-based `line`'s text, without its line
    /// break.
    #[must_use]
    pub fn line_range(&self, line: usize) -> (usize, usize) {
        let start = self.line_start(line);
        let next = self
            .line_starts
            .get(line)
            .copied()
            .unwrap_or(self.text.len());
        let text = self.text.get(start..next).unwrap_or_default();
        let content = text
            .strip_suffix("\r\n")
            .or_else(|| text.strip_suffix(['\n', '\r', '\u{2028}', '\u{2029}']))
            .unwrap_or(text);
        (start, start.saturating_add(content.len()))
    }

    /// `offset` at most the text's length, moved back to a character's
    /// start.
    #[must_use]
    pub fn boundary(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset = offset.saturating_sub(1);
        }
        offset
    }

    /// The UTF-16 offset of the byte offset `offset`, a character's start.
    fn utf16(&self, offset: usize) -> usize {
        let before = self.excess.partition_point(|&(after, _)| after <= offset);
        let excess = before
            .checked_sub(1)
            .and_then(|index| self.excess.get(index))
            .map_or(0, |&(_, total)| total);
        offset.saturating_sub(excess)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
mod tests {
    use super::{LineMap, Position};

    /// The position the definition gives: count lines and UTF-16 units.
    fn walked(text: &str, offset: usize) -> Position {
        let mut line = 1;
        let mut column = 1;
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            if at >= offset {
                break;
            }
            match c {
                '\r' => {
                    if let Some(&(next, '\n')) = chars.peek() {
                        if next >= offset {
                            // Inside CRLF: still on the line.
                            column += 1;
                            break;
                        }
                        chars.next();
                    }
                    line += 1;
                    column = 1;
                }
                '\n' | '\u{2028}' | '\u{2029}' => {
                    line += 1;
                    column = 1;
                }
                c => column += c.len_utf16(),
            }
        }
        Position { line, column }
    }

    #[test]
    fn positions_count_ecmascript_lines_and_utf16_columns() {
        for text in [
            "",
            "abc",
            "a\nb\r\nc\rd\u{2028}e\u{2029}f",
            "é😀x\n\u{FDD0}y😀\r\n",
            "\r\r\n\n",
            "x😀",
        ] {
            let map = LineMap::new(text);
            for (offset, _) in text.char_indices().chain([(text.len(), ' ')]) {
                assert_eq!(
                    map.position(offset),
                    walked(text, offset),
                    "{text:?} at {offset}"
                );
            }
        }
    }

    #[test]
    fn an_offset_inside_a_character_or_past_the_end_is_clamped() {
        let map = LineMap::new("a😀b");
        assert_eq!(map.position(2), map.position(1));
        assert_eq!(map.position(99), Position { line: 1, column: 5 });
    }

    #[test]
    fn line_ranges_leave_out_the_break() {
        let map = LineMap::new("ab\r\ncd\u{2028}e");
        assert_eq!(map.line_count(), 3);
        assert_eq!(map.line_range(1), (0, 2));
        assert_eq!(map.line_range(2), (4, 6));
        assert_eq!(map.line_range(3), (9, 10));
        assert_eq!(map.line_range(4), (10, 10));
    }

    #[test]
    fn positions_agree_with_the_pins_walk() {
        use crate::scanner_util::{
            compute_ecma_line_starts, ecma_line_and_utf16_character_of_text_position,
        };
        use submilli_tsc_core::budget::Budget;
        let text = "let a = \"é\";\r\nlet b = '😀';\u{2028}c\rd\n  e";
        let starts = compute_ecma_line_starts(text);
        let map = LineMap::new(text);
        for (offset, _) in text.char_indices() {
            let (line, column) = ecma_line_and_utf16_character_of_text_position(
                &Budget::new(),
                &starts,
                text,
                i32::try_from(offset).unwrap(),
            );
            assert_eq!(
                map.position(offset),
                Position {
                    line: usize::try_from(line).unwrap() + 1,
                    column: usize::try_from(column).unwrap() + 1,
                },
                "at {offset}"
            );
        }
    }

    #[test]
    fn many_lookups_on_one_long_line_take_no_walk_of_it() {
        let text = "é".repeat(1_000_000);
        let map = LineMap::new(&text);
        let started = std::time::Instant::now();
        for offset in (0..text.len()).step_by(2).take(500_000) {
            let _ = map.position(offset);
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }
}
