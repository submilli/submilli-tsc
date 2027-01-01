//! A rough scan of a text into tokens, for the mutations (`mutate`): what
//! they move about is a word, a literal or a bracketed group, so that much
//! of what they make still parses. It is no scanner of TypeScript: a
//! regular expression is punctuation and words, and a template one token.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Word,
    Number,
    /// A string or a template, whole.
    Text,
    Punctuation,
    /// Blank text or a comment.
    Trivia,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub text: String,
}

impl Token {
    pub fn is(&self, text: &str) -> bool {
        self.kind == Kind::Punctuation && self.text == text
    }
}

/// The operators of more than one character, the longest first.
const OPERATORS: [&str; 36] = [
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=",
    "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "**", "<<", ">>", "@@", "##", "::",
];

/// The tokens of `text`, whose texts together are `text`.
pub fn scan(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let (kind, length) = token_at(rest, first);
        let (token, after) = rest.split_at(length);
        tokens.push(Token {
            kind,
            text: token.to_string(),
        });
        rest = after;
    }
    tokens
}

pub fn join(tokens: &[Token]) -> String {
    tokens.iter().map(|token| token.text.as_str()).collect()
}

/// The kind and the byte length of the token that `rest`, whose first
/// character is `first`, begins with.
fn token_at(rest: &str, first: char) -> (Kind, usize) {
    let length_while = |is_part: fn(char) -> bool| {
        rest.find(|character| !is_part(character))
            .unwrap_or(rest.len())
    };
    if first.is_whitespace() {
        return (Kind::Trivia, length_while(char::is_whitespace));
    }
    if rest.starts_with("//") {
        return (Kind::Trivia, rest.find('\n').unwrap_or(rest.len()));
    }
    if rest.starts_with("/*") {
        let length = rest.find("*/").map_or(rest.len(), |end| end + 2);
        return (Kind::Trivia, length);
    }
    if first.is_ascii_digit() {
        let is_part =
            |character: char| character.is_alphanumeric() || matches!(character, '_' | '.');
        return (Kind::Number, length_while(is_part));
    }
    if is_word_part(first) {
        return (Kind::Word, length_while(is_word_part));
    }
    if matches!(first, '"' | '\'' | '`') {
        return (Kind::Text, text_length(rest, first));
    }
    let operator = OPERATORS
        .iter()
        .find(|operator| rest.starts_with(**operator));
    (
        Kind::Punctuation,
        operator.map_or(first.len_utf8(), |operator| operator.len()),
    )
}

fn is_word_part(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '$' | '#')
}

/// The length of the string or template that `rest` begins with, to its
/// `quote`, or, of a string that has none, to its line's end.
fn text_length(rest: &str, quote: char) -> usize {
    let mut is_escaped = false;
    for (offset, character) in rest.char_indices().skip(1) {
        if is_escaped {
            is_escaped = false;
        } else if character == '\\' {
            is_escaped = true;
        } else if character == quote {
            return offset + quote.len_utf8();
        } else if character == '\n' && quote != '`' {
            return offset;
        }
    }
    rest.len()
}

/// The index past the group that the bracket at `open` begins, `None` where
/// it is no bracket or has no end.
pub fn group_end(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        if token.kind == Kind::Punctuation {
            match token.text.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        if depth == 0 {
            return (index > open).then_some(index + 1);
        }
    }
    None
}

/// The indices past the statement (or the member) that begins at `start`:
/// its `;`, or the `}` that ends it, each bracketed group of it skipped.
pub fn statement_end(tokens: &[Token], start: usize) -> Option<usize> {
    let mut index = start;
    while let Some(token) = tokens.get(index) {
        if token.is(";") {
            return Some(index + 1);
        }
        if token.is("}") || token.is(")") || token.is("]") {
            return None;
        }
        if let Some(end) = group_end(tokens, index) {
            index = end;
            let next = tokens[index..]
                .iter()
                .find(|token| token.kind != Kind::Trivia);
            let goes_on = next.is_some_and(|next| {
                next.kind == Kind::Punctuation && !matches!(next.text.as_str(), "}" | "@" | "[")
                    || matches!(
                        next.text.as_str(),
                        "else" | "catch" | "finally" | "while" | "as"
                    )
            });
            if token.is("{") && !goes_on {
                return Some(index);
            }
        } else {
            index += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        scan(text).into_iter().map(|token| token.text).collect()
    }

    #[test]
    fn a_scan_keeps_the_text() {
        for text in [
            "const a = `x${1}`; // end",
            "\"open\nnext",
            "/* open",
            "a?.b ??= 'q\\'r' >>>= \u{1F600}é",
            "`open",
            "'\\",
        ] {
            assert_eq!(join(&scan(text)), text);
        }
        assert_eq!(texts("a?.b??=1.5"), ["a", "?.", "b", "??=", "1.5"]);
    }

    #[test]
    fn a_group_ends_past_its_bracket() {
        let tokens = scan("f(a,[b])+1");
        assert_eq!(group_end(&tokens, 1), Some(8));
        assert_eq!(group_end(&tokens, 0), None);
        assert_eq!(group_end(&scan("(a"), 0), None);
    }

    #[test]
    fn a_statement_ends_past_its_semicolon_or_block() {
        let end = |text: &str| statement_end(&scan(text), 0).map(|end| join(&scan(text)[..end]));
        assert_eq!(
            end("let a = { b: 1 }; c").as_deref(),
            Some("let a = { b: 1 };")
        );
        assert_eq!(end("if (a) { b; } c;").as_deref(), Some("if (a) { b; }"));
        assert_eq!(
            end("if (a) { b; } else { c; } d;").as_deref(),
            Some("if (a) { b; } else { c; }")
        );
        assert_eq!(end("a }"), None);
    }
}
