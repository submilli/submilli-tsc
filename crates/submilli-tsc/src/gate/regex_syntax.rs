//! The regular-expression syntax the runtime's engine does not run (row
//! `regex-features`, O-87, O-115; PRF-009): the constructs of a literal's
//! pattern and flags that upstream rejects when the literal is evaluated
//! (`runtime/prelude/regex/engine.rs`, `translate_js_pattern`, then the
//! `regex` crate's parser), read from the literal's text.
//!
//! The checker has parsed the literal: the walk is of a pattern TypeScript
//! accepts, or of one whose error the gate leaves to the checker, and takes
//! each character once. A construct the engine accepts and runs unlike
//! JavaScript is an upstream defect (D-190), not one of these, but for the
//! escapes JavaScript has in its Annex B alone, which the row names, and
//! the brackets of a class: a construct the engine rejects in one pattern
//! and misreads in another is rejected in both.
//! `docs/divergences.md`, row `regex-features`, lists the constructs; the
//! parity crate holds the list to the engine.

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

use std::str::Chars;

use rustc_hash::FxHashSet;

/// A construct of a regular expression the runtime's engine does not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Construct {
    /// `(?=…)`, `(?!…)`.
    Lookahead,
    /// `(?<=…)`, `(?<!…)`.
    Lookbehind,
    /// `\1` to `\9` and `\k` outside a class (without such a group, Annex
    /// B's octal or identity escape).
    Backreference,
    /// The `d` flag.
    IndicesFlag,
    /// The `v` flag.
    SetsFlag,
    /// An escape of a letter with no meaning (`\a`, `\y`), or of a
    /// malformed code (`\x4`): the letter itself, by Annex B.
    LetterEscape,
    /// `\p{…}`, `\P{…}` or `\u{…}` without the `u` flag: the letter, then
    /// the braces, by Annex B.
    UnicodeEscape,
    /// `\0`, an octal escape in a class, `\cA`.
    CodeEscape,
    /// A Unicode property the engine has no table of (`\p{Surrogate}`).
    Property,
    /// `\ud83d`: half of a character.
    SurrogateEscape,
    /// `\<` or `\>` in a class (outside one, the engine takes them for the
    /// start and the end of a word, an upstream defect).
    AngleEscape,
    /// A `{` that opens no quantifier, by Annex B.
    Brace,
    /// `[]`.
    EmptyClass,
    /// `[^]`.
    AnyClass,
    /// An unescaped `[` in a class, which the engine reads as a class of
    /// its own.
    ClassBracket,
    /// `[a-\d]`: a range to a class, by Annex B.
    ClassRange,
    /// A group name of a character other than letters, digits and `_`.
    GroupName,
    /// A name two groups have.
    RepeatedGroupName,
    /// `(?i-:…)`: a `-` that turns no flag off.
    Modifiers,
}

impl Construct {
    /// What the construct is, after its text, in the error's note.
    pub(super) const fn phrase(self) -> &'static str {
        match self {
            Self::Lookahead => "is a lookahead assertion",
            Self::Lookbehind => "is a lookbehind assertion",
            Self::Backreference => "is a backreference",
            Self::IndicesFlag => "is the flag of match indices",
            Self::SetsFlag => "is the flag of character class sets",
            Self::LetterEscape => "is an escape with no meaning of its own",
            Self::UnicodeEscape => "is a Unicode escape only with the `u` flag",
            Self::CodeEscape => "is an octal or control escape",
            Self::Property => "is a property the engine does not know",
            Self::SurrogateEscape => "is half of a character",
            Self::AngleEscape => "is an escaped angle bracket in a character class",
            Self::Brace => "opens no quantifier",
            Self::EmptyClass => "is a class of no character",
            Self::AnyClass => "is a class of every character",
            Self::ClassBracket => "is an unescaped bracket in a character class",
            Self::ClassRange => "is a range that ends in a class",
            Self::GroupName => "is a group name of other characters than letters, digits and `_`",
            Self::RepeatedGroupName => "is the name of two groups",
            Self::Modifiers => "is a list of modifiers that turns none off after its `-`",
        }
    }

    /// The rewrite without the construct.
    pub(super) const fn repair(self) -> &'static str {
        match self {
            Self::Lookahead => {
                "match the text after it too and read the part before it from a capture group, or test a second expression in code"
            }
            Self::Lookbehind => {
                "match the text before it too and read the part after it from a capture group"
            }
            Self::Backreference => "capture both parts and compare them in code",
            Self::IndicesFlag => {
                "remove the flag: `index` is the start of the match, and a group's place is found in the match's text"
            }
            Self::SetsFlag => "use the `u` flag, and write a set operation as two tests",
            Self::LetterEscape => "write the letter without the backslash",
            Self::UnicodeEscape => {
                "add the `u` flag, or write the letter without the backslash to match the letter"
            }
            Self::CodeEscape => "write the character's code (`\\x00`)",
            Self::Property => {
                "write the ranges of characters it stands for (`[\\u{100}-\\u{17F}]`)"
            }
            Self::SurrogateEscape => {
                "write the character itself, or its whole code with the `u` flag (`\\u{1F600}`)"
            }
            Self::AngleEscape => "write it without the backslash",
            Self::Brace => "escape it (`\\{`)",
            Self::EmptyClass => "write `[^\\s\\S]`, which matches no character either",
            Self::AnyClass => "write `[\\s\\S]`",
            Self::ClassBracket => "escape it (`\\[`)",
            Self::ClassRange => "escape the hyphen (`\\-`)",
            Self::GroupName => "name the group with letters, digits and `_`",
            Self::RepeatedGroupName => "give each group a name of its own",
            Self::Modifiers => "remove the `-`",
        }
    }
}

