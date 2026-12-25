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
    let source = "namespace N {\n  export let g: string | number = \"a\";\n  export function main(): number {\n    if (typeof g === \"string\") { return g.length; }\n    return 0;\n  }\n}\nN.main();\nN.g = 5;\n";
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
    // cache: it meets the own call in the loop too (`WalkEnds`).
    let source = "let g: string | number = \"a\";\nfunction f(n: number, a: number[]): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  if (typeof g === \"string\") {\n    for (const v of a) { if (v > 0) f(0, a); }\n    const x = g.length;\n    return x + g.length;\n  }\n  return -1;\n}\nf(1, []);\n";
    let noted = notes(source, "TS2339");
    assert_eq!(noted.len(), 2, "{noted:?}");
    assert!(noted.iter().all(|(notes, _)| notes.len() == 1), "{noted:?}");
}

#[test]
fn the_notes_of_deep_loops_report_no_limit_of_their_own() {
    // The walk made for a note types its loops as the pin does, and asks
    // questions within them that meet the pin's limit of a walk: the
    // program's one error is its own.
    let loops = crate::loop_condition_hook_tests::plain_loops(
        8,
        100,
        ["", "x = y;", "y = x; if (c) { y = true; }"],
    );
    let source = format!("{loops}const wrong: string = 5;\n");
    let start = std::time::Instant::now();
    let diagnostics = structured(&source);
    let elapsed = start.elapsed();
    let codes: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code.to_string())
        .collect();
    assert_eq!(codes, ["TS2322"]);
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn the_walks_for_notes_have_an_allowance_of_their_own() {
    // 1,000 conditions of 16 operands, each past the read of a narrowed
    // variable before it: the notes of the reads end with the allowance,
    // and the program has its one error.
    let operands: Vec<String> = (0..16).map(|index| format!("a{index}")).collect();
    let parameters: Vec<String> = operands
        .iter()
        .map(|name| format!("{name}: number | null"))
        .collect();
    let condition = format!(
        "  if ({}) {{ s = s + 1; }}\n  s = s + z;\n",
        operands.join(" ?? ")
    );
    let source = format!(
        "export function f(z: number | null, {}): number {{\n  let s = 0;\n  if (z === null) {{ return 0; }}\n{}  return s;\n}}\nconst wrong: string = 5;\n",
        parameters.join(", "),
        condition.repeat(600)
    );
    let start = std::time::Instant::now();
    let codes = |source: &str| -> Vec<String> {
        structured(source)
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            .collect()
    };
    assert_eq!(codes(&source), ["TS2322"]);
    let elapsed = start.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(15), "{elapsed:?}");
    // Submilli's rules, which ask the checker after those walks, find what
    // they find where the walks end within the allowance: no type of a walk
    // the allowance ended is kept.
    let asked = "export function h(o: { v: string | null }, z: number | null): string {\n  let t: string | number = 1;\n  if (o.v === null || z === null) { return \"\"; }\n  let n = 0;\n  for (let i = 0; i < 3; i++) {\n    n = n + z;\n    t = t === 1 ? \"a\" : 1;\n    const x: any = t;\n    console.log(x);\n  }\n  const fs: ((s: string) => void)[] = [];\n  fs.forEach.call(fs, o as any);\n  return n > 1 ? \"\" : \"b\";\n}\n";
    let short = source.replacen(&condition.repeat(600), &condition, 1);
    for (padded, plain) in [
        (format!("{source}{asked}"), format!("{short}{asked}")),
        (format!("{asked}{source}"), format!("{asked}{short}")),
    ] {
        let found = codes(&plain);
        assert!(found.len() > 2, "{found:?}");
        assert_eq!(codes(&padded), found);
    }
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
    // cache: it meets the loop's call too (`WalkEnds`), so its error has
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
    // A `case`'s test that runs a call: the note says code that may run a
    // call or write a property, and names the test.
    let source = "type Box = { v: number | null; w: number };\nexport function f(o: Box, p: Box, x: number): number {\n  if (o.v !== null) {\n    switch (x) {\n      case x + clear(p):\n        return o.v;\n    }\n  }\n  return 0;\n}\ndeclare function clear(b: Box): number;\n";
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
            "x + clear(p)".to_string(),
            "this code may run a call or write a property, which may change `o.v`".to_string()
        )]
    );
    // One that writes the path's property is named by the write.
    let source = source.replace("x + clear(p)", "(p.w = 1, p.v = 2)");
    let noted = path_notes(&source, "TS2322");
    assert!(
        noted.len() == 1
            && noted[0].0.len() == 1
            && noted[0].0[0].starts_with("`o.v` holds no narrowing past a write of a property"),
        "{noted:?}"
    );
    assert_eq!(
        noted[0].1,
        [("p.v".to_string(), "this write may change `o.v`".to_string())]
    );
}

