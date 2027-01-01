//! The goldens of the Submilli codes' repairs (DIA-004): programs of each
//! code, each repair applied to its program and the program checked again.

use submilli_front_end::FileId;

use crate::diagnostic::{Code, Diagnostic, Help, Stc};
use crate::features::{Feature, Features};

const FILE: FileId = FileId(0);

/// The features on by default (`Cargo.toml`), whatever this build has: the
/// gate runs the tests with none and with all of them too.
pub(in crate::hints) const DEFAULT: Features = Features::of(&[
    Feature::TaggedTemplates,
    Feature::Labels,
    Feature::GenericClosures,
    Feature::Intersections,
    Feature::RecordKeys,
    Feature::IntrinsicValues,
]);

/// The goldens' programs, each after a line `=== <label> <features>` of the
/// code, the row or the issue it is of and the features it is checked with (`default`, `none`,
/// `all`, or `delete`: the default ones and `delete`, off in the product).
const PROGRAMS: &str = include_str!("../../../tests/goldens/repairs-programs.txt");

/// The diagnostics of the script `source` with `features` on, structured;
/// `None` where it does not parse.
fn checked(features: Features, source: &str) -> Option<Vec<Diagnostic>> {
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let (tree, syntax) = crate::SyntaxTree::parse(source, FILE).unwrap();
    if !syntax.is_empty() {
        return None;
    }
    let checked = crate::compile_thread::run("dia004-test", || {
        crate::typechecker::infer::infer_script_structured(
            source,
            "main",
            &tree,
            &packages,
            &[],
            None,
            features,
        )
    })
    .unwrap();
    Some(checked.unwrap().1)
}

/// The programs of a text of [`PROGRAMS`]' form: each one's code, features
/// and source.
fn programs(text: &str) -> Vec<(&str, Features, &str)> {
    text.split_inclusive("\n=== ")
        .map(|part| {
            let part = part.strip_prefix("=== ").unwrap_or(part);
            let part = part.strip_suffix("=== ").unwrap_or(part);
            let (head, source) = part.split_once('\n').unwrap();
            let (code, features) = head.split_once(' ').unwrap();
            let features = match features {
                "default" => DEFAULT,
                "delete" => DEFAULT.with(Feature::Delete),
                "none" => Features::NONE,
                "all" => Features::ALL,
                other => panic!("{other}"),
            };
            (code, features, source)
        })
        .collect()
}

/// `source` with the rewrite `help` applied, if it is one.
fn applied(source: &str, help: &Help) -> Option<String> {
    let Help::Rewrite {
        span, replacement, ..
    } = help
    else {
        return None;
    };
    let mut text = source.to_string();
    text.replace_range(span.start as usize..span.end as usize, replacement);
    Some(text)
}

/// The codes of `diagnostics`, in order, joined by `, `.
fn codes(diagnostics: &[Diagnostic]) -> String {
    let codes: Vec<String> = diagnostics.iter().map(|one| one.code.to_string()).collect();
    if codes.is_empty() {
        "no error".to_string()
    } else {
        codes.join(", ")
    }
}

/// Each diagnostic of the programs of `text`, with its
/// row and helps, and after each rewrite the codes the program has with it
/// applied.
fn golden_text(text: &str) -> String {
    let programs = programs(text);
    // Each program is its own check, and each repair one more: on threads.
    let width = programs.len().div_ceil(8);
    std::thread::scope(|scope| {
        let parts: Vec<_> = programs
            .chunks(width)
            .map(|chunk| scope.spawn(|| chunk.iter().map(golden_of).collect::<String>()))
            .collect();
        parts.into_iter().map(|part| part.join().unwrap()).collect()
    })
}

/// [`golden_text`] of one program.
fn golden_of(&(code, features, source): &(&str, Features, &str)) -> String {
    let mut out = format!("=== {code}\n{source}");
    let Some(diagnostics) = checked(features, source) else {
        return format!("{out}a syntax error\n");
    };
    for diagnostic in &diagnostics {
        out.push_str(&format!("--- {} {}\n", diagnostic.code, diagnostic.message));
        let (start, end) = (diagnostic.span.start as usize, diagnostic.span.end as usize);
        out.push_str(&format!(
            "(at) {}\n",
            source[start..end].replace('\n', "\\n")
        ));
        if let Some(rule) = diagnostic.rule {
            out.push_str(&format!("(rule) {rule}\n"));
        }
        for help in &diagnostic.help {
            out.push_str(&format!("[{}] {}\n", help.kind(), help.text()));
            if let Some(text) = applied(source, help) {
                let after = checked(features, &text)
                    .map_or_else(|| "a syntax error".to_string(), |after| codes(&after));
                out.push_str(&format!("  applied: {after}\n"));
            }
        }
    }
    out
}

