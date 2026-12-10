//! The lowering through the engine (INT-004, INT-014, INT-018, D-154,
//! D-167): for every script under `tests/lowering/`,
//!
//! - our front end accepts it, and the engine compiles it through our
//!   `FrontEnd` (`compile_parsed_script`: our tree passes the engine's
//!   Submilli rules, `capture`, `desugar` and codegen);
//! - the module, run as upstream's fixture runner runs a script
//!   (`crates/interpreter/tests/fixtures.rs` at the pin), gives what the
//!   script states in its leading comment lines: `// result: <value>`,
//!   the result of `main`; `// console: <line>`, one per line the script
//!   prints, in order; `// throws: <text>`, for a script whose run fails,
//!   a text of the failure. A script that checks itself states `0` and
//!   returns the number of the first of its checks that fails. A script
//!   that states no console line prints nothing, and one whose `main`
//!   gives no result states `undefined`.
//!
//! What a script states is what the program means in TypeScript:
//! JavaScript's result. Where the engine at the pin rejects our tree or
//! runs it otherwise, the script is listed in the ledger of
//! upstream defects (`tests/lowering/upstream-defects.tsv`,
//! `common::ledger`, D-190) with its upstream issue and the failure the
//! engine gives, and is held to that failure; every other script is held
//! to what it states. A listed script that passes fails the test.
//!
//! Our tree is not compared with what upstream's front end would build: it
//! is tested on its own (D-167).

mod common;

use std::path::{Path, PathBuf};

use common::back_end::{Run, Runtime, run_ours, stdlib};
use common::ledger::Ledger;
use common::on_big_stack;
use common::stated::Stated;
use submilli_tsc_contract_parity::up;

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/lowering");

/// How many scripts there are at least: one that goes missing is noticed.
const SCRIPTS_AT_LEAST: usize = 996;

/// The scripts, in name order.
fn scripts() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(SCRIPTS)
        .expect("the scripts' directory")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ts"))
        .collect();
    paths.sort();
    paths
}

/// The file name of the script at `path`, which the ledger lists it by.
fn name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("script.ts")
        .to_string()
}

fn check_script(
    path: &Path,
    runtime: &Runtime,
    stdlib: &[up::PackageDeclaration],
    ledger: &Ledger,
) -> Result<(), String> {
    let source = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let filename = name_of(path);
    let stated = Stated::of(&source);
    if !stated.is_complete() {
        return Err("a script states its result or the failure of its run".to_string());
    }
    let run = run_ours(&source, &filename, runtime, stdlib)?;
    ledger
        .hold(&filename, &run, stated.is(&run))
        .map_err(|failure| format!("{failure}; the script states {stated:?}"))
}

#[test]
fn the_stated_expectations_of_a_script_are_read_from_its_leading_comments() {
    assert_eq!(
        Stated::of(
            "// result: 0\n// console: a b\n// console:\n// note\nlet x = 1; // result: 2\n"
        ),
        Stated {
            result: Some("0".to_string()),
            console: "a b\n\n".to_string(),
            throws: None,
        }
    );
    assert_eq!(
        Stated::of("// throws: boom\n"),
        Stated {
            result: None,
            console: String::new(),
            throws: Some("boom".to_string()),
        }
    );
    assert!(Stated::of("// throws: boom\n").is_complete());
    assert!(Stated::of("// result: 0\n").is_complete());
    for incomplete in [
        "// throws: \n",
        "// throws:   \n",
        "// result: 0\n// throws: boom\n",
        "// console: a\n",
    ] {
        assert!(
            !Stated::of(incomplete).is_complete(),
            "{incomplete:?} states no result and no failure that names a text"
        );
    }
}

#[test]
fn our_typed_asts_compile_through_upstreams_back_end_and_run_as_they_state() {
    let paths = scripts();
    assert!(paths.len() >= SCRIPTS_AT_LEAST, "the lowering's scripts");
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let ledger = Ledger::read();
        paths
            .iter()
            .filter_map(|path| {
                check_script(path, &runtime, &stdlib, &ledger)
                    .err()
                    .map(|failure| format!("--- {}:\n{failure}", path.display()))
            })
            .collect::<Vec<_>>()
    });
    assert!(
        failures.is_empty(),
        "{} of the scripts fail:\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn the_ledger_lists_tests_that_exist() {
    // A script by its file name, or a case of `tests/limits.rs`, of
    // `tests/callers.rs` or of `tests/packages.rs`, each of which holds its
    // own entries.
    let scripts: Vec<String> = scripts().iter().map(|path| name_of(path)).collect();
    let ledger = Ledger::read();
    let unknown: Vec<&str> = ledger
        .tests()
        .filter(|test| {
            !test.starts_with("limits/")
                && !test.starts_with("callers/")
                && !test.starts_with("packages/")
                && !scripts.iter().any(|script| script == test)
        })
        .collect();
    assert!(unknown.is_empty(), "the ledger lists no script {unknown:?}");
}