#[test]
fn the_end_named_is_the_one_whose_type_reaches_the_read() {
    // I-837: a call before the test, whose `null` the test takes away, and
    // a write on one branch after it.
    let on = |before: &str, after: &str, code: &str| {
        path_notes(
            &format!(
                "{BOX}export function f(o: Box, p: Box, c: boolean): number {{\n  {before}\n  if (o.v !== null) {{\n    {after}\n    const n: number = o.v;\n    return n;\n  }}\n  return 0;\n}}\n"
            ),
            code,
        )
    };
    let named = |noted: &[(Vec<String>, Vec<(String, String)>)]| {
        let [(notes, related)] = noted else {
            panic!("{noted:?}");
        };
        assert_eq!(notes.len(), 1, "{noted:?}");
        related[0].0.clone()
    };
    for (before, after, end) in [
        ("clear(p);", "if (c) { } else { p.v = null; }", "p.v"),
        ("clear(p);", "if (c) { p.v = null; }", "p.v"),
        ("clear(o);", "if (c) { clear(p); }", "clear(p)"),
        ("clear(o);", "while (c) { p.v = null; c = false; }", "p.v"),
        (
            "while (c) { clear(o); c = false; }",
            "clear(p);",
            "clear(p)",
        ),
        ("clear(o);", "try { clear(p); } catch { }", "clear(p)"),
    ] {
        assert_eq!(named(&on(before, after, "TS2322")), end, "{before} {after}");
    }
    // A `switch`'s clause and an assertion's call let no `null` through
    // either.
    for tested in [
        "switch (typeof o.v) {\n    case \"number\":",
        "assert(o.v !== null);\n  {",
    ] {
        let source = format!(
            "{BOX}function assert(c: boolean): asserts c {{\n  if (!c) throw new Error(\"no\");\n}}\nexport function f(o: Box, p: Box, c: boolean): number {{\n  clear(p);\n  {tested}\n    if (c) {{ p.v = null; }}\n    const n: number = o.v;\n    return n;\n  }}\n  return 0;\n}}\n"
        );
        assert_eq!(named(&path_notes(&source, "TS2322")), "p.v", "{tested}");
    }
    // The same for a variable's own calls.
    let source = "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  f(1);\n  if (typeof g === \"string\") {\n    if (n > 1) { f(2); }\n    return g.length;\n  }\n  return -1;\n}\nf(1);\n";
    let noted = notes(source, "TS2339");
    assert_eq!(noted.len(), 1);
    assert_eq!(noted[0].1.len(), 1, "{noted:?}");
    assert_eq!(noted[0].1[0].0, "f(2)");
    // No end's type reaches a read TypeScript types alike: no note.
    let source = format!(
        "{BOX}export function f(o: Box, p: Box): string {{\n  clear(p);\n  if (o.v !== null) {{\n    const s: string = o.v;\n    return s;\n  }}\n  const s: string = o.v;\n  return s;\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert_eq!(noted, [(Vec::new(), Vec::new()), (Vec::new(), Vec::new())]);
}

#[test]
fn an_error_of_a_const_that_holds_a_refused_read_names_the_reads_cause() {
    // I-839: the error is at the `const`'s read, not at the path's.
    let program = |body: &str| {
        format!(
            "{BOX}export function f(b: Box): number {{\n  if (b.v !== null) {{\n    clear(b);\n    {body}\n  }}\n  return 0;\n}}\n"
        )
    };
    let note = |held: &str| {
        (
            vec![format!(
                "`b.v` holds no narrowing past a call: a call may write any object it reaches, so a test or an assignment of a property does not hold after it (row `path-narrowing-across-calls`); `{held}` holds the value read from it: narrow `{held}`"
            )],
            vec![(
                "clear(b)".to_string(),
                "this call may write `b.v`".to_string(),
            )],
        )
    };
    for (body, held) in [
        ("const k = b.v;\n    return k;", "k"),
        ("const k = (b.v);\n    return k;", "k"),
        ("const { v } = b;\n    return v;", "v"),
        ("const { v: k } = b;\n    return k;", "k"),
        (
            "const k = b.v;\n    const each = (): number => {\n      return k;\n    };\n    return each();",
            "k",
        ),
    ] {
        assert_eq!(path_notes(&program(body), "TS2322"), [note(held)], "{body}");
    }
    // The repair the note states checks.
    let repaired =
        program("const k = b.v;\n    if (k !== null) {\n      return k;\n    }\n    return 1;");
    assert_eq!(structured(&repaired), []);
    // A `const` a test narrowed, a `let`, one with a type of its own, a
    // pattern's element with a default, another variable of the name.
    for body in [
        "const k = b.v;\n    if (k !== null) {\n      const s: string = k;\n      return s.length;\n    }",
        "let k = b.v;\n    k = null;\n    const n: number = k;\n    return n;",
        "const k: number | null = b.v;\n    return k;",
        "const { v: k = 1 } = b;\n    return k;",
        "const k = b.v;\n    if (k === null) {\n      const k: string = \"\";\n      return k;\n    }",
    ] {
        assert_eq!(
            path_notes(&program(body), "TS2322"),
            [(Vec::new(), Vec::new())],
            "{body}"
        );
    }
    // Another argument's error is not of the `const` a call also reads.
    let call = |arguments: &str| {
        program(&format!(
            "const k = b.v;\n    const take = (a: number | null, n: number): number => n;\n    return take({arguments});"
        ))
    };
    assert_eq!(
        path_notes(&call("k, \"wrong\""), "TS2345"),
        [(Vec::new(), Vec::new())]
    );
    assert_eq!(path_notes(&call("1, k"), "TS2345"), [note("k")]);
    // Nor another member's, a callee's, or one of a value made from it.
    for (body, code) in [
        (
            "const k = b.v;\n    const z: { a: number; b: number | null } = { a: \"x\", b: k };\n    return z.a;",
            "TS2322",
        ),
        ("const k = b.v;\n    nope(k);\n    return 1;", "TS2304"),
        (
            "const k = b.v;\n    const z: number = \"s\" + String(k);\n    return z;",
            "TS2322",
        ),
        (
            "const k = b.v;\n    const z: number = k === null ? \"s\" : 1;\n    return z;",
            "TS2322",
        ),
    ] {
        assert_eq!(
            path_notes(&program(body), code),
            [(Vec::new(), Vec::new())],
            "{body}"
        );
    }
    // Where the value goes, it is the `const`'s: a name, a member, a
    // target, through what gives it on.
    for body in [
        "const k = b.v;\n    const z: number = k;\n    return z;",
        "const k = b.v;\n    const z: { a: number } = { a: k };\n    return z.a;",
        "const k = b.v;\n    let z: number = 1;\n    z = b.w > 1 ? (k) : 2;\n    return z;",
        "const k = b.v;\n    const z: number = b.w > 1 && k!== 1 ? 1 : k!== 2 ? (0, k) : 1;\n    return z;",
    ] {
        assert_eq!(path_notes(&program(body), "TS2322"), [note("k")], "{body}");
    }
    assert_eq!(
        path_notes(
            &program("const k = b.v;\n    return k.toFixed(1).length;"),
            "TS18047"
        ),
        [note("k")]
    );
}

#[test]
fn a_member_of_a_union_at_a_refused_path_names_the_path() {
    let source = "interface U { t: { k: \"a\"; a: string } | { k: \"b\"; b: number } }\nfunction g(): void { }\nexport function f(u: U): string {\n  if (u.t.k === \"a\") {\n    g();\n    return u.t.a;\n  }\n  return \"\";\n}\n";
    let found = structured(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].help.iter().any(|help| matches!(
            help,
            Help::Note { text }
                if text.starts_with("read `u.t` into a `const` and narrow that to one member first")
        )),
        "{found:?}"
    );
}