/// A construct at a place of the literal's text, by byte offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Unsupported {
    pub(super) construct: Construct,
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The constructs the engine does not run in the regular-expression literal
/// `literal` (`/pattern/flags`), in source order: of each kind, its first.
pub(super) fn unsupported(literal: &str) -> Vec<Unsupported> {
    // (A defence: the scanner ends every literal the checker reads with a
    // `/` and its flags.)
    let Some((body, flags)) = literal.rsplit_once('/') else {
        return Vec::new();
    };
    let mut pattern = body.chars();
    if pattern.next() != Some('/') {
        return Vec::new();
    }
    let mut walk = Walk {
        length: body.len(),
        rest: pattern,
        unicode: flags.contains('u'),
        names: FxHashSet::default(),
        found: Vec::new(),
    };
    // (The `v` flag has a grammar of classes of its own: the flag alone is
    // the error.)
    if !flags.contains('v') {
        walk.pattern();
    }
    let mut found = walk.found;
    let flags_start = literal.len().saturating_sub(flags.len());
    for (at, flag) in flags.char_indices() {
        let construct = match flag {
            'd' => Construct::IndicesFlag,
            'v' => Construct::SetsFlag,
            _ => continue,
        };
        let start = flags_start.saturating_add(at);
        add(&mut found, construct, start, start.saturating_add(1));
    }
    found
}

/// Adds `construct` to `found` where it is the first of its kind.
fn add(found: &mut Vec<Unsupported>, construct: Construct, start: usize, end: usize) {
    if !found.iter().any(|earlier| earlier.construct == construct) {
        found.push(Unsupported {
            construct,
            start,
            end,
        });
    }
}

/// What an escape is of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Escaped {
    /// One character.
    Character,
    /// A class of characters (`\d`, `\p{L}`).
    Class,
}

/// The walk of a pattern.
struct Walk<'t> {
    /// The length of the text the walk reads, from the literal's start.
    length: usize,
    /// What is left of it.
    rest: Chars<'t>,
    /// Whether the literal has the `u` flag.
    unicode: bool,
    /// The names of the groups read.
    names: FxHashSet<&'t str>,
    found: Vec<Unsupported>,
}

impl<'t> Walk<'t> {
    /// The byte offset of what is left.
    fn at(&self) -> usize {
        self.length.saturating_sub(self.rest.as_str().len())
    }

    fn report(&mut self, construct: Construct, start: usize) {
        let end = self.at();
        add(&mut self.found, construct, start, end);
    }

    /// Takes `text` where what is left starts with it.
    fn take(&mut self, text: &str) -> bool {
        let Some(rest) = self.rest.as_str().strip_prefix(text) else {
            return false;
        };
        self.rest = rest.chars();
        true
    }

