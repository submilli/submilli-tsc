//! Multi-program checks: program versions in one process (the `pair` and
//! `cycles` modes of the `multiprog` driver) and several live programs (the
//! `live_programs` driver). The drivers were the bins `goport_multiprog`,
//! `goport_live_programs`, `goport_typesyms` and `goport` until DEL-004 kept
//! one binary; each now runs in a child process of this test binary
//! (`drivers`), and a report is `report::report` (the `goport -p` output).
//!
//! The `pair` tests copy `fixtures/multiprog/basic` to a new directory under
//! the system temp dir and run `multiprog pair` there. Program A is the
//! original project. Program B is the project after one edit of `src/a.ts`.
//! Each report must be byte-identical to a fresh `goport -p tsconfig.json`
//! (the `fresh` driver) on the same text, with the same exit code.
//!
//! The live tests hold several projects (`basic`, `emit`, `linked` and `cut`
//! under `fixtures/multiprog`) at once, as the language server did. Each
//! report must equal a fresh run of that project alone.
//!
//! The serial bind test runs `typesyms` and a fresh run with one bind thread
//! and with four, and compares their outputs.
//!
//! The watch, build and incremental tests went with watch mode, build mode
//! and the incremental program (DEL-004).
//!
//! `pair` writes these files to its out dir: `a.txt`, `a.status`, `b.txt`,
//! `b.status`, `b.reused` and, with `--first`, `first.txt`. A status file
//! holds the decimal exit code. `b.reused` holds `true` or `false`.
//!
//! Each test uses its own directory and processes, so the tests can run in
//! parallel. A passing test deletes its directory. A failing test keeps it
//! and names it in the message.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "multi_program/drivers.rs"]
mod drivers;
#[path = "multi_program/live_programs.rs"]
mod live_programs;
#[path = "multi_program/multiprog.rs"]
mod multiprog;
#[path = "multi_program/report.rs"]
mod report;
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

/// The two reports of one `pair` run, and whether B reused A's files.
struct Pair {
    a: Report,
    b: Report,
    reused: bool,
}

#[test]
fn edit_that_keeps_imports_shares_files() {
    let pair = check_pair("keeps-imports", Some("edits/a.ts"), false);
    assert!(
        pair.reused,
        "an edit with the same imports must reuse the other files"
    );
    assert_new_c_error(&pair);
}

#[test]
fn edit_that_changes_imports_rebuilds() {
    let pair = check_pair("changes-imports", Some("edits/a-imports.ts"), false);
    assert!(
        !pair.reused,
        "an edit that adds an import must rebuild the program"
    );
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
    assert!(
        pair.reused,
        "an edit with the same imports must reuse the other files"
    );
    assert_new_c_error(&pair);
}

/// lsshells M3b. `GOPORT_FREE_FILE_VERSIONS=1` turns freeing on in
/// `goport_multiprog` (a CLI process, where it is off by default), and
/// `GOPORT_OWNED_NODES=1` makes the parse of each freed version own its
/// nodes (M3c, off by default), so the checker reads them in scopes.
const FREE_FILE_VERSIONS: &[(&str, &str)] = &[
    ("GOPORT_FREE_FILE_VERSIONS", "1"),
    ("GOPORT_OWNED_NODES", "1"),
];

/// lsshells M3b: with freeing on, each new parse of B is a freeable file
/// version (its store and `GoFile` belong to the version, not to a leaked
/// tier 1 publish), and `goport_multiprog` checks that. A and B still report
/// like fresh runs, for an edit that keeps the imports (only the changed
/// file is new) and for one that adds an import (every file is new).
// PORT: no Go counterpart.
#[test]
fn freeable_file_versions_report_like_fresh_runs() {
    let pair = check_pair_with_env(
        "free-keeps-imports",
        Some("edits/a.ts"),
        false,
        FREE_FILE_VERSIONS,
    );
    assert!(
        pair.reused,
        "an edit with the same imports must reuse the other files"
    );
    assert_new_c_error(&pair);
    let pair = check_pair_with_env(
        "free-changes-imports",
        Some("edits/a-imports.ts"),
        false,
        FREE_FILE_VERSIONS,
    );
    assert!(
        !pair.reused,
        "an edit that adds an import must rebuild the program"
    );
    assert_new_c_error(&pair);
}

/// lsshells M3b: `goport_multiprog cycles` with freeing on frees every
/// freeable file version once no program has it: after the last release,
/// each version it made is dead. Each report equals the report of the last
/// version with the same text (`cycles` checks it). A CLI process with the
/// flag unset makes no file version and frees nothing.
// PORT: no Go counterpart.
#[test]
fn cycles_free_file_versions_only_when_the_flag_is_on() {
    const CYCLES: usize = 4;
    let (made, dead) = run_cycles("cycles-default", CYCLES, &[]);
    assert_eq!((made, dead), (0, 0), "a CLI process makes no file version");
    let (made, dead) = run_cycles("cycles-free", CYCLES, FREE_FILE_VERSIONS);
    assert!(
        made >= CYCLES,
        "each cycle parses the changed file again, so it makes a file version (made {made})"
    );
    assert_eq!(
        dead, made,
        "a file version outlives every program that had it (a missed holder)"
    );
}

