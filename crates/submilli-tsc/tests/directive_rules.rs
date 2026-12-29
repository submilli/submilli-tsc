//! Row `suppression-directives` (the operator's O-10; PRF-002,
//! `directive_rules` and the intervention in the program's diagnostics):
//! in `submilli` mode `// @ts-ignore`, `// @ts-expect-error` and
//! `// @ts-nocheck` suppress nothing. Each is a warning (STC0022) with
//! its repair; each error a directive hides at the pin is reported, naming
//! the row, with the directive as a related location; an unused
//! `@ts-expect-error` is the pin's TS2578 in both modes; `pin` mode keeps
//! the pin's suppression.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{
    FileId, FrontEnd, ModulePath, PackageDeclaration, PackageModule, PackageRequest,
    PackageSurface, ScriptRequest, Severity, Sources,
};
use submilli_tsc::diagnostic::{Code, Diagnostic};
use submilli_tsc::{FeaturedFrontEnd, Features};

const FILE: FileId = FileId(0);
const ROW: &str = "suppression-directives";
const REPAIR: &str = "remove the directive: Submilli reports every error TypeScript reports, and a suppression directive hides none of them";
const NOT_HIDDEN: &str = "this suppression directive does not hide the error in Submilli";

fn warning(name: &str) -> String {
    format!("Diagnostic suppression directive '{name}' has no effect; fix the reported errors")
}

/// The product's structured diagnostics of `source` and the pin's of the
/// same program (`submilli_tsc::oracle`).
fn both(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    (ours, pin)
}

/// A diagnostic as the tests read it: its code, the text it spans, its
/// severity, its row, and the texts its related locations span.
type Seen = (String, String, Severity, Option<&'static str>, Vec<String>);

fn seen(source: &str, diagnostics: &[Diagnostic]) -> Vec<Seen> {
    let text = |span: submilli_front_end::Span| {
        source[usize::try_from(span.start).unwrap()..usize::try_from(span.end).unwrap()].to_string()
    };
    diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code.to_string(),
                text(diagnostic.span),
                diagnostic.severity,
                diagnostic.rule,
                diagnostic
                    .related
                    .iter()
                    .map(|related| text(related.span))
                    .collect(),
            )
        })
        .collect()
}

fn error(code: &str, at: &str, rule: Option<&'static str>, related: &[&str]) -> Seen {
    (
        code.to_string(),
        at.to_string(),
        Severity::Error,
        rule,
        related.iter().map(ToString::to_string).collect(),
    )
}

fn warned(at: &str) -> Seen {
    (
        "STC0022".to_string(),
        at.to_string(),
        Severity::Warning,
        Some(ROW),
        Vec::new(),
    )
}

#[test]
fn a_directive_hides_nothing_and_is_a_warning() {
    let source =
        "function main(): number {\n  // @ts-ignore\n  const s: number = \"a\";\n  return s;\n}\n";
    let (ours, pin) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error("TS2322", "s", Some(ROW), &["// @ts-ignore"]),
            warned("// @ts-ignore"),
        ]
    );
    let warning_of = ours
        .iter()
        .find(|d| d.code.to_string() == "STC0022")
        .unwrap();
    assert_eq!(warning_of.message, warning("@ts-ignore"));
    assert_eq!(
        warning_of.help,
        [
            submilli_tsc::diagnostic::Help::Note {
                text: REPAIR.to_string()
            },
            submilli_tsc::diagnostic::Help::Rewrite {
                // The whole line.
                span: submilli_front_end::Span::new(
                    warning_of.span.file,
                    warning_of.span.start - 2,
                    warning_of.span.end + 1,
                )
                .unwrap(),
                replacement: String::new(),
                label: "the comment, which has no effect".to_string()
            }
        ]
    );
    let hidden = ours.iter().find(|d| d.code == Code::Ts(2322)).unwrap();
    assert_eq!(hidden.related[0].message, NOT_HIDDEN);
    // `pin` mode keeps the pin's suppression.
    assert_eq!(seen(source, &pin), []);
}

