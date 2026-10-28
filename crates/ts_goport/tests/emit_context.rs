//! ts#64649: one emit context per file emit. Go makes one emit context and
//! one emit resolver for the JS and the d.ts part of a file
//! (compiler/emitter.go:50-53), so the d.ts transforms and printer see what
//! the JS transforms wrote on parse-tree nodes:
//! - `EFNoTrailingSourceMap` on the names of parameters that a decorator
//!   transform changed (legacydecorators.go:145, esdecorator.go:1821): the
//!   d.ts map loses the segment after the name;
//! - `EFNoLeadingComments` on member names of a class with decorators
//!   (esdecorator.go:1439): the d.ts loses the doc comment before the name;
//! - the type node of a typed variable name (typeeraser.go:192): the d.ts
//!   repeats the comment after the type.
//!
//! The port runs the two parts in two emitters on the emit pool (split
//! files) and with the d.ts twins. There the d.ts part imports the JS
//! part's emit nodes of parse-tree nodes before its transforms
//! (`EmitContext::export_parse_emit_nodes`). An emit with no JS transforms
//! (`--emitDeclarationOnly`, a d.ts that is pending alone in an incremental
//! emit) has no such data, as in Go.
//!
//! Each project of `fixtures/emit_context` holds the outputs of Go N'
//! (fed0bf24149f): `expected/all` (as configured) and `expected/dts`
//! (`--emitDeclarationOnly`). The bump D emit2 lane writes them with its
//! round 2 tool `gen-expected.sh`.
//! - `legacy-param` and `deco-legacy` are the emit2 skeptic's probes
//!   `c-legacy-param` and `s-deco-legacy`.
//! - In `legacy`, `es`, `legacy-param` and `deco-legacy` the JS part of
//!   each file needs the checker (import elision), so with the twins on the
//!   checker runs both transforms and its twin prints them.
//! - In `legacy-vms` and `es-vms` (`verbatimModuleSyntax`) the JS part of
//!   each file runs on the emit pool and the d.ts part on the checker.
//!   `js-split` has both: `a.js` (allowJs, isolatedModules, `@type` tags on
//!   variables) splits, `b.ts` (import elision) does not.
//!
//! The tests need the emit pool on: do not set `GOPORT_EMIT_THREADS=0`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ts_goport::core::enter_program;
use ts_goport::emitter::program_emit::{
    DtsTwinMode, EmitOptions, WriteFile, WriteFileData, emit, js_twin_print_count,
    set_dts_twin_mode,
};
use ts_goport::options::{CompilerOptions, Tristate};
use ts_goport::program::{
    emit_pool_job_count, format_diagnostic, release_program, try_load_version,
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emit_context");

/// A fixture project and the emit paths that its files take with the emit
/// pool on.
struct Project {
    name: &'static str,
    /// A JS part runs on the emit pool, apart from its d.ts part.
    split: bool,
    /// A JS part runs on the checker, and its twin prints it.
    twin: bool,
}

const PROJECTS: [Project; 7] = [
    Project {
        name: "legacy-param",
        split: false,
        twin: true,
    },
    Project {
        name: "deco-legacy",
        split: false,
        twin: true,
    },
    Project {
        name: "legacy",
        split: false,
        twin: true,
    },
    Project {
        name: "legacy-vms",
        split: true,
        twin: false,
    },
    Project {
        name: "es",
        split: false,
        twin: true,
    },
    Project {
        name: "es-vms",
        split: true,
        twin: false,
    },
    Project {
        name: "js-split",
        split: true,
        twin: true,
    },
];

/// The Go N' outputs to compare with: `expected/all` or `expected/dts`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    All,
    Dts,
}

/// One in-process emit setup.
struct Mode {
    name: &'static str,
    twins: DtsTwinMode,
    edit: fn(&mut CompilerOptions),
    kind: Kind,
    /// The JS parts can run on the emit pool and the twins.
    pool: bool,
}