    /// Takes the text before the next `end`, and that character. Without one
    /// the pattern is none TypeScript accepts, whose error the gate leaves
    /// to the checker: the walk ends.
    fn take_to(&mut self, end: char) -> Option<&'t str> {
        let split = self.rest.as_str().split_once(end);
        self.rest = split.map_or("", |(_, after)| after).chars();
        split.map(|(before, _)| before)
    }

    /// Takes the characters `of` holds for, up to `most`; how many.
    fn take_while(&mut self, most: usize, of: impl Fn(char) -> bool) -> usize {
        let mut taken: usize = 0;
        while taken < most && self.rest.as_str().starts_with(&of) {
            self.rest.next();
            taken = taken.saturating_add(1);
        }
        taken
    }

    /// The whole pattern: groups need no nesting, as each construct is told
    /// by its first characters.
    fn pattern(&mut self) {
        loop {
            let start = self.at();
            match self.rest.next() {
                None => return,
                Some('\\') => {
                    self.escape(start, false);
                }
                Some('[') => self.class(start),
                Some('(') => self.group(start),
                Some('{') if !self.quantifier() => {
                    self.report(Construct::Brace, start);
                }
                Some(_) => {}
            }
        }
    }

    /// Whether what follows a `{` is a quantifier's rest (`2}`, `2,}`,
    /// `2,3}`), which it takes.
    fn quantifier(&mut self) -> bool {
        let before = self.rest.clone();
        let digit = |c: char| c.is_ascii_digit();
        let is_one = self.take_while(usize::MAX, digit) > 0 && {
            if self.take(",") {
                self.take_while(usize::MAX, digit);
            }
            self.take("}")
        };
        if !is_one {
            self.rest = before;
        }
        is_one
    }

    /// What follows a `(` at `start`.
    fn group(&mut self, start: usize) {
        if !self.take("?") {
            return;
        }
        if self.take("=") || self.take("!") {
            self.report(Construct::Lookahead, start);
        } else if self.take("<=") || self.take("<!") {
            self.report(Construct::Lookbehind, start);
        } else if self.take("<") {
            self.group_name();
        } else {
            self.take_while(usize::MAX, |c| c.is_ascii_alphabetic());
            if self.take("-") && self.rest.as_str().starts_with(':') {
                self.report(Construct::Modifiers, start);
            }
        }
    }

    /// A group's name, after its `<`.
    fn group_name(&mut self) {
        let start = self.at();
        let Some(name) = self.take_to('>') else {
            return;
        };
        let mut characters = name.chars();
        let is_name = characters
            .next()
            .is_some_and(|first| first == '_' || first.is_alphabetic())
            && characters.all(|c| c == '_' || c.is_alphanumeric());
        let end = start.saturating_add(name.len());
        if !is_name {
            add(&mut self.found, Construct::GroupName, start, end);
        } else if !self.names.insert(name) {
            add(&mut self.found, Construct::RepeatedGroupName, start, end);
        }
    }

    /// A class, after its `[` at `start`, up to its `]`.
    fn class(&mut self, start: usize) {
        let negated = self.take("^");
        if self.take("]") {
            let construct = if negated {
                Construct::AnyClass
            } else {
                Construct::EmptyClass
            };
            self.report(construct, start);
            return;
        }
        // The last atom a `-` could make a range from, by its start.
        let mut from: Option<usize> = None;
        loop {
            let at = self.at();
            match self.rest.next() {
                None | Some(']') => return,
                Some('-') if from.is_some() && !self.rest.as_str().starts_with(']') => {
                    let to = self.at();
                    if self.take("\\") && self.escape(to, true) == Escaped::Class {
                        self.report(Construct::ClassRange, from.unwrap_or(at));
                    } else if self.at() == to {
                        // (The range's end, a character of its own.)
                        self.class_character();
                    }
                    from = None;
                }
                Some('\\') => {
                    from = (self.escape(at, true) == Escaped::Character).then_some(at);
                }
                Some('[') => {
                    self.report(Construct::ClassBracket, at);
                    from = Some(at);
                }
                Some(_) => from = Some(at),
            }
        }
    }

    /// The unescaped character that ends a range.
    fn class_character(&mut self) {
        let at = self.at();
        if self.rest.next() == Some('[') {
            self.report(Construct::ClassBracket, at);
        }
    }

    /// An escape, after its `\` at `start`, in a class or not.
    fn escape(&mut self, start: usize, in_class: bool) -> Escaped {
        // (A defence: no literal ends in a backslash.)
        let Some(escaped) = self.rest.next() else {
            return Escaped::Character;
        };
        match escaped {
            'd' | 'D' | 'w' | 'W' | 's' | 'S' => return Escaped::Class,
            'f' | 'n' | 'r' | 't' | 'v' | 'b' => {}
            'B' if !in_class => {}
            'p' | 'P' if self.unicode => {
                if self.take_to('}').is_some_and(is_unknown_property) {
                    self.report(Construct::Property, start);
                }
                return Escaped::Class;
            }
            'p' | 'P' | 'u' if !self.unicode && self.rest.as_str().starts_with('{') => {
                self.report(Construct::UnicodeEscape, start);
                // (Its braces are the escape's text.)
                self.take("{");
            }
            '1'..='9' | 'k' if !in_class => {
                self.take_while(usize::MAX, |c| c.is_ascii_digit());
                self.report(Construct::Backreference, start);
            }
            '0'..='9' => {
                self.take_while(2, |c| c.is_ascii_digit());
                self.report(Construct::CodeEscape, start);
            }
            'c' => {
                self.take_while(1, |c| c.is_ascii_alphabetic());
                self.report(Construct::CodeEscape, start);
            }
            'x' if self.hex(2).is_some() => {}
            'u' => match self.code() {
                Some(0xD800..=0xDFFF) => self.report(Construct::SurrogateEscape, start),
                Some(_) => {}
                None => self.report(Construct::LetterEscape, start),
            },
            '<' | '>' if in_class => self.report(Construct::AngleEscape, start),
            _ if escaped.is_ascii_alphabetic() => {
                self.report(Construct::LetterEscape, start);
            }
            _ => {}
        }
        Escaped::Character
    }

    /// The code after a `\u`: four digits, or braces (with the `u` flag).
    fn code(&mut self) -> Option<u32> {
        if !self.rest.as_str().starts_with('{') {
            return self.hex(4);
        }
        let code = self.take_to('}')?;
        hexadecimal(code.strip_prefix('{')?)
    }

    /// The number of the next `digits` hexadecimal digits, taken where they
    /// are that many.
    fn hex(&mut self, digits: usize) -> Option<u32> {
        let before = self.rest.clone();
        if self.take_while(digits, |c| c.is_ascii_hexdigit()) == digits {
            let text = before.as_str().get(..digits)?;
            return hexadecimal(text);
        }
        self.rest = before;
        None
    }
}