#[test]
fn an_expect_error_reports_its_error_and_an_unused_one_is_the_pins_ts2578() {
    let source = "// @ts-expect-error\nconst a: number = \"a\";\n// @ts-expect-error\nconst b: number = 1;\nconsole.log(a, b);\n";
    let (ours, pin) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error("TS2322", "a", Some(ROW), &["// @ts-expect-error"]),
            error("TS2578", "// @ts-expect-error", None, &[]),
            warned("// @ts-expect-error"),
            warned("// @ts-expect-error"),
        ]
    );
    assert_eq!(
        ours.iter()
            .filter(|d| d.code.to_string() == "STC0022")
            .map(|d| d.message.clone())
            .collect::<Vec<_>>(),
        [warning("@ts-expect-error"), warning("@ts-expect-error")]
    );
    // The pin's: the second directive's TS2578 alone.
    assert_eq!(
        seen(source, &pin),
        [error("TS2578", "// @ts-expect-error", None, &[])]
    );
}

#[test]
fn a_directive_covers_the_next_line_of_code_past_blank_and_comment_lines() {
    // Past a blank line and a comment line, the next line of code; not a
    // line after it, and not the directive's own line (the pin's walk
    // starts at the line before the error's).
    let source = "// @ts-ignore\n\n// a comment\nconst a: number = \"a\";\nconst b: number = \"b\";\nconst c: number = \"c\"; // @ts-ignore\nconst d: number = \"d\";\nconsole.log(a, b, c, d);\n";
    let (ours, pin) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error("TS2322", "a", Some(ROW), &["// @ts-ignore"]),
            error("TS2322", "b", None, &[]),
            error("TS2322", "c", None, &[]),
            error("TS2322", "d", Some(ROW), &["// @ts-ignore"]),
            warned("// @ts-ignore"),
            warned("// @ts-ignore"),
        ]
    );
    assert_eq!(
        seen(source, &pin),
        [
            error("TS2322", "b", None, &[]),
            error("TS2322", "c", None, &[])
        ]
    );
}

#[test]
fn indented_and_crlf_lines_between_a_directive_and_its_line_are_walked_past() {
    // An indented comment line, and a blank line of a CRLF file (`\r`
    // alone before its `\n`), are walked past as the pin walks them.
    for (source, at) in [
        (
            "function f(): void {\n  // @ts-ignore\n  // note\n  const a: number = \"a\";\n  console.log(a);\n}\nf();\n",
            "a",
        ),
        (
            "// @ts-ignore\r\n\r\n  \t\r\nconst b: number = \"b\";\r\nconsole.log(b);\r\n",
            "b",
        ),
    ] {
        let (ours, pin) = both(source);
        assert_eq!(
            seen(source, &ours),
            [
                error("TS2322", at, Some(ROW), &["// @ts-ignore"]),
                warned("// @ts-ignore"),
            ],
            "{source:?}"
        );
        assert_eq!(seen(source, &pin), [], "{source:?}");
    }
}

#[test]
fn a_directive_at_the_end_of_one_module_covers_nothing_of_the_next() {
    // A package of two modules: `lib`'s last directive is followed by
    // blank lines alone to its file's end, so it covers through that end;
    // `b`'s error, of the next file, names no row and no directive (each
    // file's lines are its own), where `lib`'s own error under its first
    // directive does.
    let modules = [
        (
            "lib",
            "import { x } from \"./b\";\n// @ts-ignore\nconst y: number = \"t\";\nexport const k = x + y;\n// @ts-ignore\n\n",
        ),
        ("b", "export const x: number = \"s\";\n"),
    ];
    let mut sources = Sources::new();
    let paths: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let files: Vec<FileId> = modules
        .iter()
        .map(|(path, text)| sources.add(*path, *text).unwrap())
        .collect();
    let package_modules: Vec<PackageModule<'_>> = paths
        .iter()
        .zip(&files)
        .map(|(path, file)| PackageModule { path, file: *file })
        .collect();
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let root = ModulePath::from("lib");
    let checked = FeaturedFrontEnd(Features::ALL).check_package(&PackageRequest {
        name: "@acme/p",
        root_module: &root,
        modules: &package_modules,
        sources: &sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    });
    // A package with errors lowers beside them (INT-026).
    let diagnostics = match checked {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.diagnostics,
    };
    let assignment = "Type 'string' is not assignable to type 'number'.";
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message == assignment)
        .collect();
    assert_eq!(errors.len(), 2, "{diagnostics:#?}");
    let in_file = |file: FileId| {
        errors
            .iter()
            .find(|diagnostic| diagnostic.span.file == file)
            .unwrap()
    };
    let (own, found) = (in_file(files[0]), in_file(files[1]));
    // `lib`'s own error under its first directive names it.
    assert!(
        own.notes.iter().any(|(_, note)| note.contains(NOT_HIDDEN)),
        "{own:#?}"
    );
    assert!(
        found
            .notes
            .iter()
            .all(|(_, note)| !note.contains(NOT_HIDDEN))
            && found.help.iter().all(|help| !help.contains(ROW)),
        "{found:#?}"
    );
    // The directive of `lib` is still its warning.
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.span.file == files[0]
                && diagnostic.message == warning("@ts-ignore")),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_directive_covers_through_the_end_of_a_file_of_no_final_newline() {
    // The covered lines run to the file's end, whose last line has no
    // line after it.
    let source = "// @ts-ignore\nconst a: number = \"x\";";
    let (ours, pin) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error("TS2322", "a", Some(ROW), &["// @ts-ignore"]),
            warned("// @ts-ignore"),
        ]
    );
    assert_eq!(seen(source, &pin), []);
}

