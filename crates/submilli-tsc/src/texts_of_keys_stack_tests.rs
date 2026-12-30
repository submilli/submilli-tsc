//! The stack that the reads by texts of keys take (PRF-281, row
//! `object-assign-record-source`): a value made of such a read, whose write is
//! of the read that another is made of, asks for no type below that one's.

#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;

use crate::profile_hook_tests::submilli;

/// `count` values, each made of a read of `q` by a text, which a write onto the
/// next may be of the text of. (Where `q` is made is not told.)
fn values(count: usize) -> String {
    let mut source = String::from(
        "const m: Record<string, number> = { y: 6 };
const one = (): string => \"1\";
const box = { q: Object.assign({ z: \"a\" as string | number }, m) };
const q = box.q;
",
    );
    for at in 0..count {
        writeln!(
            source,
            "const r{at} = Object.assign({{ z{at}: \"a\" as string | number, w{at}: q[`x{at}-${{one()}}`] }}, m);"
        )
        .unwrap();
    }
    for at in 1..count {
        let before = at.saturating_sub(1);
        writeln!(
            source,
            "function g{at}(i: string, k: string): void {{ r{at}[`x{before}-${{i}}`] = r{at}[k]; }}"
        )
        .unwrap();
    }
    source
}

/// `count` values, each written by a function that the write onto the one before
/// asks whether it is a guard, as its key is given to it.
fn guards(count: usize) -> String {
    let mut source = String::from("const m: Record<string, number> = { y: 6 };\n");
    for at in 0..count {
        writeln!(
            source,
            "const r{at} = Object.assign({{ z: \"a\" as string | number }}, m);"
        )
        .unwrap();
    }
    for at in 0..count {
        let before = at.saturating_sub(1);
        writeln!(
            source,
            "const is{at} = (s: string) => (r{at}[s] = r{at}[\"y\" + s]) === 1;
function g{at}(j: string, k: string): void {{ if (is{at}(j)) {{ r{before}[j] = r{before}[k]; }} }}"
        )
        .unwrap();
    }
    source
}

/// That `source` is checked on a small stack, with no error but of what a key
/// writes.
fn checked_on_a_small_stack(source: String) {
    let checked = std::thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(move || submilli(&source))
        .unwrap()
        .join()
        .unwrap();
    assert!(
        checked
            .diagnostics
            .iter()
            .all(|one| one.starts_with("TS2322: Type 'string | number'")),
        "{:?}",
        checked.diagnostics.first()
    );
}

#[test]
fn values_made_of_one_anothers_texts_are_checked_on_a_small_stack() {
    checked_on_a_small_stack(values(1_000));
}

#[test]
fn guards_that_write_what_another_is_asked_for_are_checked_on_a_small_stack() {
    checked_on_a_small_stack(guards(1_000));
}
