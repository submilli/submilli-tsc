//! Tests of the hints of the syntax errors: a rule holds, and does not where
//! its condition fails.

use std::time::{Duration, Instant};

use submilli_front_end::FileId;

use crate::diagnostic::{Diagnostic, Help};

fn errors(source: &str) -> Vec<Diagnostic> {
    crate::oracle::syntax_errors(source, FileId(0)).unwrap()
}

/// The notes and the edits (`<label>` and the program with it made) of the
/// error `at` of `source`.
fn helps(source: &str, at: usize) -> (Vec<String>, Vec<(String, String)>) {
    let mut notes = Vec::new();
    let mut edits = Vec::new();
    for help in &errors(source)[at].help {
        match help {
            Help::Note { text } => notes.push(text.clone()),
            Help::Rewrite {
                span,
                replacement,
                label,
            } => {
                let mut text = source.to_string();
                text.replace_range(span.start as usize..span.end as usize, replacement);
                edits.push((label.clone(), text));
            }
            other => panic!("{other:?}"),
        }
    }
    (notes, edits)
}

/// The one note of the first error of `source`.
fn note(source: &str) -> String {
    let (notes, _) = helps(source, 0);
    assert_eq!(notes.len(), 1, "{source}: {notes:?}");
    notes[0].clone()
}

/// The program that the one edit of the first error of `source` makes, if it
/// has one.
fn repaired(source: &str) -> Option<String> {
    let (_, mut edits) = helps(source, 0);
    assert!(edits.len() <= 1, "{source}: {edits:?}");
    edits.pop().map(|(_, text)| text)
}

#[test]
fn a_word_of_another_language_is_replaced() {
    for (source, expected) in [
        ("def f(): void { }\n", Some("function f(): void { }\n")),
        ("fn f(): void { }\n", Some("function f(): void { }\n")),
        (
            "if (a) { } elif (b) { }\n",
            Some("if (a) { } else if (b) { }\n"),
        ),
        ("const x = a and b;\n", Some("const x = a && b;\n")),
        ("const x = a or b;\n", Some("const x = a || b;\n")),
        ("if (not a) { }\n", Some("if (!a) { }\n")),
        ("let mut x = 1;\n", Some("let x = 1;\n")),
        ("val x = 1;\n", Some("const x = 1;\n")),
        (
            "struct P { a: number }\n",
            Some("interface P { a: number }\n"),
        ),
        ("pub function f() { }\n", Some("export function f() { }\n")),
        ("try { } except { }\n", Some("try { } catch { }\n")),
        (
            "function f() -> number { return 1; }\n",
            Some("function f(): number { return 1; }\n"),
        ),
        ("x := 1;\n", Some("x = 1;\n")),
        ("if (a <> b) { }\n", Some("if (a !== b) { }\n")),
        ("# text\nf();\n", Some("// text\nf();\n")),
        ("f(“a”);\n", Some("f(\"a\");\n")),
        ("f(‘a’);\n", Some("f('a');\n")),
        // Of another shape: the note alone.
        ("int n = 1;\n", None),
        ("unless (a) { }\n", None),
        ("foreach (x of xs) { }\n", None),
    ] {
        assert_eq!(repaired(source).as_deref(), expected, "{source}");
    }
    assert!(note("int n = 1;\n").contains("`const name: number = 1;`"));
    assert!(note("unless (a) { }\n").contains("`if (!test) { … }`"));
}

#[test]
fn an_arrow_is_written_by_what_it_stands_for() {
    let returns = "follows a `:`";
    let function = "a function without a name is written";
    let member = "a member is read by a `.`";
    let clause = "a clause of a `switch` is written";
    for (source, expected, note_of) in [
        (
            "class A { m() -> number { return 1; } }\n",
            Some("class A { m(): number { return 1; } }\n"),
            returns,
        ),
        (
            "interface A { m() -> number; }\n",
            Some("interface A { m(): number; }\n"),
            returns,
        ),
        (
            "const f = (x: number) -> x + 1;\n",
            Some("const f = (x: number) => x + 1;\n"),
            function,
        ),
        // `user:save();` would be a label, and a call of another function.
        ("user->save();\n", None, member),
        ("user->name = 1;\n", None, member),
        ("f(user)->save();\n", None, member),
        ("xs.map(x -> x * 2);\n", None, member),
        ("const n = u->n;\n", None, member),
        // (A clause of a `match` does not run into the next.)
        ("switch (a) { case 1 -> f(); }\n", None, clause),
        ("switch (a) { case b->c: f(); }\n", None, clause),
        ("switch (a) { default -> f(); }\n", None, clause),
    ] {
        assert_eq!(repaired(source).as_deref(), expected, "{source}");
        let text = note(source);
        assert!(text.contains(note_of), "{source}: {text}");
    }
}

#[test]
fn only_the_quotes_of_the_strings_at_the_error_are_replaced() {
    for (source, expected) in [
        (
            "const a = “x”; const b = '“y”';\n",
            Some("const a = \"x\"; const b = '“y”';\n"),
        ),
        ("f(“x”); // the “note”\n", Some("f(\"x\"); // the “note”\n")),
        ("f(“a”, ‘b’);\n", Some("f(\"a\", 'b');\n")),
        (
            "f(“a”, \"\\\"“b”\", “c”);\n",
            Some("f(\"a\", \"\\\"“b”\", \"c\");\n"),
        ),
        ("f(“a ‘b’ c”);\n", Some("f(\"a ‘b’ c\");\n")),
        // The text between would end the string.
        ("f(“a \"b\" c”);\n", None),
        ("f(‘it’s’);\n", None),
        ("f(“a);\n", None),
    ] {
        assert_eq!(repaired(source).as_deref(), expected, "{source}");
    }
}

