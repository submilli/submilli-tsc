//! The mutations of a program. Most keep to whole words, groups and
//! statements, so that what they make often parses and the check has
//! something to do; a few break it anywhere.

use std::ops::Range;

use crate::random::Random;
use crate::tokens::{self, Kind, Token, group_end, statement_end};
use crate::vocabulary;

/// One mutation of `program`, in which a part of the program `other` may
/// be put. It may find nothing to change.
pub fn tokens(program: &mut Vec<Token>, other: &[Token], random: &mut Random) {
    match random.below(100) {
        0..=17 => word_of(program, None, random),
        18..=24 => word_of(program, Some(other), random),
        25..=37 => expression(program, random),
        38..=50 => written_type(program, random),
        51..=58 => group(program, other, random),
        59..=65 => group_within(program, random),
        66..=71 => statement_removed(program, random),
        72..=81 => statement_put_in(program, other, random),
        82..=88 => statement_moved(program, random),
        89..=94 => wrapped(program, random),
        95 => removed(program, random),
        96..=97 => repeated(program, random),
        98 => swapped(program, random),
        _ => any_put_in(program, random),
    }
}

/// An odd character put in, or a few characters taken out.
pub fn characters(text: &mut String, random: &mut Random) {
    let start = text.floor_char_boundary(random.below(text.len() + 1));
    if random.has_chance(60) {
        if let Some(character) = random.pick(&vocabulary::CHARACTERS) {
            text.insert(start, *character);
        }
    } else {
        let end = text.ceil_char_boundary((start + 1 + random.below(4)).min(text.len()));
        text.replace_range(start..end.max(start), "");
    }
}

/// An index of `program` whose token `is_wanted`, `None` where a few draws
/// find none.
fn place(
    program: &[Token],
    random: &mut Random,
    is_wanted: impl Fn(&[Token], usize) -> bool,
) -> Option<usize> {
    let first = random.below(program.len());
    (first..program.len())
        .chain(0..first)
        .take(400)
        .find(|&index| is_wanted(program, index))
}

fn is_punctuation(text: &'static str) -> impl Fn(&[Token], usize) -> bool {
    move |program, index| program[index].is(text)
}

fn replace(program: &mut Vec<Token>, range: Range<usize>, text: &str) {
    program.splice(range, tokens::scan(text));
}

/// The words that are a name nowhere, or are one where another name breaks
/// the syntax.
const KEYWORDS: [&str; 41] = [
    "abstract",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "constructor",
    "continue",
    "declare",
    "default",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "finally",
    "for",
    "from",
    "function",
    "get",
    "if",
    "implements",
    "import",
    "in",
    "interface",
    "let",
    "new",
    "of",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "throw",
    "try",
    "type",
    "typeof",
    "while",
    "yield",
];

/// A name, a number or a string made another of its kind, of `program`
/// itself or of `other`; rarely a keyword.
fn word_of(program: &mut [Token], other: Option<&[Token]>, random: &mut Random) {
    let kind = match random.below(10) {
        0 => Kind::Number,
        1 => Kind::Text,
        _ => Kind::Word,
    };
    let takes_keywords = random.has_chance(3);
    let is_wanted = |program: &[Token], index: usize| {
        let token = &program[index];
        token.kind == kind && (takes_keywords || !KEYWORDS.contains(&token.text.as_str()))
    };
    let source = other.unwrap_or(program);
    let Some(from) = place(source, random, is_wanted) else {
        return;
    };
    let text = source[from].text.clone();
    if let Some(at) = place(program, random, is_wanted) {
        program[at].text = text;
    }
}

/// A word, a literal or a group that stands where an expression may made
/// an expression of the vocabulary's.
fn expression(program: &mut Vec<Token>, random: &mut Random) {
    let follows = |program: &[Token], index: usize| {
        let is_written = |token: &&Token| token.kind != Kind::Trivia;
        let before = program[..index].iter().rev().find(is_written);
        // (A parameter or a property before its type or value is none.)
        let after = program[index + 1..].iter().find(is_written);
        program[index].kind != Kind::Trivia
            && !after.is_some_and(|after| after.is(":") || after.is("=>"))
            && before.is_some_and(|before| {
                matches!(
                    before.text.as_str(),
                    "=" | "("
                        | ","
                        | "["
                        | "=>"
                        | "return"
                        | "+"
                        | "&&"
                        | "||"
                        | "??"
                        | "?"
                        | "==="
                )
            })
    };
    let Some(start) = place(program, random, follows) else {
        return;
    };
    let end = group_end(program, start).unwrap_or(start + 1);
    let text = random
        .pick(&vocabulary::EXPRESSIONS)
        .copied()
        .unwrap_or_default();
    replace(program, start..end, text);
}

/// What follows a `:` (or an `as`, or a `|`) made a type of the
/// vocabulary's.
fn written_type(program: &mut Vec<Token>, random: &mut Random) {
    let is_before_type = |program: &[Token], index: usize| {
        matches!(program[index].text.as_str(), ":" | "as" | "|" | "extends")
    };
    let Some(before) = place(program, random, is_before_type) else {
        return;
    };
    let start = before + 1;
    let blank = program
        .get(start)
        .is_some_and(|token| token.kind == Kind::Trivia);
    let start = start + usize::from(blank);
    let end = group_end(program, start).unwrap_or(start + 1);
    let text = random.pick(&vocabulary::TYPES).copied().unwrap_or_default();
    let (start, end) = (start.min(program.len()), end.min(program.len()));
    replace(program, start..end, &format!(" {text}"));
}

const BRACKETS: [&str; 3] = ["(", "[", "{"];

/// The group of a bracket `open` at an index of `program`.
fn any_group(program: &[Token], open: &'static str, random: &mut Random) -> Option<Range<usize>> {
    let start = place(program, random, is_punctuation(open))?;
    group_end(program, start).map(|end| start..end)
}