/// The notes of the rows of PRF-026 in the diagnostics of `source` of
/// `code`, each with the text of its related location and its message.
fn row_notes(source: &str, code: &str, row: &str) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    for diagnostic in structured(source) {
        if diagnostic.code.to_string() != code {
            continue;
        }
        for help in &diagnostic.help {
            if let Help::Note { text } = help
                && text.contains(row)
            {
                let related = &diagnostic.related[0];
                let (start, end) = (related.span.start as usize, related.span.end as usize);
                found.push((
                    text.clone(),
                    source[start..end].to_string(),
                    related.message.clone(),
                ));
            }
        }
    }
    found
}

#[test]
fn a_read_past_a_cases_test_that_assigns_names_the_write() {
    // I-843.
    let source = "export function f(k: number): number {\n  let s: string | number = 1;\n  switch (k) {\n    case (s = \"x\", 5):\n      break;\n  }\n  const n: number = s;\n  return n;\n}\n";
    assert_eq!(
        row_notes(source, "TS2322", "case-test-assignment"),
        [(
            "`s` holds no narrowing past a `case`'s test that assigns it: any of the tests may have run, so `s` may hold what one assigned (row `case-test-assignment`); assign it before the `switch`, or test `s` again after the `case`".to_string(),
            "s".to_string(),
            "this `case`'s test assigns `s`".to_string()
        )]
    );
    // Both repairs check.
    for repaired in [
        source
            .replace("(s = \"x\", 5)", "5")
            .replace("  switch", "  s = 2;\n  switch"),
        source.replace(
            "const n: number = s;",
            "const n: number = typeof s === \"number\" ? s : 0;",
        ),
    ] {
        assert_eq!(structured(&repaired), [], "{repaired}");
    }
    // One whose test takes the assigned type away has none.
    let tested = source.replace(
        "const n: number = s;",
        "if (typeof s === \"number\") { const n: string = s; return n.length; }\n  const n = 1;",
    );
    assert_eq!(row_notes(&tested, "TS2322", "case-test-assignment"), []);
}

