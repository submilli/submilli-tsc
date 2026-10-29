//! Go: internal/execute/tsctests/tscbuild_test.go:1914-4317, from
//! `TestBuildProgramUpdates` to
//! `TestBuildProjectReferenceRedirectWithMultipleSubProjects`.
//!
//! Each Go test function is one `#[test]` for its non-watch inputs. When it
//! has watch inputs, one more `_watch` test runs those
//! (`support::runner`). Inputs keep the Go order, so each baseline gets the same
//! inputs as in Go.

use crate::support::runner::{FileMap, TscInput, WatchFilter, run_tsc_inputs};
use crate::support::stringtestutil::dedent;
use crate::support::vfstest::MapFile;

/// Go `FileMap{"path": value, ...}`. Each value goes through `MapFile::from`.
// PORT: a local copy of `support::runner::file_map!`, so this file does not
// depend on how that macro is exported.
macro_rules! file_map {
    ($($path:expr => $value:expr),* $(,)?) => {{
        let mut files = FileMap::new();
        $(files.insert(String::from($path), MapFile::from($value));)*
        files
    }};
}

/// Go `[]string{...}` for command line arguments.
// PORT: a local copy of `support::runner::args!`, for the same reason.
macro_rules! args {
    ($($arg:expr),* $(,)?) => {
        vec![$(String::from($arg)),*]
    };
}

// PORT: tscbuild_test.go TestBuildProgramUpdates, TestBuildProjectsBuilding,
// TestBuildProjectReferenceWithRootDirInParent, TestBuildReexport,
// TestBuildResolveJsonModule and TestBuildRoots went with emit (DEL-003).

// Go: tscbuild_test.go:3149 TestBuildSample
fn sample_inputs() -> Vec<TscInput> {
    // Go: tscbuild_test.go:3152 getLogicConfig
    fn get_logic_config() -> String {
        dedent(
            r#"
			{
				"compilerOptions": {
					"composite": true,
					"declaration": true,
					"sourceMap": true,
					"skipDefaultLibCheck": true,
				},
				"references": [
					{ "path": "../core" },
				],
			}"#,
        )
    }

    // Go: tscbuild_test.go:3167 getBuildSampleFileMap
    fn get_build_sample_file_map(modify: Option<fn(&mut FileMap)>) -> FileMap {
        let mut files = file_map! {
            "/user/username/projects/sample1/core/tsconfig.json" => dedent(r#"
			{
				"compilerOptions": {
					"composite": true,
					"declaration": true,
					"declarationMap": true,
					"skipDefaultLibCheck": true,
				},
			}"#),
            "/user/username/projects/sample1/core/index.ts" => dedent(r#"
				export const someString: string = "HELLO WORLD";
				export function leftPad(s: string, n: number) { return s + n; }
				export function multiply(a: number, b: number) { return a * b; }
			"#),
            "/user/username/projects/sample1/core/some_decl.d.ts" => "declare const dts: any;",
            "/user/username/projects/sample1/core/anotherModule.ts" => r#"export const World = "hello";"#,
            "/user/username/projects/sample1/logic/tsconfig.json" => get_logic_config(),
            "/user/username/projects/sample1/logic/index.ts" => dedent(r"
				import * as c from '../core/index';
				export function getSecondsInDay() {
					return c.multiply(10, 15);
				}
				import * as mod from '../core/anotherModule';
				export const m = mod;
			"),
            "/user/username/projects/sample1/tests/tsconfig.json" => dedent(r#"
			{
				"references": [
					{ "path": "../core" },
					{ "path": "../logic" },
				],
				"files": ["index.ts"],
				"compilerOptions": {
					"composite": true,
					"declaration": true,
					"skipDefaultLibCheck": true,
				},
			}"#),
            "/user/username/projects/sample1/tests/index.ts" => dedent(r#"
				import * as c from '../core/index';
				import * as logic from '../logic/index';

				c.leftPad("", 10);
				logic.getSecondsInDay();

				import * as mod from '../core/anotherModule';
				export const m = mod;
			"#),
        };
        if let Some(modify) = modify {
            modify(&mut files);
        }
        files
    }
    // PORT: every other Go row of TestBuildSample, with getStopBuildOnErrorTests,
    // getBuildSampleCoreChangeEdits, the getBuildSampleWatch*Edits helpers,
    // makeCircularReferences and getIncrementalErrorTest, went with emit (DEL-003).
    vec![
        TscInput {
            sub_scenario: "does not write any files in a dry build".into(),
            files: get_build_sample_file_map(None),
            cwd: "/user/username/projects/sample1".into(),
            command_line_args: args!["--b", "tests", "--dry"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "cleaning project in not build order doesnt throw error".into(),
            files: get_build_sample_file_map(None),
            cwd: "/user/username/projects/sample1".into(),
            command_line_args: args!["--b", "logic2", "--clean"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "building project in not build order doesnt throw error".into(),
            files: get_build_sample_file_map(None),
            cwd: "/user/username/projects/sample1".into(),
            command_line_args: args!["--b", "logic2/tsconfig.json", "--verbose"],
            ..Default::default()
        },
    ]
}

#[test]
fn build_sample() {
    run_tsc_inputs("sample", sample_inputs(), WatchFilter::NonWatch);
}

// PORT: the watch inputs of TestBuildSample and tscbuild_test.go:3973
// TestBuildTransitiveReferences went with emit (DEL-003).

// Go: tscbuild_test.go:4061 TestBuildSolutionProject
#[test]
fn build_solution_project() {
    // PORT: the Go rows "verify that subsequent builds after initial build
    // doesnt build anything", "when solution is referenced indirectly" and "does
    // not have empty files diagnostic when files is empty and references are
    // provided" went with emit (DEL-003).
    let test_cases = vec![TscInput {
        sub_scenario:
            "has empty files diagnostic when files is empty and no references are provided".into(),
        files: file_map! {
            "/home/src/workspaces/solution/no-references/tsconfig.json" => dedent(r#"
                    {
                        "references": [],
                        "files": [],
                        "compilerOptions": {
                            "composite": true,
                            "declaration": true,
                            "forceConsistentCasingInFileNames": true,
                            "skipDefaultLibCheck": true,
                        },
                    }"#),
        },
        cwd: "/home/src/workspaces/solution".into(),
        command_line_args: args!["--b", "no-references"],
        ..Default::default()
    }];

    run_tsc_inputs("solution", test_cases, WatchFilter::NonWatch);
}

// PORT: tscbuild_test.go:4225 TestBuildProjectReferenceRedirectWithMultipleSubProjects
// went with emit (DEL-003).