/// editfast1: with `GOPORT_CHECK_VERSION_TABLES=1`, `goport_multiprog`
/// builds the tables of each version that replaces files of the old one in
/// place (`go_frontend::reused_tables`) again from its files alone, and
/// panics when they differ. A pair passes with it, and so do cycles, where
/// each version starts from tables made that way and the file versions are
/// freeable. The cycles still free every file version.
// PORT: no Go counterpart.
#[test]
fn reused_version_tables_equal_a_full_build() {
    const CHECK: (&str, &str) = ("GOPORT_CHECK_VERSION_TABLES", "1");
    const CYCLES: usize = 4;
    let pair = check_pair_with_env("tables-check", Some("edits/a.ts"), false, &[CHECK]);
    assert!(
        pair.reused,
        "an edit with the same imports must reuse the other files"
    );
    assert_new_c_error(&pair);
    let env = [FREE_FILE_VERSIONS[0], FREE_FILE_VERSIONS[1], CHECK];
    let (made, dead) = run_cycles("tables-check-cycles", CYCLES, &env);
    assert!(
        made >= CYCLES,
        "each cycle parses the changed file again, so it makes a file version (made {made})"
    );
    assert_eq!(
        dead, made,
        "a file version outlives every program that had it (a missed holder)"
    );
}

/// Runs `goport_multiprog cycles` `count` times on a new copy of the fixture
/// with `env` set, and gives the numbers of its last line,
/// `file_versions made=<n> dead=<m>`. `GOPORT_FREE_FILE_VERSIONS` is unset
/// unless `env` sets it, so the test environment does not change the
/// default.
fn run_cycles(test: &str, count: usize, env: &[(&str, &str)]) -> (usize, usize) {
    let root = scratch_dir(test);
    let project = root.join("project");
    copy_dir(Path::new(FIXTURE), &project);
    let changed = project.join(CHANGED);
    let original = read(&changed);
    let run = run_driver(
        &project,
        "multiprog",
        &[
            "cycles".to_string(),
            "tsconfig.json".to_string(),
            norm(&changed),
            count.to_string(),
        ],
        env,
        &["GOPORT_FREE_FILE_VERSIONS"],
    );
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        run.success(),
        "multiprog cycles failed ({}) in {}:\n{stdout}\n{}",
        run.status,
        root.display(),
        run.stderr
    );
    assert_eq!(read(&changed), original, "cycles must restore {CHANGED}");
    let counts = stdout
        .lines()
        .last()
        .and_then(|line| line.strip_prefix("file_versions made="))
        .and_then(|rest| rest.split_once(" dead="))
        .and_then(|(made, dead)| Some((made.parse().ok()?, dead.parse().ok()?)))
        .unwrap_or_else(|| panic!("no file_versions line in the cycles output:\n{stdout}"));
    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
    counts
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
/// programs share the loading thread (`checker.txt`, see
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

/// A program is released (its checker workers joined) while a job of another
/// program waits on that program's pool. Both still report like fresh runs.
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

/// A script that uses many `lib.es5.d.ts` and `lib.dom.d.ts` symbols and
/// merges with two lib interfaces. Go N (`tsgo-oracle-673a5f17d713`) gives
/// the two errors that the test checks.
const SERIAL_BIND_SCRIPT: &str = r#"interface Array<T> { lastItem(): T | undefined; }
interface Window { appName: string; }
const div: HTMLDivElement = document.createElement("div");
const tag: number = div.tagName;
const doubled = [1, 2, 3].map((n) => n * 2).filter((n) => n > 2);
const last = doubled.lastItem();
const joined = ["a", "b"].join("-").toUpperCase().split("-");
const parsed: { a: number } = JSON.parse('{"a": 1}');
const keys = Object.keys(parsed).concat(Object.getOwnPropertyNames(Math));
const when = new Date(Date.now()).toISOString();
const found = /x+/g.exec("xxy");
const failure = new RangeError("bad");
const rounded = Math.round(Math.PI * Number.MAX_VALUE);
const bound = Function.prototype.bind.call(parseInt, null, "10");
window.addEventListener("click", (e) => e.clientX + window.appName.length);
let wrong: string = rounded;
"#;

