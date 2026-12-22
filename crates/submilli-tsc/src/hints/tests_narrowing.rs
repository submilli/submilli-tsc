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

#[test]
fn a_read_past_an_own_call_in_a_loop_another_read_walked_first_has_its_note() {
    // The second read's walk takes the loop's type from the first read's
    // cache: it meets the own call in the loop too (`LoopEnds`).
    let source = "let g: string | number = \"a\";\nfunction f(n: number, a: number[]): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (typeof g === \"string\") {\n    for (const v of a) { if (v > 0) f(0, a); }\n    const x = g.length;\n    return x + g.length;\n  }\n  return -1;\n}\nf(1, []);\n";
    let noted = notes(source, "TS2339");
    assert_eq!(noted.len(), 2, "{noted:?}");
    assert!(noted.iter().all(|(notes, _)| notes.len() == 1), "{noted:?}");
}

/// The notes of the diagnostics of `code` in `source` of row
/// `path-narrowing-across-calls`, and the related locations of their
/// causes with the text each spans.
fn path_notes(source: &str, code: &str) -> Vec<(Vec<String>, Vec<(String, String)>)> {
    structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(|diagnostic: &Diagnostic| {
            let notes = diagnostic
                .help
                .iter()
                .filter_map(|help| match help {
                    Help::Note { text } if text.contains("path-narrowing-across-calls") => {
                        Some(text.clone())
                    }
                    _ => None,
                })
                .collect();
            let related = diagnostic
                .related
                .iter()
                .filter(|related| related.message.starts_with("this "))
                .map(|related| {
                    let (start, end) = (related.span.start as usize, related.span.end as usize);
                    (source[start..end].to_string(), related.message.clone())
                })
                .collect();
            (notes, related)
        })
        .collect()
}

const BOX: &str =
    "type Box = { v: number | null };\nfunction clear(b: Box): void { b.v = null; }\n";

#[test]
fn a_path_read_past_a_call_names_the_call_and_the_repair() {
    let source = format!(
        "{BOX}export function f(b: Box): number {{\n  if (b.v !== null) {{\n    clear(b);\n    return b.v + 0;\n  }}\n  return 0;\n}}\n"
    );
    assert_eq!(
        path_notes(&source, "TS18047"),
        [(
            vec!["`b.v` holds no narrowing past a call: a call may write any object it reaches, so a test or an assignment of a property does not hold after it (row `path-narrowing-across-calls`); read `b.v` into a `const` and narrow that before the call, and read the `const`, not `b.v`, after it".to_string()],
            vec![("clear(b)".to_string(), "this call may write `b.v`".to_string())]
        )]
    );
}

#[test]
fn a_path_read_past_a_write_through_another_reference_names_the_write() {
    let source = format!(
        "{BOX}export function f(o: Box, p: Box): number {{\n  if (o.v !== null) {{\n    p.v = null;\n    return o.v + 0;\n  }}\n  return 0;\n}}\n"
    );
    assert_eq!(
        path_notes(&source, "TS18047"),
        [(
            vec!["`o.v` holds no narrowing past a write of a property it reads through another reference, which may hold the same object (row `path-narrowing-across-calls`); read `o.v` into a `const` and narrow that before the write, and read the `const`, not `o.v`, after it".to_string()],
            vec![("p.v".to_string(), "this write may change `o.v`".to_string())]
        )]
    );
}