#[test]
fn a_read_a_conditions_right_side_narrows_in_typescript_names_the_left_operand() {
    // Rows `coalesce-assignment-narrowing` (O-205) and
    // `optional-chain-condition-narrowing` (O-206).
    let note = |value: &str, left: &str, row: &str, name: &str| {
        vec![(
            format!(
                "`{name}` holds no narrowing by `{value}`: its value may be that of `{left}`, and then the right side has not run (row `{row}`); test `{name}` in a condition of its own"
            ),
            value.to_string(),
            format!("this may have the value of `{left}`"),
        )]
    };
    let assigned = "coalesce-assignment-narrowing";
    let program = |body: &str| {
        format!(
            "export function f(p: string | number, ok: boolean | null): void {{\n  let done = ok;\n  {body}\n}}\n"
        )
    };
    for operator in ["||=", "??="] {
        let value = format!("done {operator} typeof p === \"string\"");
        let held = format!("const r = ({value});\n  if (r) {{\n    const s: string = p;\n  }}");
        assert_eq!(
            row_notes(&program(&held), "TS2322", assigned),
            note(&value, "done", assigned, "p")
        );
    }
    let value = "done ??= typeof p === \"string\"";
    let branch = format!("if (!({value})) {{\n    const n: number = p;\n  }}");
    assert_eq!(
        row_notes(&program(&branch), "TS2322", assigned),
        note(value, "done", assigned, "p")
    );
    // The one whose test TypeScript narrows by, not one before or after it
    // that leaves the type as it was.
    for body in [
        format!(
            "if (!({value})) {{\n    console.log(1);\n  }}\n  const r = (seen ||= typeof p === \"string\");\n  if (r) {{\n    const s: string = p;\n  }}"
        ),
        format!(
            "const r = (seen ||= typeof p === \"string\");\n  if (r) {{\n    if (!({value})) {{\n      console.log(1);\n    }}\n    const s: string = p;\n  }}"
        ),
    ] {
        let source = program(&format!("let seen = p === 1;\n  {body}"));
        assert_eq!(
            row_notes(&source, "TS2322", assigned),
            note("seen ||= typeof p === \"string\"", "seen", assigned, "p"),
            "{source}"
        );
    }
    let chain = "optional-chain-condition-narrowing";
    assert_eq!(
        row_notes(
            "export function f(q: \"x\" | \"\", z: string): void {\n  if ((q && z)?.includes(\"\")) {\n    const s: \"x\" = q;\n  }\n}\n",
            "TS2322",
            chain
        ),
        note("q && z", "q", chain, "q")
    );
    // The repair checks, and a read TypeScript narrows by none of them has
    // no note.
    assert_eq!(
        structured(&program(
            "done ??= true;\n  if (typeof p === \"string\") {\n    const s: string = p;\n  }"
        )),
        []
    );
    assert_eq!(
        row_notes(
            &program(&format!("console.log({value});\n  const s: string = p;")),
            "TS2322",
            assigned
        ),
        []
    );
}

#[test]
fn a_read_a_coalescing_condition_narrows_in_typescript_names_the_condition() {
    let text = "`p` holds no narrowing by a condition of `??`: its false branch runs for a left operand of `0`, `\"\"` or `false` too, not only for one that is `null` or `undefined` (row `coalesce-condition-narrowing`); test `p` itself";
    let expected = |condition: &str| {
        vec![(
            text.to_string(),
            condition.to_string(),
            "this condition does not narrow `p`".to_string(),
        )]
    };
    let program = |condition: &str| {
        format!(
            "export function f(p: number | null, q: boolean): null {{\n  if ({condition}) {{\n    return null;\n  }}\n  const n: null = p;\n  return n;\n}}\n"
        )
    };
    assert_eq!(
        row_notes(&program("p ?? false"), "TS2322", "coalesce"),
        expected("p ?? false")
    );
    assert_eq!(
        row_notes(&program("q || (p ?? false)"), "TS2322", "coalesce"),
        expected("p ?? false")
    );
    assert_eq!(
        row_notes(&program("p ?? q ?? false"), "TS2322", "coalesce"),
        expected("p ?? q ?? false")
    );
    // The repair checks.
    assert_eq!(structured(&program("p !== null")), []);
    // A condition of another variable, and one past the operands read.
    let other = program("q ?? false").replace("q: boolean", "q: boolean | null");
    assert_eq!(row_notes(&other, "TS2322", "coalesce"), []);
    let long = program(&format!("p{} ?? false", " ?? q".repeat(20)));
    assert_eq!(row_notes(&long, "TS2322", "coalesce"), []);
    // The possibly-null repair tests the variable itself.
    let source = "export function f(p: number | null): string {\n  if (p ?? false) {\n    return \"\";\n  }\n  return p.toFixed(1);\n}\n";
    let (repairs, _) = helps(source, "TS18047");
    assert!(
        repairs
            .iter()
            .any(|help| help.starts_with("or check it first")),
        "{repairs:?}"
    );
}

#[test]
fn a_read_a_loops_later_turn_widens_names_the_loop() {
    // Rows of `loop_condition_hook_tests`: TypeScript gives `string`.
    let source = "export function f(c: boolean): string {\n  let x: string | number | null = \"a\";\n  let acc = \"\";\n  let i = 0;\n  while (i < 3) {\n    i = i + 1;\n    if (typeof x === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n    const s: string = x!;\n    acc = acc.concat(s);\n    if (c) {\n      x = 5;\n    }\n  }\n  return acc;\n}\n";
    let noted = row_notes(source, "TS2322", "loop-incomplete-narrowing");
    assert_eq!(noted.len(), 1, "{:#?}", structured(source));
    assert_eq!(
        noted[0].0,
        "`x` holds no narrowing across the turns of the loop: a later turn may give it another type than the first (row `loop-incomplete-narrowing`); test `x` right before its use, or read it into a `const` there and narrow that"
    );
    assert!(noted[0].1.starts_with("while (i < 3) {"), "{noted:?}");
    assert_eq!(noted[0].2, "a later turn of this loop may change `x`");
    // The repair checks.
    let repaired = source.replace(
        "const s: string = x!;",
        "const s: string = typeof x === \"string\" ? x : \"\";",
    );
    assert_eq!(structured(&repaired), []);
    // A read TypeScript types alike has none.
    let alike = source.replace(
        "    if (typeof x === \"string\") {\n      acc = acc.concat(\"s\");\n    }\n",
        "",
    );
    assert_eq!(structured(&alike).len(), 1);
    assert_eq!(row_notes(&alike, "TS2322", "loop-incomplete-narrowing"), []);
}