#[test]
fn a_directive_on_the_line_of_another_covers_what_the_later_covers() {
    // Two directives on one line: the line after is hidden at the pin by
    // the later, and each is a warning; the error names the later. A
    // directive on the file's last line covers nothing.
    let source =
        "/* @ts-ignore */ // @ts-ignore\nconst a: number = \"a\";\nconsole.log(a);\n// @ts-ignore";
    let (ours, pin) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error("TS2322", "a", Some(ROW), &["// @ts-ignore"]),
            warned("/* @ts-ignore */"),
            warned("// @ts-ignore"),
            warned("// @ts-ignore"),
        ]
    );
    assert_eq!(seen(source, &pin), []);
}

#[test]
fn a_directive_on_the_line_of_another_directive_covers_through_it() {
    // A directive's line holding a second directive (after code): the
    // first's covering reaches through it, as the pin's walk does from the
    // line after the second.
    let source = "// @ts-ignore\nconst a: number = \"a\"; // @ts-ignore\nconst b: number = \"b\";\nconsole.log(a, b);\n";
    let (ours, pin) = both(source);
    let lines: Vec<&str> = source.lines().collect();
    assert_eq!(
        seen(source, &ours),
        [
            error("TS2322", "a", Some(ROW), &["// @ts-ignore"]),
            error("TS2322", "b", Some(ROW), &["// @ts-ignore"]),
            warned("// @ts-ignore"),
            warned("// @ts-ignore"),
        ]
    );
    // Each error names its own directive: `a` the first line's, `b` the
    // second line's.
    let related: Vec<u32> = ours
        .iter()
        .filter(|d| d.code == Code::Ts(2322))
        .map(|d| d.related[0].span.start)
        .collect();
    let second = u32::try_from(lines[0].len() + 1 + lines[1].find("//").unwrap()).unwrap();
    assert_eq!(related, [0, second]);
    assert_eq!(seen(source, &pin), []);
}

#[test]
fn a_directive_on_the_last_line_covers_nothing_and_a_rules_error_keeps_its_row() {
    // A directive on the file's last line covers no line; one followed by
    // blank lines alone to the file's end covers them; neither names the
    // row on an error before it.
    for source in [
        "const a: number = \"a\";\nconsole.log(a);\n// @ts-ignore",
        "const a: number = \"a\";\nconsole.log(a);\n// @ts-ignore\n\n\n",
    ] {
        let (ours, _) = both(source);
        assert_eq!(
            seen(source, &ours),
            [error("TS2322", "a", None, &[]), warned("// @ts-ignore")],
            "{source}"
        );
    }
    // An error of a Submilli rule on a line a directive covers is the
    // rule's (it names its own row), as the pin would never report it.
    let source = "// @ts-ignore\nlet n: number;\nn = 1;\nconsole.log(n);\n";
    let (ours, _) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error("STC0062", "n", Some("required-initializer"), &[]),
            warned("// @ts-ignore"),
        ]
    );
}