#[test]
fn a_path_read_past_a_loop_another_read_walked_first_has_its_note() {
    // The second read's walk takes the loop's type from the first read's
    // cache: it meets the loop's call too (`LoopEnds`), so its error has
    // the note, and the nullable repair stores the path in a `const`.
    let source = "interface Spec { headers?: string[] }\nexport function f(spec: Spec, out: number[]): void {\n  if (spec.headers !== undefined) {\n    for (const h of spec.headers) out.push(h.length);\n    const n = spec.headers.length;\n    out.push(n + spec.headers.length);\n  }\n}\n";
    let noted = path_notes(source, "TS18048");
    assert_eq!(noted.len(), 2, "{noted:?}");
    for (notes, related) in &noted {
        assert_eq!(notes.len(), 1, "{noted:?}");
        assert_eq!(
            related,
            &[(
                "out.push(h.length)".to_string(),
                "this call may write `spec.headers`".to_string()
            )]
        );
    }
    let stores = structured(source)
        .iter()
        .flat_map(|diagnostic| diagnostic.help.iter())
        .filter(|help| matches!(help, Help::Note { text } if text.starts_with("or store it in a `const`")))
        .count();
    assert_eq!(stores, 2);
}

#[test]
fn a_statements_reads_of_one_path_get_one_note() {
    // Two reads of `b.v` in one statement, each an error: each error has
    // one note of `b.v`; a long path is named by its object and the first
    // 60 characters of its name.
    let source = format!(
        "{BOX}export function f(b: Box): number {{\n  if (b.v !== null) {{\n    clear(b);\n    return b.v + b.v;\n  }}\n  return 0;\n}}\n"
    );
    let noted = path_notes(&source, "TS18047");
    assert_eq!(noted.len(), 2, "{noted:?}");
    assert!(noted.iter().all(|(notes, _)| notes.len() == 1), "{noted:?}");
    let long = "a".repeat(70);
    let source = format!(
        "type Box = {{ {long}: number | null }};\nfunction clear(b: Box): void {{ b.{long} = null; }}\nexport function f(b: Box): number {{\n  if (b.{long} !== null) {{\n    clear(b);\n    return b.{long} + 0;\n  }}\n  return 0;\n}}\n"
    );
    let noted = path_notes(&source, "TS18047");
    let shown = format!("`b.{}…`", "a".repeat(60));
    assert_eq!(noted.len(), 1, "{noted:?}");
    assert!(
        noted.iter().all(|(notes, related)| notes.len() == 1
            && notes.iter().all(|note| note.starts_with(&shown))
            && related.len() == 1),
        "{noted:?}"
    );
}

