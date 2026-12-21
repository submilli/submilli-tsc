//! Tests of the note of a refused narrowing (PRF-005, D-956).

use super::tests::structured;
use crate::diagnostic::{Diagnostic, Help};

/// The notes of the diagnostics of `code` in `source`, and the messages
/// of their related locations with the text each spans.
fn notes(source: &str, code: &str) -> Vec<(Vec<String>, Vec<(String, String)>)> {
    structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(|diagnostic: &Diagnostic| {
            let notes = diagnostic
                .help
                .iter()
                .filter_map(|help| match help {
                    Help::Note { text } if text.contains("holds no narrowing") => {
                        Some(text.clone())
                    }
                    _ => None,
                })
                .collect();
            let related = diagnostic
                .related
                .iter()
                .filter(|related| related.message.contains("assign"))
                .map(|related| {
                    let (start, end) = (related.span.start as usize, related.span.end as usize);
                    (source[start..end].to_string(), related.message.clone())
                })
                .collect();
            (notes, related)
        })
        .collect()
}

#[test]
fn a_read_another_function_assigns_names_the_write_and_the_repair() {
    let source = "let g: string | number = \"a\";\nfunction set(): void { g = 5; }\nfunction main(): number {\n  if (typeof g === \"string\") {\n    set();\n    return g.length;\n  }\n  return 0;\n}\nmain();\n";
    assert_eq!(
        notes(source, "TS2339"),
        [(
            vec!["`g` holds no narrowing here: another function assigns it, and any call may run that function, so a test or an assignment of `g` does not hold after it (row `narrowing-across-calls`); read `g` into a `const` and narrow that".to_string()],
            vec![("g".to_string(), "`g` is assigned here, in another function".to_string())]
        )]
    );
}

#[test]
fn a_read_past_an_own_call_names_the_call_and_the_repair() {
    let source = "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (typeof g === \"string\") {\n    f(0);\n    return g.length;\n  }\n  return -1;\n}\nf(1);\n";
    assert_eq!(
        notes(source, "TS2339"),
        [(
            vec!["`g` holds no narrowing past a call that may run this function again, which assigns `g` (row `narrowing-across-own-calls`); read `g` into a `const` and narrow that before the call, and read the `const`, not `g`, after it".to_string()],
            vec![("f(0)".to_string(), "this call may run the function that assigns `g`".to_string())]
        )]
    );
}

#[test]
fn a_read_of_a_namespaces_mutable_export_names_why() {
    let source = "namespace N {\n  export let g: string | number = \"a\";\n  export function main(): number {\n    if (typeof g === \"string\") { return g.length; }\n    return 0;\n  }\n}\nN.main();\n";
    assert_eq!(
        notes(source, "TS2339"),
        [(
            vec!["`g` holds no narrowing: it is a mutable export of a namespace, which any code that reaches the namespace's object may assign (row `narrowing-across-calls`); read `g` into a `const` and narrow that".to_string()],
            Vec::new()
        )]
    );
}

#[test]
fn a_diagnostic_in_another_statement_gets_no_note() {
    // The refused read is `k`'s initializer; the error is the next
    // statement's.
    let source = "let g: string | number = \"a\";\nfunction set(): void { g = 5; }\nfunction main(): number {\n  if (typeof g === \"string\") {\n    set();\n    const k = g;\n    const n: number = \"x\";\n    return n + String(k).length;\n  }\n  return 0;\n}\nmain();\n";
    assert_eq!(notes(source, "TS2322"), [(Vec::new(), Vec::new())]);
}

#[test]
fn a_read_no_check_narrows_is_not_told_to_check_it() {
    // The pin's repair checks the read; a check of `found` does not hold
    // where another function assigns it: the repair checks a `const`.
    let source = "let found: string | null = null;\nfunction find(): void {\n  found = \"x\";\n}\nfunction main(): number {\n  if (found !== null) {\n    find();\n    return found.length;\n  }\n  return 0;\n}\nmain();\n";
    let notes: Vec<String> = structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == "TS18047")
        .flat_map(|diagnostic| diagnostic.help.iter())
        .filter_map(|help| match help {
            Help::Note { text } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        notes.contains(&"or store it in a `const` and check that first: `const value = found; if (value !== null) { … }`".to_string()),
        "{notes:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|note| note.starts_with("or check it first")),
        "{notes:?}"
    );
    // A local no other function assigns keeps the pin's repair.
    let source =
        "function main(found: string | null): number {\n  return found.length;\n}\nmain(null);\n";
    let notes: Vec<String> = structured(source)
        .iter()
        .flat_map(|diagnostic| diagnostic.help.iter())
        .filter_map(|help| match help {
            Help::Note { text } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        notes.contains(
            &"or check it first: inside `if (found !== null) { … }` the check narrows `found`"
                .to_string()
        ),
        "{notes:?}"
    );
}

#[test]
fn each_former_cause_program_is_rejected_with_the_repair() {
    // The programs of the rows' causes (`tests/narrowing_refused/`): each
    // error at a read the rows refuse names why and gives the repair.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/narrowing_refused");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 12);
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let noted = structured(&source).iter().any(|diagnostic| {
            diagnostic.help.iter().any(|help| {
                matches!(help, Help::Note { text }
                    if text.contains("holds no narrowing")
                        && text.contains("into a `const` and narrow that"))
            })
        });
        assert!(noted, "{path:?}: {:#?}", structured(&source));
    }
}

