//! Multi-program checks: two programs of one project in one process (the
//! `pair` mode of the `multiprog` driver) and several live programs (the
//! `live_programs` driver). The drivers were the bins `goport_multiprog`,
//! `goport_live_programs`, `goport_typesyms` and `goport` until DEL-004 kept
//! one binary; each now runs in a child process of this test binary
//! (`drivers`), and a report is `report::report` (the `goport -p` output).
//!
//! The `pair` tests copy `fixtures/multiprog/basic` to a new directory under
//! the system temp dir and run `multiprog pair` there. Program A is the
//! original project. Program B is the project after one edit of `src/a.ts`,
//! loaded with its own files. Each report must be byte-identical to a fresh
//! `goport -p tsconfig.json` (the `fresh` driver) on the same text, with the
//! same exit code.
//!
//! The live tests hold several projects (`basic`, `emit`, `linked` and `cut`
//! under `fixtures/multiprog`) at once, as the language server did. Each
//! report must equal a fresh run of that project alone.
//!
//! The watch, build and incremental tests went with watch mode, build mode
//! and the incremental program (DEL-004), the tests of program versions that
//! share files with sharing (ARC-009).
//!
//! `pair` writes these files to its out dir: `a.txt`, `a.status`, `b.txt`,
//! `b.status` and, with `--first`, `first.txt`. A status file holds the
//! decimal exit code.
//!
//! Each test uses its own directory and processes, so the tests can run in
//! parallel. A passing test deletes its directory. A failing test keeps it
//! and names it in the message.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "go_baselines/support/directives.rs"]
mod directives;
#[path = "multi_program/drivers.rs"]
mod drivers;
#[path = "multi_program/live_programs.rs"]
mod live_programs;
#[path = "multi_program/multiprog.rs"]
mod multiprog;
#[path = "multi_program/report.rs"]
mod report;
#[path = "go_baselines/support/test_project.rs"]
mod test_project;
#[path = "multi_program/typesyms.rs"]
mod typesyms;

use drivers::run_driver;

/// The child entry of the drivers (see `drivers`). Returns at once unless a
/// test started this process to run a driver.
#[test]
fn __driver_child() {
    drivers::child_entry();
}

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/multiprog/basic"
);

const EMIT_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/multiprog/emit");

/// The file that each test edits, relative to the project.
const CHANGED: &str = "src/a.ts";

/// The stdout text and exit code of one report.
#[derive(Debug, PartialEq)]
struct Report {
    stdout: String,
    status: i32,
}

/// The two reports of one `pair` run.
struct Pair {
    a: Report,
    b: Report,
}

/// Two programs load in one process with no shared file id (the driver
/// checks it), and each reports like a fresh run.
#[test]
fn two_programs_of_a_project_share_no_file() {
    let pair = check_pair("two-programs", Some("edits/a.ts"), false);
    assert_new_c_error(&pair);
}

#[test]
fn second_program_sees_an_edit_of_the_imports() {
    let pair = check_pair("changes-imports", Some("edits/a-imports.ts"), false);
    assert_new_c_error(&pair);
}

#[test]
fn no_op_edit_equals_first_program() {
    let pair = check_pair("no-op", None, false);
    assert_eq!(pair.b, pair.a, "the same text must give the same report");
}

#[test]
fn programs_after_an_unrelated_program() {
    let pair = check_pair("after-first", Some("edits/a.ts"), true);
    assert_new_c_error(&pair);
}

/// lsshells M3c: with `--owned-nodes` (a CLI process, where it is off by
/// default, `ast::set_editor_process`), each parse of B keeps its nodes in its
/// store until its publish makes them static. A and B still report like fresh
/// runs.
// PORT: no Go counterpart.
#[test]
fn owned_parses_report_like_fresh_runs() {
    let pair = check_pair_with_args("owned-nodes", Some("edits/a.ts"), false, &["--owned-nodes"]);
    assert_new_c_error(&pair);
}