/// followups31 (R177 reviewer item 2): the remap path of apisym1c. A
/// serial bind (`GOPORT_BIND_THREADS=1`) binds each file into the binder
/// lineage. Its first file, `lib.es5.d.ts`, loads its lib bind snapshot into
/// the new lineage arena, so the snapshot joins as a file arena and its ids
/// move (`lib_snapshot::load`, `BoundFile::remap`). The types, symbols and
/// diagnostics must equal those of the parallel bind (the default on more
/// than one core), where each file binds into an arena of its own, and
/// those of a serial live bind (`GOPORT_LIB_SNAPSHOT=0`).
#[test]
fn a_serial_bind_with_a_lib_snapshot_in_the_new_lineage_equals_the_parallel_bind() {
    let dir = scratch_dir("serial-bind");
    write(
        &dir.join("tsconfig.json"),
        r#"{ "compilerOptions": { "lib": ["dom", "es5"], "types": [], "strict": true, "noEmit": true }, "files": ["a.ts"] }"#,
    );
    write(&dir.join("a.ts"), SERIAL_BIND_SCRIPT);
    // (bind threads, GOPORT_LIB_SNAPSHOT): the serial bind traces its
    // snapshot loads.
    let sides = [
        ("serial", "1", "trace"),
        ("parallel", "4", "1"),
        ("live", "1", "0"),
    ];
    let runs: Vec<(BTreeMap<String, String>, Report, String)> = sides
        .iter()
        .map(|&(side, threads, snapshot)| {
            let env = [
                ("GOPORT_BIND_THREADS", threads),
                ("GOPORT_LIB_SNAPSHOT", snapshot),
            ];
            let out = dir.join(side);
            let typesyms = run_driver(
                &dir,
                "typesyms",
                &[
                    "-p".to_string(),
                    "tsconfig.json".to_string(),
                    "-o".to_string(),
                    norm(&out),
                ],
                &env,
                &[],
            );
            let stderr = typesyms.stderr.clone();
            assert!(typesyms.success(), "{side} typesyms: {stderr}");
            let check = run_driver(
                &dir,
                "fresh",
                &["tsconfig.json".to_string(), "--listFiles".to_string()],
                &env,
                &[],
            );
            let check = Report {
                stdout: String::from_utf8(check.stdout).expect("fresh stdout is UTF-8"),
                status: check.status,
            };
            (read_tree(&out), check, stderr)
        })
        .collect();
    let (types, check, stderr) = &runs[0];
    assert!(
        stderr.contains("goport lib snapshot: lib.es5.d.ts loaded"),
        "the serial bind loads the snapshot of its first file: {stderr}"
    );
    // `--listFiles` lists the files after the errors.
    assert!(
        check
            .stdout
            .lines()
            .find(|line| !line.contains("): error TS"))
            .is_some_and(|line| line.ends_with("/lib.es5.d.ts")),
        "lib.es5.d.ts is the first file: {}",
        check.stdout
    );
    assert_eq!(
        error_lines(&check.stdout),
        [
            "a.ts(4,7): error TS2322: Type 'string' is not assignable to type 'number'.",
            "a.ts(16,5): error TS2322: Type 'number' is not assignable to type 'string'.",
        ]
    );
    assert_eq!(check.status, 2);
    for (side, (other_types, other_check, _)) in sides.iter().zip(&runs).skip(1) {
        assert_eq!(other_types, types, "{} types and symbols", side.0);
        assert_eq!(other_check, check, "{} tsgo", side.0);
    }
    let _ = fs::remove_dir_all(&dir);
}

// PORT: the incremental `tsc -p` tests (`no_emit_large_project_reports_like_fresh_runs`,
// `no_emit_runs_between_builds_keep_go_emits` and
// `many_references_report_like_fresh_runs`) went with the incremental
// program (DEL-004).

/// The diagnostic lines of a tsc report.
fn error_lines(report: &str) -> Vec<&str> {
    report
        .lines()
        .filter(|line| line.contains("): error TS"))
        .collect()
}

/// Runs `goport_live_programs` with `cwd` as the current directory and
/// fails the test when it fails.
fn run_live_programs(cwd: &Path, args: &[&str]) {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    let run = run_driver(cwd, "live_programs", &args, &[], &[]);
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

/// The files under `dir` by path relative to `dir`, with their text.
fn read_tree(dir: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).unwrap_or_else(|error| {
            panic!("read {}: {error}", current.display());
        }) {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let name = path
                    .strip_prefix(dir)
                    .expect("a path under the dir")
                    .to_string_lossy()
                    .into_owned();
                files.insert(name, read(&path));
            }
        }
    }
    files
}

/// Runs `pair` on a new copy of the fixture and checks each report against a
/// fresh `goport`. `edit` is the fixture file whose text replaces `src/a.ts`.
/// `None` writes the original text again. With `with_first`, `pair` first
/// loads, reports and releases a second copy, so A and B are not the first
/// program of the process.
fn check_pair(test: &str, edit: Option<&str>, with_first: bool) -> Pair {
    check_pair_with_env(test, edit, with_first, &[])
}

/// `check_pair` with `env` set for `goport_multiprog` (not for the fresh
/// `goport` runs).
fn check_pair_with_env(
    test: &str,
    edit: Option<&str>,
    with_first: bool,
    env: &[(&str, &str)],
) -> Pair {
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
    let run = run_driver(&project, "multiprog", &args, env, &[]);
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

    let reused = match read(&out.join("b.reused")).trim() {
        "true" => true,
        "false" => false,
        other => panic!("b.reused must be true or false, not {other:?}"),
    };
    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
    Pair { a, b, reused }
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
    let run = run_driver(cwd, "fresh", &[norm(config)], &[], &[]);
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