const MODES: [Mode; 6] = [
    Mode {
        name: "pool, twins on",
        twins: DtsTwinMode::On,
        edit: |_| {},
        kind: Kind::All,
        pool: true,
    },
    Mode {
        name: "pool, twins off",
        twins: DtsTwinMode::Off,
        edit: |_| {},
        kind: Kind::All,
        pool: true,
    },
    Mode {
        name: "pool, twin check",
        twins: DtsTwinMode::Check,
        edit: |_| {},
        kind: Kind::All,
        pool: true,
    },
    Mode {
        name: "--checkers 1",
        twins: DtsTwinMode::On,
        edit: |options| options.checkers = Some(1),
        kind: Kind::All,
        pool: true,
    },
    Mode {
        name: "--singleThreaded (one emitter per file)",
        twins: DtsTwinMode::On,
        edit: |options| options.single_threaded = Tristate::True,
        kind: Kind::All,
        pool: false,
    },
    Mode {
        name: "--emitDeclarationOnly",
        twins: DtsTwinMode::On,
        edit: |options| options.emit_declaration_only = Tristate::True,
        kind: Kind::Dts,
        pool: false,
    },
];

#[test]
fn emit_matches_go_in_every_mode() {
    for project in &PROJECTS {
        for mode in &MODES {
            let what = format!("{} with {}", project.name, mode.name);
            set_dts_twin_mode(Some(mode.twins));
            let js_prints = js_twin_print_count();
            let run = emit_project(project.name, mode.edit);
            let js_prints = js_twin_print_count() - js_prints;
            set_dts_twin_mode(None);

            assert_eq!(run.diagnostics, Vec::<String>::new(), "{what}: diagnostics");
            assert_files(&run.files, &expected(project.name, mode.kind), &what);
            if mode.pool && project.split {
                assert!(run.pool_jobs > 0, "{what}: the emit pool got no job");
            }
            if mode.pool && project.twin && mode.twins != DtsTwinMode::Off {
                assert!(js_prints > 0, "{what}: the twins printed no JS part");
            }
        }
    }
}

#[test]
fn tsgo_matches_go_with_any_emit_pool() {
    for project in &PROJECTS {
        for env in [
            ("GOPORT_EMIT_THREADS", "0"),
            ("GOPORT_EMIT_THREADS", "1"),
            ("GOPORT_EMIT_THREADS", "8"),
            ("GOPORT_EARLY_EMIT", "0"),
        ] {
            let what = format!("{} with {}={}", project.name, env.0, env.1);
            let root = copy_project(project.name);
            let output = tsgo(&root, &["-p", "tsconfig.json"], Some(env));
            assert_success(&output, &what);
            assert_files(
                &read_tree(&root.join("out")),
                &expected(project.name, Kind::All),
                &what,
            );
            remove(&root);
        }
    }
}

/// `tsc -b` emits JS and d.ts together, so the d.ts sees the JS data. When
/// a first `tsc -b` or `tsc -p --incremental` emits only the JS, the next
/// one emits the d.ts alone (only it is pending): no JS transforms run in
/// that emit, so its d.ts equals the `--emitDeclarationOnly` output, as in
/// Go.
#[test]
fn build_and_incremental_emit_match_go() {
    for name in ["legacy-param", "es-vms"] {
        let root = copy_project(name);
        let output = tsgo(&root, &["-b", "tsconfig.json", "--incremental"], None);
        assert_success(&output, &format!("{name}: tsc -b"));
        assert_files(
            &read_tree(&root.join("out")),
            &expected(name, Kind::All),
            &format!("{name}: tsc -b"),
        );
        remove(&root);

        for flag in ["-b", "-p"] {
            let what = format!("{name}: tsc {flag}, JS then the d.ts alone");
            let root = copy_project(name);
            let first = [
                flag,
                "tsconfig.json",
                "--incremental",
                "--declaration",
                "false",
                "--declarationMap",
                "false",
            ];
            assert_success(&tsgo(&root, &first, None), &what);
            assert_success(
                &tsgo(&root, &[flag, "tsconfig.json", "--incremental"], None),
                &what,
            );
            let all = expected(name, Kind::All);
            let dts = expected(name, Kind::Dts);
            let mixed: BTreeMap<String, String> = all
                .keys()
                .map(|file| {
                    let source = if file.ends_with(".d.ts") || file.ends_with(".d.ts.map") {
                        &dts
                    } else {
                        &all
                    };
                    (file.clone(), source[file].clone())
                })
                .collect();
            assert_files(&read_tree(&root.join("out")), &mixed, &what);
            remove(&root);
        }
    }
}

