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

/// A function that reads the global `g` of the type `ty`, narrowed by
/// `test`, in `read`, past a call of its own that may assign it (row
/// `narrowing-across-own-calls`).
fn own_call(ty: &str, test: &str, read: &str) -> String {
    format!(
        "let g: {ty} = \"a\";\nfunction f(n: number): number {{\n  if (n === 0) {{\n    g = \"b\";\n    return 0;\n  }}\n  if ({test}) {{\n    f(0);\n    {read}\n  }}\n  return -1;\n}}\nf(1);\n"
    )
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
fn a_diagnostic_in_another_statement_gets_no_note() {
    // The refused read is `k`'s initializer; the error is the next
    // statement's.
    let source = own_call(
        "string | number",
        "typeof g === \"string\"",
        "const k = g;\n    const n: number = \"x\";\n    return n + String(k).length;",
    );
    assert_eq!(notes(&source, "TS2322"), [(Vec::new(), Vec::new())]);
}

#[test]
fn a_read_no_check_narrows_is_not_told_to_check_it() {
    // The pin's repair checks the read; a check of `g` does not hold past a
    // call of the function's own that assigns it: the repair checks a
    // `const`.
    let source = own_call("string | null", "g !== null", "return g.length;");
    let notes: Vec<String> = structured(&source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == "TS18047")
        .flat_map(|diagnostic| diagnostic.help.iter())
        .filter_map(|help| match help {
            Help::Note { text } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        notes.contains(&"or store it in a `const` and check that first: `const value = g; if (value !== null) { … }`".to_string()),
        "{notes:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|note| note.starts_with("or check it first")),
        "{notes:?}"
    );
    // A read no row refused keeps the pin's repair.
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
    assert_eq!(paths.len(), 10);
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
    let condition = |read: &str| format!("(o.v ?? false) ? null : {read}");
    let source = format!(
        "{BOX}const o: Box = {{ v: 1 }};\nclass C {{\n  a: null = {};\n  b: string = 1;\n}}\nclear(o);\nconsole.log(new C().a);\n",
        condition("o.v")
    );
    let noted: Vec<usize> = path_notes(&source, "TS2322").iter().map(Vec::len).collect();
    assert_eq!(noted, [1, 0], "{:#?}", structured(&source));
    // An arrow function's expression body.
    let source = format!(
        "{BOX}const o: Box = {{ v: 1 }};\nconst f = (): null => {};\nclear(o);\nconsole.log(f());\n",
        condition("o.v")
    );
    let noted: Vec<usize> = path_notes(&source, "TS2322").iter().map(Vec::len).collect();
    assert_eq!(noted, [1], "{:#?}", structured(&source));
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
    // `typeof g` narrows nothing past `f(0)`: the union's repair narrows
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
    let source = own_call(
        "string | number",
        "typeof g === \"string\"",
        "return g.length;",
    );
    assert_eq!(
        notes(&source),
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
    let source = own_call(
        "string | number",
        "typeof g === \"string\"",
        &format!("const ls = [{reads}];\n    return ls.length;"),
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

/// The notes of row `coalesce-condition-narrowing`, whose reads may be
/// property paths, of each diagnostic of `code` in `source`.
fn path_notes(source: &str, code: &str) -> Vec<Vec<String>> {
    structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(|diagnostic: &Diagnostic| {
            diagnostic
                .help
                .iter()
                .filter_map(|help| match help {
                    Help::Note { text } if text.contains("coalesce-condition-narrowing") => {
                        Some(text.clone())
                    }
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// Whether each of `noted` has one note, which names its read as `names`
/// does.
fn names(noted: &[Vec<String>], names: &[&str]) -> bool {
    noted.len() == names.len()
        && noted.iter().zip(names).all(|(notes, name)| {
            notes.len() == 1 && notes[0].starts_with(&format!("`{name}` holds no narrowing"))
        })
}

const BOX: &str =
    "type Box = { v: number | null };\nfunction clear(b: Box): void { b.v = null; }\n";

#[test]
fn a_statements_reads_of_one_path_get_one_note() {
    // Two reads of `b.v` in one statement, each an error: each error has
    // one note of `b.v`; a long path is named by its object and the first
    // 60 characters of its name.
    let source = format!(
        "{BOX}export function f(b: Box): null[] {{\n  if (b.v ?? false) {{\n    return [];\n  }}\n  return [b.v, b.v];\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert!(names(&noted, &["b.v", "b.v"]), "{noted:?}");
    let long = "a".repeat(70);
    let source = format!(
        "type Box = {{ {long}: number | null }};\nexport function f(b: Box): null {{\n  if (b.{long} ?? false) {{\n    return null;\n  }}\n  return b.{long};\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    let shown = format!("b.{}…", "a".repeat(60));
    assert!(names(&noted, &[&shown]), "{noted:?}");
}

#[test]
fn a_destructurings_read_is_named_by_its_object_and_property() {
    // `const { v } = o` reads `o.v` by a synthetic access, which has no
    // source text: the note names it by its object and its property; a key
    // that is no identifier is written as an element.
    let source = format!(
        "{BOX}type Odd = {{ \"a-b\": number | null }};\nexport function f(b: Box): null {{\n  if (b.v ?? false) {{\n    return null;\n  }}\n  const {{ v }} = b, n: null = v;\n  return n;\n}}\nexport function h(b: Odd): null {{\n  if (b[\"a-b\"] ?? false) {{\n    return null;\n  }}\n  const {{ \"a-b\": v }} = b, n: null = v;\n  return n;\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert!(names(&noted, &["b.v", "b[\"a-b\"]"]), "{noted:?}");
}

#[test]
fn a_read_with_no_quoted_text_is_named_by_its_private_name_or_its_key() {
    // A private name on two lines is written after a dot; a long key that
    // is no literal by its own text, cut at 60 characters.
    let source = "class C {\n  #p: number | null = 1;\n  m(): null {\n    if (this.#p ?? false) {\n      return null;\n    }\n    return this\n      .#p;\n  }\n}\n";
    let noted = path_notes(source, "TS2322");
    assert!(names(&noted, &["this.#p"]), "{noted:?}");
    let key = "k".repeat(70);
    let source = format!(
        "type R = {{ [key: string]: number | null }};\nexport function f(o: R, {key}: string, j: string): null {{\n  if ((o[{key}] ?? false) || (o[j] ?? false)) {{\n    return null;\n  }}\n  const n: null = o[{key}];\n  const m: null = o[j];\n  return n ?? m;\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    let cut = format!("o[{}…]", "k".repeat(60));
    assert!(names(&noted, &[&cut, "o[j]"]), "{noted:?}");
}

#[test]
fn a_path_on_lines_of_its_own_is_named_by_its_steps() {
    // `o\r\n .a\r\n .v` has no one-line text, nor has its object: the note
    // names it by its root's text and each step.
    let nested = "type A = { v: number | null };\ntype O = { a: A };\n";
    let source = format!(
        "{nested}export function f(o: O): null {{\r\n  if (o.a.v ?? false) {{\r\n    return null;\r\n  }}\r\n  const probe: null = o\r\n    .a\r\n    .v;\r\n  return probe;\r\n}}\r\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert!(names(&noted, &["o.a.v"]), "{noted:?}");
    // An object that is no access and has no one-line text is `…`.
    let source = format!(
        "{nested}export function f(o: O): null {{\n  if (o.a.v ?? false) {{\n    return null;\n  }}\n  const probe: null = (o\n    )\n    .a\n    .v;\n  return probe;\n}}\n"
    );
    let noted = path_notes(&source, "TS2322");
    assert!(names(&noted, &["….a.v"]), "{noted:?}");
    // A key of no literal with no one-line text is `[…]`; a type query's
    // qualified name on two lines is named by its steps.
    let source = "type B = { v: number | null };\nnamespace N { export const K = \"v\"; }\nexport function f(o: B, u: unknown): null {\n  if ((o[N.K] ?? false) || (o.v ?? false)) {\n    return null;\n  }\n  const probe: null = o[N\n    .K];\n  const typed: null = u as typeof o\n    .v;\n  return probe ?? typed;\n}\n";
    let noted = path_notes(source, "TS2322");
    assert!(names(&noted, &["o[…]", "o.v"]), "{noted:?}");
    // Past 60 steps, the rest is `…`.
    let steps = 70;
    let types: String = (0..steps)
        .map(|i| format!("type T{i} = {{ n: T{} }};\n", i + 1))
        .collect();
    let chain = "\n    .n".repeat(steps);
    let source = format!(
        "{types}type T{steps} = {{ v: number | null }};\nexport function f(o: T0): null {{\n  if (o{}.v ?? false) {{\n    return null;\n  }}\n  const probe: null = o{chain}\n    .v;\n  return probe;\n}}\n",
        ".n".repeat(steps)
    );
    let noted = path_notes(&source, "TS2322");
    let shown = format!("…{}.v", ".n".repeat(59));
    assert!(names(&noted, &[&shown]), "{noted:?}");
}

#[test]
fn the_end_named_is_the_one_whose_type_reaches_the_read() {
    // I-837: a call before the test, whose type the test takes away, and
    // another on one branch after it.
    let source = "let g: string | number = \"a\";\nfunction f(n: number): number {\n  if (n === 0) {\n    g = 5;\n    return 0;\n  }\n  f(1);\n  if (typeof g === \"string\") {\n    if (n > 1) { f(2); }\n    return g.length;\n  }\n  return -1;\n}\nf(1);\n";
    let noted = notes(source, "TS2339");
    assert_eq!(noted.len(), 1);
    assert_eq!(noted[0].1.len(), 1, "{noted:?}");
    assert_eq!(noted[0].1[0].0, "f(2)");
}

#[test]
fn an_error_of_a_const_that_holds_a_refused_read_names_the_reads_cause() {
    // I-839: the error is at the `const`'s read, not at the path's.
    let program = |body: &str| {
        format!(
            "type Box = {{ w: number }};\nlet g: number | null = 1;\nexport function f(b: Box): number {{\n  if (b.w === 0) {{\n    g = null;\n    return 0;\n  }}\n  if (g !== null) {{\n    f(b);\n    {body}\n  }}\n  return 0;\n}}\n"
        )
    };
    let note = |held: &str| {
        (
            vec![format!(
                "`g` holds no narrowing past a call that may run this function again, which assigns `g` (row `narrowing-across-own-calls`); `{held}` holds the value read from it: narrow `{held}`"
            )],
            vec![(
                "f(b)".to_string(),
                "this call may run the function that assigns `g`".to_string(),
            )],
        )
    };
    for (body, held) in [
        ("const k = g;\n    return k;", "k"),
        ("const k = (g);\n    return k;", "k"),
        (
            "const k = g;\n    const each = (): number => {\n      return k;\n    };\n    return each();",
            "k",
        ),
    ] {
        assert_eq!(notes(&program(body), "TS2322"), [note(held)], "{body}");
    }
    // The repair the note states checks.
    let repaired =
        program("const k = g;\n    if (k !== null) {\n      return k;\n    }\n    return 1;");
    assert_eq!(structured(&repaired), []);
    // A `const` a test narrowed, a `let`, one with a type of its own, a
    // pattern's element with a default, another variable of the name.
    for body in [
        "const k = g;\n    if (k !== null) {\n      const s: string = k;\n      return s.length;\n    }",
        "let k = g;\n    k = null;\n    const n: number = k;\n    return n;",
        "const k: number | null = g;\n    return k;",
        "const k = g;\n    if (k === null) {\n      const k: string = \"\";\n      return k;\n    }",
    ] {
        assert_eq!(
            notes(&program(body), "TS2322"),
            [(Vec::new(), Vec::new())],
            "{body}"
        );
    }
    // Another argument's error is not of the `const` a call also reads.
    let call = |arguments: &str| {
        program(&format!(
            "const k = g;\n    const take = (a: number | null, n: number): number => n;\n    return take({arguments});"
        ))
    };
    assert_eq!(
        notes(&call("k, \"wrong\""), "TS2345"),
        [(Vec::new(), Vec::new())]
    );
    assert_eq!(notes(&call("1, k"), "TS2345"), [note("k")]);
    // Nor another member's, a callee's, or one of a value made from it.
    for (body, code) in [
        (
            "const k = g;\n    const z: { a: number; b: number | null } = { a: \"x\", b: k };\n    return z.a;",
            "TS2322",
        ),
        ("const k = g;\n    nope(k);\n    return 1;", "TS2304"),
        (
            "const k = g;\n    const z: number = \"s\" + String(k);\n    return z;",
            "TS2322",
        ),
        (
            "const k = g;\n    const z: number = k === null ? \"s\" : 1;\n    return z;",
            "TS2322",
        ),
    ] {
        assert_eq!(
            notes(&program(body), code),
            [(Vec::new(), Vec::new())],
            "{body}"
        );
    }
    // Where the value goes, it is the `const`'s: a name, a member, a
    // target, through what gives it on.
    for body in [
        "const k = g;\n    const z: number = k;\n    return z;",
        "const k = g;\n    const z: { a: number } = { a: k };\n    return z.a;",
        "const k = g;\n    let z: number = 1;\n    z = b.w > 1 ? (k) : 2;\n    return z;",
        "const k = g;\n    const z: number = b.w > 1 && k!== 1 ? 1 : k!== 2 ? (0, k) : 1;\n    return z;",
    ] {
        assert_eq!(notes(&program(body), "TS2322"), [note("k")], "{body}");
    }
    assert_eq!(
        notes(
            &program("const k = g;\n    return k.toFixed(1).length;"),
            "TS18047"
        ),
        [note("k")]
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
fn a_read_an_and_assignments_value_or_an_operand_of_a_coalescing_narrows_names_it() {
    // Row `and-assignment-narrowing` (O-210).
    let row = "and-assignment-narrowing";
    let note = |value: &str, left: &str, row: &str, name: &str| {
        vec![(
            format!(
                "`{name}` holds no narrowing by `{value}`: its value may be that of `{left}`, and then the right side has not run (row `{row}`); test `{name}` in a condition of its own"
            ),
            value.to_string(),
            format!("this may have the value of `{left}`"),
        )]
    };
    let value = "done &&= typeof p === \"string\"";
    assert_eq!(
        row_notes(
            &format!(
                "export function f(p: string | number, ok: boolean): void {{\n  let done = ok;\n  const r = ({value});\n  if (!r) {{\n    const n: number = p;\n  }}\n}}\n"
            ),
            "TS2322",
            row
        ),
        note(value, "done", row, "p")
    );
    let coalesced = "(q && z) ?? (fail(), \"d\")";
    assert_eq!(
        row_notes(
            &format!(
                "function fail(): never {{\n  throw new Error(\"a\");\n}}\nexport function f(q: \"x\" | \"\", z: string | null): string {{\n  const t = {coalesced};\n  const s: \"x\" = q;\n  return t + s;\n}}\n"
            ),
            "TS2322",
            row
        ),
        note(coalesced, "q", row, "q")
    );
    // A member read of one, and of a chain that is no condition: the row of
    // the chain's.
    let chain = "optional-chain-condition-narrowing";
    assert_eq!(
        row_notes(
            "export function f(k0: \"\" | \"x\"): void {\n  let k: \"\" | \"x\" = k0;\n  if ((k &&= \"x\")?.includes(\"\")) {\n    const s: \"x\" = k;\n  }\n}\n",
            "TS2322",
            chain
        ),
        note("k &&= \"x\"", "k", chain, "k")
    );
    assert_eq!(
        row_notes(
            "export function f(q: \"x\" | \"\", r: string, z: string): string | undefined {\n  return (q && (r && z))?.concat(only(q));\n}\nfunction only(q: \"x\"): string {\n  return q;\n}\n",
            "TS2345",
            chain
        ),
        note("q && (r && z)", "q", chain, "q")
    );
}

#[test]
fn a_read_a_condition_assigns_past_its_own_test_names_the_assignment() {
    // Row `assigned-condition-old-value` (O-211).
    let row = "assigned-condition-old-value";
    let program = |body: &str| {
        format!(
            "export function f(open: string | null): void {{\n  let b: string | boolean | null = open;\n  {body}\n}}\n"
        )
    };
    assert_eq!(
        row_notes(
            &program("if (b = b === null) {\n    const s: string = b;\n  }"),
            "TS2322",
            row
        ),
        vec![(
            "`b` holds no narrowing by the right side of the assignment to `b`: that tests the value `b` had before (row `assigned-condition-old-value`); assign `b` in a statement of its own, and test `b` after that".to_string(),
            "b = b === null".to_string(),
            "this assigns `b` past the test of `b`".to_string(),
        )]
    );
    // A member of what is assigned.
    let member = "export function f(m: { v: string | null }, n0: { v: string | null }): void {\n  let n: { v: string | null } | null = n0;\n  if (n = n.v !== null && m) {\n    const s: string = n.v;\n  }\n}\n";
    assert_eq!(
        row_notes(member, "TS2322", row),
        vec![(
            "`n.v` holds no narrowing by the right side of the assignment to `n`: that tests the value `n.v` had before (row `assigned-condition-old-value`); assign `n` in a statement of its own, and test `n.v` after that".to_string(),
            "n = n.v !== null && m".to_string(),
            "this assigns `n` past the test of `n.v`".to_string(),
        )]
    );
    // An assignment that tests nothing of it is not named.
    let untested = "export function f(e0: \"x\" | \"\", w: \"x\" | \"\", y: string | undefined): void {\n  let e: \"x\" | \"\" = e0;\n  if (((e = w) && y)?.concat(\"a\")) {\n    const r: \"x\" = e;\n  }\n}\n";
    assert_eq!(row_notes(untested, "TS2322", row), []);
    // The repair checks as TypeScript reads it.
    assert_eq!(
        structured(&program(
            "b = b === null;\n  if (b) {\n    const s: true = b;\n  }"
        )),
        []
    );
}

#[test]
fn a_read_past_a_case_that_may_be_truthy_names_its_test() {
    // Row `switch-true-truthy-case` (O-212).
    let row = "switch-true-truthy-case";
    let program = |test: &str| {
        format!(
            "export function f(b: boolean, q: \"x\" | undefined): string {{\n  switch (true) {{\n    case {test}:\n      return \"t\";\n    default: {{\n      const v: undefined = q;\n      return typeof v;\n    }}\n  }}\n}}\n"
        )
    };
    assert_eq!(
        row_notes(&program("b || q"), "TS2322", row),
        vec![(
            "`q` holds no narrowing past a `case` of a `switch (true)` whose test may be a truthy value other than `true`: its clause runs for `true` alone (row `switch-true-truthy-case`); make the test a `boolean` (`case !!(…):`), or test `q` itself".to_string(),
            "b || q".to_string(),
            "this may be truthy and not `true`".to_string(),
        )]
    );
    // The repair.
    assert_eq!(structured(&program("!!(b || q)")), []);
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

/// The notes naming `row` of the diagnostics of `source`, with their codes.
fn notes_of_row(source: &str, row: &str) -> Vec<(String, String)> {
    structured(source)
        .iter()
        .flat_map(|diagnostic: &Diagnostic| {
            diagnostic.help.iter().filter_map(|help| match help {
                Help::Note { text } if text.contains(row) => {
                    Some((diagnostic.code.to_string(), text.clone()))
                }
                _ => None,
            })
        })
        .collect()
}

#[test]
fn a_value_equal_to_one_of_another_type_names_the_row_and_a_test_of_its_own() {
    for (source, code) in [
        (
            "type A = { a: number };\nfunction f(x: A | string, y: { b: number } | string): string {\n  if (x === y) {\n    return x.toUpperCase();\n  }\n  return \"\";\n}\n",
            "TS2339",
        ),
        (
            "type A = { a: number };\nfunction f(x: A | string, y: { b: number } | string): string {\n  if (x === y) {\n    const s: string = x;\n    return s;\n  }\n  return \"\";\n}\n",
            "TS2322",
        ),
    ] {
        let notes = notes_of_row(source, "narrowing-equality-overlap");
        assert_eq!(notes.len(), 1, "{source}");
        assert_eq!(notes[0].0, code);
        assert!(
            notes[0]
                .1
                .contains("test `x` itself (`typeof x === \"string\"`"),
            "{notes:?}"
        );
        // The repair the note writes is one the compiler takes.
        let repaired = source.replace("x === y", "typeof x === \"string\"");
        assert!(structured(&repaired).is_empty(), "{repaired}");
    }
    // An equality with a property, whose union the property tells apart.
    let types = "type U = { p: { a: number }; other: string } | { p: null; other: number };\n";
    // (A pattern's variables, which its declaration tells apart, get no note
    // of any row: I-1258.)
    let source = format!(
        "{types}function f(u: U, q: {{ b: number }} | null): number {{ if (u.p === q) {{ return u.other; }} return 0; }}\n"
    );
    let notes = notes_of_row(&source, "narrowing-equality-overlap");
    assert_eq!(notes.len(), 1, "{source}: {:?}", structured(&source));
    assert_eq!(notes[0].0, "TS2322");
    let repaired = source.replace("=== q)", "=== null)");
    assert!(structured(&repaired).is_empty(), "{repaired}");
    // A test that tells the types leaves no note to give.
    let source = "type A = { a: number };\nfunction f(x: A | string, y: string): string {\n  if (x === y) {\n    const n: number = x;\n    return x;\n  }\n  return \"\";\n}\n";
    assert_eq!(structured(source).len(), 1);
    assert!(notes_of_row(source, "narrowing-equality-overlap").is_empty());
}

#[test]
fn a_value_that_keeps_void_names_the_row_and_the_result_to_declare() {
    let call = "function f(g: () => { x: number } | void): number {\n  const o = g();\n  ";
    for (source, code, repair) in [
        (
            format!("{call}if (o !== undefined) {{\n    return o.x;\n  }}\n  return 0;\n}}\n"),
            "TS2339",
            "as `{ x: number; } | undefined`",
        ),
        (
            "function f(g: () => string | void): string {\n  return g() ?? \"none\";\n}\n".to_string(),
            "TS2322",
            "as `string | undefined`",
        ),
        (
            "function h(s: string): void {}\nfunction f(g: () => string | void): void {\n  h(g() ?? \"none\");\n}\n"
                .to_string(),
            "TS2345",
            "as `string | undefined`",
        ),
    ] {
        let notes = notes_of_row(&source, "void-member-narrowing");
        assert_eq!(notes.len(), 1, "{source}: {:?}", structured(&source));
        assert_eq!(notes[0].0, code);
        assert!(notes[0].1.contains(repair), "{notes:?}");
        let repaired = source.replace("| void): ", "| undefined): ");
        assert!(structured(&repaired).is_empty(), "{repaired}");
    }
    // At the other uses that need the value.
    for (body, code) in [
        ("if (!o) { return; }\n  const { x } = o;", "TS2339"),
        ("if (n !== undefined) { n++; }", "TS2356"),
        ("if (n !== undefined) { const s = xs[n]; }", "TS2538"),
        ("if (o) { for (const k in o) { } }", "TS2407"),
    ] {
        let source = format!(
            "function f(g: () => {{ x: number }} | void, h: () => number | void, xs: string[]): void {{\n  const o = g();\n  let n = h();\n  {body}\n}}\n"
        );
        let notes = notes_of_row(&source, "void-member-narrowing");
        assert_eq!(notes.len(), 1, "{source}: {:?}", structured(&source));
        assert_eq!(notes[0].0, code);
    }
    // Past a test that an object may pass (row `void-object-test`).
    for (body, code) in [
        ("if (typeof o === \"object\") { const x = o.x; }", "TS2339"),
        (
            "if (typeof o === \"object\") { const p: { x: number } = o; }",
            "TS2322",
        ),
        ("if (typeof o === \"object\" && \"x\" in o) { }", "TS2322"),
    ] {
        let source = format!(
            "function f(g: () => {{ x: number }} | void): void {{\n  const o = g();\n  {body}\n}}\n"
        );
        let notes = notes_of_row(&source, "void-object-test");
        assert_eq!(notes.len(), 1, "{source}: {:?}", structured(&source));
        assert_eq!(notes[0].0, code);
        let repaired = source.replace("| void): ", "| undefined): ");
        assert_eq!(structured(&repaired), [], "{repaired}");
    }
    // (A function's type is in parentheses beside `undefined`.)
    let source = "function f(g: () => (() => number) | void): void {\n  const o = g();\n  if (typeof o === \"function\") { o(); }\n}\n";
    let notes = notes_of_row(source, "void-object-test");
    assert_eq!(notes.len(), 1, "{:?}", structured(source));
    assert!(
        notes[0].1.contains("as `(() => number) | undefined`"),
        "{notes:?}"
    );
    // The rule of a unary operator says it by its own repair.
    let source = "function f(h: () => number | void): number {\n  const n = h();\n  return n === undefined ? 0 : -n;\n}\n";
    assert_eq!(notes_of_row(source, "void-member-narrowing").len(), 1);
    // A call's own result `void`, whose declaration says it, and an error of
    // another value of the statement get none.
    for source in [
        "function f(g: () => void): string {\n  return g();\n}\n",
        "function f(g: () => string | void, n: number): string {\n  g();\n  return n;\n}\n",
    ] {
        assert_eq!(structured(source).len(), 1, "{source}");
        assert!(notes_of_row(source, "void-member-narrowing").is_empty());
    }
}

#[test]
fn a_member_a_source_of_an_object_assign_has_and_its_value_lacks_names_the_row() {
    let of = |body: &str| {
        format!(
            "class P {{\n  x = 1;\n  m(): number {{\n    return this.x;\n  }}\n}}\nfunction f<T extends {{ b: number }}>(o: T | undefined, p: P, xs: number[], maybe?: P): void {{\n  {body}\n}}\n"
        )
    };
    let nullish = "object-assign-nullish-source";
    let instance = "object-assign-instance-source";
    for (body, row, repair) in [
        (
            "console.log(Object.assign({ a: 1 }, o).b);",
            nullish,
            "`{ ...target, ...source }`",
        ),
        (
            "const r = Object.assign({ a: 1 }, { c: 1 }, o);\n  console.log(r.b);",
            nullish,
            "`{ ...target, ...source }`",
        ),
        (
            "const r = Object.assign({}, p);\n  console.log(r.m());",
            instance,
            "call the member on the source itself",
        ),
        // (A member no copy has, whether the source is there or not.)
        (
            "console.log(Object.assign({ a: 1 }, maybe).m());",
            instance,
            "call the member on the source itself",
        ),
        (
            "console.log((Object.assign({}, xs)).length);",
            instance,
            "call the member on the source itself",
        ),
    ] {
        let source = of(body);
        let notes = notes_of_row(&source, row);
        assert_eq!(notes.len(), 1, "{source}: {:?}", structured(&source));
        assert!(notes[0].1.contains(repair), "{notes:?}");
    }
    // A member no source has, and a value that is no such call's.
    for body in [
        "console.log(Object.assign({ a: 1 }, o).other);",
        "const r = { a: 1 };\n  console.log(r.b);",
        "let r = Object.assign({ a: 1 }, o);\n  console.log(r.b);",
    ] {
        let source = of(body);
        assert_eq!(structured(&source).len(), 1, "{source}");
        assert!(notes_of_row(&source, nullish).is_empty(), "{source}");
        assert!(notes_of_row(&source, instance).is_empty(), "{source}");
    }
}

/// The note of row `row` in each program of `cases`, the pieces of its text
/// and of its related location's.
fn notes_name(row: &str, cases: &[(&str, &str, &str, &str)]) {
    for (source, text, at, message) in cases {
        let found = row_notes(source, "TS2322", row);
        let [(note, spanned, related)] = found.as_slice() else {
            panic!("one note: {source}\n{found:#?}");
        };
        assert!(note.starts_with(text), "{source}\n{note}");
        assert_eq!((spanned.as_str(), related.as_str()), (*at, *message));
    }
}

#[test]
fn a_read_past_a_comparison_with_a_boolean_names_the_value() {
    // Row `boolean-comparison-truthiness` (O-587).
    notes_name(
        "boolean-comparison-truthiness",
        &[
            (
                "export function f(b: boolean, q: \"x\" | undefined): void { const c = b || q; if (c === true) { return; } const v: undefined = q; }\n",
                "`q` holds no narrowing where `c` is not `true`: it may be another truthy value (row `boolean-comparison-truthiness`); test the value by its truth (`if (c)`, `if (!c)`), or test `q` itself",
                "c === true",
                "this may be truthy and not `true`",
            ),
            (
                "export function f(b: boolean | null, x: string | number): void { const c = false !== (b && typeof x === \"string\"); if (c) { const v: string = x; } }\n",
                "`x` holds no narrowing where `b && typeof x === \"string\"` is not `false`: it may be another falsy value (row `boolean-comparison-truthiness`); test the value by its truth (`if (b && typeof x === \"string\")`, `if (!(b && typeof x === \"string\"))`), or test `x` itself",
                "false !== (b && typeof x === \"string\")",
                "this may be falsy and not `false`",
            ),
        ],
    );
    // Both repairs check.
    for test in ["if (c) { return; }", "if (q !== undefined) { return; }"] {
        let source = format!(
            "export function f(b: boolean, q: \"x\" | undefined): void {{ const c = b || q; {test} const v: undefined = q; }}\n"
        );
        assert_eq!(structured(&source), [], "{source}");
    }
}

#[test]
fn a_read_past_an_operand_that_a_later_one_writes_names_the_write() {
    // Row `later-operand-write` (O-588).
    notes_name(
        "later-operand-write",
        &[(
            "export function f(s0: string | null, d: string | null): void { let s = s0; let k = false; if (k = (s !== null && (s = d) !== \"\")) { const v: string = s; } }\n",
            "`s` holds no narrowing by an operand that tested it before a later one wrote it (row `later-operand-write`); write `s` in a statement of its own, and test it after that",
            "(s = d) !== \"\"",
            "this writes `s` past the test of it",
        )],
    );
    assert_eq!(
        structured(
            "export function f(d: string | null): void { let s: string | null = null; let k = false; s = d; if (k = (s !== null && s !== \"\")) { const v: string = s; } }\n"
        ),
        []
    );
}

#[test]
fn a_read_in_a_chain_of_a_negation_names_the_negation() {
    // Row `negated-chain-condition-narrowing` (O-589).
    notes_name(
        "negated-chain-condition-narrowing",
        &[(
            "export function f(q: \"x\" | \"\", z: string): void { if ((!(q || z))?.toString()) { const v: \"\" = q; } }\n",
            "`q` holds no narrowing by `!(q || z)` before a `?.`: where it is `false` the member is read of that (row `negated-chain-condition-narrowing`); test `q` in a condition of its own",
            "!(q || z)",
            "this may be `false`, which has members",
        )],
    );
    assert_eq!(
        structured(
            "export function f(q: \"x\" | \"\", z: string): void { if (!(q || z)) { const v: \"\" = q; } }\n"
        ),
        []
    );
}

#[test]
fn a_read_in_a_case_of_an_object_names_the_row_of_the_case() {
    // Row `switch-equality-overlap` (O-585).
    let source = "type P = { a: number };\ntype Q = { b: number };\nexport function f(x: P | null, y: Q | null): void { switch (x) { case y: { const v: null = x; } } }\n";
    let found = row_notes(source, "TS2322", "switch-equality-overlap");
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        row_notes(source, "TS2322", "narrowing-equality-overlap"),
        []
    );
}

#[test]
fn a_literal_type_that_a_typeof_of_a_void_gives_names_the_test() {
    // Row `void-value-test` (O-661).
    let head = "export function f(g: () => \"ok\" | void): void { const o = g(); ";
    let noted = |test: &str| {
        format!(
            "`o` is any value of the type that `{test}` names, not a literal type of its declaration: a value typed `void` may be any value, as a function that returns one may stand for a function of the result `void` (row `void-value-test`); compare `o` with the value itself (`o === …`), or declare the function's result with `undefined` in place of `void`"
        )
    };
    let of_an_if = format!("{head}if (typeof o === \"string\") {{ const v: \"ok\" = o; }} }}\n");
    let of_a_switch =
        format!("{head}switch (typeof o) {{ case \"string\": {{ const v: \"ok\" = o; }} }} }}\n");
    // (Not the first test, whose branch has ended.)
    let of_the_second = format!(
        "{head}if (typeof o === \"string\") {{ console.log(o); }} if (typeof (o) === \"string\") {{ const v: \"ok\" = o; }} }}\n"
    );
    let text = noted("typeof o");
    let of_the_other = noted("typeof (o)");
    let found = "this finds what a `void` of `o` holds too";
    notes_name(
        "void-value-test",
        &[
            (&of_an_if, &text, "typeof o", found),
            (&of_a_switch, &text, "typeof o", found),
            (&of_the_second, &of_the_other, "typeof (o)", found),
        ],
    );
    // Its two repairs, and a value that is of the type it had past the test.
    for source in [
        of_an_if.replace("typeof o === \"string\"", "o === \"ok\""),
        of_an_if.replace("| void)", "| undefined)"),
        "export function f(g: () => \"ok\" | void): \"ok\" | void { const o = g(); if (typeof o === \"string\") { console.log(o); } return o; }\n".to_string(),
    ] {
        assert_eq!(structured(&source), [], "{source}");
    }
}

/// The variables that the notes of row `void-value-test` name at the errors of
/// `code` in `source`, each error's in order, and whether it has the code's own
/// note before them.
fn untold_at_end(source: &str, code: &str) -> Vec<(bool, Vec<String>)> {
    structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(|diagnostic| {
            let mut texts = diagnostic.help.iter().filter_map(|help| match help {
                Help::Note { text } => Some(text.as_str()),
                _ => None,
            });
            let own = texts
                .next()
                .is_some_and(|text| !text.contains("void-value-test"));
            let named = texts
                .filter(|text| text.contains("void-value-test"))
                .map(|text| text.split('`').nth(1).unwrap().to_string())
                .collect();
            (own, named)
        })
        .collect()
}

#[test]
fn an_error_at_a_bodys_end_names_the_row_of_what_its_switch_tests() {
    // I-2458. The error is at the result type, or at the function; the
    // `switch` that leaves a value untold is a statement of the body.
    let head = "const o = g(); if (typeof o === \"string\") {";
    let returned =
        format!("{{ {head} switch (o) {{ case \"ok\": return 1; }} }} else {{ return 0; }} }}");
    let thrown = format!(
        "{{ {head} switch (o) {{ case \"ok\": throw new Error(\"\"); }} }} else {{ throw new Error(\"\"); }} }}"
    );
    let of_a_const = format!(
        "{{ {head} const k = o; switch (k) {{ case \"ok\": return 1; }} }} else {{ return 0; }} }}"
    );
    let g = "g: () => \"ok\" | void";
    for (source, code) in [
        (
            format!("export function f({g}): number {returned}\n"),
            "TS2366",
        ),
        (
            format!("export function f({g}): number {of_a_const}\n"),
            "TS2366",
        ),
        (
            format!("export function f({g}): number {thrown}\n"),
            "TS2355",
        ),
        (
            format!("export function f({g}): never {thrown}\n"),
            "TS2534",
        ),
        (format!("export const f = ({g}) => {returned};\n"), "TS7030"),
        (
            format!("export class C {{ m({g}): number {returned} }}\n"),
            "TS2366",
        ),
        // (Its result type is of a function of its own.)
        (
            format!(
                "export function f({g}): (n: number) => number {}\n",
                returned
                    .replace("return 1", "return (n) => n")
                    .replace("return 0", "return (n) => n")
            ),
            "TS2366",
        ),
    ] {
        assert_eq!(
            untold_at_end(&source, code),
            [(true, vec!["o".to_string()])],
            "{source}"
        );
    }
    // With the test as the related location.
    let source = format!("export function f({g}): number {returned}\n");
    let found = row_notes(&source, "TS2366", "void-value-test");
    let [(_, test, message)] = found.as_slice() else {
        panic!("{found:#?}");
    };
    assert_eq!(
        (test.as_str(), message.as_str()),
        ("typeof o", "this finds what a `void` of `o` holds too")
    );
}

#[test]
fn an_error_at_a_bodys_end_that_no_switch_is_the_cause_of_names_no_row() {
    let head = "export function f(g: () => \"ok\" | void, h: () => \"ok\" | void, c: boolean): number { const o = g(); const p = h(); ";
    let same = "declare function same(v: string): \"ok\" | \"no\";\n";
    let both = "if (typeof o === \"string\" && typeof p === \"string\") {";
    let of = |name: &str| format!("switch ({name}) {{ case \"ok\": return 1; }}");
    let (o, p) = (of("o"), of("p"));
    let assigns = "let k: 1 | 2 = 2; switch (o) { case \"ok\": k = 1; break; }";
    let of_k = "switch (k) { case 1: return 1; }";
    for (body, named) in [
        // Another way reaches the end.
        (format!("{both} {o} }} else if (c) {{ return 0; }}"), vec![]),
        // The clause's own does.
        (
            format!("{both} switch (o) {{ case \"ok\": break; }} }} else {{ return 0; }}"),
            vec![],
        ),
        // The `switch` has a clause for each value.
        (
            format!(
                "{both} switch (o) {{ case \"ok\": return 1; default: }} }} else {{ return 0; }}"
            ),
            vec![],
        ),
        // A clause tests the read, and not the `switch`.
        (
            format!("{both} switch (c) {{ case o === \"ok\": return 1; }} }} else {{ return 0; }}"),
            vec![],
        ),
        // A function within has the `switch`.
        (
            format!("{both} const k = () => {{ {o} return 0; }}; k(); }} else {{ return 0; }}"),
            vec![],
        ),
        // Past the first of two the second is reached.
        (format!("{both} {o} {p} }} else {{ return 0; }}"), vec!["p"]),
        // One that tests a part of what it tests: the row is not why it has no
        // clause for a value.
        (
            format!("{both} switch (o.length) {{ case 1: return 1; }} }} else {{ return 0; }}"),
            vec![],
        ),
        (
            format!("{both} switch (same(o)) {{ case \"ok\": return 1; }} }} else {{ return 0; }}"),
            vec![],
        ),
        // A function called where it is written has the `switch`.
        (
            format!(
                "{both} (() => {{ switch (o) {{ case \"ok\": throw new Error(\"\"); }} }})(); }} else {{ return 0; }}"
            ),
            vec!["o"],
        ),
        // What another `switch` tests is of what the first left: whether that
        // one has every clause is told by its types here, in either order.
        (
            format!("{both} {assigns} if (c) {{ {p} }} else {{ {of_k} }} }} else {{ return 0; }}"),
            vec![],
        ),
        (
            format!("{both} {assigns} if (c) {{ {of_k} }} else {{ {p} }} }} else {{ return 0; }}"),
            vec![],
        ),
        // Each of two is a way to the end.
        (
            format!("{both} if (c) {{ {o} }} else {{ {p} }} }} else {{ return 0; }}"),
            vec!["o", "p"],
        ),
    ] {
        let source = format!("{same}{head}{body} }}\n");
        assert_eq!(
            untold_at_end(&source, "TS2366"),
            [(true, named.iter().map(ToString::to_string).collect())],
            "{source}"
        );
    }
    // The row's repair.
    let source = "export function f(g: () => \"ok\" | undefined): number { const o = g(); if (typeof o === \"string\") { switch (o) { case \"ok\": return 1; } } else { return 0; } }\n";
    assert_eq!(structured(source), []);
}

#[test]
fn an_error_at_a_bodys_end_that_typescript_has_too_names_no_row() {
    // (The `switch` lacks a clause for a value of TypeScript's narrower type.)
    let of_void = |clauses: &str| {
        format!(
            "export function f(g: () => \"ok\" | \"no\" | void): number {{ const o = g(); if (typeof o === \"string\") {{ switch (o) {{ {clauses} }} }} else {{ return 0; }} }}\n"
        )
    };
    assert_eq!(
        untold_at_end(&of_void("case \"ok\": return 1;"), "TS2366"),
        [(true, vec![])]
    );
    assert_eq!(
        untold_at_end(
            &of_void("case \"ok\": return 1; case \"no\": return 2;"),
            "TS2366"
        ),
        [(true, vec!["o".to_string()])]
    );
    // Of row `narrowing-across-own-calls`: a value, its member and its `typeof`.
    let across = |declared: &str, (test, first): (&str, &str), tested: &str, clauses: &str| {
        let source = format!(
            "let s: {declared} = {first}; export function f(n: number): number {{ if ({test}) {{ if (n > 0) {{ f(n - 1); }} switch ({tested}) {{ {clauses} }} }} else {{ s = {first}; return 0; }} }}\n"
        );
        row_notes(&source, "TS2366", "narrowing-across-own-calls").len()
    };
    let word = ("s !== \"c\"", "\"a\"");
    // (By another member: the path `s.kind` keeps a test of its own.)
    let object = ("s.tag !== 2", "{ tag: 1, kind: \"a\" }");
    let kinds = "{ tag: 1, kind: \"a\" } | { tag: 1, kind: \"b\" } | { tag: 2, kind: \"c\" }";
    let of_a = "case \"a\": s = OTHER; return 1;";
    let (of_word, of_object) = (
        of_a.replace("OTHER", "\"c\""),
        of_a.replace("OTHER", "{ tag: 2, kind: \"c\" }"),
    );
    let of_b = "case \"b\": return 2;";
    for (declared, test, tested, of_a) in [
        ("\"a\" | \"b\" | \"c\"", word, "s", &of_word),
        ("\"a\" | \"b\" | \"c\"", word, "(s)", &of_word),
        (kinds, object, "s.kind", &of_object),
    ] {
        assert_eq!(across(declared, test, tested, of_a), 0, "{tested}");
        let every = format!("{of_a} {of_b}");
        assert_eq!(across(declared, test, tested, &every), 1, "{tested}");
    }
    let a_type = ("typeof s !== \"boolean\"", "1");
    let of_number = "case \"number\": s = true; return 1;";
    let declared = "number | string | boolean";
    assert_eq!(across(declared, a_type, "typeof s", of_number), 0);
    let every = format!("{of_number} case \"string\": return 2;");
    assert_eq!(across(declared, a_type, "typeof s", &every), 1);
}

#[test]
fn a_switch_at_the_top_level_that_tests_a_refused_read_is_of_no_body() {
    let head = "function g(): \"ok\" | void { return; } const o = g(); ";
    let test = "if (typeof o === \"string\") { switch (o) { case \"ok\": break; } }";
    for body in [
        test.to_string(),
        format!("(() => {{ {test} }})();"),
        format!("const v = (function () {{ {test} return 1; }})();"),
        format!("(() => {{ (() => {{ {test} }})(); }})();"),
        format!("class C {{ static {{ {test} }} }}"),
    ] {
        // (An error elsewhere, for which the refused reads are gathered.)
        let source = format!("{head}{body} const n: number = \"x\";\n");
        let found = structured(&source);
        let codes: Vec<String> = found.iter().map(|found| found.code.to_string()).collect();
        assert_eq!(codes, ["TS2322"], "{source}");
    }
}

#[test]
fn an_error_at_a_bodys_end_names_up_to_eight_variables() {
    let of = |count: usize| {
        let each = |text: &dyn Fn(usize) -> String| (0..count).map(text).collect::<String>();
        format!(
            "export function f(g: () => \"ok\" | void, n: number): number {{ {} {} return 0; }}\n",
            each(&|at| format!("const o{at} = g(); ")),
            each(&|at| format!(
                "if (n === {at}) {{ if (typeof o{at} !== \"string\") {{ return 0; }} switch (o{at}) {{ case \"ok\": return 1; }} }} else "
            )),
        )
        .replace("else  return 0;", "else { return 0; }")
    };
    let names = |count: usize| (0..count).map(|at| format!("o{at}")).collect::<Vec<_>>();
    assert_eq!(untold_at_end(&of(8), "TS2366"), [(true, names(8))]);
    // Of nine the end is reached past one that is not asked about.
    assert_eq!(untold_at_end(&of(9), "TS2366"), [(true, vec![])]);
}

#[test]
fn the_note_at_the_end_of_a_body_with_a_finally_takes_bounded_time() {
    // The checker's own walk goes each way through the statements before a
    // `finally` where none leads to the start: twice as many for each `if`.
    let of = |statements: &str| {
        format!(
            "declare function q(): boolean;\nexport function f(g: () => \"ok\" | void): number {{ const o = g(); if (typeof o === \"string\") {{ switch (o) {{ case \"ok\": return 1; }} }} else {{ return 0; }}\n{statements} }}\n"
        )
    };
    let ways = "if (q()) { q(); }\n".repeat(60);
    let nested = (0..12).fold("q();".to_string(), |inner, _| {
        format!("try {{ {inner} }} finally {{ if (q()) {{ q(); }} }}")
    });
    for statements in [
        format!("{ways} try {{ q(); }} finally {{ q(); }}"),
        format!("{ways} {nested}"),
    ] {
        let start = std::time::Instant::now();
        let found = untold_at_end(&of(&statements), "TS2366");
        let elapsed = start.elapsed();
        assert_eq!(found, [(true, vec!["o".to_string()])]);
        assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
    }
    // Past the limit of its steps the error has the code's own note.
    let source = of(&"if (q()) { q(); }\n".repeat(60_000));
    assert_eq!(untold_at_end(&source, "TS2366"), [(true, vec![])]);
}

#[test]
fn the_notes_at_the_ends_of_large_bodies_take_bounded_time() {
    let ways =
        |count: usize| "if (c) { switch (o) { case \"ok\": return 1; } } else ".repeat(count);
    let of = |name: usize, count: usize| {
        format!(
            "export function f{name}(g: () => \"ok\" | void, c: boolean): number {{ const o = g(); if (typeof o === \"string\") {{ {} {{ return 2; }} }} else {{ return 0; }} }}\n",
            ways(count)
        )
    };
    // One body of many `switch`es, and many bodies of some.
    let one = of(0, 400);
    let many: String = (0..400).map(|name| of(name, 9)).collect();
    for source in [one, many] {
        let start = std::time::Instant::now();
        let found = structured(&source);
        let elapsed = start.elapsed();
        assert!(!found.is_empty());
        assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
    }
}
