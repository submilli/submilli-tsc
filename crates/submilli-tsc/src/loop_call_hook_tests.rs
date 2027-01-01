//! The type of a `const` in a loop whose value is a conditional of calls, each
//! given what the loop assigns from that `const` (row `loop-call-circularity`,
//! O-1150; PRF-481, the checker's `loop_calls`), in both modes: `pin` mode
//! reports TypeScript's circle (TS7022), and `submilli` mode gives the union of
//! the calls' results, as where the type is written.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::Duration;

use crate::loop_condition_hook_tests::timed;
use crate::profile_hook_tests::{Checked, pin, submilli};
use crate::time_limits::time_limit;

const PAGES: &str = "interface Page { items: number[]; next: string | null }
interface Total { total: number; next: string | null }
interface Linked { next: string | null; again(c: string | null): Linked }
interface Options { limit: number; cursor?: string }
declare function listA(c: string | null): Page;
declare function listB(c: string | null): Page;
declare function totals(c: string | null): Total;
declare function linked(c: string | null): Linked;
declare function listed(o: Options): Page;
declare function numbered(c: number): Page;
declare function generic<T>(c: T): { value: T; next: string | null };
declare function maybe(c: string | null): Page | undefined;
declare const over: { (c: null): Page; (c: string | null): Total };
declare class Lister { constructor(c: string | null); next: string | null }
";

/// The codes of the errors of `checked`, in order.
fn codes(checked: &Checked) -> Vec<&str> {
    let codes = checked.diagnostics.iter();
    codes
        .map(|diagnostic| diagnostic.split(':').next().unwrap())
        .collect()
}

/// A function that declares `cursor`, and `body` in it.
fn paged(body: &str) -> String {
    format!(
        "{PAGES}function f(k: boolean, n: number): void {{\n  let cursor: string | null = null;\n  {body}\n}}\nconsole.log(f);\n"
    )
}

/// Asserts that `pin` mode reports a circle and nothing else in the loop
/// `body`, and that `submilli` mode gives `probe` the type `ours`, with no
/// error.
fn accepted(body: &str, ours: &str) {
    let source = paged(body);
    let pinned = pin(&source);
    assert!(
        !pinned.diagnostics.is_empty() && codes(&pinned).iter().all(|code| *code == "TS7022"),
        "{source}\n{:?}",
        pinned.diagnostics
    );
    let checked = submilli(&source);
    assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
    assert_eq!(checked.probes, [ours], "{source}");
}

/// Asserts that both modes report the errors `expected` of the loop `body`.
fn refused(body: &str, expected: &[&str]) {
    let source = paged(body);
    for checked in [pin(&source), submilli(&source)] {
        assert_eq!(
            codes(&checked),
            expected,
            "{source}\n{:?}",
            checked.diagnostics
        );
    }
}

/// The loop that reads pages by `page`, the value of `probe`.
fn looped(page: &str) -> String {
    format!(
        "while (true) {{ const probe = {page}; if (probe.next === null) {{ break; }} cursor = probe.next; }}"
    )
}

#[test]
fn a_const_of_a_conditional_of_calls_has_the_calls_types_in_submilli_mode() {
    for (page, ours) in [
        ("k ? listA(cursor) : listB(cursor)", "Page"),
        ("k ? listA(cursor) : totals(cursor)", "Page | Total"),
        // The condition asks for the cursor too.
        ("cursor === null ? listA(null) : listA(cursor)", "Page"),
        (
            "cursor === null ? listed({ limit: 1 }) : listed({ limit: 1, cursor })",
            "Page",
        ),
        // A way that is a conditional, and parentheses.
        (
            "(k ? (n > 1 ? listA(cursor) : listB(cursor)) : (totals(cursor)))",
            "Page | Total",
        ),
        // The other ways that TypeScript has the type of without a full check.
        ("k ? (listA(cursor) as Page) : listB(cursor)", "Page"),
        ("k ? new Lister(cursor) : new Lister(null)", "Lister"),
    ] {
        accepted(&looped(page), ours);
    }
}

#[test]
fn each_loop_and_each_way_to_the_cursor_is_accepted() {
    for body in [
        "do { const probe = k ? listA(cursor) : listB(cursor); cursor = probe.next; } while (cursor !== null);",
        "for (let i = 0; i < n; i++) { const probe = k ? listA(cursor) : listB(cursor); cursor = probe.next; }",
        "for (const q of [1, 2]) { const probe = q > n ? listA(cursor) : listB(cursor); cursor = probe.next; }",
        // The next cursor in a `const` of its own, and the options in one.
        "while (true) { const probe = k ? listA(cursor) : listB(cursor); const next = probe.next; if (next === null) { break; } cursor = next; }",
        "while (true) { const o = cursor === null ? { limit: 1 } : { limit: 1, cursor }; const probe = k ? listed(o) : listB(null); if (probe.next === null) { break; } cursor = probe.next; }",
    ] {
        accepted(body, "Page");
    }
}

#[test]
fn the_calls_and_the_reads_are_still_checked() {
    for (body, expected) in [
        (
            looped("k ? listA(cursor) : numbered(cursor)"),
            "TS2345: Argument of type 'string | null' is not assignable to parameter of type 'number'.",
        ),
        (
            looped("k ? listA(cursor) : listB(5)"),
            "TS2345: Argument of type 'number' is not assignable to parameter of type 'string'.",
        ),
        (
            "while (true) { const probe = k ? listA(cursor) : totals(cursor); cursor = probe.next; if (probe.total > n) { break; } }".to_string(),
            "TS2339: Property 'total' does not exist on type 'Page | Total'.",
        ),
    ] {
        let source = paged(&body);
        let checked = submilli(&source);
        assert_eq!(checked.diagnostics.len(), 1, "{source}\n{:?}", checked.diagnostics);
        assert!(
            checked.diagnostics[0].starts_with(expected),
            "{source}\n{:?}",
            checked.diagnostics
        );
    }
}