/// A bracketed group made another of its bracket, of the program or of
/// `other`.
fn group(program: &mut Vec<Token>, other: &[Token], random: &mut Random) {
    let open = random.pick(&BRACKETS).copied().unwrap_or("(");
    let of_other = random.has_chance(50);
    let source = if of_other { other } else { program.as_slice() };
    let Some(from) = any_group(source, open, random) else {
        return;
    };
    let taken = source[from].to_vec();
    if let Some(at) = any_group(program, open, random) {
        program.splice(at, taken);
    }
}

/// A group made the group of its bracket that it holds, or the reverse: a
/// level of the nesting less, or one more.
fn group_within(program: &mut Vec<Token>, random: &mut Random) {
    let open = random.pick(&BRACKETS).copied().unwrap_or("(");
    let Some(outer) = any_group(program, open, random) else {
        return;
    };
    let mut within = outer.start + 1..outer.end;
    let inner = within
        .find(|&index| program[index].is(open))
        .and_then(|start| group_end(program, start).map(|end| start..end));
    let Some(inner) = inner else {
        return;
    };
    if random.has_chance(50) {
        let taken = program[inner].to_vec();
        program.splice(outer, taken);
    } else {
        let taken = program[outer].to_vec();
        program.splice(inner, taken);
    }
}

/// The start of a statement or a member: past a `;`, a `{` or a `}`, or the
/// program's.
fn statement_start(program: &[Token], random: &mut Random) -> usize {
    let is_end = |program: &[Token], index: usize| {
        program[index].is(";") || program[index].is("{") || program[index].is("}")
    };
    match place(program, random, is_end) {
        Some(index) if !random.has_chance(5) => index + 1,
        _ => 0,
    }
}

fn any_statement(program: &[Token], random: &mut Random) -> Option<Range<usize>> {
    let start = statement_start(program, random);
    statement_end(program, start).map(|end| start..end)
}

fn statement_removed(program: &mut Vec<Token>, random: &mut Random) {
    if let Some(statement) = any_statement(program, random) {
        program.drain(statement);
    }
}

fn statement_put_in(program: &mut Vec<Token>, other: &[Token], random: &mut Random) {
    let taken = match random.below(3) {
        0 => tokens::scan(
            random
                .pick(&vocabulary::STATEMENTS)
                .copied()
                .unwrap_or_default(),
        ),
        1 => any_statement(other, random)
            .map(|range| other[range].to_vec())
            .unwrap_or_default(),
        _ => any_statement(program, random)
            .map(|range| program[range].to_vec())
            .unwrap_or_default(),
    };
    let at = statement_start(program, random);
    program.splice(at..at, taken);
}

fn statement_moved(program: &mut Vec<Token>, random: &mut Random) {
    let Some(statement) = any_statement(program, random) else {
        return;
    };
    let taken: Vec<Token> = program.drain(statement).collect();
    let at = statement_start(program, random);
    program.splice(at..at, taken);
}

/// A statement put in a block, a loop, a closure, a `try` or a class.
fn wrapped(program: &mut Vec<Token>, random: &mut Random) {
    const WRAPPERS: [(&str, &str); 9] = [
        ("{", "}"),
        ("if (a) {", "}"),
        ("for (const a of [1, 2]) {", "}"),
        ("while (true) {", "}"),
        ("const a = () => {", "};"),
        ("function a<T>(x: T) {", "}"),
        ("try {", "} catch (e) { throw e; }"),
        ("switch (1) { case 1:", "}"),
        ("class A { m() {", "} }"),
    ];
    let Some(statement) = any_statement(program, random) else {
        return;
    };
    let (before, after) = random.pick(&WRAPPERS).copied().unwrap_or_default();
    replace(program, statement.end..statement.end, after);
    replace(program, statement.start..statement.start, before);
}

fn short_range(program: &[Token], random: &mut Random) -> Range<usize> {
    let start = random.below(program.len());
    start..(start + 1 + random.below(5)).min(program.len())
}

fn removed(program: &mut Vec<Token>, random: &mut Random) {
    let range = short_range(program, random);
    program.drain(range);
}

fn repeated(program: &mut Vec<Token>, random: &mut Random) {
    let range = short_range(program, random);
    let taken = program[range.clone()].to_vec();
    program.splice(range.end..range.end, taken);
}

fn swapped(program: &mut [Token], random: &mut Random) {
    let (first, second) = (random.below(program.len()), random.below(program.len()));
    if first < program.len() && second < program.len() {
        program.swap(first, second);
    }
}

fn any_put_in(program: &mut Vec<Token>, random: &mut Random) {
    let at = random.below(program.len() + 1);
    let text = vocabulary::any_token(random);
    replace(program, at..at, &format!(" {text} "));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No mutation fails, on a program with nothing to change either, and
    /// most change a program that has.
    #[test]
    fn a_mutation_takes_any_program() {
        let other = tokens::scan("class B { m(a: number): string { return `${a}`; } } f([1]);");
        let program = "const a: { b: number } = { b: (1 + 2) }; if (a.b) { g([a.b, \"s\"]); }";
        let mut changed = 0_usize;
        for iteration in 0..4_000 {
            let mut random = Random::of_input(3, iteration);
            for text in ["", ";", "(", "}", ":", "a", program] {
                let mut mutated = tokens::scan(text);
                tokens(&mut mutated, &other, &mut random);
                tokens(&mut mutated, &[], &mut random);
                let mut joined = tokens::join(&mutated);
                characters(&mut joined, &mut random);
                changed += usize::from(text == program && tokens::join(&mutated) != program);
            }
        }
        assert!(changed > 3_000, "{changed}");
    }
}
