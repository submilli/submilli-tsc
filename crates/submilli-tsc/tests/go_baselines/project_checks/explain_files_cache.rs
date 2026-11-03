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
//! and it printed the absolute name. The expected lines are Go N's. The
//! test runs as `tsc -p` did through `ProjectCheck` (DEL-004).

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
    let want = "src/a.ts\n   Root file specified for compilation\nsrc/lib/b.ts\n";
    assert!(output.contains(want), "no {want:?} in:\n{output}");
}

// The pin at target ESNext; a program has no `lib` option (D-049).
#[test]
fn explain_files_names_the_target_of_the_default_library() {
    let result = ProjectCheck::new(
        PROJECT,
        &[
            (&format!("{PROJECT}/tsconfig.json"), "{}"),
            (&format!("{PROJECT}/a.ts"), "export const a = 1;\n"),
        ],
        &["-p", ".", "--explainFiles", "--noEmit", "--pretty", "false"],
    )
    .run();
    assert_eq!(result.status, 0, "{}", result.output);
    let output = result.output;
    let want = "   Default library for target 'ESNext'\n";
    assert!(output.contains(want), "no {want:?} in:\n{output}");
}
