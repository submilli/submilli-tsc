//! The words of other languages (DIA-005): what a program that writes one
//! where TypeScript has a syntax error meant, and TypeScript's own form.

/// What stands in the place of a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Written {
    /// A word or a token of TypeScript, which an edit writes for it.
    As(&'static str),
    /// A construct of another shape, which the note alone tells.
    Otherwise,
}

/// A word another language writes, what TypeScript writes for it, and the
/// note of both.
pub(super) struct Word {
    pub(super) word: &'static str,
    pub(super) written: Written,
    pub(super) note: &'static str,
}

const fn written_as(word: &'static str, written: &'static str, note: &'static str) -> Word {
    Word {
        word,
        written: Written::As(written),
        note,
    }
}

const fn otherwise(word: &'static str, note: &'static str) -> Word {
    Word {
        word,
        written: Written::Otherwise,
        note,
    }
}

const FUNCTION: &str = "a function is declared by `function name(a: A): R { … }`";
const VARIABLE: &str = "a variable is declared by its name and then its type: `const name: number = 1;`, by `let` where it is assigned again";
const RECORD: &str = "a type of fields is declared by `interface Name { field: T; }`, a class of methods by `class Name { … }`";
const ELSE_IF: &str = "a further test is written `else if (test) { … }`";

/// The words, sorted.
pub(super) const WORDS: &[Word] = &[
    written_as("and", "&&", "`and` is written `&&`"),
    otherwise("bool", VARIABLE),
    otherwise("char", VARIABLE),
    written_as("def", "function", FUNCTION),
    otherwise("double", VARIABLE),
    written_as("elif", "else if", ELSE_IF),
    written_as("elseif", "else if", ELSE_IF),
    written_as("elsif", "else if", ELSE_IF),
    written_as(
        "except",
        "catch",
        "an error is caught by `catch (error) { … }`",
    ),
    otherwise("float", VARIABLE),
    written_as("fn", "function", FUNCTION),
    otherwise(
        "foreach",
        "each item is read by `for (const item of items) { … }`, or `items.forEach((item) => { … })`",
    ),
    written_as("fun", "function", FUNCTION),
    written_as("func", "function", FUNCTION),
    otherwise(
        "impl",
        "methods are written in the class: `class Name implements Shape { method(): R { … } }`",
    ),
    otherwise("int", VARIABLE),
    otherwise(
        "lambda",
        "a function without a name is written `(a: A) => value`",
    ),
    otherwise("long", VARIABLE),
    otherwise(
        "match",
        "a choice by value is written `switch (value) { case 1: …; break; default: … }`",
    ),
    written_as(
        "mut",
        "",
        "a variable that is assigned again is declared by `let name = value;`",
    ),
    written_as("not", "!", "`not` is written `!`"),
    written_as("or", "||", "`or` is written `||`"),
    written_as(
        "pub",
        "export",
        "a declaration other modules may use is written `export` before it",
    ),
    written_as(
        "raise",
        "throw",
        "an error is raised by `throw new Error(\"message\");`",
    ),
    otherwise(
        "repeat",
        "a loop that runs its body first is written `do { … } while (test);`",
    ),
    otherwise("string", VARIABLE),
    written_as("struct", "interface", RECORD),
    otherwise(
        "then",
        "the branch of an `if` is a block: `if (test) { … }`",
    ),
    written_as(
        "trait",
        "interface",
        "a shape that classes share is declared by `interface Name { method(): R; }`",
    ),
    otherwise("unless", "the opposite test is written `if (!test) { … }`"),
    otherwise(
        "until",
        "a loop until a test holds is written `while (!test) { … }`",
    ),
    written_as("val", "const", VARIABLE),
];

/// The `->` of a function without a name.
pub(super) const ARROW_FUNCTION: &Word = &written_as(
    "->",
    "=>",
    "a function without a name is written `(a: A) => value`",
);

/// The `->` of a clause of a `match`, which runs into no other clause.
pub(super) const ARROW_CLAUSE: &Word = &otherwise(
    "->",
    "a clause of a `switch` is written `case value: … break;`, the last one `default: …`",
);

/// The `->` in an expression, where the text does not tell which was meant.
pub(super) const ARROW_MEMBER: &Word = &otherwise(
    "->",
    "a member is read by a `.`, `object.member`, and a function without a name is written `(a: A) => value`",
);

/// The entry of `word`.
pub(super) fn word(word: &str) -> Option<&'static Word> {
    let found = WORDS.binary_search_by(|entry| entry.word.cmp(word)).ok()?;
    WORDS.get(found)
}

/// The tokens of other languages: the text at the error, what TypeScript
/// writes for it, and the note.
pub(super) const TOKENS: &[Word] = &[
    written_as(
        "->",
        ":",
        "the type a function returns follows a `:`: `function name(a: A): R { … }`",
    ),
    written_as(
        ":=",
        "=",
        "a variable is declared by `const name = value;` and assigned by `name = value;`",
    ),
    written_as("<>", "!==", "\"not equal\" is written `!==`"),
    written_as("#", "//", "a comment starts with `//`"),
    written_as(
        "“",
        "\"",
        "a string is written between plain quotes: `\"text\"`",
    ),
    written_as(
        "”",
        "\"",
        "a string is written between plain quotes: `\"text\"`",
    ),
    written_as(
        "‘",
        "'",
        "a string is written between plain quotes: `'text'`",
    ),
    written_as(
        "’",
        "'",
        "a string is written between plain quotes: `'text'`",
    ),
    written_as(
        "\u{a0}",
        " ",
        "the character is a space other than the plain one",
    ),
];

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::{WORDS, word};

    #[test]
    fn the_words_are_sorted() {
        for pair in WORDS.windows(2) {
            assert!(pair[0].word < pair[1].word, "{}", pair[1].word);
        }
        assert_eq!(word("elif").unwrap().note, super::ELSE_IF);
        assert!(word("function").is_none());
    }
}