/// The number that `text`, hexadecimal digits alone, writes.
fn hexadecimal(text: &str) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    text.chars().try_fold(0_u32, |number, digit| {
        let (from, value) = match digit {
            '0'..='9' => ('0', 0),
            'a'..='f' => ('a', 10),
            'A'..='F' => ('A', 10),
            _ => return None,
        };
        let digit = u32::from(digit).checked_sub(u32::from(from))?;
        number
            .checked_mul(16)?
            .checked_add(digit.checked_add(value)?)
    })
}

/// Whether `property`, the text of a `\p{…}` after its `p` and before its
/// `}`, is one of JavaScript's the engine has no table of.
fn is_unknown_property(property: &str) -> bool {
    let name = property.trim_start_matches('{');
    let value = name.split_once('=').map_or(name, |(_, value)| value);
    matches!(
        value,
        "Changes_When_NFKC_Casefolded" | "CWKCF" | "Surrogate" | "Cs"
    )
}

#[cfg(test)]
mod tests {
    use super::{Construct, unsupported};

    /// The constructs of `literal`, each with its text.
    fn found(literal: &str) -> Vec<(Construct, &str)> {
        unsupported(literal)
            .into_iter()
            .map(|one| {
                let text = literal.get(one.start..one.end).unwrap_or("outside");
                (one.construct, text)
            })
            .collect()
    }

