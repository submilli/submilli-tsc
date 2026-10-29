//! Port of the typescript-go `internal/execute/tsctests/tsc_test.go` lines 2380-4614:
//! `TestTscModuleResolution`, `TestTscNoCheck`, `TestTscNoEmit`, `TestTscNoEmitOnError`,
//! `TestTscProjectReferences`, `TestTypeAcquisition` and `TestGenerateTrace`.
//!
//! Each Go test function builds the same inputs in the same order and runs them through
//! `run_tsc_inputs`. Inputs with a watch flag run in a separate `_watch` test. Go backtick
//! literals are Rust raw strings with the same bytes (tabs kept).

use crate::support::runner::{
    FileMap, TscEdit, TscInput, WatchFilter, edit, no_change_only_edit, run_tsc_inputs,
};
use crate::support::stringtestutil::dedent;
use crate::support::vfstest::MapFile;

/// Go `FileMap{path: value, ...}`. Each value goes through `MapFile::from`.
// PORT: a local macro with the same job as `support::runner::file_map!`,
// so this file does not depend on how that macro is exported.
macro_rules! files {
    ($($path:expr => $value:expr),* $(,)?) => {{
        let mut map = FileMap::new();
        $(map.insert(String::from($path), MapFile::from($value));)*
        map
    }};
}

/// Go `[]string{...}`.
fn argv(args: &[&str]) -> Vec<String> {
    args.iter().map(std::string::ToString::to_string).collect()
}

// PORT: tsc_test.go:2380 TestTscModuleResolution went with emit (DEL-003).

// PORT: tsc_test.go:3150 TestTscNoCheck went with emit (DEL-003).

