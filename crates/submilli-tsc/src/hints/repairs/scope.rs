//! Whether the names of a type a repair writes are in scope where it writes
//! it (`repairs`): the checker renders a type of another module, or of
//! another function, by a name the program cannot use there.

use rustc_hash::FxHashSet;

use super::super::RESERVED_PREFIX;
use super::super::rank::Work;
use crate::prelude::{Checker, Node, SymbolFlags, TypeId};

/// The work of the text of one type.
const RENDERED: u64 = 512;

/// The longest type a repair or its note writes, in bytes.
const SHOWN: usize = 160;

/// The work of the lookup of one name.
const LOOKUP: u64 = 64;

/// The words of a type that name nothing.
const WORDS: [&str; 33] = [
    "abstract",
    "any",
    "as",
    "asserts",
    "bigint",
    "boolean",
    "const",
    "extends",
    "false",
    "get",
    "import",
    "in",
    "infer",
    "is",
    "keyof",
    "never",
    "new",
    "null",
    "number",
    "object",
    "out",
    "readonly",
    "set",
    "string",
    "symbol",
    "this",
    "true",
    "typeof",
    "undefined",
    "unique",
    "unknown",
    "void",
    "accessor",
];

/// One word of a type's text, with what is right before and after it.
struct Word<'t> {
    text: &'t str,
    before: &'t str,
    after: &'t str,
}

/// The words of `text`, a type as the checker renders it, outside its
/// strings.
fn words(text: &str) -> Vec<Word<'_>> {
    let mut found = Vec::new();
    let mut quote = None;
    let mut is_escaped = false;
    let mut start = None;
    // (One past the end closes the last word.)
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if let Some(open) = quote {
            if is_escaped {
                is_escaped = false;
            } else if c == '\\' {
                is_escaped = true;
            } else if c == open {
                quote = None;
            }
            continue;
        }
        if c.is_alphanumeric() || matches!(c, '_' | '$') {
            start = start.or(Some(at));
            continue;
        }
        if let Some(from) = start.take()
            && let (Some(word), Some(before), Some(after)) =
                (text.get(from..at), text.get(..from), text.get(at..))
        {
            found.push(Word {
                text: word,
                before,
                after,
            });
        }
        if matches!(c, '"' | '\'') {
            quote = Some(c);
        }
    }
    found
}

/// The names that `text` itself declares: the type parameters of a function
/// type (`<T>(x: T) => T`), the key of a mapped type and `infer`'s.
fn declared<'t>(words: &[Word<'t>]) -> FxHashSet<&'t str> {
    words
        .iter()
        .filter(|word| {
            word.before.ends_with('[') && word.after.starts_with(" in ")
                || word.before.ends_with("infer ")
                || is_type_parameter(word)
        })
        .map(|word| word.text)
        .collect()
}

/// Whether `word` starts one part of a list in `<` and `>` that a `(`
/// follows.
fn is_type_parameter(word: &Word<'_>) -> bool {
    let before = word.before.trim_end_matches("const ");
    if !before.ends_with('<') && !before.ends_with(", ") {
        return false;
    }
    let mut depth: usize = 0;
    let mut previous = ' ';
    let mut rest = word.after.chars();
    while let Some(c) = rest.next() {
        match c {
            '<' | '(' | '[' | '{' => depth = depth.saturating_add(1),
            '>' if previous == '=' => {}
            '>' if depth == 0 => return rest.as_str().starts_with('('),
            '>' | ')' | ']' | '}' => {
                let Some(outer) = depth.checked_sub(1) else {
                    return false;
                };
                depth = outer;
            }
            _ => {}
        }
        previous = c;
    }
    false
}

/// The type `ty` as a program writes it, where it is short and has no name
/// or form of the checker's own.
pub(in crate::hints) fn shown_type(
    checker: &mut Checker<'_>,
    work: &mut Work,
    ty: TypeId,
) -> Option<String> {
    rendered(checker, work, ty, Node::NIL)
}

/// The type `ty` as the checker renders it at `at`, where it is short and
/// has no name or form of the checker's own.
fn rendered(checker: &mut Checker<'_>, work: &mut Work, ty: TypeId, at: Node) -> Option<String> {
    if !work.charge(RENDERED) {
        return None;
    }
    let text = checker.type_to_string_enclosing(ty, at);
    work.spend(super::count(text.len()));
    (text.len() <= SHOWN && !text.contains("...") && !text.contains(RESERVED_PREFIX))
        .then_some(text)
}

/// [`shown_type`] where a program may write it at `at`: each name of it is
/// in scope there, and is the type's own there: rendered for the place, a
/// type that another of the name hides is `import("…").T`, which is none.
pub(in crate::hints) fn written_type(
    checker: &mut Checker<'_>,
    work: &mut Work,
    ty: TypeId,
    at: Node,
) -> Option<String> {
    let text = rendered(checker, work, ty, at)?;
    are_names_in_scope(checker, work, at, &text).then_some(text)
}

/// Whether each name of `text`, a type as the checker renders it, is in
/// scope at `at`: not a type of another module that this one does not
/// import, nor one of another function's body.
pub(in crate::hints) fn are_names_in_scope(
    checker: &mut Checker<'_>,
    work: &mut Work,
    at: Node,
    text: &str,
) -> bool {
    // (A template type's holes are inside its quotes.)
    if text.contains("import(") || text.contains('`') {
        return false;
    }
    let words = words(text);
    let declared = declared(&words);
    let mut known = FxHashSet::default();
    let any = SymbolFlags::TYPE
        .union(SymbolFlags::VALUE)
        .union(SymbolFlags::NAMESPACE);
    for word in &words {
        let is_member = word.before.ends_with('.')
            || word.after.starts_with(':')
            || word.after.starts_with("?:")
            || word.after.starts_with('(')
            || word.after.starts_with("?(")
            || word.after.starts_with(" is ");
        if is_member
            || word.text.starts_with(|c: char| c.is_ascii_digit())
            || WORDS.contains(&word.text)
            || declared.contains(word.text)
            || !known.insert(word.text)
        {
            continue;
        }
        if !work.charge(LOOKUP)
            || checker
                .resolve_name(at, word.text, any, None, false, false)
                .is_nil()
        {
            return false;
        }
    }
    true
}
