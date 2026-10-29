//! `tsc -p` and `tsc -b` runs whose output needs no emitted file: the
//! `--extendedDiagnostics` check time of a `tsc -b` task whose check started
//! with its program, the global diagnostics of a `noCheck` program and of a
//! program with a missing file, and `tsc -p --listFilesOnly` on an
//! incremental project. They were tests of the early emit
//! (`tests/early_emit.rs`), which went with emit in DEL-003; these parts
//! test retained behavior.
//!
//! Each test makes its own project in a new directory under the system temp
//! dir. A passing test deletes it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// pr9192 (#88, #87): `tsc -b --extendedDiagnostics` on a chain of 300
/// modules (the repro of #88), with the lib check. The task's check starts
/// with its program and ends before the task finishes, so
/// `EmitFilesAndReportErrors` does not wait for it. Its check time must
/// still be the time to the end of the check, as in `tsc -p` (`StartedTimes`
/// in `build/build_task.rs`): at least a fifth of the total time. With
/// jemalloc (not Windows) `Memory allocs` and `Aggregate Memory allocs`
/// count its allocation requests: they were 0. The bound compares two times
/// of one run, so a load moves both sides. On a CI host, also with 4 times
/// as many busy threads as cores, the check was 52 to 81% of the total time
/// (before #91: 0 to 2%, up to 0.011s, so a fixed bound of 2 ms passed
/// there). (Its emit-time half went with emit, DEL-003.)
#[test]
fn build_statistics_time_the_started_check() {
    let config = |extra: &str| {
        format!(
            r#"{{"compilerOptions": {{"composite": true, "strict": true, "target": "es2022",
  "module": "esnext", "moduleResolution": "bundler", "outDir": "dist", "rootDir": "src"{extra}}},
  "include": ["src"]}}"#
        )
    };
    let solution = Solution::new();
    solution.write("tsconfig.json", &config(""));
    for i in 1..=300 {
        solution.write(&format!("src/m{i}.ts"), &chain_module(i));
    }
    let (status, build) = solution.build(&["--force", "--extendedDiagnostics"]);
    assert_eq!(status, Some(0), "{build}");
    let (check, total) = (seconds(&build, "Check time"), seconds(&build, "Total time"));
    assert!(
        check > 0.0 && check * 5.0 >= total,
        "check time {check}s, total time {total}s:\n{build}"
    );

    if cfg!(all(feature = "jemalloc", not(windows))) {
        let allocs = |name: &str| -> u64 {
            statistic(&build, name).map_or(0, |value| value.parse().expect("a count"))
        };
        assert!(allocs("Memory allocs") > 0, "{build}");
        assert!(allocs("Aggregate Memory allocs") > 0, "{build}");
    }
    solution.remove();
}

/// Module `i` of the chain of #88: it imports module `i - 1`.
fn chain_module(i: usize) -> String {
    if i == 1 {
        return "export interface T1 { a: number; b: string; c: number[] }\n\
                export function f1(x: T1): number { return x.c.reduce((p, q) => p + q, 0) + x.b.length; }\n"
            .to_owned();
    }
    let j = i - 1;
    format!(
        "import {{ f{j}, T{j} }} from \"./m{j}\";\n\
         export interface T{i} {{ a: number; b: string; c: T{j}[] }}\n\
         export function f{i}(x: T{i}): number {{ return x.c.map(y => y.a + f{j}(y)).reduce((p, q) => p + q, 0) + x.b.length; }}\n\
         export const v{i} = [1, 2, 3].map(n => ({{ a: n, b: String(n), c: [] as T{j}[] }})).filter(o => o.a > 1);\n\
         export type U{i} = {{ [K in keyof T{i}]: T{i}[K] extends number ? string : T{i}[K] }};\n"
    )
}

/// The value of the `--extendedDiagnostics` row `name` in `stdout`.
fn statistic<'a>(stdout: &'a str, name: &str) -> Option<&'a str> {
    stdout.lines().find_map(|line| {
        let value = line.strip_prefix(name)?.strip_prefix(':')?;
        Some(value.trim())
    })
}

/// The seconds of the time row `name` in `stdout`: 0 without the row (Go
/// prints no row for a zero time).
fn seconds(stdout: &str, name: &str) -> f64 {
    statistic(stdout, name).map_or(0.0, |value| {
        let value = value.strip_suffix('s').expect("a time ends in s");
        value.parse().expect("a time in seconds")
    })
}