// Go: tsc_test.go:3233 TestTscNoEmit
fn tsc_no_emit_inputs() -> Vec<TscInput> {
    // PORT: getTscNoEmitAndErrorsTestCases, getTscNoEmitChangesTestCases,
    // getTscNoEmitDtsChangesTestCases, getTscNoEmitDtsChangesMultiFileErrorsTestCases,
    // getTscNoEmitAndErrorsWatchTestCases and the " with incremental" loop
    // row went with emit (DEL-003).
    fn get_tsc_no_emit_loop_test_case(suffix: &str, command_line_args: Vec<String>) -> TscInput {
        TscInput {
            sub_scenario: "does not go in loop when watching when no files are emitted".to_string()
                + suffix,
            files: files! {
                "/user/username/projects/myproject/a.js" => "",
                "/user/username/projects/myproject/b.ts" => "",
                "/user/username/projects/myproject/tsconfig.json" => dedent(r#"
					{
                        "compilerOptions": {
                            "allowJs": true,
                            "noEmit": true,
                        },
                    }"#),
            },
            cwd: "/user/username/projects/myproject".to_string(),
            command_line_args,
            edits: vec![
                TscEdit {
                    caption: "No change".to_string(),
                    edit: edit(|sys| {
                        sys.write_file_no_error(
                            r"/user/username/projects/myproject/a.js",
                            &sys.read_file_no_error(r"/user/username/projects/myproject/a.js"),
                        );
                    }),
                    ..Default::default()
                },
                TscEdit {
                    caption: "change".to_string(),
                    edit: edit(|sys| {
                        sys.write_file_no_error(
                            r"/user/username/projects/myproject/a.js",
                            "const x = 10;",
                        );
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }
    vec![
        TscInput {
            sub_scenario: "when project has strict true".to_string(),
            files: files! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
						{
							"compilerOptions": {
								"incremental": true,
								"strict": true
							}
						}"#),
                "/home/src/workspaces/project/class1.ts" => r"export class class1 {}",
            },
            command_line_args: argv(&["--noEmit"]),
            edits: no_change_only_edit(),
            ..Default::default()
        },
        get_tsc_no_emit_loop_test_case("", argv(&["-b", "-w", "-verbose"])),
    ]
}

#[test]
fn tsc_no_emit() {
    run_tsc_inputs("noEmit", tsc_no_emit_inputs(), WatchFilter::NonWatch);
}

#[test]
fn tsc_no_emit_watch() {
    run_tsc_inputs("noEmit", tsc_no_emit_inputs(), WatchFilter::WatchOnly);
}

// Go: tsc_test.go:3703 TestTscNoEmitOnError
// PORT: only the input that emits no file stays; the scenarios of
// `getTscNoEmitOnErrorTestCases`, `getTscWatchNoEmitOnErrorTestCases` and
// "when declarationMap changes" compare emitted files and went with emit
// (DEL-003).
fn tsc_no_emit_on_error_inputs() -> Vec<TscInput> {
    vec![TscInput {
        sub_scenario: "file deleted before fixing error with noEmitOnError".to_string(),
        files: files! {
            "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
						{
							"compilerOptions": {
								"outDir": "outDir",
								"noEmitOnError": true,
							},
						}"#),
            "/home/src/workspaces/project/file1.ts" => r#"export const x: 30 = "hello";"#,
            "/home/src/workspaces/project/file2.ts" => r"export class D { }",
        },
        command_line_args: argv(&["-i"]),
        edits: vec![TscEdit {
            caption: "delete file without error".to_string(),
            edit: edit(|sys| sys.remove_no_error("/home/src/workspaces/project/file2.ts")),
            ..Default::default()
        }],
        ..Default::default()
    }]
}

#[test]
fn tsc_no_emit_on_error() {
    run_tsc_inputs(
        "noEmitOnError",
        tsc_no_emit_on_error_inputs(),
        WatchFilter::NonWatch,
    );
}

// Go: tsc_test.go:3947 TestTscProjectReferences
fn tsc_project_references_inputs() -> Vec<TscInput> {
    // PORT: every other Go row of TestTscProjectReferences went with emit
    // (DEL-003).
    vec![
        TscInput {
            sub_scenario: "when project references have invalid fields".to_string(),
            files: files! {
                "/home/src/workspaces/solution/project/index.ts" => r"export const x = 10;",
                "/home/src/workspaces/solution/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"noEmit": true
					},
					"files": ["index.ts"],
					"references": [
						{ "path": true },
						{ "circular": true },
						{ "path": "../utils", "circular": "yes" },
						{ "path": "" },
						{ "path": "../valid", "circular": true }
					]
				}"#),
                "/home/src/workspaces/solution/utils/index.ts" => "export const y = 10;",
                "/home/src/workspaces/solution/utils/index.d.ts" => "export declare const y = 10;",
                "/home/src/workspaces/solution/utils/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"composite": true
					}
				}"#),
                "/home/src/workspaces/solution/valid/index.ts" => "export const z = 10;",
                "/home/src/workspaces/solution/valid/index.d.ts" => "export declare const z = 10;",
                "/home/src/workspaces/solution/valid/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"composite": true
					}
				}"#),
            },
            cwd: "/home/src/workspaces/solution".to_string(),
            command_line_args: argv(&["--p", "project"]),
            ..Default::default()
        },
        TscInput {
            sub_scenario:
                "does not error when the referenced project doesnt have composite if its a container project"
                    .to_string(),
            files: files! {
                "/home/src/workspaces/project/primary/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"composite": false,
						"outDir": "bin",
					}
				}"#),
                "/home/src/workspaces/project/primary/a.ts" => "export { };",
                "/home/src/workspaces/project/reference/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"composite": true,
						"outDir": "bin",
					},
					"files": [ ],
					"references": [{
						"path": "../primary"
					}]
				}"#),
                "/home/src/workspaces/project/reference/b.ts" => r#"import * as mod_1 from "../primary/a";"#,
            },
            command_line_args: argv(&["--p", "reference/tsconfig.json"]),
            ..Default::default()
        },
    ]
}

#[test]
fn tsc_project_references() {
    run_tsc_inputs(
        "projectReferences",
        tsc_project_references_inputs(),
        WatchFilter::NonWatch,
    );
}

// Go: tsc_test.go:4538 TestTypeAcquisition
#[test]
fn type_acquisition() {
    run_tsc_inputs(
        "typeAcquisition",
        vec![TscInput {
            sub_scenario: "parse tsconfig with typeAcquisition".to_string(),
            files: files! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
			{
				"compilerOptions": {
					"composite": true,
					"noEmit": true,
				},
				"typeAcquisition": {
					"enable": true,
					"include": ["0.d.ts", "1.d.ts"],
					"exclude": ["0.js", "1.js"],
					"disableFilenameBasedTypeAcquisition": true,
				},
			}"#),
            },
            command_line_args: argv(&[]),
            ..Default::default()
        }],
        WatchFilter::NonWatch,
    );
}

