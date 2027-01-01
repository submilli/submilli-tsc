//! The evaluation set of the diagnostics (DIA-005): programs of the mistakes
//! a model makes, each rendered as the command line shows it, with what each
//! edit leaves; the hints of each rule of `advice` and `conversions`; and the
//! check that every error of these programs, and of the runtime's own that
//! the parity table's rows name, has a place, an excerpt and a help.

use submilli_front_end::FileId;

use super::repairs::tests::DEFAULT;
use crate::diagnostic::{Code, Diagnostic, Help, SourceTable, Stc};

const EVALUATION: &str = include_str!("../../tests/goldens/evaluation-programs.txt");
const ADVICE: &str = include_str!("../../tests/goldens/advice-programs.txt");
const REPAIRS: &str = include_str!("../../tests/goldens/repairs-programs.txt");
/// The programs of the parity table's rows, each after a line `=== <row>`.
const ROWS: &str = include_str!("../../tests/parity/fixtures/own/rows.txt");

/// The programs of `text`, each after a line `=== <label>`: its label and its
/// source.
pub(super) fn programs(text: &str) -> Vec<(&str, &str)> {
    text.strip_prefix("=== ")
        .unwrap()
        .split("\n=== ")
        .map(|part| part.split_once('\n').unwrap_or((part, "")))
        .collect()
}

/// The modules of `program`, each after a line `// FILE <path>`; one with no
/// such line is a script.
fn modules(program: &str) -> Vec<(&str, &str)> {
    match program.strip_prefix("// FILE ") {
        Some(rest) => rest
            .split("\n// FILE ")
            .map(|module| module.split_once('\n').unwrap_or((module, "")))
            .collect(),
        None => Vec::new(),
    }
}

/// The diagnostics of `program` as the compiler gives them: the syntax errors
/// alone where it has some, else the check's.
pub(super) fn diagnostics(program: &str) -> Vec<Diagnostic> {
    let modules = modules(program);
    let syntax = |source: &str, file: usize| {
        let file = FileId(u32::try_from(file).unwrap());
        crate::oracle::syntax_errors(source, file).unwrap()
    };
    let mut errors: Vec<Diagnostic> = if modules.is_empty() {
        syntax(program, 0)
    } else {
        modules
            .iter()
            .enumerate()
            .flat_map(|(file, (_, source))| syntax(source, file))
            .collect()
    };
    if errors.is_empty() {
        errors = if modules.is_empty() {
            super::tests::structured_default(program)
        } else {
            super::tests_modules::package_default(&modules)
        };
    }
    errors
}