/// The codes whose repair is no edit of the program at hand: their notes
/// say what to do instead, and why none is written.
const NOTE_ONLY: [(Stc, &str); 24] = [
    (
        Stc::ComputedKeyOverMember,
        "the function that gives the key takes its type, and its callers give it",
    ),
    (
        Stc::RecordOverMember,
        "what gives the record gives it the members' types",
    ),
    (Stc::InternalFailure, "a defect of the compiler"),
    (
        Stc::CompilerLimit,
        "a program too large or too deep: its own to split",
    ),
    (
        Stc::SplitSurrogatePair,
        "the text the two halves were to be is not known",
    ),
    (
        Stc::NotLowered,
        "a construct of its own each: the note says what this compiler has no lowering for, and for the forms \
         with one other way to write them (`Repairs::not_lowered`) what that is",
    ),
    (
        Stc::TypeOnlyPackageImport,
        "the repair is in the package's manifest",
    ),
    (
        Stc::CircularImport,
        "the repair moves declarations between modules",
    ),
    (
        Stc::GenericFunctionValue,
        "the function that calls the generic one takes the caller's types",
    ),
    (
        Stc::CircularPatternRead,
        "the value read is one the pattern makes later",
    ),
    (
        Stc::Labels,
        "the loop's condition takes the place of the label",
    ),
    (
        Stc::NestedClasses,
        "the class may read the variables around it",
    ),
    (
        Stc::Intersections,
        "the members of both types go in an interface",
    ),
    (
        Stc::InstantiatedTupleRest,
        "the tuple is made by a type argument elsewhere",
    ),
    (Stc::GenericUpdateKind, "the kind of number is the caller's"),
    (
        Stc::GenericArithmeticKind,
        "the kind of number is the caller's",
    ),
    (
        Stc::FunctionType,
        "the signature the program calls by is not written",
    ),
    (
        Stc::SharedTypeParameter,
        "which function's type parameter is meant is not known",
    ),
    (
        Stc::BrandedMemberWrite,
        "the value written is to be made anew",
    ),
    (
        Stc::NarrowedThisWrite,
        "the member is to be declared in the class",
    ),
    (Stc::ErasedCast, "no value shows the type at run time"),
    (Stc::UntestedCast, "no value shows the type at run time"),
    (
        Stc::LiteralAbsentMember,
        "the member is the caller's to give or to leave out",
    ),
    (
        Stc::OptionalInheritedMember,
        "the member is to be declared in the base",
    ),
];

#[test]
fn each_repair_has_its_golden() {
    let golden = include_str!("../../../tests/goldens/repairs.txt");
    let text = golden_text(PROGRAMS);
    if std::env::var_os("HINTS_GOLDEN_WRITE").is_some() {
        std::fs::write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/goldens/repairs.txt"),
            &text,
        )
        .unwrap();
        return;
    }
    assert_eq!(text, golden);
}

/// The goldens' packages, each after a line `=== <label>`: its modules, each
/// after a line `// FILE <path>`.
const PACKAGES: &str = include_str!("../../../tests/goldens/repairs-modules-programs.txt");

/// The modules of a package of [`PACKAGES`], in their order.
fn modules_of(package: &str) -> Vec<(&str, &str)> {
    package
        .split("// FILE ")
        .skip(1)
        .map(|module| module.split_once('\n').unwrap())
        .collect()
}

/// The golden of [`PACKAGES`]: each error, with the module it is in, its
/// helps, and after each edit the package's codes with it made.
fn packages_golden() -> String {
    let mut out = String::new();
    for package in PACKAGES.split_inclusive("\n=== ") {
        let package = package.strip_suffix("=== ").unwrap_or(package);
        let package = package.strip_prefix("=== ").unwrap_or(package);
        out.push_str(&format!("=== {package}"));
        let modules = modules_of(package);
        for one in super::super::tests_modules::package_default(&modules) {
            let (path, text) = modules[one.span.file.0 as usize];
            let at = &text[one.span.start as usize..one.span.end as usize];
            out.push_str(&format!(
                "--- {} {}\n(at) {path}: {at}\n",
                one.code, one.message
            ));
            for help in &one.help {
                out.push_str(&format!("[{}] {}\n", help.kind(), help.text()));
                let Help::Rewrite { span, .. } = help else {
                    continue;
                };
                let index = span.file.0 as usize;
                let edited = applied(modules[index].1, help).unwrap();
                let mut after = modules.clone();
                after[index].1 = &edited;
                let after = codes(&super::super::tests_modules::package_default(&after));
                out.push_str(&format!("  applied: {after}\n"));
            }
        }
    }
    out
}