#[test]
fn a_read_another_variables_loop_widens_names_the_loop() {
    // I-862: the type that reaches the read comes through another
    // variable, whose loop TypeScript cached before the end of its
    // analysis (ways (a) and (c) of `loop_condition_hook_tests`).
    for (source, name) in [
        (
            "export function f(p: number): string { let acc = \"\"; let b: boolean | string = \"q\"; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; b = b; let k3 = 0; while (k3 < 1) { k3 = k3 + 1; const probe: string = b; acc = acc.concat(String(b), \",\"); } if (p > 0) { b = true; } } return acc; }",
            "b",
        ),
        (
            "export function f(): string { let a: string | boolean = false; let b: string | boolean = false; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; a = b; let k2 = 0; while (k2 < 2) { k2 = k2 + 1; if (a === b) { const probe: false = a; b = a; b = \"t\"; } } } return String(a).concat(String(b)); }",
            "a",
        ),
    ] {
        let noted = row_notes(source, "TS2322", "loop-incomplete-narrowing");
        assert_eq!(noted.len(), 1, "{:#?}", structured(source));
        assert!(
            noted[0]
                .0
                .starts_with(&format!("`{name}` holds no narrowing"))
        );
        assert!(noted[0].1.starts_with("while ("), "{noted:?}");
    }
    // An error TypeScript has too gets none: the read is widened in its
    // own analysis.
    let alike = "export function f(p: number): string { let acc = \"\"; let b: boolean | string = \"q\"; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; const probe: string = b; acc = acc.concat(String(b)); if (p > 0) { b = true; } } return acc; }";
    assert_eq!(structured(alike).len(), 1);
    assert_eq!(row_notes(alike, "TS2322", "loop-incomplete-narrowing"), []);
}

/// The programs of `loop_condition_hook_tests` whose read the row changes,
/// each with TypeScript's type of it.
const WIDENED_READS: [(&str, &str); 8] = [
    (
        "function f(p: number): string { let acc = \"\"; let b: boolean | string = \"q\"; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; b = b; let k3 = 0; while (k3 < 1) { k3 = k3 + 1; const probe = b; acc = acc.concat(String(b), \",\"); } if (p > 0) { b = true; } } return acc; }",
        "string",
    ),
    (
        "function f(): string { let a: string | boolean = false; let b: string | boolean = false; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; a = b; let k2 = 0; while (k2 < 2) { k2 = k2 + 1; if (a === b) { const probe = a; b = a; b = \"t\"; } } } return String(a).concat(String(b)); }",
        "false",
    ),
    (
        "function h(c: boolean): string { let x: string | number | null = null; let w: string | number = 1; let acc = \"\"; let i = 0; while (i < 3) { i = i + 1; if (typeof w === \"number\") { } if (typeof x === \"number\") { } const v1: string | number = (x || 7); w = v1; if (c) { x = \"ab\"; } } const probe = w; return acc.concat(String(w)); }",
        "number",
    ),
    (
        "function f(c: boolean): string { let x: string | number | null = \"a\"; let acc = \"\"; let i = 0; while (i < 3) { i = i + 1; if (typeof x === \"string\") { acc = acc.concat(\"s\"); } const probe = x!; acc = acc.concat(String(x!), \",\"); if (c) { x = 5; } } return acc; }",
        "string",
    ),
    (
        "function f(): string { let x: string | number | null = \"a\"; let y: string | number | null = 2; let i = 0; while (i < 3) { i = i + 1; let k1 = 0; while (k1 < 2) { k1 = k1 + 1; let k2 = 0; while (k2 < 3) { k2 = k2 + 1; x = y; } } if (typeof x === \"string\") { } } const probe = x; return String(x); }",
        "string",
    ),
    (
        "function f(n: number, p: number | null): string { let acc = \"\"; let x: string | number | null = p === null ? n : p; let i = 0; while (i < 2) { i = i + 1; if (x) { const probe = x; acc = acc.concat(\"t\"); } let j = 0; while (j < 3) { j = j + 1; let k = 0; while (k < 3) { k = k + 1; x = acc; } } if (typeof x !== \"object\") { acc = acc.concat(\"o\"); } else { continue; } } return acc; }",
        "number",
    ),
    (
        "function f(): string { let x: string | boolean | null = null; let y: string | boolean | null = true; let z: string | boolean | null = true; let acc = \"\"; let k1 = 0; while (k1 < 1) { k1 = k1 + 1; x = x; x = \"\"; let k5 = 0; while (k5 < 2) { k5 = k5 + 1; z = (y || null); let k7 = 0; while (k7 < 3 - k5) { k7 = k7 + 1; y = z; z = (typeof x === \"string\" ? x : y); } x = y; } if (x !== true) { const probe = x; acc = acc.concat(String(x)); } } return acc; }",
        "string",
    ),
    (
        "function f(): string { let x: string | boolean | null = null; let y: string | boolean | null = null; let z: string | boolean | null = true; let acc = \"\"; let k1 = 0; while (k1 < 4) { k1 = k1 + 1; let k2 = 0; while (k2 < (k1 === 4 ? 1 : 0)) { k2 = k2 + 1; x = z; y = x; } if (y !== null && y !== true) { const probe = y; acc = acc.concat(String(y)); } if (k1 === 2) { x = (z || \"b\"); } else { z = x; } } return acc; }",
        "never",
    ),
];