/// tscbemit2: Go reads the global diagnostics before the emit, also with
/// `noCheck` or program diagnostics (here TS6053, a missing file). With
/// `lib` es5 the d.ts emit of a generator asked for the missing global type
/// `IterableIterator`, which added TS2318 to the checker's global
/// diagnostics, and Go never reported it (it read them before). `tsc -p` and
/// `tsc -b` give only the program diagnostics (Go N gives that).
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
        for args in [
            &["-p", "tsconfig.json"][..],
            &["-b", "tsconfig.json", "--force"],
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_tsgo"))
                .current_dir(&root)
                .args(args)
                .args(["--pretty", "false"])
                .output()
                .expect("run tsgo");
            assert_eq!(
                (
                    output.status.code(),
                    String::from_utf8_lossy(&output.stdout).into_owned()
                ),
                (Some(status), expected.clone()),
                "tsgo {args:?} with{options} and {files}: no TS2318"
            );
        }
        fs::remove_dir_all(&root)
            .unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
    }
}

/// k2gaps1 (M6): `tsc -p --listFilesOnly` on an incremental project lists
/// the program files, exits 0 and writes nothing (Go N gives that).
#[test]
fn tsc_p_list_files_only_writes_no_output() {
    let root = scratch_dir();
    fs::write(
        root.join("tsconfig.json"),
        r#"{"compilerOptions": {"incremental": true, "strict": true, "target": "es2022",
  "module": "esnext", "moduleResolution": "bundler", "outDir": "dist", "rootDir": "src",
  "declaration": true, "skipLibCheck": true, "lib": ["es5"]}, "include": ["src"]}"#,
    )
    .expect("write the config");
    fs::create_dir(root.join("src")).expect("create src");
    fs::write(root.join("src/a.ts"), "export const a = 1;\n").expect("write a.ts");
    let output = Command::new(env!("CARGO_BIN_EXE_tsgo"))
        .current_dir(&root)
        .args([
            "-p",
            "tsconfig.json",
            "--listFilesOnly",
            "--pretty",
            "false",
        ])
        .output()
        .expect("run tsgo");
    assert_eq!(
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned()
        ),
        (
            Some(0),
            format!(
                "bundled:///libs/lib.es5.d.ts\nbundled:///libs/lib.decorators.d.ts\n\
                 bundled:///libs/lib.decorators.legacy.d.ts\n{}/src/a.ts\n",
                norm(&root)
            )
        ),
        "tsc -p --listFilesOnly lists the files"
    );
    let mut files = BTreeMap::new();
    read_files(&root, &root, &mut files);
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        ["src/a.ts", "tsconfig.json"],
        "tsc -p --listFilesOnly writes nothing"
    );
    fs::remove_dir_all(&root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
}

/// A `tsc -b` solution in a scratch dir.
struct Solution {
    root: PathBuf,
}

impl Solution {
    fn new() -> Self {
        Solution {
            root: scratch_dir(),
        }
    }

    /// Writes `text` to `path` under the root, and makes its directories.
    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().expect("a file in a project"))
            .unwrap_or_else(|error| panic!("create the dir of {}: {error}", path.display()));
        fs::write(&path, text).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
    }

    /// Runs `tsgo -b` with `args` and `--pretty false`, and returns its exit
    /// code and stdout.
    fn build(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_tsgo"))
            .current_dir(&self.root)
            .arg("-b")
            .args(args)
            .args(["--pretty", "false"])
            .output()
            .expect("run tsgo -b");
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    /// Removes the scratch dir. A failed test keeps it.
    fn remove(self) {
        fs::remove_dir_all(&self.root)
            .unwrap_or_else(|error| panic!("remove {}: {error}", self.root.display()));
    }
}

/// Reads every file under `dir` into `files`, by path relative to `root`
/// with `/` separators (on Windows too).
fn read_files(root: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
    {
        let path = entry.expect("out dir entry").path();
        if path.is_dir() {
            read_files(root, &path, files);
        } else {
            let name = path
                .strip_prefix(root)
                .expect("a path under the out dir")
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let bytes =
                fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            files.insert(name, bytes);
        }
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
