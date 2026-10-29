//! Port of typescript-go `internal/execute/tsctests/tsc_test.go` lines 1-2379
//! (`TestTscCommandline` through `TestTscListFilesOnly`), pinned at dc37b5249,
//! with the later Go additions that cite their PR (bump E: the
//! `TestTscCommandline` rows of ts#64850 and `TestTscIncrementalDeletion` of
//! ts#64845, at 3e9236361fa9).
//!
//! Each Go `TestX` becomes `x_inputs()`, with the same inputs in the same order, and a
//! `#[test] fn x()` that runs the non-watch inputs. When a test has watch inputs,
//! `x_watch()` runs them. String literals are byte-for-byte copies of the Go
//! literals (Go `Dedent` literals are raw strings with their original tabs).

use std::collections::BTreeMap;

use crate::support::runner::*;
use crate::support::stringtestutil::dedent;
use crate::support::test_sys::TestSys;
// PORT: `file_map!` and `args!` resolve through this glob when the runner
// `#[macro_export]`s them, and through the runner glob when it re-exports them.
#[allow(unused_imports)]
use crate::*;

// Go: tsc_test.go:58 TestTscCommandline
fn tsc_commandline_inputs() -> Vec<TscInput> {
    // Go: tsc_test.go:60 colorTest (ts#63941)
    let color_test = |sub_scenario: &str, env: &[(&str, &str)], output_is_tty: bool| TscInput {
        sub_scenario: sub_scenario.into(),
        files: file_map! {
            "/home/src/workspaces/project/index.ts" => "const x: string = 1;",
        },
        command_line_args: args!["index.ts", "--noEmit"],
        env: env
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
        output_is_tty: Some(output_is_tty),
        ..Default::default()
    };
    // PORT: the Go rows "malformed tsconfig property without value", "Parse
    // --lib option with file name", "option diagnostics are suppressed when
    // there are syntactic errors", "Parse -p with empty tsconfig file" and
    // "compiler option at top level of tsconfig" went with emit (DEL-003).
    let mut test_cases = vec![
        // ts#64452
        TscInput {
            sub_scenario: "global diagnostics produced during ordinary semantic checking".into(),
            files: file_map! {
                "/home/src/workspaces/project/index.ts" => "export function* values() { yield 1; }",
            },
            command_line_args: args!["index.ts", "--noEmit"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "show help with ExitStatus.DiagnosticsPresent_OutputsSkipped".into(),
            env: BTreeMap::from([
                ("TS_TEST_TERMINAL_WIDTH".to_string(), "120".to_string()),
            ]),
            ..Default::default()
        },
        TscInput {
            sub_scenario: "show help with ExitStatus.DiagnosticsPresent_OutputsSkipped when host cannot provide terminal width".into(),
            ..Default::default()
        },
        color_test("does not add color when NO_COLOR is set", &[("NO_COLOR", "true")], true),
        color_test("adds color when NO_COLOR is empty", &[("NO_COLOR", "")], true),
        color_test("adds color when FORCE_COLOR is empty and output is not a TTY", &[("FORCE_COLOR", "")], false),
        color_test("does not add color when FORCE_COLOR is zero", &[("FORCE_COLOR", "0")], true),
        color_test("adds color when FORCE_COLOR is one and output is not a TTY", &[("FORCE_COLOR", "1")], false),
        color_test("adds color when FORCE_COLOR is two and output is not a TTY", &[("FORCE_COLOR", "2")], false),
        color_test("adds color when FORCE_COLOR is three and output is not a TTY", &[("FORCE_COLOR", "3")], false),
        color_test("does not add color when FORCE_COLOR is four", &[("FORCE_COLOR", "4")], true),
        color_test("adds color when FORCE_COLOR is true and output is not a TTY", &[("FORCE_COLOR", "true")], false),
        color_test("does not add color when FORCE_COLOR is false", &[("FORCE_COLOR", "false")], true),
        color_test("does not add color when FORCE_COLOR is invalid", &[("FORCE_COLOR", "invalid")], true),
        color_test("FORCE_COLOR overrides NO_COLOR", &[("NO_COLOR", "true"), ("FORCE_COLOR", "true")], false),
        color_test("does not add color when TERM is dumb", &[("TERM", "dumb")], true),
        color_test("FORCE_COLOR overrides dumb TERM", &[("TERM", "dumb"), ("FORCE_COLOR", "true")], false),
        TscInput {
            sub_scenario: "when build not first argument".into(),
            command_line_args: args!["--verbose", "--build"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with files options".into(),
            command_line_args: args!["--init", "file0.st", "file1.ts", "file2.ts"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with boolean value compiler options".into(),
            command_line_args: args!["--init", "--noUnusedLocals"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with enum value compiler options".into(),
            command_line_args: args!["--init", "--target", "es5", "--jsx", "react"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with list compiler options".into(),
            command_line_args: args!["--init", "--types", "jquery,mocha"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with list compiler options with enum value".into(),
            command_line_args: args!["--init", "--lib", "es5,es2015.core"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with incorrect compiler option".into(),
            command_line_args: args!["--init", "--someNonExistOption"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with incorrect compiler option value".into(),
            command_line_args: args!["--init", "--lib", "nonExistLib,es5,es2015.promise"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with advanced options".into(),
            command_line_args: args!["--init", "--declaration", "--declarationDir", "lib", "--skipLibCheck", "--noErrorTruncation"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with --help".into(),
            command_line_args: args!["--init", "--help"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with --watch".into(),
            command_line_args: args!["--init", "--watch"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Initialized TSConfig with tsconfig.json".into(),
            command_line_args: args!["--init"],
            files: file_map! {
                "/home/src/workspaces/project/first.ts" => "export const a = 1",
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
            },
            ..Default::default()
        },
        TscInput {
            sub_scenario: "help".into(),
            command_line_args: args!["--help"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "help all".into(),
            command_line_args: args!["--help", "--all"],
            ..Default::default()
        },
        // #4407
        TscInput {
            sub_scenario: "noEmit with type error".into(),
            files: file_map! {
                "/home/src/workspaces/project/index.ts" => "x = 5;",
            },
            command_line_args: args!["--noEmit", "index.ts"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "non-object config root".into(),
            files: file_map! {
                "/home/src/workspaces/project/tsconfig.json" => "[]",
            },
            command_line_args: vec![],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Project is empty string".into(),
            files: file_map! {
                "/home/src/workspaces/project/first.ts" => "export const a = 1",
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
            },
            command_line_args: vec![],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Parse -p".into(),
            files: file_map! {
                "/home/src/workspaces/project/first.ts" => "export const a = 1",
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
            },
            command_line_args: args!["-p", "."],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Parse -p with path to tsconfig file".into(),
            files: file_map! {
                "/home/src/workspaces/project/first.ts" => "export const a = 1",
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
            },
            command_line_args: args!["-p", "/home/src/workspaces/project/tsconfig.json"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Parse -p with path to tsconfig folder".into(),
            files: file_map! {
                "/home/src/workspaces/project/first.ts" => "export const a = 1",
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
            },
            command_line_args: args!["-p", "/home/src/workspaces/project"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Parse enum type options".into(),
            command_line_args: args!["--moduleResolution", "nodenext ", "first.ts", "--module", "nodenext", "--target", "esnext", "--moduleDetection", "auto", "--jsx", "react", "--newLine", "crlf"],
            ..Default::default()
        },
        TscInput {
            // ts#64457: the watch interval option is removed (TS5023).
            sub_scenario: "Reject removed watch interval option".into(),
            files: file_map! {
                "/home/src/workspaces/project/first.ts" => "export const a = 1",
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"
				{
					"compilerOptions": {
						"strict": true,
						"noEmit": true
					}
				}"#),
            },
            command_line_args: args!["-w", "--watchInterval", "1000"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Reject removed watch interval option without tsconfig.json".into(),
            command_line_args: args!["-w", "--watchInterval", "1000"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "Config with references and empty file and refers to config with noEmit".into(),
            files: file_map! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"{
					"files": [],
					"references": [
						{
							"path": "./packages/pkg1"
						},
					],
				}"#),
                "/home/src/workspaces/project/packages/pkg1/tsconfig.json" => dedent(r#"{
					"compilerOptions": {
						"composite": true,
						"noEmit": true
					},
					"files": [
						"./index.ts",
					],
				}"#),
                "/home/src/workspaces/project/packages/pkg1/index.ts" => "export const a = 1;",
            },
            command_line_args: args!["-p", "."],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "locale".into(),
            command_line_args: args!["--locale", "cs", "--version"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "bad locale".into(),
            command_line_args: args!["--locale", "whoops", "--version"],
            ..Default::default()
        },
    ];
    // Go: tsc_test.go:328-364 (ts#64850)
    for value in ["false", "true", "omitted"] {
        let option = if value == "omitted" {
            String::new()
        } else {
            format!(r#", "alwaysStrict": {value}"#)
        };
        test_cases.push(TscInput {
            sub_scenario: format!("alwaysStrict {value} in configuration"),
            files: file_map! {
                "/home/src/workspaces/project/tsconfig.json" => format!(r#"{{"compilerOptions": {{"target": "es2015"{option}}}}}"#),
                "/home/src/workspaces/project/index.ts" => "export {};",
            },
            command_line_args: args!["--noEmit"],
            ..Default::default()
        });
    }
    for (name, config, base) in [
        (
            "relative",
            r#"{"compilerOptions": {"target": "es2015", "baseUrl": "."}}"#,
            "",
        ),
        (
            "empty",
            r#"{"compilerOptions": {"target": "es2015", "baseUrl": ""}}"#,
            "",
        ),
        (
            "inherited",
            r#"{"extends": "./base.json"}"#,
            r#"{"compilerOptions": {"target": "es2015", "baseUrl": "."}}"#,
        ),
        (
            "omitted",
            r#"{"compilerOptions": {"target": "es2015"}}"#,
            "",
        ),
    ] {
        let mut files = file_map! {
            "/home/src/workspaces/project/tsconfig.json" => config,
            "/home/src/workspaces/project/index.ts" => "export {};",
        };
        if !base.is_empty() {
            files.insert("/home/src/workspaces/project/base.json".into(), base.into());
        }
        test_cases.push(TscInput {
            sub_scenario: format!("baseUrl {name} in configuration"),
            files,
            command_line_args: args!["--noEmit"],
            ..Default::default()
        });
    }
    test_cases
}

#[test]
fn tsc_commandline() {
    run_tsc_inputs(
        "commandLine",
        tsc_commandline_inputs(),
        WatchFilter::NonWatch,
    );
}

#[test]
fn tsc_commandline_watch() {
    run_tsc_inputs(
        "commandLine",
        tsc_commandline_inputs(),
        WatchFilter::WatchOnly,
    );
}

// Go: tsc_test.go:251 TestTscMissingFiles
fn tsc_missing_files_inputs() -> Vec<TscInput> {
    vec![
        TscInput {
            sub_scenario: "file in tsconfig does not exist".into(),
            files: file_map! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"{
					"files": ["./src/doesNotExist.ts"]
					}"#),
            },
            command_line_args: args!["-p", "./tsconfig.json"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "extensionless file in tsconfig does not exist".into(),
            files: file_map! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"{
					"files": ["./src/doesNotExist"]
					}"#),
            },
            command_line_args: args!["-p", "./tsconfig.json"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "extensionless file in tsconfig exists".into(),
            files: file_map! {
                "/home/src/workspaces/project/tsconfig.json" => dedent(r#"{
					"files": ["./src/script"]
					}"#),
                "/home/src/workspaces/project/src/script" => r#"const n: number = "s";"#,
            },
            command_line_args: args!["-p", "./tsconfig.json"],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "extensionless file on command line exists".into(),
            files: file_map! {
                "/home/src/workspaces/project/script" => r#"const n: number = "s";"#,
            },
            command_line_args: args!["script"],
            ..Default::default()
        },
        TscInput {
            sub_scenario:
                "extensionless file in extended tsconfig in different folder does not exist".into(),
            files: file_map! {
                "/home/src/workspaces/project/src/tsconfig.json" => dedent(r#"{
					"extends": "./../tsconfig.base.json",
					}"#),
                "/home/src/workspaces/project/src/oops.ts" => "export const abc = 10;",
                "/home/src/workspaces/project/tsconfig.base.json" => dedent(r#"{
					"files": ["./oops"],
					}"#),
            },
            command_line_args: args!["-p", "./src/tsconfig.json"],
            ..Default::default()
        },
    ]
}

#[test]
fn tsc_missing_files() {
    run_tsc_inputs(
        "commandLine",
        tsc_missing_files_inputs(),
        WatchFilter::NonWatch,
    );
}

// PORT: tsc_test.go:300 TestTscComposite went with emit (DEL-003).

// PORT: tsc_test.go:459 TestTscDeclarationEmit went with emit (DEL-003).

// Go: tsc_test.go:952 TestTscExtends
fn tsc_extends_inputs() -> Vec<TscInput> {
    // Go: tsc_test.go:1025 getTscExtendsConfigDirTestCase
    fn get_tsc_extends_config_dir_test_case(
        sub_scenario_sufix: &str,
        command_line_args: Vec<String>,
        edits: Vec<TscEdit>,
    ) -> TscInput {
        TscInput {
            sub_scenario: format!("{}{}", "configDir template", sub_scenario_sufix),
            files: file_map! {
                "/home/src/projects/configs/first/tsconfig.json" => dedent(r#"
				{
					"extends": "../second/tsconfig.json",
					"include": ["${configDir}/src"],
					"compilerOptions": {
						"typeRoots": ["root1", "${configDir}/root2", "root3"],
						"types": [],
					},
				}"#),
                "/home/src/projects/configs/second/tsconfig.json" => dedent(r#"
				{
					"files": ["${configDir}/main.ts"],
					"compilerOptions": {
						"declarationDir": "${configDir}/decls",
						"paths": {
							"@myscope/*": ["${configDir}/types/*"],
						},
					},
				}"#),
                "/home/src/projects/myproject/tsconfig.json" => dedent(r#"
				{
					"extends": "../configs/first/tsconfig.json",
					"compilerOptions": {
						"declaration": true,
						"outDir": "outDir",
						"traceResolution": true,
					},
				}"#),
                "/home/src/projects/myproject/main.ts" => dedent(r#"
					// some comment
					export const y = 10;
					import { x } from "@myscope/sometype";
				"#),
                "/home/src/projects/myproject/types/sometype.ts" => dedent(r"
					export const x = 10;
				"),
            },
            cwd: "/home/src/projects/myproject".into(),
            command_line_args,
            edits,
            ..Default::default()
        }
    }

    // Go: tsc_test.go:1074 getTscExtendsNonStringPathTestCase (tsgo#4384)
    fn get_tsc_extends_non_string_path_test_case(property_name: &str) -> TscInput {
        TscInput {
            sub_scenario: format!("extends config with non-string {property_name}"),
            files: file_map! {
                "/home/src/projects/project/tsconfig.json" => dedent(r#"
					{
						"extends": "./base.json",
					}"#),
                "/home/src/projects/project/base.json" => dedent(&(r#"
					{
						""#.to_string() + property_name + r#"": [1],
					}"#)),
                "/home/src/projects/project/main.ts" => "export const x = 1;",
            },
            cwd: "/home/src/projects/project".into(),
            command_line_args: args!["-p", "tsconfig.json", "--pretty", "false"],
            ..Default::default()
        }
    }

    // PORT: the Go rows "when building solution with projects extends config
    // with include", "extends config with non-string exclude", "extends config
    // with mixed valid and non-string include", "when building project uses
    // reference and both extend config with include", both "resolves the
    // symlink path" rows and every "configDir template" row but showConfig
    // went with emit (DEL-003).
    vec![
        get_tsc_extends_non_string_path_test_case("include"),
        get_tsc_extends_non_string_path_test_case("files"),
        get_tsc_extends_config_dir_test_case(" showConfig", args!["--showConfig"], vec![]),
    ]
}

#[test]
fn tsc_extends() {
    run_tsc_inputs("extends", tsc_extends_inputs(), WatchFilter::NonWatch);
}

// PORT: the watch input of TestTscExtends went with emit (DEL-003).

// Go: tsc_test.go:1119 TestForceConsistentCasingInFileNames
fn force_consistent_casing_in_file_names_inputs() -> Vec<TscInput> {
    // PORT: the Go rows "when file is included from multiple places with
    // different casing", "with triple slash ref from file" and "two files
    // exist on disk that differs only in casing" went with emit (DEL-003).
    vec![
        TscInput {
            sub_scenario: "with relative and non relative file resolutions".into(),
            files: file_map! {
                "/user/username/projects/myproject/src/struct.d.ts" => dedent(r#"
                    import * as xs1 from "fp-ts/lib/Struct";
                    import * as xs2 from "fp-ts/lib/struct";
                    import * as xs3 from "./Struct";
                    import * as xs4 from "./struct";
                "#),
                "/user/username/projects/myproject/node_modules/fp-ts/lib/struct.d.ts" => "export function foo(): void",
            },
            cwd: "/user/username/projects/myproject".into(),
            command_line_args: args![
                "/user/username/projects/myproject/src/struct.d.ts",
                "--forceConsistentCasingInFileNames",
                "--explainFiles"
            ],
            ignore_case: true,
            ..Default::default()
        },
        TscInput {
            sub_scenario: "with type ref from file".into(),
            files: file_map! {
                "/user/username/projects/myproject/src/fileOne.d.ts" => "declare class c { }",
                "/user/username/projects/myproject/src/file2.d.ts" => dedent(r#"
                    /// <reference types="./fileOne.d.ts"/>
                    declare const y: c;
                "#),
                "/user/username/projects/myproject/tsconfig.json" => "{ }",
            },
            cwd: "/user/username/projects/myproject".into(),
            command_line_args: args![
                "-p",
                "/user/username/projects/myproject",
                "--explainFiles",
                "--traceResolution"
            ],
            ignore_case: true,
            ..Default::default()
        },
    ]
}

#[test]
fn force_consistent_casing_in_file_names() {
    run_tsc_inputs(
        "forceConsistentCasingInFileNames",
        force_consistent_casing_in_file_names_inputs(),
        WatchFilter::NonWatch,
    );
}

// Go: tsc_test.go:1206 TestTscIgnoreConfig
fn tsc_ignore_config_inputs() -> Vec<TscInput> {
    // Go: tsc_test.go:1208 filesWithoutConfig
    fn files_without_config() -> FileMap {
        file_map! {
            "/home/src/workspaces/project/src/a.ts" => "export const a = 10;",
            "/home/src/workspaces/project/src/b.ts" => "export const b = 10;",
            "/home/src/workspaces/project/c.ts" => "export const c = 10;",
        }
    }

    // Go: tsc_test.go:1215 filesWithConfig
    fn files_with_config() -> FileMap {
        let mut files = files_without_config();
        files.insert(
            "/home/src/workspaces/project/tsconfig.json".into(),
            dedent(
                r#"
			{
                "include": ["src"],
			}"#,
            )
            .into(),
        );
        files
    }

    // Go: tsc_test.go:1223 getScenarios
    // PORT: one fn per input that getScenarios builds, so that a row keeps
    // only the inputs that did not go with emit (DEL-003).
    fn with_config(sub_scenario: &str, command_line_args: Vec<String>) -> TscInput {
        TscInput {
            sub_scenario: sub_scenario.into(),
            files: files_with_config(),
            command_line_args,
            ..Default::default()
        }
    }

    fn with_config_ignore_config(sub_scenario: &str, command_line_args: Vec<String>) -> TscInput {
        TscInput {
            sub_scenario: format!("{}{}", sub_scenario, " with --ignoreConfig"),
            files: files_with_config(),
            command_line_args: [command_line_args, args!["--ignoreConfig"]].concat(),
            ..Default::default()
        }
    }

    fn config_absent(sub_scenario: &str, command_line_args: Vec<String>) -> TscInput {
        TscInput {
            sub_scenario: format!("{}{}", sub_scenario, " when config file absent"),
            files: files_without_config(),
            command_line_args,
            ..Default::default()
        }
    }

    fn config_absent_ignore_config(sub_scenario: &str, command_line_args: Vec<String>) -> TscInput {
        TscInput {
            sub_scenario: format!(
                "{}{}",
                sub_scenario, " when config file absent with --ignoreConfig"
            ),
            files: files_without_config(),
            command_line_args: [command_line_args, args!["--ignoreConfig"]].concat(),
            ..Default::default()
        }
    }

    // PORT: "without any options" and "specifying project" keep only their
    // inputs without a config file, "specifying files" only its input with
    // the config file; the others went with emit (DEL-003).
    vec![
        config_absent("without any options", vec![]),
        config_absent_ignore_config("without any options", vec![]),
        with_config("specifying files", args!["src/a.ts"]),
        config_absent("specifying project", args!["-p", "."]),
        config_absent_ignore_config("specifying project", args!["-p", "."]),
        with_config(
            "mixing project and files",
            args!["-p", ".", "src/a.ts", "c.ts"],
        ),
        with_config_ignore_config(
            "mixing project and files",
            args!["-p", ".", "src/a.ts", "c.ts"],
        ),
        config_absent(
            "mixing project and files",
            args!["-p", ".", "src/a.ts", "c.ts"],
        ),
        config_absent_ignore_config(
            "mixing project and files",
            args!["-p", ".", "src/a.ts", "c.ts"],
        ),
    ]
}

#[test]
fn tsc_ignore_config() {
    run_tsc_inputs(
        "ignoreConfig",
        tsc_ignore_config_inputs(),
        WatchFilter::NonWatch,
    );
}

// Go: tsc_test.go:1259 TestTscIncremental
fn tsc_incremental_inputs() -> Vec<TscInput> {
    // PORT: every other Go row of TestTscIncremental, with the helpers
    // libWithReadonlyArray, getRecursiveTypeTest and getConstEnumTest, went
    // with emit (DEL-003).
    vec![
        TscInput {
            sub_scenario: "with only dts files".into(),
            files: file_map! {
                "/home/src/workspaces/project/src/main.d.ts" => "export const x = 10;",
                "/home/src/workspaces/project/src/another.d.ts" => "export const y = 10;",
                "/home/src/workspaces/project/tsconfig.json" => "{}",
            },
            command_line_args: args!["--incremental"],
            edits: vec![
                no_change(),
                TscEdit {
                    caption: "modify d.ts file".into(),
                    edit: edit(|sys: &TestSys| {
                        sys.append_file(
                            "/home/src/workspaces/project/src/main.d.ts",
                            "export const xy = 100;",
                        );
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        TscInput {
            sub_scenario: "global diagnostics produced during unchecked javascript checking".into(),
            files: file_map! {
                "/home/src/workspaces/project/tsconfig.json" => r#"{"compilerOptions": {"allowJs": true, "noEmit": true, "incremental": true}}"#,
                "/home/src/workspaces/project/repro.js" => "export function* values() { yield 1; }",
            },
            edits: vec![
                no_change(),
                TscEdit {
                    caption: "enable javascript checking".into(),
                    edit: edit(|sys: &TestSys| {
                        sys.replace_file_text(
                            "/home/src/workspaces/project/tsconfig.json",
                            r#""allowJs": true"#,
                            r#""allowJs": true, "checkJs": true"#,
                        );
                    }),
                    ..Default::default()
                },
                no_change(),
            ],
            ..Default::default()
        },
    ]
}

#[test]
fn tsc_incremental() {
    run_tsc_inputs(
        "incremental",
        tsc_incremental_inputs(),
        WatchFilter::NonWatch,
    );
}

// PORT: tsc_test.go:2609 TestTscIncrementalDeletion (ts#64845) went with emit (DEL-003).

// PORT: tsc_test.go:2189 TestTscLibraryResolution went with emit (DEL-003).

// Go: tsc_test.go:2344 TestTscListFilesOnly
fn tsc_list_files_only_inputs() -> Vec<TscInput> {
    // PORT: the Go row "combined with incremental" went with emit (DEL-003).
    vec![TscInput {
        sub_scenario: "loose file".into(),
        files: file_map! {
            "/home/src/workspaces/project/test.ts" => "export const x = 1;",
        },
        command_line_args: args!["test.ts", "--listFilesOnly"],
        ..Default::default()
    }]
}

#[test]
fn tsc_list_files_only() {
    run_tsc_inputs(
        "listFilesOnly",
        tsc_list_files_only_inputs(),
        WatchFilter::NonWatch,
    );
}