// Go: tsc_test.go:4561 TestGenerateTrace
fn generate_trace_inputs() -> Vec<TscInput> {
    vec![
        TscInput {
            sub_scenario: "generateTrace generates types file".to_string(),
            files: files! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
                "/home/src/workspaces/project/a.ts" => dedent(r#"
				interface Person {
					name: string;
					age: number;
				}
				const p: Person = { name: "Alice", age: 30 };
				"#),
            },
            command_line_args: argv(&[
                "--generateTrace",
                "/home/src/workspaces/project/trace",
                "--singleThreaded",
            ]),
            ..Default::default()
        },
        TscInput {
            sub_scenario: "generateTrace with multiple files and complex types".to_string(),
            files: files! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
                "/home/src/workspaces/project/types.ts" => dedent(r"
				export interface Container<T> {
					value: T;
					map<U>(fn: (x: T) => U): Container<U>;
				}
				export type Nullable<T> = T | null | undefined;
				"),
                "/home/src/workspaces/project/main.ts" => dedent(r#"
				import { Container, Nullable } from "./types";
				const c: Container<number> = { value: 42, map: (fn) => ({ value: fn(42), map: c.map }) };
				const n: Nullable<string> = "hello";
				"#),
            },
            command_line_args: argv(&[
                "--generateTrace",
                "/home/src/workspaces/project/trace",
                "--singleThreaded",
            ]),
            ..Default::default()
        },
    ]
}

#[test]
fn generate_trace() {
    run_tsc_inputs(
        "generateTrace",
        generate_trace_inputs(),
        WatchFilter::NonWatch,
    );
}

/// Port-only tests of two `tsc -b --verbose` statuses that ts#64159 changed
/// in build/buildtask.go (the bump D build skeptic's probes). The empty
/// `latestChangedDtsFile` one went with emit (DEL-003).
///
/// PORT: no Go counterpart. The expected text is what the Go N'
/// (fed0bf24149f) oracle prints for the same steps. They run the real
/// `tsgo` on a temp dir, because the first status needs the bundled default
/// library directory.
#[cfg(unix)]
mod build_status_64159 {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use ts_goport::core::version;

    /// A new empty dir under the system temp dir; removed on drop.
    struct TmpDir(PathBuf);

    impl TmpDir {
        fn new(name: &str) -> TmpDir {
            let dir = std::env::temp_dir().join(format!("goport-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)
                .unwrap_or_else(|e| panic!("mkdir {}: {e}", dir.display()));
            TmpDir(dir)
        }

        fn write(&self, name: &str, text: &str) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().expect("a parent dir"))
                .unwrap_or_else(|e| panic!("mkdir for {name}: {e}"));
            std::fs::write(path, text).unwrap_or_else(|e| panic!("write {name}: {e}"));
        }

        /// Runs `tsgo` with `args`: the exit code and stdout without the
        /// `-b` time stamps and empty lines.
        fn tsgo(&self, args: &[&str]) -> (Option<i32>, String) {
            let output = Command::new(env!("CARGO_BIN_EXE_tsgo"))
                .args(args)
                .current_dir(&self.0)
                .stdin(Stdio::null())
                .output()
                .expect("run tsgo");
            let stdout = String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter(|line| !line.is_empty())
                .map(|line| match line.split_once(" - ") {
                    Some((time, rest)) if time.ends_with("AM") || time.ends_with("PM") => rest,
                    _ => line,
                })
                .collect::<Vec<_>>()
                .join("\n");
            (output.status.code(), stdout)
        }
    }

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // buildtask.go:733-739 TsVersionOutputOfDate: since ts#64159 the build
    // info version is printed as it is, not as a file name relative to the
    // current directory.
    #[test]
    fn ts_version_output_of_date_prints_the_version_as_is() {
        let dir = TmpDir::new("ts-version-as-is");
        dir.write("tsconfig.json", r#"{"compilerOptions":{"composite":true}}"#);
        dir.write("a.ts", "export const a = 1;\n");
        assert_eq!(dir.tsgo(&["-b"]).0, Some(0));
        let build_info = dir.0.join("tsconfig.tsbuildinfo");
        let text = std::fs::read_to_string(&build_info).expect("build info");
        let start = text.find(r#""version":""#).expect("a version") + r#""version":""#.len();
        let end = start + text[start..].find('"').expect("the version end");
        std::fs::write(
            &build_info,
            format!("{}/weird/ver{}", &text[..start], &text[end..]),
        )
        .expect("write build info");
        let current = version();
        assert_eq!(
            dir.tsgo(&["-b", "--verbose"]),
            (
                Some(0),
                format!(
                    "Projects in this build: \n    * tsconfig.json\nProject 'tsconfig.json' is out of date because output for it was generated with version '/weird/ver' that differs with current version '{current}'\nBuilding project 'tsconfig.json'..."
                )
            )
        );
    }
}