#[test]
fn each_read_the_loop_row_widens_names_a_loop() {
    // I-862: whatever gave TypeScript its narrower type: the loop's own
    // first pass, another variable's, a join, or the order of its check.
    for (program, pinned) in WIDENED_READS {
        let source = format!(
            "export {}",
            program.replace("const probe = ", &format!("const probe: {pinned} = "))
        );
        let noted = row_notes(&source, "TS2322", "loop-incomplete-narrowing");
        assert_eq!(noted.len(), 1, "{source}\n{:#?}", structured(&source));
        assert!(noted[0].1.starts_with("while ("), "{noted:?}");
    }
}

/// A loop whose `w` TypeScript types a `number` by the order of its check.
const WIDENED_BY_ORDER: &str = r#"let x: string | number | null = null; let w: string | number = 1; let i = 0;
while (i < 3) { i = i + 1; if (typeof w === "number") { } if (typeof x === "number") { } const v: string | number = (x || 7); w = v; if (i > 1) { x = "ab"; } }"#;

#[test]
fn a_read_widened_by_the_order_of_the_check_is_noted_where_it_is_read() {
    // At the top of a module, and after a block that holds the loop.
    for source in [
        format!("export {{}};\n{WIDENED_BY_ORDER}\nconst q: number = w;"),
        format!("export function f(): void {{ {{ {WIDENED_BY_ORDER} const q: number = w; }} }}"),
    ] {
        let noted = row_notes(&source, "TS2322", "loop-incomplete-narrowing");
        assert_eq!(noted.len(), 1, "{source}\n{:#?}", structured(&source));
        assert!(noted[0].1.starts_with("while ("), "{noted:?}");
    }
    // Not at a read that is wrong in TypeScript too, nor in another function.
    for source in [
        format!("export function f(): void {{ {WIDENED_BY_ORDER} const q: boolean = i; }}"),
        format!(
            "export function f(): void {{ {WIDENED_BY_ORDER} }}\nexport function g(w: string | number): number {{ let i = 0; while (i < 3) {{ i = i + 1; }} return w; }}"
        ),
    ] {
        let noted = row_notes(&source, "TS2322", "loop-incomplete-narrowing");
        assert_eq!(noted, [], "{source}");
        assert_eq!(structured(&source).len(), 1, "{source}");
    }
}

/// The trial check of the loops, which finds the reads the order of the check
/// widened, ends at its allowance: labelled loops in another function that
/// jump to each other make its walk exponential in their depth.
#[test]
fn the_trial_check_of_the_loops_ends_at_its_allowance() {
    let depth = 14;
    let opened: String = (1..=depth)
        .map(|level| format!("l{level}: while (c()) {{ "))
        .collect();
    let closed: String = (1..=depth)
        .rev()
        .map(|level| format!("for (; c();) {{ y = y; if (c()) break l{level}; }} }} "))
        .collect();
    let source = format!(
        "function c(): boolean {{ return Math.random() > 0.5; }}\nexport function f(): void {{ {WIDENED_BY_ORDER} const q: boolean = i; }}\nexport function g(): void {{ let y: string | number | null = null; {opened}{closed}y; }}"
    );
    let started = std::time::Instant::now();
    assert_eq!(
        row_notes(&source, "TS2322", "loop-incomplete-narrowing"),
        []
    );
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    assert_eq!(structured(&source).len(), 1);
}

#[test]
fn a_loop_analysed_again_gives_no_note_at_a_read_typed_as_typescript_types_it() {
    // A random program two of whose loops are analysed more than once: the
    // later analysis's first pass finds less than the pin's one does, and is
    // no type the pin kept. The two reads have the pin's type.
    let source = r#"function f(c: boolean): void {
 let x: string | number | boolean | null = "q";
 let y: string | number | boolean | null = "q";
 let z: string | number | boolean | null = 1;
 let k1 = 0;
 while (k1 < 2) { k1 = k1 + 1;
  z = x;
 }
 z = x;
 x = true;
 let k = 0;
 while (k < 3) { k = k + 1;
  if (x === z) {
   let k101 = 0;
   while (k101 < 2) { k101 = k101 + 1;
    if (x) {
     { const first: never = x; }
     x = (y || "b");
    } else {
     const v102: string | number | boolean | null = y; x = v102;
     y = null;
     if (c) { break; }
    }
    let k103 = 0;
    while (k103 < 2) { k103 = k103 + 1;
     x = y;
    }
   }
   { const probe: never = z; }
   z = y;
   { const second: never = x; }
   if (c) { continue; }
  } else {
   { const probe: never = x; }
   x = x;
  }
  if (x === null) {
   y = y;
   if (c) { continue; }
   let k104 = 0;
   while (k104 < 2) { k104 = k104 + 1;
    z = "a";
    if (c) {
     z = z;
     const v105: string | number | boolean | null = x; z = v105;
    } else {
     { const probe: never = z; }
    }
    const v106: string | number | boolean | null = z; y = v106;
   }
   x = z;
   let k107 = 0;
   while (k107 < 2) { k107 = k107 + 1;
    y = y;
    let k108 = 0;
    while (k108 < 2) { k108 = k108 + 1;
     y = 5;
     { const probe: never = x; }
     { const probe: never = x; }
    }
    z = (y || "b");
   }
  }
  if (c) { break; }
  let k109 = 0;
  while (k109 < 2) { k109 = k109 + 1;
   z = x;
   { const probe: never = y; }
  }
 }
 { const probe: never = x; }
 { const probe: never = y; }
 { const probe: never = z; }
}
"#;
    let noted: Vec<bool> = ["first", "second"]
        .into_iter()
        .map(|name| {
            let at = source.find(name).unwrap();
            let diagnostics = structured(source);
            let diagnostic = diagnostics
                .iter()
                .find(|diagnostic| diagnostic.span.start as usize == at)
                .unwrap();
            diagnostic.help.iter().any(|help| {
                matches!(help, Help::Note { text } if text.contains("loop-incomplete-narrowing"))
            })
        })
        .collect();
    assert_eq!(noted, [false, false]);
}