#[test]
fn a_note_is_of_the_field_or_arrow_body_that_holds_the_read() {
    // A field's initializer: its own declaration, not the class's.
    let source = "let g: string | number = \"a\";\nfunction set(): void { g = 5; }\nclass C {\n  a: number = typeof g === \"string\" ? g.length : 0;\n  b: string = 1;\n}\nset();\nconsole.log(new C().a);\n";
    assert_eq!(notes(source, "TS2339").len(), 1);
    assert_eq!(notes(source, "TS2339")[0].0.len(), 1);
    assert_eq!(notes(source, "TS2322"), [(Vec::new(), Vec::new())]);
    // An arrow function's expression body.
    let source = "let g: string | number = \"a\";\nfunction set(): void { g = 5; }\nconst f = (): number => typeof g === \"string\" ? g.length : 0;\nset();\nconsole.log(f());\n";
    assert_eq!(notes(source, "TS2339")[0].0.len(), 1);
}

#[test]
fn an_own_calls_note_points_at_the_call() {
    // The call node of the `finally` spans the `try` block: the related
    // location is the call in it that may run the function again.
    let source = "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (typeof g === \"string\") {\n    try {\n      console.log(\"a\");\n      if (n > 9) { f(0); throw new Error(\"x\"); }\n    } finally {\n      console.log(g.length);\n    }\n  }\n  return -1;\n}\nf(1);\n";
    assert_eq!(
        notes(source, "TS2339")[0].1,
        [(
            "f(0)".to_string(),
            "this call may run the function that assigns `g`".to_string()
        )]
    );
}

#[test]
fn a_read_whose_type_the_call_did_not_change_gets_no_note() {
    // After `f(0)` the pin's walk has no narrowing of `g` either.
    let source = "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  f(0);\n  const z: number = typeof g === \"string\" ? \"x\" : 1;\n  return z;\n}\nf(1);\n";
    assert_eq!(notes(source, "TS2322"), [(Vec::new(), Vec::new())]);
}

#[test]
fn a_members_note_at_a_refused_read_narrows_a_const() {
    // `typeof g` narrows nothing past `set()`: the union's repair narrows
    // a `const` of `g`.
    let notes = |source: &str| -> Vec<String> {
        structured(source)
            .iter()
            .filter(|diagnostic| diagnostic.code.to_string() == "TS2339")
            .flat_map(|diagnostic| diagnostic.help.iter())
            .filter_map(|help| match help {
                Help::Note { text } if text.contains("to one member first") => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    let source = "let g: string | number = \"a\";\nfunction set(): void { g = 5; }\nfunction main(): number {\n  if (typeof g === \"string\") {\n    set();\n    return g.length;\n  }\n  return 0;\n}\nmain();\n";
    assert_eq!(
        notes(source),
        [
            "read `g` into a `const` and narrow that to one member first: `typeof`, `instanceof` or a discriminant field"
        ]
    );
    // A union read no row refused keeps the pin's repair.
    let source = "function main(g: string | number): number {\n  return g.length;\n}\nmain(1);\n";
    assert_eq!(
        notes(source),
        [
            "narrow `string | number` to one member first: `typeof`, `instanceof` or a discriminant field"
        ]
    );
}

#[test]
fn the_notes_of_many_refused_reads_in_one_statement_are_linear() {
    // 20,000 refused reads of `g` in one statement, each a TS2339: each
    // diagnostic's note looks at one read per variable of the statement,
    // not at every read (about 15 s when it looked at each).
    let reads = vec!["g.length"; 20_000].join(", ");
    let source = format!(
        "let g: string | number = \"a\";\nfunction set(): void {{ g = 5; }}\nfunction main(): number {{\n  if (typeof g === \"string\") {{\n    set();\n    const ls = [{reads}];\n    return ls.length;\n  }}\n  return 0;\n}}\nmain();\n"
    );
    let start = std::time::Instant::now();
    let noted = notes(&source, "TS2339");
    let elapsed = start.elapsed();
    assert!(!noted.is_empty());
    assert!(noted.iter().all(|(notes, _)| notes.len() <= 1));
    assert_eq!(noted.first().map(|(notes, _)| notes.len()), Some(1));
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn a_function_too_large_for_flow_analysis_has_its_one_error_and_no_note() {
    // 2,100 tests before the own call: the pin's walk stops at its depth
    // limit (TS2563); the second walk, made only for the note, is not made
    // where the analysis is disabled.
    let tests = "    if (c) { n++; }\n".repeat(2_100);
    let source = format!(
        "let g: string | number = \"a\";\nfunction f(n: number, c: boolean): number {{\n  if (n === 0) {{ g = 5; return 0; }}\n  if (typeof g === \"string\") {{\n{tests}    if (c) {{ f(0, c); }}\n    return g.length;\n  }}\n  return -1;\n}}\nf(1, true);\n"
    );
    let diagnostics = structured(&source);
    let codes: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect();
    assert_eq!(codes, ["TS2563"]);
    assert!(diagnostics.iter().all(|diagnostic| {
        diagnostic
            .help
            .iter()
            .all(|help| !matches!(help, Help::Note { text } if text.contains("holds no narrowing")))
    }));
}
