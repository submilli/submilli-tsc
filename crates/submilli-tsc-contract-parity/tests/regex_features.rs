//! Row `regex-features` (O-87, O-115; PRF-009): with the Cargo feature off,
//! the gate rejects a regular expression exactly where the engine of the
//! pinned back end does not run its syntax. Each pattern is held to the
//! engine twice over: `new RegExp(…)` of its text, which the gate does not
//! read, throws where the literal is rejected and is made where it is not;
//! but for the constructs the engine takes in one pattern and misreads in
//! another, which the gate rejects in both.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::back_end::{Run, Runtime, compile_ours, run_compiled_linked, stdlib};
use common::on_big_stack;
use submilli_front_end::{FileId, FrontEnd};
use submilli_tsc::{FeaturedFrontEnd, Features, TscFrontEnd};
use submilli_tsc_contract_parity::up;

/// What the engine does with a pattern of [`PATTERNS`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Engine {
    /// It makes the expression, which the gate accepts.
    Runs,
    /// It throws at the expression, which the gate rejects.
    Throws,
    /// It makes it with another meaning than JavaScript's, and throws at
    /// the construct in other patterns: the gate rejects it.
    Misreads,
}
use Engine::{Misreads, Runs, Throws};

/// A literal's pattern and flags.
const PATTERNS: &[(&str, &str, Engine)] = &[
    ("a|b", "", Runs),
    ("(?:a)(b)(?<n>c)", "", Runs),
    ("^\\s*\\S+\\d\\D\\w\\W\\b\\B$", "gimsuy", Runs),
    ("[a-z\\d_.-]+", "i", Runs),
    ("[^\\s,]", "", Runs),
    ("a{2}b{1,}c{0,3}d*?e+?f??g{2,3}?", "", Runs),
    (
        "\\t\\n\\v\\f\\r\\/\\.\\*\\+\\?\\(\\)\\[\\]\\{\\}\\|\\^\\$\\\\",
        "",
        Runs,
    ),
    ("\\x41\\u0041", "", Runs),
    ("\\u{41}\\p{L}\\P{Lu}\\p{Script=Greek}", "u", Runs),
    ("[\\]\\\\\\-^]", "", Runs),
    ("a]", "", Runs),
    ("}", "", Runs),
    ("a(?=b)", "", Throws),
    ("a(?!b)", "", Throws),
    ("(?<=a)b", "", Throws),
    ("(?<!a)b", "", Throws),
    ("(a)\\1", "", Throws),
    ("(?<n>a)\\k<n>", "", Throws),
    ("a", "d", Throws),
    ("a", "v", Throws),
    ("[]", "", Throws),
    ("[^]", "", Throws),
    ("\\cA", "", Throws),
    ("\\0", "", Throws),
    ("\\ud83d", "", Throws),
    ("\\y", "", Throws),
    ("a{", "", Throws),
    ("a{x}", "", Throws),
    ("[[]", "", Throws),
    ("\\a", "", Misreads),
    ("[[a]", "", Throws),
];

#[test]
fn the_gate_rejects_what_the_engine_does_not_run() {
    on_big_stack(|| {
        let stdlib = stdlib();
        let mut source = String::from(
            "function made(pattern: string, flags: string): string {\n  try {\n    new RegExp(pattern, flags);\n    return \"1\";\n  } catch (e) {\n    return \"0\";\n  }\n}\nfunction main(): string {\n  let made_ = \"\";\n",
        );
        for (pattern, flags, _) in PATTERNS {
            let text = pattern.replace('\\', "\\\\");
            writeln!(source, "  made_ += made(\"{text}\", \"{flags}\");").unwrap();
        }
        source.push_str("  return made_;\n}\n");
        let run = run_compiled_linked(
            compile_ours(&TscFrontEnd, &source, "script.ts", &stdlib, &[]),
            &[],
            &Runtime::new(),
        )
        .unwrap();
        let Run::Ran(outcome) = run else {
            panic!("{run:?}");
        };
        let made = outcome.outcome.unwrap().unwrap();
        let made: Vec<bool> = made.trim_matches('"').chars().map(|c| c == '1').collect();
        assert_eq!(made.len(), PATTERNS.len());

        let stdlib: Vec<&up::PackageDeclaration> = stdlib.iter().collect();
        let request = up::script_request(&stdlib);
        let mut wrong = Vec::new();
        for ((pattern, flags, engine), made) in PATTERNS.iter().zip(made) {
            let literal = format!("console.log(/{pattern}/{flags});\n");
            let diagnostics = match FeaturedFrontEnd(Features::BUILT)
                .parse_script(literal, FileId(0))
                .check(&request)
            {
                Ok(checked) => checked.diagnostics,
                Err(error) => error.into_diagnostics(FileId(0)),
            };
            let rejected = diagnostics.iter().any(|diagnostic| {
                diagnostic
                    .message
                    .starts_with("Regular-expression syntax the runtime's engine does not run")
            });
            let found = match (made, rejected) {
                (true, false) => Some(Runs),
                (false, true) => Some(Throws),
                (true, true) => Some(Misreads),
                (false, false) => None,
            };
            if found != Some(*engine) || diagnostics.len() != usize::from(rejected) {
                wrong.push(format!(
                    "/{pattern}/{flags}: stated {engine:?}, found {found:?}: {diagnostics:?}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    });
}
