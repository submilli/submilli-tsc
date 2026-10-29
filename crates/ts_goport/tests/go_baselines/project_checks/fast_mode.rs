//! Fast mode (`fast_mode.rs`, not in Go). Without `GOPORT_FAST=1` the
//! checker keeps Go's 4 checkers and Go's eager member tables; with it, both
//! change, and the output is the same on every run. Each test checks a
//! project in a new scratch dir (`ProjectCheck::on_disk`) with no fast-mode
//! variable set, except the ones that the test sets. A passing test deletes
//! its dir.
//!
//! These ran `tsgo` until DEL-004 (`tests/tsgo_fast.rs`). The `--fast` flag
//! went with the command line, so fast mode is `GOPORT_FAST=1` here; the
//! checker counts read from `--generateTrace` went with tracing, and the
//! `tsc -b` test (`build_keeps_four_checkers`) with build mode. DEL-005
//! deletes fast mode.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::support::project_check::{CheckResult, ProjectCheck};

/// The variables that turn fast mode or one of its parts on or off.
const FAST_VARS: &[&str] = &[
    "GOPORT_FAST",
    "GOPORT_FAST_ARENAS",
    "GOPORT_FAST_NEVER_ORDER",
    "GOPORT_FAST_SPLIT",
    "GOPORT_FAST_SPLIT_DEP",
    "GOPORT_FAST_STEAL",
    "GOPORT_LAZY_MEMBERS",
];

/// Writes `files` to a new scratch dir and returns it.
fn scratch(name: &str, files: &[(String, String)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fast_mode_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        fs::write(dir.join(file), text).unwrap();
    }
    dir
}

/// Checks `-p tsconfig.json --pretty false` and `args` in `dir`, with only
/// the fast-mode variables in `vars`.
fn check(dir: &Path, args: &[&str], vars: &[(&str, &str)]) -> CheckResult {
    let mut all = vec!["-p", "tsconfig.json", "--pretty", "false"];
    all.extend_from_slice(args);
    let mut check = ProjectCheck::on_disk(dir, &all);
    for var in FAST_VARS {
        check = check.env_remove(var);
    }
    for (name, value) in vars {
        check = check.env(name, value);
    }
    check.run()
}

/// The `Symbols` count of a check that gives no diagnostics.
fn symbols(result: &CheckResult) -> u64 {
    assert_eq!(result.status, 0, "{}", result.output);
    result.symbols
}

/// A class with 8 members, of which the program reads 1 from an instance.
/// Lazy members make only that one, so `Symbols` goes down.
const BOX_TS: &str = "export class Box<T> {
  a!: T; b!: T; c!: T; d!: T; e!: T; f!: T; g!: T; h!: T;
}
export const first: string = new Box<string>().a;
";

/// The fast parts that change `Symbols`, set off.
const PARTS_OFF: &[(&str, &str)] = &[
    ("GOPORT_LAZY_MEMBERS", "0"),
    ("GOPORT_FAST_NEVER_ORDER", "0"),
];

/// 200 one-line files and `BOX_TS`: 201 source files, so fast mode starts
/// up to 7 checkers (one per 32 files).
fn project_201() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = (0..200)
        .map(|i| {
            (
                format!("f{i}.ts"),
                format!("export const v{i}: number = {i};\n"),
            )
        })
        .collect();
    files.push(("box.ts".into(), BOX_TS.into()));
    files.push((
        "tsconfig.json".into(),
        r#"{ "compilerOptions": { "noEmit": true, "types": [], "lib": ["es2015"] }, "include": ["*.ts"] }"#.into(),
    ));
    files
}

/// The default path keeps the eager member tables: the same `Symbols`
/// count as with the fast parts set off. Fast mode with `--checkers 4`
/// makes fewer symbols (lazy members). Each checker makes its own symbols,
/// so only runs with the same count compare `Symbols`. (The checker counts
/// that the test read from `--generateTrace` went with tracing, DEL-004.)
#[test]
fn fast_mode_is_off_by_default() {
    let dir = scratch("off", &project_201());
    let run = |args: &[&str], vars: &[(&str, &str)]| symbols(&check(&dir, args, vars));
    let default = run(&[], &[]);
    assert_eq!(run(&[], PARTS_OFF), default);
    let lazy = run(&["--checkers", "4"], &[("GOPORT_FAST", "1")]);
    assert!(lazy < default, "{lazy} < {default}");
    fs::remove_dir_all(&dir).unwrap();
}