#[test]
fn a_nocheck_file_is_checked_and_warned() {
    // I-289: the file is checked, so its reads are typed and lower.
    let source =
        "// @ts-nocheck\nfunction main(): number {\n  let t = 0;\n  t = 1;\n  return t;\n}\n";
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &ours), [warned("// @ts-nocheck")]);
    assert_eq!(ours[0].message, warning("@ts-nocheck"), "{ours:#?}");
    assert_eq!(seen(source, &pin), []);
    let (typed_ast, diagnostics) = common::typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics.iter().all(|d| d.severity == Severity::Warning),
        "{diagnostics:#?}"
    );
    assert!(common::placeholders(&typed_ast).is_empty());
    // An error of a file of `// @ts-nocheck` is reported, naming the row
    // and the pragma; a `// @ts-check` is no directive.
    let source = "// @ts-nocheck\nconst a: number = \"a\";\nconsole.log(a);\n";
    let (ours, pin) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error("TS2322", "a", Some(ROW), &["// @ts-nocheck"]),
            warned("// @ts-nocheck"),
        ]
    );
    assert_eq!(seen(source, &pin), []);
    // An unused `@ts-expect-error` of such a file is TS2578, which the pin
    // does not report there (it checks no such file): it names the row.
    let source = "// @ts-nocheck\n// @ts-expect-error\nconst a = 1;\nconsole.log(a);\n";
    let (ours, pin) = both(source);
    assert_eq!(
        seen(source, &ours),
        [
            error(
                "TS2578",
                "// @ts-expect-error",
                Some(ROW),
                &["// @ts-nocheck"]
            ),
            warned("// @ts-nocheck"),
            warned("// @ts-expect-error"),
        ]
    );
    assert_eq!(seen(source, &pin), []);
    let source = "// @ts-check\nconst a: number = \"a\";\nconsole.log(a);\n";
    let (ours, _) = both(source);
    assert_eq!(seen(source, &ours), [error("TS2322", "a", None, &[])]);
}

#[test]
fn a_program_whose_only_errors_a_directive_hid_is_no_clean_tree() {
    // I-143: each program has its error, which covers its construct.
    for (source, code) in [
        (
            "function main(): number {\n  // @ts-ignore\n  const s: number = \"a\";\n  return 0;\n}\n",
            "TS2322",
        ),
        (
            "function main(): number {\n  let a = 1;\n  // @ts-ignore\n  let a = 2;\n  return a;\n}\n",
            "TS2451",
        ),
        (
            "function f(a: number, // @ts-ignore\n  a: number): number { return a; }\nfunction main(): number { return f(1, 2); }\n",
            "TS2300",
        ),
        (
            "const f = function me(): number {\n  // @ts-ignore\n  me = f;\n  return 1;\n};\nfunction main(): number { return f(); }\n",
            "TS2630",
        ),
    ] {
        let (_, diagnostics) = common::typecheck_to_typed_ast(source, FILE);
        let errors: Vec<&submilli_front_end::Diagnostic> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(!errors.is_empty(), "{source}");
        assert!(
            errors.iter().all(|d| !d.message.contains("cannot lower")),
            "{source}\n{diagnostics:#?}"
        );
        let (ours, _) = both(source);
        assert!(
            ours.iter()
                .any(|d| d.code.to_string() == code && d.rule == Some(ROW)),
            "{source}\n{ours:#?}"
        );
    }
}

