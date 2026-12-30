//! The stack that the reads by texts of keys take (PRF-281, row
//! `object-assign-record-source`): a value made of such a read, whose write is
//! of the read that another is made of, asks for no type below that one's. So
//! does the question that is asked once the check is over, whether it guessed right
//! (PRF-289, D-1686).

#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;

use submilli_tsc_core::options::Profile;

use crate::front_end::submilli_options;
use crate::prelude::CompilerOptions;
use crate::profile_hook_tests::{submilli, with_probes};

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

/// `count` values, each written in a callback with what the text of the one before
/// reads, itself or by its type alone (`is_by_a_type`), and the first with what a
/// key reads: what each holds is told after the check.
fn guesses(count: usize, is_by_a_type: bool) -> String {
    let mut source = String::from("const m: Record<string, number> = { y: 6 };\n");
    for at in 0..count {
        writeln!(
            source,
            "const r{at} = Object.assign({{ z: \"a\" as string | number }}, m);"
        )
        .unwrap();
    }
    source.push_str("function g0(j: string, k: string): void { r0[j] = r0[k]; }\n");
    for at in 1..count {
        let before = at.saturating_sub(1);
        let read = format!("r{before}[`x${{i}}`]");
        let written = if is_by_a_type {
            format!("[{read}].map((d) => d)[0]")
        } else {
            read
        };
        writeln!(
            source,
            "function g{at}(j: string, i: string): void {{ console.log([1].map((e) => {{ r{at}[j] = {written} ?? e; return r{at}[`x${{i}}`]; }})); }}"
        )
        .unwrap();
    }
    source
}

/// Whether another check of `source` is asked for, on a small stack.
fn is_checked_again(source: String) -> bool {
    let options = CompilerOptions {
        profile: Profile::Submilli(Default::default()),
        ..submilli_options()
    };
    std::thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(move || {
            with_probes(&source, options, |checker, _, _, _| {
                checker.settle_typed_facts();
                checker.values_for_another_check(true).is_some()
            })
        })
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn what_a_check_guessed_is_asked_again_on_a_small_stack() {
    assert!(is_checked_again(guesses(800, true)));
    // (The texts say that each holds a text: the guesses were right.)
    assert!(!is_checked_again(guesses(800, false)));
}
