//! One checker per program (D-005, DEL-006): a project whose Go output
//! depends on which files share a checker gives Go's one-checker output
//! (`--checkers 1`) with any `--checkers` count. Go's split of the files
//! over more checkers (`fileAssociations`) went with the threads. The test
//! checks a project in a new scratch dir (`ProjectCheck::on_disk`); a
//! passing test deletes its dir.
//!
//! It ran `tsgo` until DEL-004 (`tests/tsgo_fast.rs`), and with fast mode
//! until DEL-005 deleted fast mode.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::support::project_check::{CheckResult, ProjectCheck};

/// Writes `files` to a new scratch dir and returns it.
fn scratch(name: &str, files: &[(String, String)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("checker_split_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        fs::write(dir.join(file), text).unwrap();
    }
    dir
}

/// Checks `-p tsconfig.json --pretty false` and `args` in `dir`.
fn check(dir: &Path, args: &[&str]) -> CheckResult {
    let mut all = vec!["-p", "tsconfig.json", "--pretty", "false"];
    all.extend_from_slice(args);
    ProjectCheck::on_disk(dir, &all).run()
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

/// On a project whose output depends on which files share a checker, the
/// check gives Go's `--checkers 1` output with no `--checkers`, with
/// `--singleThreaded`, and with `--checkers N` for N from 2 to 7: the
/// option no longer changes the checker count.
///
/// `skipLibCheck` keeps the lib files out of the check work.
#[test]
fn output_is_go_one_checker_output_for_every_checker_count() {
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
    let dir = scratch("split", &files);
    let check_with = |args: &[&str], label: &str| {
        let result = check(&dir, args);
        assert_eq!(result.output, split_go(1), "{label}");
        assert_eq!(result.status, 2, "{label}");
    };
    check_with(&[], "no --checkers");
    check_with(&["--singleThreaded"], "--singleThreaded");
    for checkers in 1..=7 {
        let count = checkers.to_string();
        check_with(&["--checkers", &count], &format!("--checkers {checkers}"));
    }
    fs::remove_dir_all(&dir).unwrap();
}