#[test]
fn many_directives_are_found_in_linear_time() {
    // Each directive covers its lines once: n directives and n errors.
    let program = |n: usize| {
        let mut source = String::new();
        for i in 0..n {
            write!(
                source,
                "// @ts-ignore\n\n// c\nconst a{i}: number = \"a\";\n"
            )
            .unwrap();
        }
        source
    };
    let time = |n: usize| {
        let source = program(n);
        let start = Instant::now();
        let (_, diagnostics) = common::typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 2 * n);
        start.elapsed()
    };
    let small = time(2_500);
    let large = time(20_000);
    // 8x the program: a quadratic pairing would take 64x, and at these
    // sizes its pairs (400 million) outweigh the linear work.
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn a_run_of_directive_lines_is_walked_in_linear_time() {
    // n directives on n lines in a row, then one error: each directive's
    // lines end where the next directive's start, so the run is walked
    // once, and the error names the run's last directive.
    let program = |n: usize| format!("{}const a: number = \"x\";\n", "// @ts-ignore\n".repeat(n));
    let time = |n: usize| {
        let source = program(n);
        let start = Instant::now();
        let (ours, _) = both(&source);
        let elapsed = start.elapsed();
        let last = u32::try_from(source.rfind("// @ts-ignore").unwrap()).unwrap();
        let errors: Vec<_> = ours
            .iter()
            .filter(|diagnostic| diagnostic.code.to_string() == "TS2322")
            .collect();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].rule, Some(ROW));
        assert_eq!(
            errors[0]
                .related
                .iter()
                .map(|related| related.span.start)
                .collect::<Vec<_>>(),
            [last]
        );
        assert_eq!(ours.len(), n + 1);
        elapsed
    };
    let small = time(2_500);
    let large = time(20_000);
    // 8x the run: a walk from each directive to the run's end would take
    // 64x.
    assert!(
        large < small * 14 + Duration::from_millis(50),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn the_programs_a_directive_hid_an_error_of_have_it_and_no_refusal() {
    // The entries a directive's hidden error owned (I-252, I-265, I-276,
    // I-277, I-282, I-334, I-389, I-444, I-460): each program reports the
    // pin's error, naming the row, and the lowering adds nothing of its
    // own beside it (no refusal, no internal failure).
    let class_a = "class A {\n  v = 1;\n  a(x: number): number {\n    return this.v + x;\n  }\n}\n";
    for (source, code) in [
        (
            "function fn6<T extends { x: string }>(n: T, fun: (x: T) => void, n2: T): void {}\nfunction main(): void {\n  // @ts-ignore\n  fn6({ x: null }, y => { }, { x: \"\" });\n}\n".to_string(),
            "TS2322",
        ),
        (
            "// @ts-ignore\ntype F = (a: number, this: number) => number;\nfunction main(f: F): number { return f(1); }\n".to_string(),
            "TS2680",
        ),
        (
            "function g(x: string | { charAt: (i: number) => string }): string {\n  // @ts-ignore\n  return x.charAt(\"q\");\n}\nfunction main(): string { return g(\"ab\"); }\n".to_string(),
            "TS2345",
        ),
        (
            "function f(g: () => number): number {\n  // @ts-ignore\n  g.length = 3;\n  return 0;\n}\nfunction main(): number { return f(() => 1); }\n".to_string(),
            "TS2540",
        ),
        (
            "function main(): number {\n  let k = 0;\n  // @ts-ignore\n  for (k in { a: 1 }) {}\n  return k;\n}\n".to_string(),
            "TS2405",
        ),
        (
            "function main(): string {\n  let x = \"\";\n  // @ts-ignore\n  for (x of [1]) {}\n  return x;\n}\n".to_string(),
            "TS2322",
        ),
        (
            "function main(): void {\n  // @ts-ignore\n  const k: \"x\" | \"y\" = 3;\n  console.log(k);\n}\n".to_string(),
            "TS2322",
        ),
        (
            "class B {\n  get x(): number { return 1; }\n  set x(v: number) {}\n}\nclass E extends B {\n  g(): string {\n    // @ts-ignore\n    const s: string = super.x;\n    return s;\n  }\n}\nfunction main(): string { return new E().g(); }\n".to_string(),
            "TS2322",
        ),
        (
            format!("{class_a}function main(): number {{\n  const o = new A();\n  // @ts-ignore\n  return o.a();\n}}\n"),
            "TS2554",
        ),
        (
            "function fx3<T extends Record<keyof T, string> | undefined, K extends keyof T>(obj: T, key: K): void {\n  // @ts-ignore\n  const x1 = obj[key];\n  console.log(x1);\n}\nfunction main(): void {}\n".to_string(),
            "TS18048",
        ),
    ] {
        let (_, diagnostics) = common::typecheck_to_typed_ast(&source, FILE);
        assert!(
            diagnostics.iter().all(|d| !d.message.contains("cannot lower")
                && !d.message.contains("internal compiler failure")),
            "{source}\n{diagnostics:#?}"
        );
        let (ours, _) = both(&source);
        assert!(
            ours.iter()
                .any(|d| d.code.to_string() == code && d.rule == Some(ROW)),
            "{source}\n{ours:#?}"
        );
    }
}