/// `Rec<300>` instantiates too deep. A checker reports TS5114 at the first
/// reference to it that it checks and keeps the result, so a later file on
/// the same checker gets no error. Which of `f1.ts` to `f6.ts` report it
/// depends on which files share a checker.
const REC_TS: &str = r#"export type Rec<N extends number, A extends unknown[] = []> = A["length"] extends N ? A : [0, ...Rec<N, [...A, 0]>];"#;

/// The files that report TS5114 in Go's output for the
/// `same_output_on_every_run` project with `--checkers N`, for N from 1 to
/// 7 (tsgo-oracle-fed0bf24149f; exit code 2 at each count). No `--checkers`
/// is 4. Go's output is different at each count.
const SPLIT_GO: [&[u8]; 7] = [
    &[1],
    &[1, 5],
    &[1, 4],
    &[1, 2, 3],
    &[1, 2, 3, 4],
    &[1, 2, 3, 4, 5],
    &[1, 2, 3, 4, 5, 6],
];

/// Go's output for that project with `--checkers checkers`.
fn split_go(checkers: usize) -> String {
    let mut out = String::new();
    for i in SPLIT_GO[checkers - 1] {
        writeln!(
            out,
            "f{i}.ts(2,18): error TS5114: Instantiations of type 'Rec' appear infinitely circular."
        )
        .unwrap();
    }
    out
}

/// On a project whose output depends on which files share a checker, fast
/// mode (`GOPORT_FAST=1`; the test used the `--fast` flag of the deleted
/// command line) gives Go's `--checkers 4` output in each of 5 runs: with 7
/// source files its count is 4 on every machine (at most one checker per
/// 32 files, at least 4). Fast mode with `--checkers N` gives Go's output
/// for N in each of 3 runs, for each other N from 2 to 7. The `--checkers 1`
/// run shows that the port's output also depends on the split.
///
/// `skipLibCheck` keeps the lib files out of the check work, so the
/// work-stealing pass (`GOPORT_FAST_STEAL=1`, not deterministic) would move
/// some of these files to another checker. A check gets no fast-mode
/// variable of the caller (`check`), so the result does not depend on it.
/// Only the last run sets it, without fast mode: the steal pass is part of
/// fast mode, so the default keeps Go's split.
#[test]
fn same_output_on_every_run() {
    let mut files = vec![("deep.ts".to_string(), format!("{REC_TS}\n"))];
    files.extend((1..=6).map(|i| {
        (
            format!("f{i}.ts"),
            format!("import type {{ Rec }} from \"./deep\";\nexport type T{i} = Rec<300>;\n"),
        )
    }));
    files.push((
        "tsconfig.json".into(),
        r#"{ "compilerOptions": { "noEmit": true, "strict": true, "skipLibCheck": true, "types": [], "lib": ["es2015"] }, "files": ["deep.ts", "f1.ts", "f2.ts", "f3.ts", "f4.ts", "f5.ts", "f6.ts"] }"#.into(),
    ));
    let dir = scratch("same", &files);
    let check_with = |args: &[&str], vars: &[(&str, &str)], checkers: usize, label: &str| {
        let result = check(&dir, args, vars);
        assert_eq!(result.output, split_go(checkers), "{label}");
        assert_eq!(result.status, 2, "{label}");
    };
    let fast = [("GOPORT_FAST", "1")];
    check_with(&["--checkers", "1"], &[], 1, "--checkers 1");
    for run in 0..5 {
        check_with(&[], &fast, 4, &format!("fast, run {run}"));
    }
    for checkers in [2, 3, 5, 6, 7] {
        let count = checkers.to_string();
        for run in 0..3 {
            let label = format!("fast --checkers {checkers}, run {run}");
            check_with(&["--checkers", &count], &fast, checkers, &label);
        }
    }
    let steal = [("GOPORT_FAST_STEAL", "1")];
    check_with(&[], &steal, 4, "GOPORT_FAST_STEAL=1 without fast mode");
    fs::remove_dir_all(&dir).unwrap();
}
