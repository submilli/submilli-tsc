//! Rust port of `internal/execute/tsctests/tscbuild_test.go` lines 1-1913:
//! `TestBuildCommandLine` through `TestBuildOutputPaths`.
//!
//! Each Go test function is one `#[test]` that runs its non-watch inputs.
//! When a Go test function also has watch inputs (`-w`), a second `_watch`
//! test runs them. Inputs are built in the Go order.

use crate::support::runner::{FileMap, TscInput, WatchFilter, run_tsc_inputs};
use crate::support::stringtestutil::dedent;
use crate::support::vfstest::MapFile;

/// Go `FileMap{"path": value, ...}`. Each value goes through `MapFile::from`.
// PORT: a local macro with the same job as `support::runner::file_map!`,
// so this file does not depend on how that macro is exported.
macro_rules! files {
    ($($path:expr => $value:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut files = FileMap::new();
        $(files.insert(String::from($path), MapFile::from($value));)*
        files
    }};
}

/// Go `[]string{...}` for command line arguments.
fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(std::string::ToString::to_string).collect()
}

// ---------------------------------------------------------------------------
// TestBuildCommandLine
// ---------------------------------------------------------------------------

// Go: tscbuild_test.go:19 TestBuildCommandLine
#[test]
fn build_command_line() {
    // PORT: the Go rows "different options", "different options with
    // incremental" and the getBuildCommandLineEmitDeclarationOnlyTestCases
    // rows went with emit (DEL-003).
    let test_cases = vec![
        TscInput {
            sub_scenario: "included tsconfig json can be imported as json input".into(),
            files: files! {
                "/home/src/workspaces/project/index.ts" => r#"import tsconfig from "./tsconfig.json" with { type: "json" };
declare global {
    interface ImportAttributes {
        type: "json";
    }
}
console.log(tsconfig);"#,
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
					{
						"compilerOptions": {
							"module": "preserve",
							"moduleResolution": "bundler",
							"noEmit": true,
							"resolveJsonModule": true,
							"strict": true,
							"target": "esnext"
						},
						"include": ["index.ts", "tsconfig.json"]
					}"#),
            },
            command_line_args: args(&["--build"]),
            ..Default::default()
        },
        TscInput {
            sub_scenario: "help".into(),
            files: FileMap::new(),
            command_line_args: args(&["--build", "--help"]),
            ..Default::default()
        },
        TscInput {
            sub_scenario: "locale".into(),
            files: FileMap::new(),
            command_line_args: args(&["--build", "--help", "--locale", "en"]),
            ..Default::default()
        },
        TscInput {
            sub_scenario: "bad locale".into(),
            files: FileMap::new(),
            command_line_args: args(&["--build", "--help", "--locale", "whoops"]),
            ..Default::default()
        },
    ];

    run_tsc_inputs("commandLine", test_cases, WatchFilter::NonWatch);
}

// ---------------------------------------------------------------------------
// TestBuildClean
// ---------------------------------------------------------------------------

// Go: tscbuild_test.go:300 TestBuildClean
#[test]
fn build_clean() {
    // PORT: the Go row "tsx with dts emit" went with emit (DEL-003).
    let test_cases = vec![TscInput {
        sub_scenario: "file name and output name clashing".into(),
        files: files! {
            "/home/src/workspaces/solution/index.js" => "",
            "/home/src/workspaces/solution/bar.ts" => "",
            "/home/src/workspaces/solution/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": { "allowJs": true }
				}"#),
        },
        cwd: "/home/src/workspaces/solution".into(),
        command_line_args: args(&["--b", "--clean"]),
        ..Default::default()
    }];

    run_tsc_inputs("clean", test_cases, WatchFilter::NonWatch);
}

// ---------------------------------------------------------------------------
// TestBuildConfigFileErrors
// ---------------------------------------------------------------------------