/// With `--check-include-diagnostics` the driver checks the include processor
/// diagnostics of each program against the frontend collection
/// (`program::load_input_checked`).
// PORT: no Go counterpart.
#[test]
fn checked_loads_report_like_fresh_runs() {
    let pair = check_pair_with_args(
        "checked",
        Some("edits/a.ts"),
        false,
        &["--check-include-diagnostics"],
    );
    assert_new_c_error(&pair);
}

/// The projects of the live tests: the fixture dir and a line that its
/// `checker.txt` must hold.
/// The `emit` and `linked` lines are `import(...)` types, so the checkers
/// on the shared thread make module specifiers. The `linked` one needs the
/// symlink cache of its own program (see `link_shelf`).
// Only the Unix-only test `three_live_projects_report_like_fresh_runs` uses this.
#[cfg(unix)]
const LIVE_PROJECTS: [(&str, &str); 3] = [
    ("basic", "side: \"left\" | \"right\""),
    ("emit", "b: import(\"./shapes\").Box"),
    ("linked", "second: import(\"shelf\").Book"),
];

/// Three live projects, loaded in both orders, each checked like `goport`
/// (DEL-003 deleted the `emit` mode). Each report equals a fresh run of that project alone. The checkers of all
/// programs share one thread (`checker.txt`, see
/// `goport_live_programs`), and what they write does not depend on the load
/// order or the other programs.
#[cfg(unix)]
#[test]
fn three_live_projects_report_like_fresh_runs() {
    let root = scratch_dir("live");
    let fixtures = Path::new(FIXTURE).parent().expect("fixture root");
    for (dir, _) in LIVE_PROJECTS {
        copy_dir(&fixtures.join(dir), &root.join(dir));
    }
    link_shelf(&root.join("linked"));
    let projects: Vec<String> = LIVE_PROJECTS
        .iter()
        .map(|(dir, _)| format!("check:{dir}/tsconfig.json"))
        .collect();
    let mut args = vec!["live", "out-1"];
    args.extend(projects.iter().map(String::as_str));
    run_live_programs(&root, &args);
    let mut args = vec!["live", "out-2"];
    args.extend(projects.iter().rev().map(String::as_str));
    run_live_programs(&root, &args);

    let last = LIVE_PROJECTS.len() - 1;
    for (i, (dir, line)) in LIVE_PROJECTS.into_iter().enumerate() {
        let config = format!("{dir}/tsconfig.json");
        let fresh = goport(&root, Path::new(&config));
        let mut texts = Vec::new();
        for (out, index) in [("out-1", i), ("out-2", last - i)] {
            let program = root.join(out).join(index.to_string());
            assert_eq!(
                read_live_report(&program),
                fresh,
                "{out} {dir}: report against a fresh run ({})",
                root.display()
            );
            texts.push(read(&program.join("checker.txt")));
        }
        assert_eq!(
            texts[0],
            texts[1],
            "{dir}: checker text depends on the load order ({})",
            root.display()
        );
        assert!(
            texts[0].lines().any(|text| text == line),
            "{dir}: checker text has no line {line:?}:\n{}",
            texts[0]
        );
    }
    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
}

