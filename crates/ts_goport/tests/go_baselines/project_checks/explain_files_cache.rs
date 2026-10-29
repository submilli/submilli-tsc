//! Port-only test of the `--explainFiles` lines that tell a file's module
//! format (Go `compiler/includeprocessor.go:123
//! explainRedirectAndImpliedFormat`).
//!
//! PORT: no Go counterpart (projfuzz1 EXPLAIN_ABS, loadparity1). Go caches
//! these lines per file, and the first caller's names win: `ExplainFiles`
//! uses names relative to the cwd (`program.go:2120`), and the include
//! processor diagnostics use absolute names (`processingDiagnostic.go:106`).
//! After a syntax error Go never builds those diagnostics (`program.go:2031`),
//! so the names are relative. The port built them when it made the program,
//! and it printed the absolute name. The lines also read the CommonJS
//! indicator that the binder sets, so the point where Go first reads the
//! include processor diagnostics, before or after the bind, shows in them.
//! The expected lines of the first test are Go N's, the others Go's at pin
//! 3e9236361fa9. Each runs as `tsc -p` did through `ProjectCheck` (DEL-004).

use crate::support::project_check::ProjectCheck;

const PROJECT: &str = "/home/src/workspaces/project";

#[test]
fn explain_files_after_a_syntax_error_uses_relative_names() {
    let result = ProjectCheck::new(
        PROJECT,
        &[
            (
                &format!("{PROJECT}/tsconfig.json"),
                r#"{"compilerOptions":{"module":"nodenext","rootDir":"src/lib"}}"#,
            ),
            // TS6059 (not under rootDir) explains src/a.ts.
            (&format!("{PROJECT}/src/a.ts"), "let = ;\n"),
            (&format!("{PROJECT}/src/lib/b.ts"), "export const b = 1;\n"),
            (&format!("{PROJECT}/package.json"), r#"{"type":"module"}"#),
        ],
        &["-p", ".", "--explainFiles", "--noEmit", "--pretty", "false"],
    )
    .run();
    // Go N exits 2.
    assert_eq!(result.status, 2, "{}", result.output);
    let output = result.output;
    let want = "src/a.ts\n   Matched by default include pattern '**/*'\n   File is ECMAScript module because 'package.json' has field \"type\" with value \"module\"\nsrc/lib/b.ts\n";
    assert!(output.contains(want), "no {want:?} in:\n{output}");
}

/// Runs tsc in `PROJECT` with `files` and `args`, and returns the output
/// without the TS2318 lines (`noLib` gives one per global type).
fn tsc_output(files: &[(&str, &str)], args: &[&str]) -> String {
    let paths: Vec<(String, &str)> = files
        .iter()
        .map(|(name, text)| (format!("{PROJECT}/{name}"), *text))
        .collect();
    let files: Vec<(&str, &str)> = paths
        .iter()
        .map(|(path, text)| (path.as_str(), *text))
        .collect();
    ProjectCheck::new(PROJECT, &files, args)
        .run()
        .output
        .lines()
        .filter(|line| !line.contains("TS2318"))
        .map(|line| format!("{line}\n"))
        .collect()
}

// Go `ast.IsExternalOrCommonJSModule` reads the CommonJS indicator that the
// binder sets. With `moduleDetection: legacy` the parser gives a file with
// only CommonJS syntax no external module indicator. tsc binds before
// `ExplainFiles`, so a.js and b.js get the format line and c.js does not.
// The expected lines are Go's (pin 3e9236361fa9).
#[test]
fn explain_files_reads_the_bound_common_js_indicator() {
    let output = tsc_output(
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"allowJs":true,"module":"nodenext","moduleDetection":"legacy","noLib":true,"types":[]}}"#,
            ),
            (
                "src/a.js",
                "const b = require(\"./b\");\nmodule.exports = { b };\n",
            ),
            ("src/b.js", "exports.y = 1;\n"),
            ("src/c.js", "var c = 1;\n"),
        ],
        &["-p", ".", "--explainFiles", "--noEmit", "--pretty", "false"],
    );
    let want = concat!(
        "src/b.js\n",
        "   Imported via \"./b\" from file 'src/a.js'\n",
        "   Matched by default include pattern '**/*'\n",
        "   File is CommonJS module because 'package.json' was not found\n",
        "src/a.js\n",
        "   Matched by default include pattern '**/*'\n",
        "   File is CommonJS module because 'package.json' was not found\n",
        "src/c.js\n",
        "   Matched by default include pattern '**/*'\n",
    );
    assert!(output.contains(want), "no {want:?} in:\n{output}");
}

/// The TS6059 diagnostic and the `--explainFiles` lines of src/c.js, which
/// has only CommonJS syntax. Both share Go's per-file cache of the format
/// line, which the include processor diagnostics fill at their first read.
fn root_dir_output(extra_args: &[&str]) -> String {
    let mut args = vec!["-p", ".", "--explainFiles", "--noEmit", "--pretty", "false"];
    args.extend_from_slice(extra_args);
    tsc_output(
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"allowJs":true,"module":"nodenext","moduleDetection":"legacy","rootDir":"src/sub","noLib":true,"types":[]}}"#,
            ),
            ("src/sub/a.ts", "export const a = 1;\n"),
            ("src/c.js", "module.exports = 1;\n"),
        ],
        &args,
    )
}

// tsc reads the include processor diagnostics in `GetProgramDiagnostics`,
// before the bind (program.go:2078), so neither TS6059 nor `ExplainFiles`
// has the CommonJS line of c.js. The expected lines are Go's.
#[test]
fn root_dir_diagnostic_before_the_bind_has_no_common_js_line() {
    let output = root_dir_output(&[]);
    let want = format!(
        concat!(
            "error TS6059: File '{p}/src/c.js' is not under 'rootDir' '{p}/src/sub'. 'rootDir' is expected to contain all source files.\n",
            "  The file is in the program because:\n",
            "    Matched by default include pattern '**/*'\n",
            "src/c.js\n",
            "   Matched by default include pattern '**/*'\n",
            "src/sub/a.ts\n",
            "   Matched by default include pattern '**/*'\n",
            "   File is CommonJS module because 'package.json' was not found\n",
        ),
        p = PROJECT
    );
    assert!(output.contains(&want), "no {want:?} in:\n{output}");
}

// PORT: `root_dir_diagnostic_of_an_incremental_program_has_the_common_js_line`
// (an incremental program binds first) and the `tsc -b --watch` tests of
// kept file versions (R232 inputs A and B, loadparity2 case L) went with
// incremental, build and watch mode (DEL-004).