#[test]
fn a_call_that_returns_a_defaulted_parameter_names_the_assignment() {
    // I-880: the closure writes no result, so the error is at its call.
    let source = "export function f(p: number | undefined = 1): number {\n  const g = () => p;\n  p = undefined;\n  return g();\n}\n";
    let row = "closure-parameter-default";
    let note = |call: &str| {
        (
            format!(
                "`{call}` returns the value of `p`, which may be `undefined` when that function runs, though it has a default: an assignment may store `undefined` in it first (row `closure-parameter-default`); give the function a return type, and there test `p` or give a fallback (`p ?? …`)"
            ),
            "p".to_string(),
            "this may store `undefined` in `p`".to_string(),
        )
    };
    assert_eq!(row_notes(source, "TS2322", row), [note("g()")]);
    // Its repair checks.
    let repaired = source.replace("() => p", "(): number => p ?? 1");
    assert_eq!(structured(&repaired), [], "{repaired}");
    // Each form of the function, of the value it returns and of its use.
    for (function, call) in [
        ("function g() { return p; }", "g()"),
        ("const g = function () { return (p); };", "g()"),
        ("const g = (n = 1) => n > 0 ? p : 2;", "g()"),
        (
            "const g = () => { if (p === 3) { return 2; } return p; };",
            "g()",
        ),
        ("const h = () => p; const g = () => h();", "g()"),
        ("const g = () => { const v = p; return v; };", "g()"),
        ("const o = { g: () => p };", "o.g()"),
        ("const o = { g() { return p; } };", "o.g()"),
        ("class C { static g() { return p; } }", "C.g()"),
        ("class C { static g = function () { return p; }; }", "C.g()"),
        ("const g = () => (n1(), p);", "g()"),
        ("const g = () => q1 ?? p;", "g()"),
        ("const g = () => q1 || p;", "g()"),
        ("const g = () => n1() && p;", "g()"),
        ("const g = () => (p satisfies number | undefined);", "g()"),
        ("const g = (() => p);", "g()"),
        // One note, whatever the number of its returns.
        (
            "const g = () => { if (n1() > 1) { return p; } return p; };",
            "g()",
        ),
    ] {
        let source = source
            .replace("const g = () => p;", function)
            .replace("g();", &format!("{call};"));
        let source = format!(
            "{source}let q1: number | undefined = undefined;\nfunction n1() {{ return 1; }}\n"
        );
        assert_eq!(row_notes(&source, "TS2322", row), [note(call)], "{source}");
    }
    // None where what is called has a type of its own.
    for (function, call) in [
        ("const g: () => number | undefined = () => p;", "g()"),
        (
            "const o: { g: () => number | undefined } = { g: () => p };",
            "o.g()",
        ),
        (
            "class C { static g: () => number | undefined = () => p; }",
            "C.g()",
        ),
        ("const o = { get v() { return p; } };", "o.v"),
        ("const g = () => () => p;", "g()()"),
        ("const g = () => ({ p });", "g().p"),
    ] {
        let source = source
            .replace("const g = () => p;", function)
            .replace("g();", &format!("{call};"));
        assert_eq!(row_notes(&source, "TS2322", row), [], "{source}");
        assert!(!structured(&source).is_empty(), "{source}");
    }
    for (used, code) in [
        ("const v: number = g(); return v;", "TS2322"),
        ("const v = g(); return v;", "TS2322"),
        ("return g() + 1;", "TS2532"),
        ("return Math.max(g(), 1);", "TS2345"),
        ("return g().toFixed(1).length;", "TS2532"),
    ] {
        let source = source.replace("return g();", used);
        assert_eq!(row_notes(&source, code, row), [note("g()")], "{source}");
    }
    // An error of another cause, a use that takes the `undefined`, a value
    // that the function tested or does not return, and one it types itself.
    for (function, used, code) in [
        (
            "const g = () => p;",
            "const s: string = g() ?? 1; return s.length;",
            "TS2322",
        ),
        (
            "const g = () => p;",
            "g(); const s: string = 1; return s.length;",
            "TS2322",
        ),
        (
            "const g = () => p;",
            "const v = { a: g(), b: q }; const w: number = v.b; return w;",
            "TS2322",
        ),
        (
            "const g = () => { console.log(p); return q; };",
            "return g();",
            "TS2322",
        ),
        (
            "const g = () => p === undefined ? q : p;",
            "return g();",
            "TS2322",
        ),
        ("const g = () => (p, q);", "return g();", "TS2322"),
        (
            "const g = () => p! + (q as number);",
            "const s: string = g(); return s.length;",
            "TS2322",
        ),
    ] {
        let source = source
            .replace("(p:", "(q: number | undefined, p:")
            .replace("const g = () => p;", function)
            .replace("return g();", used);
        assert!(
            structured(&source)
                .iter()
                .any(|diagnostic| diagnostic.code.to_string() == code),
            "{source}"
        );
        assert_eq!(row_notes(&source, code, row), [], "{source}");
    }
}