    #[test]
    fn each_construct_is_found_at_its_text() {
        use Construct as C;
        for (literal, construct, text) in [
            (r"/a(?=b)/", C::Lookahead, "(?="),
            (r"/é(?!b)/", C::Lookahead, "(?!"),
            (r"/(?<=a)b/", C::Lookbehind, "(?<="),
            (r"/(?<!a)b/", C::Lookbehind, "(?<!"),
            (r"/(a)\1/", C::Backreference, r"\1"),
            (r"/a\12b/", C::Backreference, r"\12"),
            (r"/(?<n>a)\k<n>/", C::Backreference, r"\k"),
            (r"/a/gd", C::IndicesFlag, "d"),
            (r"/[[a]&&[b]]/v", C::SetsFlag, "v"),
            (r"/\a/", C::LetterEscape, r"\a"),
            (r"/[\B]/", C::LetterEscape, r"\B"),
            (r"/\x4g/", C::LetterEscape, r"\x"),
            (r"/\u004/", C::LetterEscape, r"\u"),
            (r"/\p/", C::LetterEscape, r"\p"),
            (r"/[\k]/", C::LetterEscape, r"\k"),
            (r"/\p{L}/", C::UnicodeEscape, r"\p"),
            (r"/[\P{L}]/", C::UnicodeEscape, r"\P"),
            (r"/\u{41}/", C::UnicodeEscape, r"\u"),
            (r"/\0/", C::CodeEscape, r"\0"),
            (r"/[\012]/", C::CodeEscape, r"\012"),
            (r"/\cA/", C::CodeEscape, r"\cA"),
            (r"/\c/", C::CodeEscape, r"\c"),
            (r"/\p{gc=Cs}/u", C::Property, r"\p{gc=Cs}"),
            (r"/\P{Surrogate}/u", C::Property, r"\P{Surrogate}"),
            (r"/\ud83d\ude00/", C::SurrogateEscape, r"\ud83d"),
            (r"/\u{dfff}/u", C::SurrogateEscape, r"\u{dfff}"),
            (r"/[\<]/", C::AngleEscape, r"\<"),
            (r"/[a\>]/", C::AngleEscape, r"\>"),
            (r"/a{/", C::Brace, "{"),
            (r"/a{,3}/", C::Brace, "{"),
            (r"/a{x}/", C::Brace, "{"),
            (r"/a{1,2/", C::Brace, "{"),
            (r"/a|[]/", C::EmptyClass, "[]"),
            (r"/[^]*/", C::AnyClass, "[^]"),
            (r"/[^[]/", C::ClassBracket, "["),
            (r"/[A-[]/", C::ClassBracket, "["),
            (r"/[a[b]]/", C::ClassBracket, "["),
            (r"/[a-\d]/", C::ClassRange, r"a-\d"),
            (r"/[+-\s]/", C::ClassRange, r"+-\s"),
            (r"/(?<$a>x)/", C::GroupName, "$a"),
            (r"/(?<\u0061>x)/", C::GroupName, r"\u0061"),
            (r"/(?<a>x)|(?<a>y)/", C::RepeatedGroupName, "a"),
            (r"/(?i-:a)/", C::Modifiers, "(?i-"),
        ] {
            assert_eq!(found(literal), [(construct, text)], "{literal}");
            assert!(!construct.phrase().is_empty() && !construct.repair().is_empty());
        }
    }

    #[test]
    fn a_pattern_the_engine_runs_has_none() {
        for literal in [
            r"/^(?:a|b)*?c+$/gimsuy",
            r"/(?<n>a)(?<é1>b)(?<_>c)/",
            r"/\d\D\w\W\s\S\b\B\f\n\r\t\v\x41\u0041/",
            r"/\p{L}\P{Script=Greek}\u{1F600}/u",
            r"/a{2}b{2,}c{2,3}?/",
            r"/]}\]\}\{\[\(\)\/\.\-\_\%\é\\/",
            r"/[\d-z\b\n\-\]{}()|.*+?^$/]/",
            r"/[a-z-]|[-a]|[^^]|[\\]|[\x00-\x1f]/",
            r"/(?i:a)(?-i:b)(?i-s:c)/",
            r"/\</",
            "/(?:)/",
        ] {
            assert_eq!(found(literal), [], "{literal}");
        }
    }

    #[test]
    fn each_kind_is_found_once_and_an_unfinished_text_is_walked() {
        use Construct as C;
        assert_eq!(
            found(r"/(?=a)(?!b)\a\y[]/d"),
            [
                (C::Lookahead, "(?="),
                (C::LetterEscape, r"\a"),
                (C::EmptyClass, "[]"),
                (C::IndicesFlag, "d"),
            ]
        );
        // No text of a literal, or one the checker rejects.
        for text in ["", "/", "a", "a/", r"/\/", "/[a", "/(?<n", "/[a-/"] {
            assert_eq!(found(text), [], "{text}");
        }
        assert_eq!(found(r"/\p{L/u"), []);
        assert_eq!(found(r"/\u{41/u"), [(C::LetterEscape, r"\u{41")]);
    }
}