#[test]
fn a_destructurings_read_is_named_by_its_object_and_property() {
    // `const { v } = o` reads `o.v` by a synthetic access, which has no
    // source text: the note names it by its object and its property, and
    // the call; a key that is no identifier is written as an element.
    let source = format!(
        "{BOX}type Odd = {{ \"a-b\": number | null }};\nfunction clearOdd(b: Odd): void {{ b[\"a-b\"] = null; }}\nexport function f(b: Box): number {{\n  if (b.v !== null) {{\n    clear(b);\n    const {{ v }} = b, n: number = v;\n    return n;\n  }}\n  return 0;\n}}\nexport function h(b: Odd): number {{\n  if (b[\"a-b\"] !== null) {{\n    clearOdd(b);\n    const {{ \"a-b\": v }} = b, n: number = v;\n    return n;\n  }}\n  return 0;\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert_eq!(noted.len(), 2, "{noted:?}");
    let (first, second) = (&noted[0], &noted[1]);
    assert!(
        first.0.len() == 1 && first.0[0].starts_with("`b.v` holds no narrowing past a call"),
        "{noted:?}"
    );
    assert_eq!(
        first.1,
        [(
            "clear(b)".to_string(),
            "this call may write `b.v`".to_string()
        )]
    );
    assert!(
        second.0.len() == 1
            && second.0[0].starts_with("`b[\"a-b\"]` holds no narrowing past a call"),
        "{noted:?}"
    );
}

#[test]
fn a_read_with_no_quoted_text_is_named_by_its_private_name_or_its_key() {
    // A private name on two lines is written after a dot; a long key that
    // is no literal by its own text, cut at 60 characters.
    let source = "class C {\n  #p: number | null = 1;\n  m(g: () => void): number {\n    if (this.#p !== null) {\n      g();\n      return this\n        .#p;\n    }\n    return 0;\n  }\n}\n";
    let noted = path_notes(source, "TS2322");
    assert!(
        noted.len() == 1 && noted[0].0.len() == 1 && noted[0].0[0].starts_with("`this.#p` holds"),
        "{noted:?}"
    );
    let key = "k".repeat(70);
    let source = format!(
        "type R = {{ [key: string]: number | null }};\nexport function f(o: R, {key}: string, j: string, g: () => void): number {{\n  if (o[{key}] !== null && o[j] !== null) {{\n    g();\n    const n: number = o[{key}];\n    const m: number = o[j];\n    return n + m;\n  }}\n  return 0;\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert_eq!(noted.len(), 2, "{noted:?}");
    assert!(
        noted[0].0.len() == 1
            && noted[0].0[0].starts_with(&format!("`o[{}…]` holds", "k".repeat(60))),
        "{noted:?}"
    );
    assert!(
        noted[1].0.len() == 1 && noted[1].0[0].starts_with("`o[j]` holds"),
        "{noted:?}"
    );
}

#[test]
fn a_path_on_lines_of_its_own_is_named_by_its_steps() {
    // `o\r\n .a\r\n .v` has no one-line text, nor has its object: the note
    // names it by its root's text and each step.
    let source = format!(
        "type A = {{ v: number | null }};\ntype O = {{ a: A }};\nfunction clear(o: O): void {{ o.a.v = null; }}\nexport function f(o: O): number {{\r\n  if (o.a.v !== null) {{\r\n    clear(o);\r\n    const probe: number = o\r\n      .a\r\n      .v;\r\n    return probe;\r\n  }}\r\n  return 0;\r\n}}\r\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert!(
        noted.len() == 1 && noted[0].0.len() == 1 && noted[0].0[0].starts_with("`o.a.v` holds"),
        "{noted:?}"
    );
    // An object that is no access and has no one-line text is `…`.
    let source = "type A = { v: number | null };\ntype O = { a: A };\nfunction clear(o: O): void { o.a.v = null; }\nexport function f(o: O): number {\n  if (o.a.v !== null) {\n    clear(o);\n    const probe: number = (o\n      )\n      .a\n      .v;\n    return probe;\n  }\n  return 0;\n}\n";
    let noted = path_notes(source, "TS2322");
    assert!(
        noted.len() == 1 && noted[0].0.len() == 1 && noted[0].0[0].starts_with("`….a.v` holds"),
        "{noted:?}"
    );
    // A key of no literal with no one-line text is `[…]`; a type query's
    // qualified name on two lines is named by its steps.
    let source = "type B = { v: number | null };\nnamespace N { export const K = \"v\"; }\nfunction clear(o: B): void { o.v = null; }\nexport function f(o: B, u: unknown): number {\n  if (o[N.K] !== null && o.v !== null) {\n    clear(o);\n    const probe: number = o[N\n      .K];\n    const typed: number = u as typeof o\n      .v;\n    return probe + typed;\n  }\n  return 0;\n}\n";
    let noted = path_notes(source, "TS2322");
    assert_eq!(noted.len(), 2, "{noted:?}");
    assert!(
        noted[0].0.len() == 1 && noted[0].0[0].starts_with("`o[…]` holds"),
        "{noted:?}"
    );
    assert!(
        noted[1].0.len() == 1 && noted[1].0[0].starts_with("`o.v` holds"),
        "{noted:?}"
    );
    // Past 60 steps, the rest is `…`.
    let steps = 70;
    let types: String = (0..steps)
        .map(|i| format!("type T{i} = {{ n: T{} }};\n", i + 1))
        .collect();
    let chain = "\n      .n".repeat(steps);
    let source = format!(
        "{types}type T{steps} = {{ v: number | null }};\nfunction clear(o: T0): void {{}}\nexport function f(o: T0): number {{\n  if (o{}.v !== null) {{\n    clear(o);\n    const probe: number = o{chain}\n      .v;\n    return probe;\n  }}\n  return 0;\n}}\n",
        ".n".repeat(steps)
    );
    let noted = path_notes(&source, "TS2322");
    let shown = format!("`…{}.v` holds", ".n".repeat(59));
    assert!(
        noted.len() == 1 && noted[0].0.len() == 1 && noted[0].0[0].starts_with(&shown),
        "{noted:?}"
    );
}

#[test]
fn a_range_that_is_no_call_is_named_as_code_that_may_run_a_call_or_write() {
    // A `case`'s test that writes a property and runs no call: the note
    // says code that may run a call or write a property, not a call.
    let source = "type Box = { v: number | null; w: number };\nexport function f(o: Box, p: Box, x: number): number {\n  if (o.v !== null) {\n    switch (x) {\n      case (p.w = 2):\n        return o.v;\n    }\n  }\n  return 0;\n}\n";
    let noted = path_notes(source, "TS2322");
    assert_eq!(noted.len(), 1, "{noted:?}");
    assert!(
        noted[0].0.len() == 1
            && noted[0].0[0].starts_with(
                "`o.v` holds no narrowing past code that may run a call or write a property"
            ),
        "{noted:?}"
    );
    assert_eq!(
        noted[0].1,
        [(
            "(p.w = 2)".to_string(),
            "this code may run a call or write a property, which may change `o.v`".to_string()
        )]
    );
}

/// Every help of the one diagnostic of `source`, whose code is `code`, in
/// words (a rewrite as its replacement), and the text of each related
/// location with its message.
fn helps(source: &str, code: &str) -> (Vec<String>, Vec<(String, String)>) {
    let diagnostics = structured(source);
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{diagnostics:#?}");
    };
    assert_eq!(diagnostic.code.to_string(), code);
    let helps = diagnostic
        .help
        .iter()
        .map(|help| match help {
            Help::Note { text } => text.clone(),
            Help::Rewrite { replacement, .. } => replacement.clone(),
            help => format!("{help:?}"),
        })
        .collect();
    let related = diagnostic
        .related
        .iter()
        .map(|related| {
            let (start, end) = (related.span.start as usize, related.span.end as usize);
            (source[start..end].to_string(), related.message.clone())
        })
        .collect();
    (helps, related)
}

const UNDETERMINED: &str = "`b` is declared with no type, and what it holds here does not follow from the code before it in this function, so it is `unknown` (row `evolving-variable-fallback`); give it a type where it is declared (`let b: string | null = null`), or read it into a `const` and narrow that (`const value = b; if (typeof value === \"string\") { … }`)";

fn brand_note(read: &str) -> String {
    format!(
        "`{read}` is `undefined` where the value read is a branded primitive (such as `string & {{ __brand: \"Id\" }}`): the members its brand states are phantom, and no primitive has them (row `brand-member`); state the member optional (`__brand?: \"Id\"`) and test the read, or read the brand from the type only (`Id[\"__brand\"]`)"
    )
}

#[test]
fn a_read_of_an_undetermined_variable_names_its_declaration_and_the_repairs() {
    let source = "let b = null;\nfunction set(): void { b = \"a\"; }\nfunction main(): string {\n  set();\n  return b;\n}\nmain();\n";
    assert_eq!(
        helps(source, "TS2322"),
        (
            vec![UNDETERMINED.to_string()],
            vec![(
                "b".to_string(),
                "`b` is declared here with no type".to_string()
            )]
        )
    );
    // Both repairs check.
    for repaired in [
        source
            .replace("let b = null;", "let b: string | null = null;")
            .replace("return b;", "return b ?? \"\";"),
        source.replace(
            "return b;",
            "const value = b; if (typeof value === \"string\") { return value; }\n  return \"\";",
        ),
    ] {
        assert_eq!(structured(&repaired), [], "{repaired}");
    }
}

#[test]
fn a_read_of_a_brands_phantom_member_names_the_row_and_no_repair_that_gives_it_no_value() {
    // Every value reads `undefined`: `x.m!`, a fallback and a test of it
    // are no repairs.
    for (read, code) in [
        ("x.m()", "TS2722"),
        ("x.tag.length", "TS18048"),
        ("x[\"tag\"].length", "TS2532"),
    ] {
        let source = format!(
            "type Id = string & {{ tag: string; m(): number }};\nfunction f(x: Id): number {{\n  return {read};\n}}\n"
        );
        let named = read.trim_end_matches("()").trim_end_matches(".length");
        assert_eq!(
            helps(&source, code),
            (vec![brand_note(named)], Vec::new()),
            "{read}"
        );
    }
}

#[test]
fn a_read_a_brand_of_a_union_lacks_keeps_the_repairs_of_an_undefined_value() {
    let source = "type Id = string & { tag: string };\nfunction f(x: Id | { tag: string }): number {\n  return x.tag.length;\n}\n";
    assert_eq!(
        helps(source, "TS18048"),
        (
            vec![
                "x.tag!".to_string(),
                "(x.tag ?? \"\")".to_string(),
                "or check it first: inside `if (x.tag !== undefined) { … }` the check narrows `x.tag`".to_string(),
                brand_note("x.tag"),
            ],
            Vec::new()
        )
    );
    // The check narrows it, as the note says.
    let repaired = source.replace(
        "return x.tag.length;",
        "if (x.tag !== undefined) { return x.tag.length; }\n  return 0;",
    );
    assert_eq!(structured(&repaired), []);
}

#[test]
fn a_read_of_a_variable_a_pattern_binds_to_a_phantom_member_names_the_row() {
    let id = "type Id = string & { tag: string };\n";
    for (function, named) in [
        ("function f({ tag }: Id): string { return tag; }", "tag"),
        (
            "function f({ tag: t }: Id): string {\n  const s: string = t;\n  return s;\n}",
            "t",
        ),
        (
            "function f(x: Id): string {\n  const { tag } = x;\n  return tag;\n}",
            "tag",
        ),
    ] {
        assert_eq!(
            helps(&format!("{id}{function}\n"), "TS2322"),
            (vec![brand_note(named)], Vec::new()),
            "{function}"
        );
    }
    // Another variable of the name, and one the pattern binds to a member
    // the primitive has, get no note.
    for function in [
        "function f({ tag }: Id): string { const g = (tag: number): string => { return tag; }; return String(tag).concat(g(1)); }",
        "function f({ tag, length }: Id): string { const s: string = length; return s.concat(String(tag)); }",
    ] {
        let (helps, related) = helps(&format!("{id}{function}\n"), "TS2322");
        assert!(
            helps.iter().all(|help| !help.contains("brand-member")),
            "{helps:?}"
        );
        assert!(related.is_empty());
    }
}

#[test]
fn a_read_a_test_or_an_assignment_gave_a_value_gets_no_brand_note() {
    let id = "type Id = string & { tag: string };\n";
    for function in [
        "function f(x: Id | { tag: string }): number { let { tag } = x; tag = \"s\"; const n: number = tag; return n; }",
        "function f(x: Id | { tag: string }): number { if (x.tag !== undefined) { const n: number = x.tag; return n; } return 0; }",
    ] {
        let (helps, _) = helps(&format!("{id}{function}\n"), "TS2322");
        assert!(
            helps.iter().all(|help| !help.contains("brand-member")),
            "{helps:?}"
        );
    }
    // One no value reaches keeps it: the test is of the member.
    let function = "function f(x: Id): number { if (x.tag) { return x.tag.length; } return 0; }";
    let (helps, _) = helps(&format!("{id}{function}\n"), "TS2339");
    assert_eq!(helps, [brand_note("x.tag")]);
}
