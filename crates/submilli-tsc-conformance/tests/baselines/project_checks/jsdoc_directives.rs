//! Issue #49: a `// @ts-ignore` or `// @ts-expect-error` inside a `JSDoc`
//! type expression. Go drops it and keeps the file's other directives
//! (parser/jsdoc.go:153-181: the `JSDoc` scan appends to a new slice). The
//! port wrote it over the earlier directives: after 2 of them the parse
//! panicked (exit 70), after 1 the wrong line was suppressed. TS files parse
//! at once only a `JSDoc` with `@see` or `@link`. Each test checks
//! `-p tsconfig.json` in a new scratch dir and expects the result of Go N
//! prime (tsgo-oracle-fed0bf24149f): no output and exit code 0. A passing
//! test deletes its dir. The checks ran `tsgo` until DEL-004; they now run
//! through `ProjectCheck::on_disk`.

use std::fs;
use std::path::PathBuf;

use crate::support::project_check::ProjectCheck;

/// Writes `files` to a new scratch dir, checks `-p tsconfig.json` there and
/// returns the exit status, the output and the dir.
fn tsc(name: &str, files: &[(&str, &str)]) -> (Option<i32>, String, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "tsgo_jsdoc_directives_{}_{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        fs::write(dir.join(file), text).unwrap();
    }
    let result = ProjectCheck::on_disk(&dir, &["-p", "tsconfig.json"]).run();
    (i32::try_from(result.status).ok(), result.output, dir)
}

/// The issue's repro 2: a TS file parses a `JSDoc` with `@see` at once
/// (Go jsdoc.go:62-72), and the parse panicked.
#[test]
fn ts_directive_in_jsdoc_with_see() {
    let (code, output, dir) = tsc(
        "see",
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true,"noEmit":true},"files":["a.ts"]}"#,
            ),
            (
                "a.ts",
                concat!(
                    "// @ts-ignore\nlet a: number = \"x\";\n// @ts-ignore\nlet c: number = \"y\";\n",
                    "/**\n * See {@link f}.\n * @see f\n * @param x {number // @ts-ignore\n * }\n */\n",
                    "export function f(x: number) { return x; }\n",
                ),
            ),
        ],
    );
    assert_eq!((code, output.as_str()), (Some(0), ""));
    fs::remove_dir_all(&dir).unwrap();
}