/// A repair in a package's module: a type, a class or a method of another
/// module is not in scope there.
#[test]
fn each_repair_of_a_package_has_its_golden() {
    let golden = packages_golden();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/goldens/repairs-modules.txt"
    );
    if std::env::var_os("HINTS_GOLDEN_WRITE").is_some() {
        std::fs::write(path, &golden).unwrap();
        return;
    }
    assert_eq!(golden, std::fs::read_to_string(path).unwrap());
}

/// The program of the package's one module `source` with its first repair
/// of the code `code` applied, and the codes it has then.
fn repaired_module(source: &str, code: &str) -> (String, String) {
    let found = super::super::tests_modules::package_with(&[("lib", source)], &[]);
    let help = found
        .iter()
        .filter(|one| one.code.to_string() == code)
        .flat_map(|one| &one.help)
        .find(|help| matches!(help, Help::Rewrite { .. }))
        .unwrap_or_else(|| panic!("{found:?}"));
    let text = applied(source, help).unwrap();
    let after = codes(&super::super::tests_modules::package_with(
        &[("lib", &text)],
        &[],
    ));
    (text, after)
}

#[test]
fn the_export_of_a_global_is_removed() {
    let import = "import { Temporal } from \"temporal\";\n";
    for (exports, expected) in [
        (
            "export { Temporal };\nexport const a = 1;\n",
            "\nexport const a = 1;\n",
        ),
        (
            "const a = 1;\nexport { Temporal, a };\n",
            "const a = 1;\nexport { a };\n",
        ),
        (
            "const a = 1;\nexport { a, Temporal };\n",
            "const a = 1;\nexport { a };\n",
        ),
    ] {
        let (text, after) = repaired_module(&format!("{import}{exports}"), "STC0033");
        assert_eq!(text, format!("{import}{expected}"));
        assert_eq!(after, "no error");
    }
}

#[test]
fn a_merged_default_export_is_repaired_in_a_module() {
    // (`(ns).default` and a pattern of `default` alone have the export's
    // error only, I-1046.)
    let found = super::super::tests_modules::package_with(
        &[
            (
                "lib",
                "import * as ns from \"./d\";\nexport function a(): number { return (ns).default; }\nexport function b(): number { const { default: h } = ns; return h; }\n",
            ),
            ("d", "const n = 1;\nexport default n;\n"),
        ],
        &[],
    );
    assert_eq!(codes(&found), "STC0115", "{found:?}");
    // Another member of the namespace beside it is read as a value.
    let found = super::super::tests_modules::package_with(
        &[
            (
                "lib",
                "import * as ns from \"./d\";\nexport function b(): number { const { default: h, m } = ns; return h + m; }\n",
            ),
            (
                "d",
                "const n = 1;\nexport const m = 2;\nexport default n;\n",
            ),
        ],
        &[],
    );
    assert!(codes(&found).contains("STC0025"), "{found:?}");
}