#[test]
fn a_closures_read_of_a_defaulted_parameter_names_the_assignment() {
    // Row `closure-parameter-default`.
    let source = "export function f(p: number | undefined = 0): number {\n  const g = (): number => p + 1;\n  p = 2;\n  p = undefined;\n  return g();\n}\n";
    assert_eq!(
        row_notes(source, "TS18048", "closure-parameter-default"),
        [(
            "`p` may be `undefined` when this function runs, though it has a default: an assignment may store `undefined` in it first (row `closure-parameter-default`); test `p` or give a fallback here (`p ?? …`), or assign it a value whose stated type has no `undefined` (a variable's annotation, a function's return type)".to_string(),
            "p".to_string(),
            "this may store `undefined` in `p`".to_string()
        )]
    );
    // The location is the assignment that may, not the first one.
    let [diagnostic] = structured(source).try_into().unwrap();
    let start = diagnostic.related[0].span.start as usize;
    assert!(source[start..].starts_with("p = undefined;"));
    // Each repair checks.
    for repaired in [
        source.replace("=> p + 1", "=> (p ?? 0) + 1"),
        source.replace("=> p + 1", "=> p === undefined ? 0 : p + 1"),
        source.replace("p = undefined;", "p = 3;"),
    ] {
        assert_eq!(structured(&repaired), [], "{repaired}");
    }
    // A value whose type nothing written tells, and the type stated.
    let untold = format!(
        "export class A {{ v = Math.max(1, 2); }}\nexport class B extends A {{}}\n{}",
        source
            .replace("p = undefined;", "p = b.v;")
            .replace("f(p", "f(b: B, p")
    );
    assert_eq!(
        row_notes(&untold, "TS18048", "closure-parameter-default").len(),
        1
    );
    let stated = untold.replace("p = b.v;", "const v: number = b.v; p = v;");
    assert_eq!(structured(&stated), [], "{stated}");
    // A read whose own test gave it a value has another error's helps only.
    let tested = source.replace(
        "=> p + 1",
        "=> { if (p === undefined) { return 0; } const s: string = p; return s.length; }",
    );
    assert_eq!(structured(&tested).len(), 1);
    assert_eq!(
        row_notes(&tested, "TS2322", "closure-parameter-default"),
        []
    );
    // So has a read that its own function set or tested to `undefined`, one
    // whose `undefined` its use takes, and one of an error of another cause.
    let of = |ty: &str, first: &str, read: &str| {
        format!(
            "export function f(q: string | undefined, p: {ty} | undefined = {first}): void {{\n  const g = (): number => {{ {read} }};\n  p = undefined;\n  g();\n}}\n"
        )
    };
    for (source, code) in [
        (of("number", "0", "p = undefined; return p;"), "TS2322"),
        (
            of(
                "string",
                "\"\"",
                "if (p === undefined) { return p; } return 0;",
            ),
            "TS2322",
        ),
        (
            of("string", "\"\"", "return p!.length + q.length;"),
            "TS18048",
        ),
        (
            of("string", "\"\"", "return ((p) ?? \"\").length + q.length;"),
            "TS18048",
        ),
        (
            of("string", "\"\"", "return (p || \"\").length + q.length;"),
            "TS18048",
        ),
        (
            of("string", "\"\"", "return (typeof p).length + q.length;"),
            "TS18048",
        ),
        (
            of("\"a\" | \"b\"", "\"a\"", "return p === \"c\" ? 1 : 2;"),
            "TS2367",
        ),
        (of("{ a: number }", "{ a: 1 }", "return p?.b;"), "TS2339"),
    ] {
        assert!(
            structured(&source)
                .iter()
                .any(|diagnostic| diagnostic.code.to_string() == code),
            "{source}"
        );
        assert_eq!(
            row_notes(&source, code, "closure-parameter-default"),
            [],
            "{source}"
        );
    }
    for source in [
        of("string", "\"\"", "return (q ?? p).length;"),
        of("number", "0", "return p;"),
    ] {
        let code = if source.contains("??") {
            "TS2532"
        } else {
            "TS2322"
        };
        assert_eq!(
            row_notes(&source, code, "closure-parameter-default").len(),
            1,
            "{source}"
        );
    }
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