/// What one in-process emit wrote and returned.
struct Run {
    /// The written text by path relative to the project's `out` dir.
    files: BTreeMap<String, String>,
    diagnostics: Vec<String>,
    pool_jobs: usize,
}

/// Loads the project `name` with `edit` applied to its options, emits it
/// with a write callback that keeps the writes, and releases it.
fn emit_project(name: &str, edit: fn(&mut CompilerOptions)) -> Run {
    let config = format!("{FIXTURES}/{name}/tsconfig.json");
    let program = try_load_version(&config, edit)
        .unwrap_or_else(|error| panic!("cannot load {config}: {error}"));
    let writes: Arc<Mutex<BTreeMap<String, String>>> = Arc::default();
    let sink = Arc::clone(&writes);
    // The emit gives paths with "/" on every OS (Go normalizes them).
    let out = format!("{FIXTURES}/{name}/out/").replace('\\', "/");
    let write_file: WriteFile =
        Arc::new(move |file: &str, text: &str, _data: &mut WriteFileData| {
            let file = file
                .strip_prefix(&out)
                .unwrap_or_else(|| panic!("{file} is not under {out}"));
            sink.lock()
                .expect("writes lock")
                .insert(file.to_string(), text.to_string());
            Ok(())
        });
    let run = {
        let _scope = enter_program(Some(program));
        let result = emit(EmitOptions {
            write_file: Some(write_file),
            ..EmitOptions::default()
        });
        Run {
            files: std::mem::take(&mut *writes.lock().expect("writes lock")),
            diagnostics: result.diagnostics.iter().map(format_diagnostic).collect(),
            pool_jobs: emit_pool_job_count(),
        }
    };
    release_program(program);
    run
}

/// The Go N' outputs of the project `name`.
fn expected(name: &str, kind: Kind) -> BTreeMap<String, String> {
    let kind = match kind {
        Kind::All => "all",
        Kind::Dts => "dts",
    };
    read_tree(&Path::new(FIXTURES).join(name).join("expected").join(kind))
}

/// Asserts that `files` and `expected` have the same files with the same
/// text, and names each file that differs.
fn assert_files(files: &BTreeMap<String, String>, expected: &BTreeMap<String, String>, what: &str) {
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "{what}: written files"
    );
    for (file, text) in files {
        assert_eq!(text, &expected[file], "{what}: {file} differs from Go N'");
    }
}

/// The text of each file under `dir`, by relative path.
fn read_tree(dir: &Path) -> BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, files: &mut BTreeMap<String, String>) {
        let entries =
            fs::read_dir(dir).unwrap_or_else(|error| panic!("read {}: {error}", dir.display()));
        for entry in entries {
            let path = entry.expect("a dir entry").path();
            if path.is_dir() {
                walk(root, &path, files);
            } else {
                let name = path
                    .strip_prefix(root)
                    .expect("under the root")
                    .to_string_lossy()
                    .into_owned();
                let text = fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
                files.insert(name, text);
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(dir, dir, &mut files);
    files
}

/// A copy of the project `name` (its config and `src`) in a new scratch
/// dir, so `tsgo` can write there.
fn copy_project(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after 1970")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "goport-emit-context-{name}-{}-{nanos}",
        std::process::id()
    ));
    let from = Path::new(FIXTURES).join(name);
    fs::create_dir_all(root.join("src")).expect("create the scratch dir");
    fs::copy(from.join("tsconfig.json"), root.join("tsconfig.json")).expect("copy the config");
    for (file, text) in read_tree(&from.join("src")) {
        fs::write(root.join("src").join(file), text).expect("copy a source file");
    }
    root
}

fn remove(root: &Path) {
    fs::remove_dir_all(root).unwrap_or_else(|error| panic!("remove {}: {error}", root.display()));
}

/// Runs `tsgo` in `root` with `args`, and the environment variable `env`.
fn tsgo(root: &Path, args: &[&str], env: Option<(&str, &str)>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tsgo"));
    command
        .current_dir(root)
        .args(args)
        .args(["--pretty", "false"]);
    if let Some((name, value)) = env {
        command.env(name, value);
    }
    command.output().expect("run tsgo")
}

fn assert_success(output: &Output, what: &str) {
    assert_eq!(
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout)
        ),
        (Some(0), "".into()),
        "{what}: tsgo failed"
    );
}
