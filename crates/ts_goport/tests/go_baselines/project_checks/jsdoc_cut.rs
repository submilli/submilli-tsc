//! Port-only test of the JSDoc text cut of `parse_js_doc_comment` (Go
//! `parser/jsdoc.go:163 parseJSDocComment`).
//!
//! PORT: no Go counterpart (optapifuzz1 A). An unterminated JSDoc comment
//! runs to the end of the file, and Go cuts its text 2 bytes before the end.
//! When those 2 bytes split a char, Go keeps the bytes of the char before
//! the cut and its scanner reads each one as RuneError. The port panicked on
//! that cut and `tsc` exited 70. A JS file parses its JSDoc at once. Each
//! expected output is Go N's.

use crate::support::project_check::ProjectCheck;

const PROJECT: &str = "/home/src/workspaces/project";

#[test]
fn jsdoc_cut_inside_a_char_at_the_end_of_a_js_file() {
    let cases = [
        // The last char has 4 bytes: Go keeps 2.
        ("/** x 😀", "a.js(1,9): error TS1010: '*/' expected.\n"),
        // A 2-byte char and 1 ASCII byte: Go keeps 1 byte of the char.
        ("/** Cafés", "a.js(1,10): error TS1010: '*/' expected.\n"),
        // A tag with a comment that runs to the end of the file.
        (
            "function g(p) { p.x; }\n/** @param {G} p *=>/\nfunction h() {}\né中😀",
            "a.js(4,5): error TS1010: '*/' expected.\n",
        ),
    ];
    for (text, want) in cases {
        let result = ProjectCheck::new(
            PROJECT,
            &[
                (&format!("{PROJECT}/a.js"), text),
                (
                    &format!("{PROJECT}/tsconfig.json"),
                    r#"{"compilerOptions":{"allowJs":true,"checkJs":true,"noEmit":true},"files":["a.js"]}"#,
                ),
            ],
            &["-p", "tsconfig.json", "--pretty", "false"],
        )
        .run();
        assert_eq!(result.output, want, "{text}");
        assert_eq!(result.status, 2, "{text}");
    }
}