/// Two programs of one file with different options, live in one process and
/// loaded in both orders, take turns on one thread (`live_programs`). Each
/// report equals a fresh run, what each checker wrote at its turns (`checker.txt`)
/// equals a run of that program alone, ids in the text included, and the options
/// act: the strict program reports what the other does not.
#[cfg(unix)]
#[test]
fn programs_with_different_options_report_like_fresh_runs() {
    let root = scratch_dir("options");
    write(
        &root.join("a.ts"),
        "export function f(x) { return x; }\nexport const n: number = null;\n\
         export class C { p: string; }\nexport type O = { a?: string };\n\
         export const o: O = { a: undefined };\n\
         class D { static readonly #d: unique symbol; \
         static t() { const n: number = D.#d; } }\n",
    );
    for (config, options) in [
        (
            "strict.json",
            r#""strict": true, "exactOptionalPropertyTypes": true"#,
        ),
        ("loose.json", r#""strict": false, "noImplicitAny": false"#),
    ] {
        write(
            &root.join(config),
            &format!(
                r#"{{ "compilerOptions": {{ {options}, "lib": ["es5"], "types": [] }}, "files": ["a.ts"] }}"#
            ),
        );
    }
    let projects = ["check:strict.json", "check:loose.json"];
    run_live_programs(&root, &["live", "out-1", projects[0], projects[1]]);
    run_live_programs(&root, &["live", "out-2", projects[1], projects[0]]);
    run_live_programs(&root, &["live", "alone-strict", projects[0]]);
    run_live_programs(&root, &["live", "alone-loose", projects[1]]);

    let strict = goport(&root, Path::new("strict.json"));
    let loose = goport(&root, Path::new("loose.json"));
    for code in ["TS7006", "TS2564", "TS2375"] {
        assert!(
            strict.stdout.contains(code) && !loose.stdout.contains(code),
            "{code} comes with the strict program's options:\n{}{}",
            strict.stdout,
            loose.stdout
        );
    }
    // A private name prints its class's symbol id, which a program counts from
    // the start of its own ids, whatever ran before it.
    assert!(
        strict.stdout.contains("#1@#d") && loose.stdout.contains("#1@#d"),
        "a private name has the id of a first program:\n{}{}",
        strict.stdout,
        loose.stdout
    );
    let strict_text = read(&root.join("alone-strict/0/checker.txt"));
    let loose_text = read(&root.join("alone-loose/0/checker.txt"));
    assert_ne!(strict_text, loose_text, "the options reach the checkers");
    for (out, index_strict, index_loose) in [("out-1", 0, 1), ("out-2", 1, 0)] {
        let strict_dir = root.join(out).join(index_strict.to_string());
        let loose_dir = root.join(out).join(index_loose.to_string());
        assert_eq!(read_live_report(&strict_dir), strict);
        assert_eq!(read_live_report(&loose_dir), loose);
        assert_eq!(read(&strict_dir.join("checker.txt")), strict_text);
        assert_eq!(read(&loose_dir.join("checker.txt")), loose_text);
    }
    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
}

/// A type longer than Go's limit is cut inside a 2-byte char (the `cut`
/// fixture), in a live program next to another one. Go `typeToStringEx`
/// keeps the first 317 bytes and adds "...", so the type line in
/// `checker.txt` ends with the first byte of the char. Go
/// `diagnostics.Format` turns that byte into U+FFFD in the error message.
/// Pinned tsgo prints the same message.
#[test]
fn type_cut_inside_a_char_keeps_go_bytes() {
    let root = scratch_dir("cut");
    let fixtures = Path::new(FIXTURE).parent().expect("fixture root");
    for dir in ["basic", "cut"] {
        copy_dir(&fixtures.join(dir), &root.join(dir));
    }
    run_live_programs(
        &root,
        &[
            "live",
            "out",
            "check:basic/tsconfig.json",
            "check:cut/tsconfig.json",
        ],
    );
    let program = root.join("out").join("1");

    let source = read(&root.join("cut/src/word.ts"));
    let word = source
        .split('"')
        .find(|text| text.starts_with('x') && text.len() > 320)
        .expect("the fixture declares a long word");
    let literal = format!("\"{word}\"");
    let cut = &literal.as_bytes()[..317];
    assert!(
        std::str::from_utf8(cut).is_err(),
        "byte 317 of the fixture type must be inside a char"
    );

    let line = [b"word: ", cut, b"..."].concat();
    let checker = fs::read(program.join("checker.txt")).expect("read checker.txt");
    assert!(
        checker.split(|&b| b == b'\n').any(|text| text == line),
        "checker.txt has no line {:?} ({})",
        String::from_utf8_lossy(&line),
        root.display()
    );

    let report = read_live_report(&program);
    assert_eq!(
        report,
        goport(&root, Path::new("cut/tsconfig.json")),
        "report against a fresh run ({})",
        root.display()
    );
    let message = format!(
        "Type '{}...' is not assignable to type '\"x\"'.",
        String::from_utf8_lossy(cut)
    );
    assert!(
        report.stdout.contains(&message),
        "the report has no message {message:?}:\n{}",
        report.stdout
    );
    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
}

/// Links `node_modules/shelf` to `packages/shelf` in a copy of the `linked`
/// fixture, as a workspace package manager does. The program resolves
/// `shelf` through the link and keeps it in its symlink cache.
#[cfg(unix)]
fn link_shelf(project: &Path) {
    let modules = project.join("node_modules");
    fs::create_dir(&modules)
        .unwrap_or_else(|error| panic!("create {}: {error}", modules.display()));
    std::os::unix::fs::symlink("../packages/shelf", modules.join("shelf"))
        .unwrap_or_else(|error| panic!("link shelf in {}: {error}", project.display()));
}

/// A program is dropped, with its checker, while a check of another program
/// on a second thread waits. Both still report like fresh runs.
#[test]
fn release_while_another_program_checks_on_the_pool() {
    let root = scratch_dir("release");
    copy_dir(Path::new(FIXTURE), &root.join("p"));
    copy_dir(Path::new(EMIT_FIXTURE), &root.join("q"));
    run_live_programs(
        &root,
        &["release", "out", "p/tsconfig.json", "q/tsconfig.json"],
    );
    let out = root.join("out");
    for name in ["p", "q"] {
        let config = format!("{name}/tsconfig.json");
        assert_eq!(
            read_report(&out, name),
            goport(&root, Path::new(&config)),
            "{name} against goport ({})",
            root.display()
        );
    }
    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
}

// PORT: the watch tests (`watch_builds_report_like_fresh_runs`,
// `watch_frees_file_versions`, `watch_build_frees_file_versions`, through
// `goport_watch`) and the build test
// (`build_includes_files_that_an_earlier_project_left_out`, through
// `goport_build -b`) went with watch and build mode (DEL-004).

// PORT: the incremental `tsc -p` tests (`no_emit_large_project_reports_like_fresh_runs`,
// `no_emit_runs_between_builds_keep_go_emits` and
// `many_references_report_like_fresh_runs`) went with the incremental
// program (DEL-004).

/// Runs `goport_live_programs` with `cwd` as the current directory and
/// fails the test when it fails.
fn run_live_programs(cwd: &Path, args: &[&str]) {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    let run = run_driver(cwd, "live_programs", &args);
    assert!(
        run.success(),
        "live_programs {args:?} failed ({}) in {}:\n{}",
        run.status,
        cwd.display(),
        run.stderr
    );
}

/// Reads `report.txt` and `status` of one `live` program dir.
fn read_live_report(dir: &Path) -> Report {
    let status = read(&dir.join("status"));
    Report {
        stdout: read(&dir.join("report.txt")),
        status: status
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{} must hold an exit code", dir.display())),
    }
}

/// Runs `pair` on a new copy of the fixture and checks each report against a
/// fresh `goport`. `edit` is the fixture file whose text replaces `src/a.ts`.
/// `None` writes the original text again. With `with_first`, `pair` first
/// loads, reports and releases a second copy, so A and B are not the first
/// program of the process.
fn check_pair(test: &str, edit: Option<&str>, with_first: bool) -> Pair {
    check_pair_with_args(test, edit, with_first, &[])
}

/// `check_pair` with the driver flags `flags` for `multiprog` (not for the
/// fresh `goport` runs).
fn check_pair_with_args(test: &str, edit: Option<&str>, with_first: bool, flags: &[&str]) -> Pair {
    let root = scratch_dir(test);
    let project = root.join("project");
    copy_dir(Path::new(FIXTURE), &project);
    let changed = project.join(CHANGED);
    let original = read(&changed);
    let new_text = edit.map_or_else(|| original.clone(), |edit| read(&project.join(edit)));
    let new_text_file = root.join("new-text.ts");
    write(&new_text_file, &new_text);
    let out = root.join("out");
    fs::create_dir(&out).unwrap_or_else(|error| panic!("create {}: {error}", out.display()));

    let fresh_a = goport(&project, Path::new("tsconfig.json"));

    let mut args: Vec<String> = vec![
        "pair".into(),
        "tsconfig.json".into(),
        norm(&changed),
        norm(&new_text_file),
        norm(&out),
    ];
    let first_config = with_first.then(|| {
        let other = root.join("other");
        copy_dir(Path::new(FIXTURE), &other);
        other.join("tsconfig.json")
    });
    if let Some(config) = &first_config {
        args.push("--first".into());
        args.push(norm(config));
    }
    args.extend(flags.iter().map(ToString::to_string));
    let run = run_driver(&project, "multiprog", &args);
    assert!(
        run.success(),
        "multiprog pair failed ({}) in {}:\n{}",
        run.status,
        root.display(),
        run.stderr
    );
    assert_eq!(read(&changed), original, "pair must restore {CHANGED}");

    let a = read_report(&out, "a");
    assert_eq!(
        a,
        fresh_a,
        "a.txt against goport on the original ({})",
        root.display()
    );

    write(&changed, &new_text);
    let fresh_b = goport(&project, Path::new("tsconfig.json"));
    let b = read_report(&out, "b");
    assert_eq!(
        b,
        fresh_b,
        "b.txt against goport on the edited text ({})",
        root.display()
    );

    if let Some(config) = &first_config {
        assert_eq!(
            read(&out.join("first.txt")),
            goport(&project, config).stdout,
            "first.txt against goport on the other copy ({})",
            root.display()
        );
    }

    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
    Pair { a, b }
}

/// Both edits make `Point.y` a string, so the unchanged `c.ts` has an error
/// in B only. This makes sure the edit is visible in the reports.
fn assert_new_c_error(pair: &Pair) {
    assert!(
        !pair.a.stdout.contains("src/c.ts("),
        "c.ts must have no error before the edit:\n{}",
        pair.a.stdout
    );
    assert!(
        pair.b.stdout.contains("src/c.ts("),
        "c.ts must have an error after the edit:\n{}",
        pair.b.stdout
    );
}

/// Runs a fresh `goport -p <config>` (the `fresh` driver, a process of its
/// own) with `cwd` as the current directory.
fn goport(cwd: &Path, config: &Path) -> Report {
    let run = run_driver(cwd, "fresh", &[norm(config)]);
    assert_ne!(
        run.status,
        1,
        "the fresh run failed in {}:\n{}",
        cwd.display(),
        run.stderr
    );
    Report {
        stdout: String::from_utf8(run.stdout).expect("fresh stdout is UTF-8"),
        status: run.status,
    }
}

/// Reads `<name>.txt` and `<name>.status` from the `pair` out dir.
fn read_report(out: &Path, name: &str) -> Report {
    let status = read(&out.join(format!("{name}.status")));
    Report {
        stdout: read(&out.join(format!("{name}.txt"))),
        status: status
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{name}.status must hold an exit code, not {status:?}")),
    }
}

/// Makes a new empty directory for one test run.
fn scratch_dir(test: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after 1970")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "goport-multiprog-{test}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap_or_else(|error| panic!("create {}: {error}", dir.display()));
    // The programs see the real current directory, so the paths given to
    // `pair` must use the real path too.
    let real = fs::canonicalize(&dir).expect("canonical scratch dir");
    // On Windows the real path is verbatim (`\\?\C:\...`), which the programs
    // do not take as a cwd or in an argument.
    #[cfg(windows)]
    let real = PathBuf::from(unverbatim(&real.to_string_lossy()));
    real
}

/// `text` without the Windows verbatim prefix: `\\?\C:\x` is `C:\x`, and
/// `\\?\UNC\server\share\x` is `\\server\share\x` (the root stays).
#[cfg(windows)]
fn unverbatim(text: &str) -> String {
    if let Some(unc) = text.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{unc}")
    } else {
        text.strip_prefix("\\\\?\\").unwrap_or(text).to_owned()
    }
}

/// `path` as the programs name it: absolute with `/` separators
/// (`C:/Users/x/y` on Windows). The identity on Unix.
fn norm(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    #[cfg(windows)]
    let text = unverbatim(&text).replace('\\', "/");
    text
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap_or_else(|error| panic!("create {}: {error}", to.display()));
    for entry in fs::read_dir(from).expect("read fixture dir") {
        let entry = entry.expect("fixture dir entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("fixture file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target)
                .unwrap_or_else(|error| panic!("copy to {}: {error}", target.display()));
        }
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}