// Go: tscbuild_test.go:343 TestBuildConfigFileErrors
fn build_config_file_errors_inputs() -> Vec<TscInput> {
    // PORT: the Go rows "reports syntax errors in config file" (with and
    // without -w) went with emit (DEL-003).
    vec![
        TscInput {
            sub_scenario: "when tsconfig extends the missing file".into(),
            files: files! {
                "/home/src/workspaces/project/tsconfig.first.json" => dedent(r#"
					{
						"extends": "./foobar.json",
						"compilerOptions": {
							"composite": true
						}
					}"#),
                "/home/src/workspaces/project/tsconfig.second.json" => dedent(r#"
					{
						"extends": "./foobar.json",
						"compilerOptions": {
							"composite": true
						}
					}"#),
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
					{
						"compilerOptions": {
							"composite": true
						},
						"references": [
							{ "path": "./tsconfig.first.json" },
							{ "path": "./tsconfig.second.json" }
						]
					}"#),
            },
            command_line_args: args(&["--b"]),
            ..Default::default()
        },
        TscInput {
            sub_scenario: "reports invalid project reference fields".into(),
            files: files! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
					{
						"compilerOptions": {
							"composite": true
						},
						"files": ["index.ts"],
						"references": [
							{ "path": true },
							{ "circular": true },
							{ "path": "./utils", "circular": "yes" },
							{ "path": "" },
							{ "path": "./valid", "circular": true }
						]
					}"#),
                "/home/src/workspaces/project/index.ts" => "export const x = 10;",
                "/home/src/workspaces/project/utils/tsconfig.json" => dedent(r#"
					{
						"compilerOptions": {
							"composite": true
						},
						"files": ["index.ts"]
					}"#),
                "/home/src/workspaces/project/utils/index.ts" => "export const y = 10;",
                "/home/src/workspaces/project/valid/tsconfig.json" => dedent(r#"
					{
						"compilerOptions": {
							"composite": true
						},
						"files": ["index.ts"]
					}"#),
                "/home/src/workspaces/project/valid/index.ts" => "export const z = 10;",
            },
            command_line_args: args(&["--b", "--dry"]),
            ..Default::default()
        },
        TscInput {
            sub_scenario: "missing config file".into(),
            files: FileMap::new(),
            command_line_args: args(&["--b", "bogus.json"]),
            ..Default::default()
        },
    ]
}

#[test]
fn build_config_file_errors() {
    run_tsc_inputs(
        "configFileErrors",
        build_config_file_errors_inputs(),
        WatchFilter::NonWatch,
    );
}

// PORT: the watch input of TestBuildConfigFileErrors went with emit (DEL-003).

// ---------------------------------------------------------------------------
// TestBuildDemoProject
// ---------------------------------------------------------------------------

// Go: tscbuild_test.go:492 getBuildDemoFileMap
// PORT: Go passes a nil `modify` for no change; callers here pass `|_| {}`.
fn get_build_demo_file_map(modify: impl FnOnce(&mut FileMap)) -> FileMap {
    let mut files = files! {
        "/user/username/projects/demo/animals/animal.ts" => dedent(r#"
				export type Size = "small" | "medium" | "large";
				export default interface Animal {
					size: Size;
				}
			"#),
        "/user/username/projects/demo/animals/dog.ts" => dedent(r#"
				import Animal from '.';
				import { makeRandomName } from '../core/utilities';

				export interface Dog extends Animal {
					woof(): void;
					name: string;
				}

				export function createDog(): Dog {
					return ({
						size: "medium",
						woof: function(this: Dog) {
							console.log(`${ this.name } says "Woof"!`);
						},
						name: makeRandomName()
					});
				}
			"#),
        "/user/username/projects/demo/animals/index.ts" => dedent(r"
				import Animal from './animal';

				export default Animal;
				import { createDog, Dog } from './dog';
				export { createDog, Dog };
			"),
        "/user/username/projects/demo/animals/tsconfig.json" => dedent(r#"
				{
					"extends": "../tsconfig-base.json",
					"compilerOptions": {
						"outDir": "../lib/animals",
						"rootDir": "."
					},
					"references": [
						{ "path": "../core" }
					]
				}
			"#),
        "/user/username/projects/demo/core/utilities.ts" => dedent(r#"

				export function makeRandomName() {
					return "Bob!?! ";
				}

				export function lastElementOf<T>(arr: T[]): T | undefined {
					if (arr.length === 0) return undefined;
					return arr[arr.length - 1];
				}
			"#),
        "/user/username/projects/demo/core/tsconfig.json" => dedent(r#"
				{
					"extends": "../tsconfig-base.json",
					"compilerOptions": {
						"outDir": "../lib/core",
						"rootDir": "."
					},
				}
			"#),
        "/user/username/projects/demo/zoo/zoo.ts" => dedent(r"
				import { Dog, createDog } from '../animals/index';

				export function createZoo(): Array<Dog> {
					return [
						createDog()
					];
				}
			"),
        "/user/username/projects/demo/zoo/tsconfig.json" => dedent(r#"
				{
					"extends": "../tsconfig-base.json",
					"compilerOptions": {
						"outDir": "../lib/zoo",
						"rootDir": "."
					},
					"references": [
						{
							"path": "../animals"
						}
					]
				}
			"#),
        "/user/username/projects/demo/tsconfig-base.json" => dedent(r#"
				{
					"compilerOptions": {
						"declaration": true,
						"target": "es5",
						"module": "commonjs",
						"strict": true,
						"noUnusedLocals": true,
						"noUnusedParameters": true,
						"noImplicitReturns": true,
						"noFallthroughCasesInSwitch": true,
						"composite": true,
					},
				}
			"#),
        "/user/username/projects/demo/tsconfig.json" => dedent(r#"
				{
					"files": [],
					"references": [
						{
							"path": "./core"
						},
						{
							"path": "./animals",
						},
						{
							"path": "./zoo",
						},
					],
				}
			"#),
    };
    modify(&mut files);
    files
}

// Go: tscbuild_test.go:489 TestBuildDemoProject
fn build_demo_project_inputs() -> Vec<TscInput> {
    // PORT: every other Go row of TestBuildDemoProject went with emit (DEL-003).
    vec![TscInput {
        sub_scenario: "in circular branch reports the error about it by stopping build".into(),
        files: get_build_demo_file_map(|files| {
            files.insert(
                "/user/username/projects/demo/core/tsconfig.json".into(),
                MapFile::from(dedent(
                    r#"
					{
						"extends": "../tsconfig-base.json",
						"compilerOptions": {
							"outDir": "../lib/core",
							"rootDir": "."
						},
						"references": [
							{
								"path": "../zoo",
							}
						]
					}
				"#,
                )),
            );
        }),
        cwd: "/user/username/projects/demo".into(),
        command_line_args: args(&["--b", "--verbose"]),
        ..Default::default()
    }]
}

#[test]
fn build_demo_project() {
    run_tsc_inputs("demo", build_demo_project_inputs(), WatchFilter::NonWatch);
}

// PORT: the watch inputs of TestBuildDemoProject went with emit (DEL-003).

// PORT: tscbuild_test.go TestBuildEmitDeclarationOnly, TestBuildFileDelete,
// TestBuildDependencyUpdate, TestBuildInferredTypeFromTransitiveModule,
// TestBuildInferredTypeFromMonorepoReference,
// TestBuildDeclarationEmitForReferencedProjectTypesSubpath,
// TestBuildJavascriptProjectEmit, TestBuildLateBoundSymbol,
// TestBuildModuleSpecifiers and TestBuildOutputPaths went with emit (DEL-003).
