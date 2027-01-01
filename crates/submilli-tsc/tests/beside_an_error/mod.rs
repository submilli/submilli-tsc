//! What a program with an error refuses, held to what it refuses once the
//! error is fixed.
//!
//! A case is a body and the places the lowering refuses, stated once for
//! both forms of the program. The error is written in the body as
//! `«wrong¦fixed»`; a body of none stands beside `const f = (x) => x;`
//! (TypeScript's TS7006), whose fixed form is `(x: number) => x`. `$X` is
//! the type that error decides (`ReturnType<typeof f>`), `$Y` a `symbol`
//! cast. A place may write its error so too.

#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};

use crate::common::time_limits::time_limit;
use crate::common::typecheck_to_typed_ast;

const FILE: FileId = FileId(4);

/// `text`, each error written in it as it is or `fixed`.
fn form(text: &str, fixed: bool) -> String {
    let body = text
        .replace("$X", "ReturnType<typeof f>")
        .replace("$Y", "1 as unknown as symbol");
    let mut written = String::new();
    let mut rest = body.as_str();
    while let Some((before, after)) = rest.split_once('«') {
        let (choice, after) = after.split_once('»').unwrap();
        let (wrong, right) = choice.split_once('¦').unwrap();
        written.push_str(before);
        written.push_str(if fixed { right } else { wrong });
        rest = after;
    }
    written.push_str(rest);
    written
}

/// The program of `body`, its error as it is or `fixed`.
pub fn program(body: &str, fixed: bool) -> String {
    let written = form(body, fixed);
    if body.contains('«') {
        written
    } else {
        let parameter = if fixed { "x: number" } else { "x" };
        format!("const f = ({parameter}) => x;\n{written}")
    }
}

/// Whether `diagnostic` is a refusal of the lowering's.
fn is_refusal(diagnostic: &Diagnostic) -> bool {
    diagnostic.message.starts_with("this compiler cannot lower")
        || diagnostic.message.contains("cannot be checked at run time")
}

/// The places (source texts) of the lowering's refusals of `source`,
/// sorted, and whether another error is reported; no internal failure.
pub fn refused(source: &str) -> (Vec<String>, bool) {
    let found = typecheck_to_typed_ast(source, FILE).1;
    let mut places = Vec::new();
    let mut rejected = false;
    for diagnostic in &found {
        assert!(
            !diagnostic.message.contains("internal compiler failure"),
            "{source}\n{found:#?}"
        );
        if is_refusal(diagnostic) {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            places.push(source.get(start..end).unwrap().to_string());
        } else if diagnostic.severity == submilli_front_end::Severity::Error {
            rejected = true;
        }
    }
    places.sort();
    (places, rejected)
}

/// Asserts that each body refuses its stated places with its error, which
/// is reported, and once that is fixed.
pub fn as_fixed(cases: &[(&str, &[&str])]) {
    for (body, stated) in cases {
        let stated = |fixed: bool| {
            let mut places: Vec<String> = stated.iter().map(|place| form(place, fixed)).collect();
            places.sort();
            places
        };
        let wrong = program(body, false);
        let (places, rejected) = refused(&wrong);
        assert!(rejected, "no error: {wrong}");
        assert_eq!(places, stated(false), "{wrong}");
        let fixed = program(body, true);
        assert_eq!(refused(&fixed).0, stated(true), "{fixed}");
    }
}

/// Asserts that the program of `body`, with its error, is decided within
/// `limit`.
pub fn decided_within(limit: Duration, body: &str) {
    let source = program(body, false);
    let started = Instant::now();
    let _ = refused(&source);
    let taken = started.elapsed();
    let head: String = source.chars().take(120).collect();
    assert!(taken < time_limit(limit), "{taken:?}: {head}");
}
