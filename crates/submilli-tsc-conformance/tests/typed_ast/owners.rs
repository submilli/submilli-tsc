//! The owner of each construct the lowering refuses (`owners.tsv`): the row
//! of `docs/plan.md` that lowers it, or the profile row that rejects it.
//! One `<construct>\t<owner>[\t<note>]` per line, the construct in the
//! class `construct_class` gives it. A refused construct no line owns
//! fails the runner, as does a line no refusal of the corpus reaches.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::triage::Documents;

/// A construct's class: its text with what it holds in backticks left out
/// (`the type `…``), so that the counts group one construct of many types
/// or names. A construct that is one syntax kind (`a `ForInStatement``)
/// keeps it: the kind is the construct.
pub(super) fn construct_class(construct: &str) -> String {
    let kind = construct
        .strip_prefix("a `")
        .or_else(|| construct.strip_prefix("an `"))
        .and_then(|rest| rest.strip_suffix('`'))
        .is_some_and(|kind| {
            kind.starts_with(|c: char| c.is_ascii_uppercase())
                && kind.chars().all(|c| c.is_ascii_alphanumeric())
        });
    if kind {
        return construct.to_string();
    }
    let mut class = String::new();
    let mut rest = construct;
    while let Some(open) = rest.find('`') {
        class.push_str(&rest[..open]);
        let quoted = &rest[open..];
        let run = quoted.len() - quoted.trim_start_matches('`').len();
        let body = &quoted[run..];
        // The run of backticks that closes it: as long as the opening one
        // and at the end of a word, so that a template literal type the
        // construct quotes (`` `a${T}` ``, or `Uppercase<`${T}`>` in single
        // ones) is one quoted text.
        let close = body.char_indices().map(|(at, _)| at).find(|&at| {
            let after = &body[at..];
            let closing = after.len() - after.trim_start_matches('`').len();
            closing == run
                && (at == 0 || !body[..at].ends_with('`'))
                && after[run..]
                    .chars()
                    .next()
                    .is_none_or(|c| c.is_whitespace() || ",;:)".contains(c))
        });
        class.push_str("`…`");
        match close {
            Some(at) => rest = &body[at + run..],
            None => return class,
        }
    }
    class.push_str(rest);
    class
}

/// The constructs refused for a type they hold: what the type holds decides
/// their owner, and the refusal's note says it.
const OF_A_TYPE: [&str; 4] = [
    "the type `…`",
    "the index signatures of the interface `…`",
    "a `PropertySignature`",
    "a `MethodSignature`",
];

/// The part of a type that a decided row, or the operator's decision on a
/// contract row, rejects: what the refusal's note names it by, and what the
/// class of the construct says after its text.
const PARTS: [(&str, &str); 12] = [
    ("CD-034", ", of two variadic elements"),
    ("row `tuple-rest`", ", of a tuple of a rest element"),
    ("row `overloads`", ", of several call signatures"),
    ("row `construct-signatures`", ", of a class's value"),
    ("row `symbols`", ", of `symbol`"),
    ("row `any-ban`", ", of `any`"),
    ("row `function-expando`", ", of a function with members"),
    ("row `this-outside-class`", ", of a `this` parameter"),
    ("CD-163", ", of an `infer` name bound to an inner name"),
    (
        "row `generic-value-conversions`",
        ", of a generic function JavaScript may call itself",
    ),
    (
        "holds itself inside a generic function type",
        ", that holds itself through a generic function type",
    ),
    ("CD-375", ", of an interface's `this` in a package"),
];

/// The class of a refusal of `construct` with the notes `notes`: the
/// construct's (`construct_class`), and of one refused for a type it holds
/// the part of the type the note names. The construct's text does not say
/// it (an alias's name, `typeof C`).
pub(super) fn refusal_class<'n>(construct: &str, notes: impl Iterator<Item = &'n str>) -> String {
    let class = construct_class(construct);
    if !OF_A_TYPE.contains(&class.as_str()) {
        return class;
    }
    let notes: Vec<&str> = notes.collect();
    let part = PARTS
        .iter()
        .find(|(named, _)| notes.iter().any(|note| note.contains(named)));
    match part {
        Some((_, part)) => format!("{class}{part}"),
        None => class,
    }
}

/// The owners of the refused constructs.
pub(super) struct Owners {
    owners: BTreeMap<String, String>,
    problems: Vec<String>,
}

