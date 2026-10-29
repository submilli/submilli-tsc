//! A `tsc -p` check whose output needs no emitted file: the global
//! diagnostics of a `noCheck` program and of a program with a missing file.
//! It was a test of the early emit (`tests/early_emit.rs`, which went with
//! emit in DEL-003) and then of `tests/tsc_check_runs.rs`, whose `tsc -b`
//! statistics, `tsc -b` half and `--listFilesOnly` tests went with the
//! command line (DEL-004). It runs through `ProjectCheck::on_disk`.
//!
//! The test makes its own project in a new directory under the system temp
//! dir. A passing test deletes it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::support::project_check::ProjectCheck;

/// tscbemit2: Go reads the global diagnostics before the emit, also with
/// `noCheck` or program diagnostics (here TS6053, a missing file). With
/// `lib` es5 the d.ts emit of a generator asked for the missing global type
/// `IterableIterator`, which added TS2318 to the checker's global
/// diagnostics, and Go never reported it (it read them before). `tsc -p` and
/// `tsc -b` gave only the program diagnostics (Go N gives that).
#[test]
fn tsc_reports_only_the_program_diagnostics_of_a_no_check_or_missing_file_program() {
    let missing = concat!(
        "error TS6053: File '{root}/src/missing.ts' not found.\n",
        "  The file is in the program because:\n",
        "    Part of 'files' list in tsconfig.json\n"
    );
    for (options, files, expected) in [
        (r#", "noCheck": true"#, r#""include": ["src"]"#, None),
        (
            "",
            r#""files": ["src/a.ts", "src/missing.ts"]"#,
            Some(missing),
        ),
    ] {
        let root = scratch_dir();
        let config = format!(
            r#"{{"compilerOptions": {{"composite": true, "strict": true, "target": "es2022",
  "module": "esnext", "moduleResolution": "bundler", "outDir": "dist", "rootDir": "src",
  "skipLibCheck": true, "lib": ["es5"]{options}}}, {files}}}"#
        );
        fs::write(root.join("tsconfig.json"), config).expect("write the config");
        fs::create_dir(root.join("src")).expect("create src");
        fs::write(root.join("src/a.ts"), "export function* g() { yield 1; }\n")
            .expect("write a.ts");
        let expected =
            expected.map_or_else(String::new, |text| text.replace("{root}", &norm(&root)));
        let status = if expected.is_empty() { 0 } else { 2 };
        // The `tsc -b` half went with build mode (DEL-004).
        let result =
            ProjectCheck::on_disk(&root, &["-p", "tsconfig.json", "--pretty", "false"]).run();
        assert_eq!(
            (result.status, result.output),
            (status, expected.clone()),
            "-p with{options} and {files}: no TS2318"
        );
        fs::remove_dir_all(&root)
            .unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
    }
}

/// A new directory under the system temp dir, by its real path (the
/// program sees real paths). The name holds the process id, the time and a
/// count of this process: two tests that start at once can read the same
/// time (3 of 20 runs on 2 CPUs failed so).
fn scratch_dir() -> PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let count = MADE.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after 1970")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "goport-tsc-check-runs-{}-{nanos}-{count}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap_or_else(|error| panic!("create {}: {error}", dir.display()));
    let real = fs::canonicalize(&dir).expect("canonical scratch dir");
    // On Windows the real path is verbatim (`\\?\C:\...`), which the program
    // does not take as a cwd or in an argument.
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

/// `text` as the program names a path: with `/` separators and no verbatim
/// prefix (`C:/Users/x/y` on Windows). The identity on Unix.
fn norm_str(text: &str) -> String {
    #[cfg(windows)]
    let text = unverbatim(text).replace('\\', "/");
    #[cfg(not(windows))]
    let text = text.to_owned();
    text
}

/// `norm_str` of a path.
fn norm(path: &Path) -> String {
    norm_str(&path.to_string_lossy())
}