/// Each code has its golden, whose repair is a `Rewrite` that leaves a
/// program that parses, or is of [`NOTE_ONLY`]; and each diagnostic of a
/// code of a rule names the row of `docs/divergences.md` it is of.
#[test]
fn each_code_has_a_rewrite_or_the_reason_for_none() {
    let mut rewritten = std::collections::BTreeSet::new();
    let mut failures = Vec::new();
    for (label, features, source) in programs(PROGRAMS) {
        for diagnostic in checked(features, source).unwrap() {
            let Code::Stc(code) = diagnostic.code else {
                continue;
            };
            if !code.rows().is_empty() && diagnostic.rule.is_none() {
                failures.push(format!("{label}: {code:?} names no row"));
            }
            for help in &diagnostic.help {
                if let Some(text) = applied(source, help) {
                    rewritten.insert(code);
                    if checked(features, &text).is_none() {
                        failures.push(format!("{label}: `{}` does not parse", help.text()));
                    }
                }
            }
        }
    }
    // (Of a package's modules: `the_export_of_a_global_is_removed`.)
    rewritten.insert(Stc::ForgivenPreludeExport);
    let noted: std::collections::BTreeMap<Stc, &str> = NOTE_ONLY.into_iter().collect();
    for code in Stc::ALL {
        match (rewritten.contains(&code), noted.get(&code)) {
            (true, None) => {}
            (false, Some(reason)) => assert!(!reason.is_empty()),
            (true, Some(_)) => {
                failures.push(format!("{code:?} has a rewrite and a reason for none"))
            }
            (false, None) => failures.push(format!("{code:?} has no rewrite")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The time the check of `count` copies of `part` takes, each with its
/// number for `#`, and how many of its diagnostics have a rewrite.
pub(crate) fn timed(part: &str, count: usize, tail: &str) -> (std::time::Duration, usize) {
    let mut source: String = (0..count)
        .map(|at| part.replace('#', &at.to_string()))
        .collect();
    source.push_str(tail);
    let started = std::time::Instant::now();
    let found = checked(DEFAULT, &source).unwrap();
    let rewritten = found.iter().filter(|one| has_rewrite(one)).count();
    (started.elapsed(), rewritten)
}

/// Many errors of the kinds whose repair reads more than its own node cost
/// no more each than few do: a function's reads, the file's names, a
/// type's members, the returns of a called function.
#[test]
fn the_repairs_of_many_errors_are_linear() {
    let wide = format!(
        "type Wide = [number, string];\ndeclare const wide: [{}];\n",
        "number, string, ".repeat(100)
    );
    let parts = [
        (
            "a `var`",
            "function f#(): number { var a# = 1; return a#; }\n",
            "",
        ),
        ("`var`s of one function", "var a# = 1; a#;\n", ""),
        ("`any`", "function g#(x: any): number { return 1; }\n", ""),
        (
            "a thrown value",
            "function t#(c: number): never { throw c; }\n",
            "",
        ),
        (
            "an unstable read",
            "function u#(xs: (number | string)[]): void { let i = 0; if (typeof xs[i] === \"number\") { const n: number = xs[i]; } }\n",
            "",
        ),
        (
            "a stored read",
            "function s#(xs: number[]): number { G = xs[5]; return G + 1; }\n",
            "let G: number | undefined = 0;\n",
        ),
        ("a namespace", "namespace N# { export const x = 1; }\n", ""),
        (
            "a returned value",
            "let v# = make#();\nfunction make#() { if (1 > 0) { return new K(); } return { x: 1 }; }\n",
            "class K { x = 1; }\n",
        ),
        (
            "a held value",
            "w = n;\n",
            "const n: number[] = [1]; let w: (number | string)[] = [];\n",
        ),
        (
            "a pop of a wide tuple",
            "function o#(p: Wide): void { p.pop(); }\nfunction q#(): void { wide.pop(); }\n",
            wide.as_str(),
        ),
        (
            "a padded line",
            "function i#(): number { /*                                                                                                                                                                                                                                */ var a# = 1; return a#; }\n",
            "",
        ),
        (
            "a commented setter",
            "class S# { /* a comment of some length before the setter, which the scan of its first token skips each time it is asked for */ set v(x: number) { console.log(x); } r(): number { return this.v; } }\n",
            "",
        ),
    ];
    std::thread::scope(|scope| {
        for (what, part, tail) in parts {
            scope.spawn(move || {
                let (few, some) = timed(part, 250, tail);
                let (many, all) = timed(part, 2000, tail);
                assert!(some > 0 && all >= some, "{what}: {some}, {all}");
                assert!(
                    many < few.saturating_mul(24) + std::time::Duration::from_secs(1),
                    "{what}: {many:?} against {few:?}"
                );
            });
        }
    });
}

/// Whether `one` has an edit.
fn has_rewrite(one: &Diagnostic) -> bool {
    one.help
        .iter()
        .any(|help| matches!(help, Help::Rewrite { .. }))
}

/// Many errors in one statement: each edit's check reads all of it, so past
/// the budget of the checks the errors keep their notes alone, and the
/// check of the program ends in the time of its size.
#[test]
fn the_edits_of_a_wide_statement_end_with_their_budget() {
    let of = |count: usize| format!("const a = [{}];\n", "1 as any, ".repeat(count));
    let few = checked(DEFAULT, &of(100)).unwrap();
    assert_eq!(few.len(), 100);
    assert!(few.iter().all(has_rewrite));
    let started = std::time::Instant::now();
    let many = checked(DEFAULT, &of(8000)).unwrap();
    assert_eq!(many.len(), 8000);
    let edited = many.iter().filter(|one| has_rewrite(one)).count();
    assert!((1..8000).contains(&edited), "{edited}");
    // (No text is made for an edit the budget has no room for.)
    let wide = format!(
        "const c = [{}];\n",
        "(x: any): number => 0, ".repeat(60_000)
    );
    assert_eq!(checked(DEFAULT, &wide).unwrap().len(), 60_000);
    assert!(many.iter().all(|one| !one.help.is_empty()));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

/// Many reads in one block, each of which asks for all the block's: past
/// the pass's budget the errors keep their notes alone.
#[test]
fn the_edits_of_many_reads_of_a_block_end_with_their_budget() {
    let test = "if (xs[#] !== null) { const s#: string = xs[#]; }\n";
    // (Forty functions: one of more than 16,384 bytes gets no such edit.)
    let of = |count: usize| {
        let tests: String = (0..count)
            .map(|at| test.replace('#', &at.to_string()))
            .collect();
        (0..40)
            .map(|at| format!("function f{at}(xs: (string | null)[]): void {{\n{tests}}}\n"))
            .collect::<String>()
    };
    let few = checked(DEFAULT, &of(3)).unwrap();
    assert_eq!(few.len(), 120, "{few:?}");
    assert!(few.iter().all(has_rewrite));
    let started = std::time::Instant::now();
    let many = checked(DEFAULT, &of(250)).unwrap();
    assert_eq!(many.len(), 10_000);
    let edited = many.iter().filter(|one| has_rewrite(one)).count();
    assert!((1..10_000).contains(&edited), "{edited}");
    assert!(many.iter().all(|one| !one.help.is_empty()));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

/// The body of a predicate, and the changes of a function, are read once,
/// however many tests ask: each error gets its edit.
#[test]
fn the_tests_of_a_large_predicate_cost_one_walk_of_it() {
    let predicate = format!(
        "function isText(v: unknown): v is string {{ const k = 0; {} return typeof v === \"string\"; }}\nclass Box {{ get v(): string | null {{ return \"a\"; }} }}\n",
        "k + 1; ".repeat(6_000)
    );
    let tests = "if (isText(b.v)) { console.log(b.v.length); } ".repeat(5);
    let functions: String = (0..200)
        .map(|at| format!("function f{at}(b: Box): void {{ {tests}}}\n"))
        .collect();
    let found = checked(DEFAULT, &(predicate + &functions)).unwrap();
    let reads: Vec<&Diagnostic> = found
        .iter()
        .filter(|one| one.code == Code::Stc(Stc::UnstableNarrowing))
        .collect();
    assert_eq!(reads.len(), 1_000);
    assert!(reads.into_iter().all(has_rewrite));
}

/// The repeated error of a value and of the assignment in it is dropped;
/// past the search's budget both stay.
#[test]
fn the_search_of_repeated_errors_ends_with_its_budget() {
    let of = |more: &str| {
        format!(
            "type S = {{ p: number; e?: number }};\nfunction g(s: S, n: S | undefined): void {{ n ?? (s = {{ p: 1 }}); {more} }}\n"
        )
    };
    let rows = |source: &str| {
        checked(DEFAULT, source)
            .unwrap()
            .iter()
            .filter(|one| one.rule == Some("optional-member-width"))
            .count()
    };
    let deep = |count: usize| {
        format!(
            "const z = {}{}{};",
            "[".repeat(200),
            "s = { p: 1 }, ".repeat(count),
            "]".repeat(200)
        )
    };
    assert_eq!(rows(&of("")), 1);
    assert_eq!(rows(&of(&deep(10))), 11);
    assert_eq!(rows(&of(&deep(25_000))), 25_002);
}

/// A source of a character the parser keeps for its own marks gets notes
/// and no edit, whose offsets would be another text's.
#[test]
fn a_source_the_compiler_reads_otherwise_gets_no_edit() {
    let source = |text: &str| format!("const s = \"{text}\";\nconst a = 1 as any;\n");
    let found = checked(DEFAULT, &source("a")).unwrap();
    assert!(found.iter().any(has_rewrite), "{found:?}");
    let found = checked(DEFAULT, &source("\u{fdd0}")).unwrap();
    assert!(
        !found.is_empty() && !found.iter().any(has_rewrite),
        "{found:?}"
    );
    assert!(found.iter().all(|one| !one.help.is_empty()));
}
