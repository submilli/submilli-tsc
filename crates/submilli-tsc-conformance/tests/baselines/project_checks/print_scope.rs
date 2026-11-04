//! Print scopes (n1free): the checker frees the nodes of each to-string call
//! when the call ends (`ast::synthetic::enter_print_scope`, `PrintScope` in
//! `checker/display/printing.rs`), as Go `getNodeBuilder`'s `release` lets the GC
//! take them. A read of a freed node panics, so a check that gives Go's text
//! read none.
//!
//! The fixture `fixtures/print_scope` (the n1note scratch project) has 27
//! errors that print object, mapped, conditional, tuple, generic signature,
//! type predicate, class, enum, late-bound key and long-union types. Its
//! to-string calls pin (a serialized type stored under an enclosing
//! declaration), hit that cache, and make fake scopes (n1note probe: 159
//! calls, 7 pinned, 10 cache hits, 4 fake scopes). The expected text is
//! the output of `tsgo-oracle-fed0bf24149f` (Go N') on the same files: `-p
//! tsconfig.json --pretty false`, run in the fixture dir (the d.ts test
//! went with declaration emit, DEL-003). It ran `tsgo` until DEL-004 (the
//! `--generateTrace` types dump test went with tracing); each check now runs
//! through `ProjectCheck::on_disk`. The check with print scopes off
//! went with its environment switch (DEL-005).

use std::fs;
use std::path::Path;

use crate::support::project_check::{CheckResult, ProjectCheck};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/print_scope");

/// The check of the fixture with `args`.
fn check(args: &[&str]) -> CheckResult {
    ProjectCheck::on_disk(Path::new(FIXTURE), args).run()
}

fn expected(name: &str) -> String {
    let path = Path::new(FIXTURE).join("expected").join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The check must give Go's diagnostics and Go's exit status 2.
fn assert_go_diagnostics(result: &CheckResult, case: &str) {
    assert_eq!(result.status, 2, "{case}: exit status");
    assert_eq!(
        result.output,
        expected("diagnostics.txt"),
        "{case}: diagnostics"
    );
}

#[test]
fn print_scope_diagnostics_are_go_text() {
    for checkers in [&["--singleThreaded"][..], &["--checkers", "4"]] {
        let mut args = vec!["-p", "tsconfig.json", "--pretty", "false"];
        args.extend_from_slice(checkers);
        assert_go_diagnostics(&check(&args), &format!("{checkers:?}"));
        // The same text without truncation (the long union fits).
        args.push("--noErrorTruncation");
        assert_go_diagnostics(&check(&args), &format!("{checkers:?} noErrorTruncation"));
    }
}