impl Owners {
    pub(super) fn read(path: &Path, documents: &Documents) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        Self::parse(&text, documents)
    }

    pub(super) fn parse(text: &str, documents: &Documents) -> Self {
        let mut owners = BTreeMap::new();
        let mut problems = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let (Some(construct), Some(owner)) = (fields.next(), fields.next()) else {
                problems.push(format!(
                    "--- owners.tsv ---\nline {}: `{line}` is not `<construct>\\t<owner>[\\t<note>]`",
                    i + 1
                ));
                continue;
            };
            if !documents.is_plan_row(owner) {
                problems.push(format!(
                    "--- owners.tsv ---\nline {}: `{owner}` is no row of docs/plan.md that is not done",
                    i + 1
                ));
            }
            if owners
                .insert(construct.to_string(), owner.to_string())
                .is_some()
            {
                problems.push(format!(
                    "--- owners.tsv ---\nline {}: `{construct}` is owned twice",
                    i + 1
                ));
            }
        }
        Owners { owners, problems }
    }

    /// The problems of the table's lines.
    pub(super) fn problems(&self) -> &[String] {
        &self.problems
    }

    pub(super) fn owner(&self, construct: &str) -> Option<&str> {
        self.owners.get(construct).map(String::as_str)
    }

    /// The constructs of the table, each with its owner.
    pub(super) fn constructs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.owners.iter().map(|(c, o)| (c.as_str(), o.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_construct_refused_for_a_type_is_classed_by_its_note() {
        let class =
            |construct: &str, notes: &[&str]| refusal_class(construct, notes.iter().copied());
        for (note, part) in PARTS {
            let note = format!("… ({note}, …) …");
            for construct in ["the type `Add<A, B>`", "a `PropertySignature`"] {
                assert_eq!(
                    class(construct, &["another note", &note]),
                    format!("{}{part}", construct_class(construct))
                );
            }
            // Another construct keeps its class.
            assert_eq!(
                class("the type argument `X` for `T`", &[&note]),
                "the type argument `…` for `…`"
            );
        }
        // Of no note, or of another, a type is any type, whatever its text.
        assert_eq!(class("the type `Add<A, B>`", &[]), "the type `…`");
        assert_eq!(class("the type `any`", &["another note"]), "the type `…`");
    }

    #[test]
    fn a_class_leaves_out_what_backticks_hold_but_a_kind() {
        assert_eq!(construct_class("a `ForInStatement`"), "a `ForInStatement`");
        assert_eq!(construct_class("an `AwaitKeyword`"), "an `AwaitKeyword`");
        assert_eq!(construct_class("the type `Foo<T>`"), "the type `…`");
        assert_eq!(
            construct_class("the read of `p` in a pattern, of a value of the type `T`"),
            "the read of `…` in a pattern, of a value of the type `…`"
        );
        assert_eq!(construct_class("a `x` y"), "a `…` y");
        assert_eq!(construct_class("a `lower`"), "a `…`");
        assert_eq!(construct_class("no backticks"), "no backticks");
        assert_eq!(construct_class("the type ``a${any}``"), "the type `…`");
        assert_eq!(
            construct_class("the type `<T>() => Uppercase<`${\"a\"}`> ? 1 : 2`"),
            "the type `…`"
        );
        assert_eq!(
            construct_class("the member `f `abc`.member` of an object type"),
            "the member `…` of an object type"
        );
        assert_eq!(construct_class("an open `quote"), "an open `…`");
        assert_eq!(construct_class("the name `𝑚…` here"), "the name `…` here");
    }

    #[test]
    fn a_line_of_the_table_is_a_construct_and_an_owner_to_do() {
        let documents = Documents::of(
            "| ID | Meaning |\n|---|---|\n| var | x |\n",
            "| ID | Status |\n|---|---|\n| PRF-001 | Planned | x |\n| INT-001 | Done | y |\n",
        );
        let owners = Owners::parse("# a comment\n\na `X`\tPRF-001\tits note\n", &documents);
        assert!(owners.problems().is_empty(), "{:?}", owners.problems());
        assert_eq!(owners.owner("a `X`"), Some("PRF-001"));
        for (text, problem) in [
            ("a `X`\n", "is not `<construct>"),
            (
                "a `X`\tINT-001\n",
                "is no row of docs/plan.md that is not done",
            ),
            (
                "a `X`\tINT-999\n",
                "is no row of docs/plan.md that is not done",
            ),
            ("a `X`\tPRF-001\na `X`\tPRF-001\n", "is owned twice"),
        ] {
            let owners = Owners::parse(text, &documents);
            assert_eq!(
                owners.problems().len(),
                1,
                "{text:?}: {:?}",
                owners.problems()
            );
            assert!(
                owners.problems()[0].contains(problem),
                "{text:?}: {:?}",
                owners.problems()
            );
        }
    }
}