#[test]
fn a_way_of_no_one_plain_signature_keeps_typescripts_error() {
    for page in [
        "k ? generic(cursor) : listB(cursor)",
        "k ? over(cursor) : listB(cursor)",
    ] {
        refused(&looped(page), &["TS7022"]);
    }
    // A way that is no call, a `??` and a `||`, a `let` and a pattern.
    for body in [
        "while (true) { const probe = k ? listA(cursor) : null; if (probe === null) { break; } cursor = probe.next; }",
        "while (true) { const probe = maybe(cursor) ?? listB(cursor); if (probe.next === null) { break; } cursor = probe.next; }",
        "while (true) { const probe = maybe(cursor) || listB(cursor); if (probe.next === null) { break; } cursor = probe.next; }",
        "while (true) { let probe = k ? listA(cursor) : listB(cursor); if (probe.next === null) { break; } cursor = probe.next; }",
        "while (true) { const { next } = k ? listA(cursor) : listB(cursor); if (next === null) { break; } cursor = next; }",
    ] {
        refused(body, &["TS7022"]);
    }
}

#[test]
fn a_const_that_its_own_callee_reads_is_still_a_circle() {
    refused(
        &looped("k ? probe.again(cursor) : linked(cursor)"),
        &["TS7022", "TS2448"],
    );
    refused(
        "while (true) { const from = probe; const probe = k ? from.again(cursor) : linked(cursor); if (probe.next === null) { break; } cursor = probe.next; }",
        &["TS7022", "TS2448", "TS7022"],
    );
}

/// Two sources, each of whose pages goes on with the other: what `source.open`
/// gives is known only once every turn of the loop is.
const SOURCES: &str = "interface Text { next: Source; value: string; open: Open }
interface Num { next: Source; value: number; open: Open }
interface TextSource { kind: \"t\"; open(from: Source): Text }
interface NumSource { kind: \"n\"; open(from: Source): Num }
type Source = TextSource | NumSource;
type Open = ((from: Source) => Text) | ((from: Source) => Num);
declare const text: TextSource;
declare function wrap<T>(v: T): { open(from: Source): { value: T; next: Source } };
declare function pick(from: Source): Source;
";

/// A loop over sources, with `body` in it, reading `source`.
fn sourced(body: &str) -> String {
    format!(
        "{SOURCES}function f(k: boolean): void {{\n  let source: Source = text;\n  let open: Open = text.open;\n  for (let turn = 0; turn < 2; turn++) {{ {body} }}\n}}\nconsole.log(f);\n"
    )
}

#[test]
fn a_callee_that_the_loop_gives_another_type_is_still_a_circle() {
    // The type of the first turn alone (`Text`) would be wrong for the next.
    for (body, expected) in [
        (
            "const probe = k ? source.open(text) : source.open(source); const v: string = probe.value; source = probe.next;",
            vec!["TS7022"],
        ),
        // The source is asked first, for another variable.
        (
            "const kind = source.kind; const probe = k ? source.open(text) : source.open(source); source = probe.next;",
            vec!["TS7022"],
        ),
        // A function that the loop assigns.
        (
            "const probe = k ? open(text) : open(source); const v: string = probe.value; open = probe.open; source = probe.next;",
            vec!["TS7022"],
        ),
        // A callee that is itself of a call that takes the source.
        (
            "const probe = k ? wrap(source.kind).open(text) : wrap(source.kind).open(source); source = probe.next;",
            vec!["TS7022"],
        ),
        (
            "const probe = k ? pick(source).open(text) : pick(source).open(source); source = probe.next;",
            vec!["TS7022"],
        ),
    ] {
        let source = sourced(body);
        for checked in [pin(&source), submilli(&source)] {
            assert_eq!(
                codes(&checked),
                expected,
                "{source}\n{:?}",
                checked.diagnostics
            );
        }
    }
}

#[test]
fn a_callee_that_the_loop_leaves_as_it_is_has_its_narrowed_type() {
    // `source` is assigned, and `open` is not: it is `text.open` in every turn.
    let source = sourced(
        "const probe = k ? open(text) : open(source); const v: string = probe.value; source = probe.next;",
    );
    assert_eq!(codes(&pin(&source)), ["TS7022"], "{source}");
    let checked = submilli(&source);
    assert_eq!(checked.diagnostics, Vec::<String>::new(), "{source}");
    assert_eq!(checked.probes, ["Text"], "{source}");
}

#[test]
fn outside_a_loop_the_circle_is_typescripts() {
    let source = format!(
        "{PAGES}declare function later(f: () => unknown): Page;\nfunction f(k: boolean): void {{\n  const page = k ? later(() => page) : listA(null);\n  console.log(page.next);\n}}\nconsole.log(f);\n"
    );
    for checked in [pin(&source), submilli(&source)] {
        assert_eq!(
            codes(&checked),
            ["TS7022", "TS7024"],
            "{:?}",
            checked.diagnostics
        );
    }
}

#[test]
fn a_conditional_of_many_ways_is_typed_in_bounded_time() {
    let ways = 1000;
    let mut page = String::new();
    for way in 0..ways {
        write!(page, "n === {way} ? listA(cursor) : ").unwrap();
    }
    let source = paged(&looped(&format!("{page}listB(cursor)")));
    let (checked, elapsed) = timed(source);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert_eq!(checked.probes, ["Page"]);
    let limit = time_limit(Duration::from_secs(10));
    assert!(elapsed < limit, "{ways} ways took {elapsed:?}");
}