#[test]
fn a_listed_script_is_held_to_its_recorded_failure() {
    use common::back_end::Output;
    use common::ledger::Failure;
    let ran = |outcome: Result<Option<&str>, &str>, console: &str| {
        Run::Ran(Output {
            outcome: outcome
                .map(|value| value.map(str::to_string))
                .map_err(str::to_string),
            console: console.to_string(),
        })
    };
    let ledger = Ledger::parse(
        "# a comment\nwrong.ts\tSUB-1\tresult\t2\t(nothing)\nthrows.ts\tSUB-2\tthrows\tcast failure\tx\\n\nnone.ts\tSUB-3\tresult\tundefined\t(nothing)\nprints.ts\tSUB-4\tresult\t0\ta\\nb\\n\nrejected.ts\tSUB-5\tcodegen\tclosure signature\nunloaded.ts\tSUB-6\tload\ttype mismatch\n",
    )
    .expect("a ledger");
    // An unlisted script passes, or fails the gate.
    assert_eq!(
        ledger.hold("plain.ts", &ran(Ok(Some("0")), ""), true),
        Ok(())
    );
    assert!(
        ledger
            .hold("plain.ts", &ran(Ok(Some("1")), ""), false)
            .is_err()
    );
    // A listed script gives its recorded failure: the whole run, its
    // outcome and what it prints.
    assert_eq!(
        ledger.hold("wrong.ts", &ran(Ok(Some("2")), ""), false),
        Ok(())
    );
    assert_eq!(
        ledger.hold(
            "throws.ts",
            &ran(Err("wasm: cast failure at 3"), "x\n"),
            false
        ),
        Ok(())
    );
    assert_eq!(ledger.hold("none.ts", &ran(Ok(None), ""), false), Ok(()));
    assert_eq!(
        ledger.hold("prints.ts", &ran(Ok(Some("0")), "a\nb\n"), false),
        Ok(())
    );
    assert_eq!(
        ledger.hold(
            "rejected.ts",
            &Run::Rejected("codegen: closure signature has 256 parameter slots".to_string()),
            false
        ),
        Ok(())
    );
    assert_eq!(
        ledger.hold(
            "unloaded.ts",
            &Run::Unloaded("type mismatch: expected (ref $type)".to_string()),
            false
        ),
        Ok(())
    );
    // One that passes fails the gate: the entry goes with the fix.
    let passes = ledger.hold("wrong.ts", &ran(Ok(Some("0")), ""), true);
    assert!(passes.is_err_and(|failure| failure.contains("remove its entry")));
    // So does another run than the recorded one: another outcome, at any
    // stage, or the recorded outcome with another console.
    for (test, run) in [
        ("wrong.ts", ran(Ok(Some("3")), "")),
        ("wrong.ts", ran(Err("cast failure"), "")),
        ("wrong.ts", ran(Ok(Some("2")), "unexpected\n")),
        ("throws.ts", ran(Err("RangeError"), "x\n")),
        ("throws.ts", ran(Err("cast failure"), "")),
        ("throws.ts", ran(Err("cast failure"), "x\ny\n")),
        ("none.ts", ran(Ok(Some("undefined!")), "")),
        ("prints.ts", ran(Ok(Some("0")), "a\n")),
        ("prints.ts", ran(Ok(Some("7")), "a\nb\n")),
        ("prints.ts", ran(Err("boom"), "a\nb\n")),
        (
            "rejected.ts",
            Run::Unloaded("closure signature".to_string()),
        ),
        ("rejected.ts", Run::Loaded),
        ("unloaded.ts", Run::Rejected("type mismatch".to_string())),
    ] {
        assert!(ledger.hold(test, &run, false).is_err(), "{test}: {run:?}");
    }
    // Our own refusal is never a recorded failure, listed or not.
    let refused = Run::Refused("STC0025".to_string());
    assert!(ledger.hold("wrong.ts", &refused, false).is_err());
    assert!(ledger.hold("rejected.ts", &refused, false).is_err());
    assert!(ledger.hold("plain.ts", &refused, false).is_err());
    assert!(!Failure::Codegen("STC0025".to_string()).is(&refused));
    // An entry names its issue and records its failure, a run's with what
    // it prints; a test is listed once.
    for text in [
        "a.ts\tto file\tresult\t1\t(nothing)\n",
        "a.ts\tSUB-1\tresult\t\t(nothing)\n",
        "a.ts\tSUB-1\tskipped\t1\n",
        "a.ts\tSUB-1\tresult\n",
        "a.ts\tSUB-1\tresult\t1\n",
        "a.ts\tSUB-1\tthrows\tboom\t\n",
        "a.ts\tSUB-1\tconsole\ta\\n\n",
        "a.ts\tSUB-1\tcodegen\tboom\t(nothing)\n",
        "a.ts\tSUB-1\tresult\t1\t(nothing)\na.ts\tSUB-2\tresult\t2\t(nothing)\n",
    ] {
        assert!(Ledger::parse(text).is_err(), "{text:?}");
    }
}