/// `work` of each of `items`, on eight threads, in order.
pub(super) fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let width = items.len().div_ceil(8).max(1);
    let work = &work;
    std::thread::scope(|scope| {
        let parts: Vec<_> = items
            .chunks(width)
            .map(|chunk| scope.spawn(move || chunk.iter().map(work).collect::<Vec<R>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    })
}

/// The codes of the program `source` with the rewrite `help` made.
fn applied(source: &str, help: &Help) -> Option<String> {
    let Help::Rewrite {
        span, replacement, ..
    } = help
    else {
        return None;
    };
    let mut text = source.to_string();
    text.replace_range(span.start as usize..span.end as usize, replacement);
    let codes: Vec<String> = diagnostics(&text)
        .iter()
        .map(|one| one.code.to_string())
        .collect();
    Some(if codes.is_empty() {
        "no error".to_string()
    } else {
        codes.join(", ")
    })
}

/// The errors of `program` rendered as the command line renders them.
fn rendered(program: &str, diagnostics: &[Diagnostic]) -> String {
    let modules = modules(program);
    let mut sources = SourceTable::new();
    if modules.is_empty() {
        sources.add(FileId(0), "main.ts", program);
    }
    for (file, (path, source)) in modules.iter().enumerate() {
        let file = FileId(u32::try_from(file).unwrap());
        sources.add(file, format!("{path}.ts"), source);
    }
    crate::diagnostic::text::render(diagnostics, &sources)
}

/// Each program of `text`, its errors, and after each rewrite the codes of the
/// program with it made: rendered in full, or by the helps alone.
fn golden(text: &str, in_full: bool) -> String {
    each(&programs(text), |(label, source)| {
        let found = diagnostics(source);
        let mut out = format!("=== {label}\n{source}\n");
        for diagnostic in &found {
            if in_full {
                out.push_str(&rendered(source, std::slice::from_ref(diagnostic)));
            } else {
                let (start, end) = (diagnostic.span.start as usize, diagnostic.span.end as usize);
                out.push_str(&format!(
                    "--- {} {}\n(at) {}\n",
                    diagnostic.code,
                    diagnostic.message,
                    source[start..end].replace('\n', "\\n")
                ));
            }
            for help in &diagnostic.help {
                if !in_full {
                    out.push_str(&format!("[{}] {}\n", help.kind(), help.text()));
                }
                if let Some(after) = applied(source, help) {
                    let label = if in_full {
                        format!("`{}` made", help.text().lines().next().unwrap_or_default())
                    } else {
                        "applied".to_string()
                    };
                    out.push_str(&format!("  {label}: {after}\n"));
                }
            }
        }
        if found.is_empty() {
            out.push_str("no error\n");
        }
        out
    })
    .concat()
}

/// Compares `text` with the golden `name`, or writes it there where
/// `HINTS_GOLDEN_WRITE` is set.
fn compare(text: &str, name: &str, golden: &str) {
    if std::env::var_os("HINTS_GOLDEN_WRITE").is_some() {
        let path = format!("{}/tests/goldens/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(path, text).unwrap();
        return;
    }
    assert_eq!(text, golden);
}

/// What `diagnostics`, those of `program`, lack: an error is at a place of a
/// file of the program, or related to one (a type of the global scope that a
/// construct needs has no place of its own), the text of the place is shown
/// with a mark under it, and a help says what to do.
fn lacks(label: &str, program: &str, found: &[Diagnostic]) -> Vec<String> {
    let mut lacks = Vec::new();
    for diagnostic in found {
        let what = |what: &str| {
            format!(
                "{label}: {} {}: {what}",
                diagnostic.code, diagnostic.message
            )
        };
        let is_placed = std::iter::once(diagnostic.span)
            .chain(diagnostic.related.iter().map(|related| related.span))
            .any(|span| span.file != FileId::COMPILER);
        if !is_placed {
            lacks.push(what("no place"));
        }
        let text = rendered(program, std::slice::from_ref(diagnostic));
        let has_excerpt = text.lines().any(|line| {
            line.split_once(" | ")
                .is_some_and(|(_, marks)| marks.contains('^'))
        });
        if !text.contains("--> ") || !has_excerpt {
            lacks.push(what("no excerpt"));
        }
        if diagnostic.help.is_empty() {
            lacks.push(what("no help"));
        }
    }
    lacks
}

#[test]
fn the_evaluation_set_has_its_golden() {
    let golden_text = include_str!("../../tests/goldens/evaluation.txt");
    compare(&golden(EVALUATION, true), "evaluation.txt", golden_text);
}

#[test]
fn each_advice_has_its_golden() {
    let golden_text = include_str!("../../tests/goldens/advice.txt");
    compare(&golden(ADVICE, false), "advice.txt", golden_text);
}

#[test]
fn the_evaluation_set_holds_sixty_mistakes_and_more() {
    let set = programs(EVALUATION);
    let labels: std::collections::BTreeSet<&str> = set.iter().map(|(label, _)| *label).collect();
    assert!(set.len() >= 60, "{}", set.len());
    assert_eq!(labels.len(), set.len());
    let without: Vec<&str> = each(&set, |(_, source)| diagnostics(source).is_empty())
        .into_iter()
        .zip(&set)
        .filter(|(is_empty, _)| *is_empty)
        .map(|(_, (label, _))| *label)
        .collect();
    assert!(without.is_empty(), "no error: {without:?}");
}

#[test]
fn every_error_has_a_place_an_excerpt_and_a_help() {
    let mut set = programs(EVALUATION);
    set.extend(programs(ADVICE));
    set.extend(programs(REPAIRS));
    set.extend(programs(ROWS));
    let counts = each(&set, |(label, source)| {
        let found = diagnostics(source);
        (found.len(), lacks(label, source, &found))
    });
    let errors: usize = counts.iter().map(|(count, _)| count).sum();
    let lacks: Vec<String> = counts.into_iter().flat_map(|(_, lacks)| lacks).collect();
    assert!(errors >= 1_000, "{errors} errors");
    assert!(lacks.is_empty(), "{}", lacks.join("\n"));
}

#[test]
fn the_check_of_an_error_finds_what_it_lacks() {
    let program = "const n = 1;\n";
    let of = |span| vec![Diagnostic::stc(Stc::InternalFailure, span, "a message")];
    let at = |file| submilli_front_end::Span {
        file,
        start: 6,
        end: 7,
    };
    let bare = lacks("p", program, &of(at(FileId::COMPILER)));
    assert_eq!(bare.len(), 3, "{bare:?}");
    let helped: Vec<Diagnostic> = of(at(FileId(0)))
        .into_iter()
        .map(|one| one.with_note("a note"))
        .collect();
    assert!(lacks("p", program, &helped).is_empty());
    assert_eq!(helped[0].code, Code::Stc(Stc::InternalFailure));
}

/// The codes of the checker's, the binder's and the parser's messages that no
/// error a program gets has, by why.
const NO_ERROR_OF_ITS_OWN: [(&str, &[i32]); 6] = [
    (
        "an entry of an error's chain, or a place related to one",
        &[
            5082, 5113, 1007, 1348, 1349, 1356, 2200, 2201, 2202, 2203, 2204, 2205, 2208, 2319,
            2324, 2325, 2326, 2327, 2328, 2329, 2330, 2442, 2443, 2444, 2530, 2618, 2619, 2620,
            2621, 2623, 2624, 2625, 2626, 2627, 2634, 2658, 2672, 2735, 2750, 2751, 2752, 2753,
            2755, 2756, 2757, 2758, 2759, 2760, 2761, 2762, 2770, 2771, 2773, 2785, 2798, 2843,
            2849, 4125, 4126, 5075, 6236, 7035, 7040, 7058, 8034, 18_015, 18_017, 18_018, 18_032,
            18_116,
        ],
    ),
    (
        "of an option that `submilli` mode does not set (`front_end::submilli_options`)",
        &[
            1205, 1250, 1251, 1252, 1269, 1280, 1281, 1282, 1283, 1284, 1285, 1286, 1287, 1288,
            1289, 1290, 1291, 1292, 1294, 1295, 1448, 1484, 1485, 2580, 2581, 2582, 2725, 2748,
            2856, 2867, 5052, 5061, 5062, 5063, 5066, 5090, 5091, 6140, 6142, 6231, 18_115,
        ],
    ),
    (
        "of a directive that names a file or a library, which a program has none of",
        &[2688, 2726, 2727, 5116],
    ),
    (
        "of a documentation comment of a JavaScript file, which a program has none of",
        &[1069, 8024, 8033, 8039],
    ),
    (
        "a suggestion of an editor's",
        &[6133, 6138, 6192, 6196, 6198, 6199, 6205],
    ),
    (
        "of a type of the global scope: `gate::relate_global_types` says what needs it",
        &[2316, 2317, 2318, 2468],
    ),
];

/// The `.rs` files below `dir`.
fn sources_below(dir: std::path::PathBuf) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![dir];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|end| end == "rs") {
                found.push(std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn each_error_the_checker_reports_has_a_help() {
    use crate::diagnostics::{Category, catalog_entry};
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let catalog = std::fs::read_to_string(crates.join("submilli-tsc-core/src/diag.rs")).unwrap();
    // `pub static Name: &Message = catalog_entry(1);`, on a line or two.
    let messages: std::collections::HashMap<&str, i32> = catalog
        .split("pub static ")
        .skip(1)
        .filter_map(|entry| {
            let (name, rest) = entry.split_once(':')?;
            let index = rest.split_once("catalog_entry(")?.1.split_once(')')?.0;
            let message = catalog_entry(index.parse().ok()?);
            (message.category() == Category::Error)
                .then(|| (name, i32::try_from(message.code()).unwrap()))
        })
        .collect();
    let mut named = std::collections::BTreeSet::new();
    for source in ["binder", "checker", "program", "syntax"]
        .into_iter()
        .flat_map(|name| sources_below(crates.join(format!("submilli-tsc-{name}/src"))))
    {
        for part in source.split("diag::").skip(1) {
            let end = part
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(part.len());
            named.extend(messages.get(&part[..end]));
        }
    }
    assert!(named.len() >= 850, "{} codes", named.len());
    let apart: std::collections::BTreeSet<i32> = NO_ERROR_OF_ITS_OWN
        .iter()
        .flat_map(|(_, codes)| codes.iter().copied())
        .collect();
    let without: Vec<i32> = named
        .iter()
        .copied()
        .filter(|code| !super::advice::advises(*code) && !apart.contains(code))
        .collect();
    assert!(without.is_empty(), "no help: {without:?}");
    // A code of the list that has one belongs there no more.
    let stale: Vec<i32> = apart
        .into_iter()
        .filter(|code| super::Family::of(*code).is_some() || !named.contains(code))
        .collect();
    assert!(stale.is_empty(), "{stale:?}");
}

/// The advice and the conversions of many errors cost no more each than those
/// of few do; of a wide type, a long pattern or a large function too.
#[test]
fn the_advice_of_many_errors_is_linear() {
    let lines = |count: usize, line: &str| -> String {
        (0..count)
            .map(|at| line.replace('#', &at.to_string()))
            .collect()
    };
    let members = lines(400, "m#: number, ");
    let enumerated = format!("enum Wide {{ {} }}\n", lines(400, "M# = \"v#\", "));
    let union = format!("type Side = {};\n", lines(400, "\"v#\" | ") + "\"last\"");
    let object = format!("type Fields = {{ {members} }};\ndeclare const fields: Fields;\n");
    let parts = [
        (
            "a text for a number",
            "const n#: number = \"#\";\n",
            String::new(),
        ),
        (
            "a call's text",
            "function t#(n: number): void { n; }\nt#(\"4\".trim());\n",
            String::new(),
        ),
        (
            "a member of a wide enum",
            "const w#: Wide = \"v399\";\n",
            enumerated,
        ),
        (
            "a near text of a wide union",
            "const s#: Side = \"lastt\";\n",
            union,
        ),
        (
            "a test and a value",
            "function a#(n: number, s: string): string { return n && s; }\n",
            String::new(),
        ),
        (
            "a constant assigned",
            "const c# = 1; c# = 2;\n",
            String::new(),
        ),
        (
            "constants of one function",
            "k# = 2;\n",
            format!("const {};\n", lines(2000, "k# = 1, ") + "z = 1"),
        ),
        (
            "a readonly field",
            "interface R# { readonly x: number }\nfunction r#(v: R#): void { v.x = 1; }\n",
            String::new(),
        ),
        (
            "an iterated object",
            "for (const i# of fields) { i#; }\n",
            object.clone(),
        ),
        (
            "type arguments of a function of none",
            "function g#(): void { }\ng#<number>();\n",
            String::new(),
        ),
        (
            "`JSON.parse` of a type",
            "const p# = JSON.parse<number>(\"#\");\n",
            String::new(),
        ),
        (
            "a comparison with `NaN`",
            "function e#(n: number): boolean { return n === NaN; }\n",
            String::new(),
        ),
        (
            "an operand of text",
            "function o#(s: string): number { return s * 2; }\n",
            String::new(),
        ),
        ("a call of no function", "fields.m1();\n", object),
    ];
    std::thread::scope(|scope| {
        for (what, part, tail) in parts {
            scope.spawn(move || {
                let (few, some) = super::repairs::tests::timed(part, 250, &tail);
                let (many, all) = super::repairs::tests::timed(part, 2000, &tail);
                assert!(some > 0 && all >= some, "{what}: {some}, {all}");
                assert!(
                    many < few.saturating_mul(24) + std::time::Duration::from_secs(1),
                    "{what}: {many:?} against {few:?}"
                );
            });
        }
    });
}

/// The members of the patterns nested in one array pattern: each reads the
/// types of the patterns around it.
#[test]
fn the_members_of_many_nested_patterns_are_bounded() {
    let depth = 60;
    let nested = format!("{}{{ gone }}{}", "[".repeat(depth), "]".repeat(depth));
    let value = format!("{}{{ here: 1 }}{}", "[".repeat(depth), "]".repeat(depth));
    let program = format!(
        "let gone = 0;\n{}",
        format!("{nested} = {value};\n").repeat(300)
    );
    let started = std::time::Instant::now();
    let found = diagnostics(&program);
    assert!(found.len() >= 300, "{}", found.len());
    assert!(!found[0].help.is_empty());
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(
        started.elapsed() < crate::time_limits::time_limit(std::time::Duration::from_secs(bound)),
        "{:?}",
        started.elapsed()
    );
}