#[test]
fn a_name_that_is_such_a_word_is_none() {
    // `val`, `match` and `int` are names here: no statement starts at them.
    for source in ["f(val x);\n", "f(match x);\n", "const y = int x;\n"] {
        let text = note(source);
        assert!(
            !text.contains("declared by") && !text.contains("switch"),
            "{source}: {text}"
        );
    }
    // A program with no syntax error at all gets nothing.
    assert!(errors("const val = 1, match = 2, and = 3; f(val, match, and);\n").is_empty());
}

#[test]
fn the_note_is_the_form_of_the_construct() {
    for (source, expected) in [
        ("for (const x of xs { }\n", "`for…of` loop is written"),
        ("while (a { }\n", "`while` loop is written"),
        ("do { } f;\n", "`do` loop is written"),
        ("switch (a) { case 1 f(); }\n", "clause of a `switch`"),
        ("const o = { a: 1 b: 2 };\n", "an object is written"),
        ("const o = [1 2];\n", "an array is written"),
        ("f(1 2);\n", "arguments are written"),
        ("const x = a ? 1;\n", "a conditional is written"),
        ("import { a b } from \"p\";\n", "an import is written"),
        ("type T = [A B];\n", "a tuple type is written"),
        ("type T = M<A B>;\n", "type arguments are written"),
        (
            "interface I { m(a: A b: B): R }\n",
            "parameters are written",
        ),
        ("function f(): void {\n", "a block ends with `}`"),
        ("class C {\n", "a class is written"),
        ("throw;\n", "a `throw` is written"),
        ("const x = `a${b;\n", "a value in a template is written"),
    ] {
        let text = note(source);
        assert!(text.contains(expected), "{source}: {text}");
    }
}

#[test]
fn an_edit_is_one_the_parser_takes() {
    for (source, expected) in [
        ("f(1;\n", Some("f(1);\n")),
        ("const o = [1 2];\n", Some("const o = [1, 2];\n")),
        (
            "const o = { a: 1 b: 2 };\n",
            Some("const o = { a: 1, b: 2 };\n"),
        ),
        (
            "function f() {\n  g();\n",
            Some("function f() {\n  g();\n}\n"),
        ),
        ("const s = \"a;\n", Some("const s = \"a\";\n")),
        ("f('a);\n", Some("f('a');\n")),
        ("const n = 017;\n", Some("const n = 0o17;\n")),
        ("const n = - 017;\n", Some("const n = - 0o17;\n")),
        ("const n = -017;\n", Some("const n = -0o17;\n")),
        ("const n = -\u{a0}017;\n", Some("const n = -\u{a0}0o17;\n")),
        // Whether a second variable or a second statement was meant.
        ("let x = 1 y;\n", None),
        // The token alone does not repair it.
        ("const x = a ? 1;\n", None),
    ] {
        assert_eq!(repaired(source).as_deref(), expected, "{source}");
    }
}

#[test]
fn an_edit_leaves_the_later_errors_of_other_lines() {
    let source = "f(1;\ng(2;\n";
    assert_eq!(errors(source).len(), 2);
    assert_eq!(repaired(source).as_deref(), Some("f(1);\ng(2;\n"));
    // The first error alone has an edit: a later one may follow from it.
    let (notes, edits) = helps(source, 1);
    assert_eq!((notes.len(), edits.len()), (1, 0), "{notes:?} {edits:?}");
    assert!(notes[0].contains("arguments"), "{notes:?}");
}

#[test]
fn an_error_after_another_on_its_line_may_follow_from_it() {
    let source = "def f(a: number): number { return a; }\n";
    let all = errors(source);
    assert!(all.len() > 1);
    for at in 1..all.len() {
        let (notes, edits) = helps(source, at);
        assert_eq!(
            notes,
            ["it may follow from the error before it on this line: repair that one first"]
        );
        assert!(edits.is_empty());
    }
}

#[test]
fn an_error_within_a_character_has_its_note() {
    // The span the pin gives starts at the second byte of the space.
    assert!(note("const n = -\u{a0}017;\n").contains("-0o17"));
}

/// The time the hints of `source` take, and how many errors have one, of how
/// many.
fn timed(source: &str) -> (Duration, usize, usize) {
    let started = Instant::now();
    let found = errors(source);
    let helped = found.iter().filter(|one| !one.help.is_empty()).count();
    (started.elapsed(), helped, found.len())
}

#[test]
fn the_hints_of_many_syntax_errors_are_bounded() {
    let bound = Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 5 });
    let nested = 900;
    for (what, source, all) in [
        ("lines", "f(1;\n".repeat(20_000), true),
        ("one line", "f(1; ".repeat(20_000), true),
        ("words", "int n = 1;\n".repeat(20_000), true),
        (
            "one long line of blanks",
            format!("f(1{};\n", " ".repeat(1_000_000)),
            true,
        ),
        (
            "errors deep in one construct",
            format!(
                "{}{}{}",
                "[".repeat(nested),
                "1 2,\n".repeat(5_000),
                "]".repeat(nested)
            ),
            true,
        ),
        ("open blocks", "{".repeat(nested), true),
        (
            "a long string",
            format!("const s = \"{};\n", ";".repeat(1_000_000)),
            true,
        ),
    ] {
        let (elapsed, helped, found) = timed(&source);
        assert!(found > 0, "{what}");
        assert!(
            helped > 0 && (!all || helped == found),
            "{what}: {helped} of {found}"
        );
        assert!(elapsed < bound, "{what}: {elapsed:?}");
    }
}
