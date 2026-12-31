//! `submilli-tsc check` (DEL-004, D-040) on the probe of
//! `docs/diagnostics.md` and on small projects. Since INT-011 (D-129) it
//! checks in `submilli` mode with the runtime's declarations, as the API
//! does: the expected text is the pinned checker's `--noEmit --pretty false`
//! output on the same files with `submilli` mode's options and library (the
//! fork point's `tsgo` printed the same bytes with its own library, where
//! that library does not matter), then Submilli's own errors, of the rules
//! and of the lowering (INT-098, D-1780); the JSON is the same diagnostics in
//! the fields `check` documents. On a single file the diagnostics are the
//! API's: each single-file test also runs `assert_api_agrees`.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use submilli_front_end::{FileId, Severity, Span};
use submilli_tsc::{Feature, Features};

/// The probe of `docs/diagnostics.md` ("Today's output, and the target").
const PROBE: &str = r#"interface User { id: number; name: string; email?: string }
const users: User[] = [{ id: 1, name: "a" }];
users.pussh({ id: 2, name: "b" });
const n = users.lenght;
const u: User = { id: 3, nme: "c" };
function greet(user: User, loud: boolean): string { return user.name; }
greet(users[0]);
let total: number;
const s = "abc".toUppercase();
const m = new Map<string, number>();
m.add("x", 1);
const r: string = users.find(x => x.id === 1).name;
const x = [1, , 3];
async function f() { await 1; }
"#;

const PROBE_TEXT: &str = "\
probe.ts(3,7): error TS2551: Property 'pussh' does not exist on type 'User[]'. Did you mean 'push'?
probe.ts(4,17): error TS2551: Property 'lenght' does not exist on type 'User[]'. Did you mean 'length'?
probe.ts(5,26): error TS2561: Object literal may only specify known properties, but 'nme' does not exist in type 'User'. Did you mean to write 'name'?
probe.ts(7,1): error TS2554: Expected 2 arguments, but got 1.
probe.ts(9,17): error TS2551: Property 'toUppercase' does not exist on type '\"abc\"'. Did you mean 'toUpperCase'?
probe.ts(11,3): error TS2339: Property 'add' does not exist on type 'Map<string, number>'.
probe.ts(12,19): error TS2532: Object is possibly 'undefined'.
";

/// A new directory with `files` (relative path, text).
fn project(files: &[(&str, &str)]) -> PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "submilli-tsc-{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the dir");
    for (name, text) in files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("create the dir");
        std::fs::write(path, text).expect("write a file");
    }
    dir
}

/// Runs `submilli-tsc` with `args` in `dir`.
fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_submilli-tsc"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run submilli-tsc")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8 output")
}

/// One diagnostic as the CLI and the API both give it: the severity, the
/// range in the checked file (`None` elsewhere: in the library, or no
/// file), the message, the flattened chain and help, and the related
/// locations as (range, message).
type Compared = (
    String,
    Option<(u64, u64)>,
    String,
    Vec<String>,
    Vec<(Option<(u64, u64)>, String)>,
);

/// The range of a CLI JSON `span` when it is in `file`.
fn cli_range(span: &serde_json::Value, file: &str) -> Option<(u64, u64)> {
    (span["file"] == file).then(|| {
        (
            span["start"].as_u64().expect("a start"),
            span["end"].as_u64().expect("an end"),
        )
    })
}

/// Asserts that `submilli-tsc check --json <file>` in `dir` gives the
/// diagnostics the API gives for the file's text as a script
/// (`typecheck_to_typed_ast`), but for the rule of a script (STC0032), as
/// the command line's files are modules that import each other (D-149). The
/// file must be ASCII, so that the pin's offsets are the API's byte offsets.
fn assert_api_agrees(dir: &Path, file: &str) {
    let source = std::fs::read_to_string(dir.join(file)).expect("the file");
    assert!(source.is_ascii(), "{file}");
    let output = run(dir, &["check", "--json", file]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON output");
    assert_eq!(json["schema"], 1, "{file}");
    // The texts of a list of objects (the chain's `message`, the help's
    // `text`), as the projection writes them into the contract's `help`.
    let strings = |value: &serde_json::Value, field: &str| -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .map(|entry| entry[field].as_str().expect("a string").to_string())
            .collect()
    };
    let cli: Vec<Compared> = json["diagnostics"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|diagnostic| {
            let mut help = strings(&diagnostic["chain"], "message");
            help.extend(strings(&diagnostic["help"], "text"));
            (
                diagnostic["severity"]
                    .as_str()
                    .expect("a severity")
                    .to_string(),
                cli_range(&diagnostic["span"], file),
                diagnostic["message"]
                    .as_str()
                    .expect("a message")
                    .to_string(),
                help,
                diagnostic["related"]
                    .as_array()
                    .expect("a list")
                    .iter()
                    .map(|related| {
                        (
                            cli_range(&related["span"], file),
                            related["message"].as_str().expect("a message").to_string(),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    let script = FileId(0);
    let range =
        |span: Span| (span.file == script).then(|| (u64::from(span.start), u64::from(span.end)));
    // (With the features of the build, as the command line has them.)
    let diagnostics = match common::check_script_with(Features::BUILT, &source, script) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(script),
    };
    let api: Vec<Compared> = diagnostics
        .iter()
        .filter(|diagnostic| !SCRIPT_RULES.contains(&diagnostic.message.as_str()))
        .map(|diagnostic| {
            (
                match diagnostic.severity {
                    Severity::Error => "error".to_string(),
                    Severity::Warning => "warning".to_string(),
                },
                range(diagnostic.span),
                diagnostic.message.clone(),
                diagnostic.help.clone(),
                diagnostic
                    .notes
                    .iter()
                    .map(|(span, message)| (range(*span), message.clone()))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(cli, api, "{file}: {source}");
    assert_eq!(
        output.status.code(),
        Some(i32::from(
            api.iter().any(|(severity, ..)| severity == "error")
        )),
        "{file}"
    );
}

/// TypeScript's part of the output of `check --pin`: what is before the first
/// of Submilli's own diagnostics.
fn typescripts(stdout: &str) -> &str {
    let mut at = 0;
    for line in stdout.split_inclusive('\n') {
        if line.contains(": error STC") || line.contains(": warning STC") {
            break;
        }
        at += line.len();
    }
    &stdout[..at]
}

/// The messages of a script's rules (STC0032).
const SCRIPT_RULES: [&str; 1] = ["`declare` is not allowed in a script"];

// DIA-001: the probe in each output, against its golden: the text
// renderer (the default), the versioned JSON and the pin's form. The
// related locations of the runtime's declarations show their excerpts.
#[test]
fn check_renders_the_probe_in_each_output() {
    // (Without the probe's `async` function, whose errors depend on the
    // features of the build.)
    let (probe, _) = PROBE.split_once("async").expect("the last line");
    let dir = project(&[("probe.ts", probe)]);
    for (args, golden) in [
        (
            &["check", "probe.ts"][..],
            include_str!("goldens/probe.txt"),
        ),
        (
            &["check", "--json", "probe.ts"][..],
            include_str!("goldens/probe.json"),
        ),
        (
            &["check", "--pin", "probe.ts"][..],
            include_str!("goldens/probe.pin.txt"),
        ),
    ] {
        let output = run(&dir, args);
        assert_eq!(text(&output.stdout), golden, "{args:?}");
        assert_eq!(text(&output.stderr), "", "{args:?}");
        assert_eq!(output.status.code(), Some(1), "{args:?}");
    }
    assert_eq!(
        typescripts(include_str!("goldens/probe.pin.txt")),
        PROBE_TEXT
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_prints_the_probe_diagnostics_as_the_pin_does() {
    let dir = project(&[("probe.ts", PROBE)]);
    let output = run(&dir, &["check", "--pin", "probe.ts"]);
    assert_eq!(typescripts(&text(&output.stdout)), PROBE_TEXT);
    assert_eq!(text(&output.stderr), "");
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "probe.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_prints_json_with_the_spans_chain_and_related_locations() {
    let dir = project(&[
        ("probe.ts", PROBE),
        (
            "chain.ts",
            "const v: { a: { b: number } } = { a: { b: \"x\" } };\n",
        ),
    ]);
    let output = run(&dir, &["check", "--json", "probe.ts", "chain.ts"]);
    assert_eq!(output.status.code(), Some(1));
    let json = text(&output.stdout);
    assert!(
        json.starts_with("{\"schema\":1,\"diagnostics\":[{\"code\":\"TS2322\""),
        "{json}"
    );
    assert!(json.ends_with("]}\n"), "{json}");
    // The first probe diagnostic: TS2551 at line 3, column 7, bytes 112 to
    // 117, with the related location of `push` in the prelude's `Array`,
    // which the global file of the rendered library declares.
    assert!(
        json.contains(
            "{\"code\":\"TS2551\",\"severity\":\"error\",\"span\":{\"file\":\"probe.ts\",\"start\":112,\"end\":117},\"start\":{\"line\":3,\"column\":7},\"end\":{\"line\":3,\"column\":12},\"message\":\"Property 'pussh' does not exist on type 'User[]'. Did you mean 'push'?\",\"chain\":[],\"related\":[{\"span\":{\"file\":\"submilli:///declarations/submilli.globals.d.ts\""
        ),
        "{json}"
    );
    // A message with quotes, escaped.
    assert!(
        json.contains("\"message\":\"Property 'toUppercase' does not exist on type '\\\"abc\\\"'. Did you mean 'toUpperCase'?\""),
        "{json}"
    );
    // This TS2322 elaborates through its related location.
    assert!(
        json.contains("\"code\":\"TS2322\",\"severity\":\"error\",\"span\":{\"file\":\"chain.ts\",\"start\":39,\"end\":40},\"start\":{\"line\":1,\"column\":40},\"end\":{\"line\":1,\"column\":41},\"message\":\"Type 'string' is not assignable to type 'number'.\",\"chain\":[],\"related\":[{\"span\":{\"file\":\"chain.ts\",\"start\":16,\"end\":17},\"start\":{\"line\":1,\"column\":17},\"end\":{\"line\":1,\"column\":18},\"message\":\"The expected type comes from property 'b' which is declared here on type '{ b: number; }'\"}],\"help\":[{\"kind\":\"note\",\"text\":\"give a value of the type `number`, or declare the place to take `string` too\"}],\"rule\":null}"),
        "{json}"
    );
    assert_eq!(json.matches("\"code\":\"TS").count(), 8, "{json}");
    assert_api_agrees(&dir, "probe.ts");
    assert_api_agrees(&dir, "chain.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A relation error whose message chain has two levels: the pin's text and
/// the text renderer indent each level, and the JSON gives each entry its
/// depth, in pre-order.
#[test]
fn check_flattens_a_message_chain_in_json() {
    let dir = project(&[(
        "c.ts",
        "let a: { x: { y: number } } = { x: { y: 1 } };\nlet b: { x: { y: string } } = a;\n",
    )]);
    let output = run(&dir, &["check", "--pin", "c.ts"]);
    assert_eq!(
        text(&output.stdout),
        "c.ts(2,5): error TS2322: Type '{ x: { y: number; }; }' is not assignable to type '{ x: { y: string; }; }'.\n  The types of 'x.y' are incompatible between these types.\n    Type 'number' is not assignable to type 'string'.\n"
    );
    let output = run(&dir, &["check", "--json", "c.ts"]);
    assert_eq!(
        text(&output.stdout),
        "{\"schema\":1,\"diagnostics\":[{\"code\":\"TS2322\",\"severity\":\"error\",\"span\":{\"file\":\"c.ts\",\"start\":51,\"end\":52},\"start\":{\"line\":2,\"column\":5},\"end\":{\"line\":2,\"column\":6},\"message\":\"Type '{ x: { y: number; }; }' is not assignable to type '{ x: { y: string; }; }'.\",\"chain\":[{\"depth\":1,\"message\":\"The types of 'x.y' are incompatible between these types.\"},{\"depth\":2,\"message\":\"Type 'number' is not assignable to type 'string'.\"}],\"related\":[],\"help\":[{\"kind\":\"field_diff\",\"missing\":[],\"extra\":[],\"mismatched\":[{\"name\":\"x\",\"expected\":\"{ y: string; }\",\"actual\":\"{ y: number; }\"}],\"text\":\"`x`: expected `{ y: string; }`, got `{ y: number; }`\"}],\"rule\":null}]}\n"
    );
    let output = run(&dir, &["check", "c.ts"]);
    assert_eq!(
        text(&output.stdout),
        "error[TS2322]: Type '{ x: { y: number; }; }' is not assignable to type '{ x: { y: string; }; }'.\n\
         \x20 The types of 'x.y' are incompatible between these types.\n\
         \x20   Type 'number' is not assignable to type 'string'.\n\
         \x20--> c.ts:2:5\n\
         \x20 |\n\
         1 | let a: { x: { y: number } } = { x: { y: 1 } };\n\
         2 | let b: { x: { y: string } } = a;\n\
         \x20 |     ^\n\
         3 | \n\
         \x20 |\n\
         help: `x`: expected `{ y: string; }`, got `{ y: number; }`\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "c.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// I-054 (DIA-001): a span is a byte offset of the file as written, where
// each U+FDD0 is 3 bytes (the program's port form writes it twice; the
// base gave 32..33 here, counting 6 each), and the column counts UTF-16.
#[test]
fn check_gives_byte_offsets_of_the_files_text() {
    let source = "const s = \"\u{FDD0}\u{FDD0}\"; const n: number = \"x\";\n";
    let dir = project(&[("a.ts", source)]);
    let output = run(&dir, &["check", "--json", "a.ts"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON output");
    let diagnostic = &json["diagnostics"][0];
    assert_eq!(diagnostic["code"], "TS2322");
    let start = source.find("n: number").expect("the name");
    assert_eq!(
        diagnostic["span"]["start"].as_u64(),
        u64::try_from(start).ok()
    );
    assert_eq!(
        diagnostic["span"]["end"].as_u64(),
        u64::try_from(start + 1).ok()
    );
    assert_eq!(diagnostic["start"]["column"], 23);
    let output = run(&dir, &["check", "a.ts"]);
    assert!(
        text(&output.stdout).starts_with(
            "error[TS2322]: Type 'string' is not assignable to type 'number'.\n --> a.ts:1:23\n"
        ),
        "{}",
        text(&output.stdout)
    );
    assert_api_agrees_on_text(source, &json);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The API's spans of `source` as a script, the same as the command
/// line's `json`.
fn assert_api_agrees_on_text(source: &str, json: &serde_json::Value) {
    let (_, diagnostics) = common::typecheck_to_typed_ast(source, FileId(0));
    let api: Vec<(u64, u64)> = diagnostics
        .iter()
        .map(|diagnostic| {
            (
                u64::from(diagnostic.span.start),
                u64::from(diagnostic.span.end),
            )
        })
        .collect();
    let cli: Vec<(u64, u64)> = json["diagnostics"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|diagnostic| {
            (
                diagnostic["span"]["start"].as_u64().expect("a start"),
                diagnostic["span"]["end"].as_u64().expect("an end"),
            )
        })
        .collect();
    assert_eq!(cli, api, "{source}");
}

#[test]
fn check_of_a_clean_file_prints_nothing_and_exits_0() {
    let dir = project(&[
        ("a.ts", "export const a: number = 1;\n"),
        (
            "b.ts",
            "import { a } from \"./a\";\nexport const b = a + 1;\n",
        ),
    ]);
    let output = run(&dir, &["check", "--pin", "b.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
    let output = run(&dir, &["check", "--json", "b.ts"]);
    assert_eq!(text(&output.stdout), "{\"schema\":1,\"diagnostics\":[]}\n");
    assert_eq!(output.status.code(), Some(0));
    let output = run(&dir, &["check", "b.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A function of another file that only reads its parameter is known as one of the
/// same file is (PRF-367), in either order of the files; one that writes keeps the
/// row's error.
#[test]
fn check_knows_what_a_function_of_another_file_only_reads() {
    let dir = project(&[
        (
            "b.ts",
            "export function show(p: { v: string | number }): string { return `${p.v}`; }\nexport function clear(p: { v: string | number }): void { p.v = \"\"; }\n",
        ),
        (
            "a.ts",
            "import { show, clear as empty } from \"./b\";\nexport function reads(s: { v: number }): string { return show(s); }\nexport function writes(s: { v: number }): void { empty(s); }\n",
        ),
    ]);
    for files in [["a.ts", "b.ts"], ["b.ts", "a.ts"]] {
        let output = run(&dir, &["check", "--json", files[0], files[1]]);
        let found: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
        let found: Vec<(&str, u64)> = found["diagnostics"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|one| {
                (
                    one["rule"].as_str().unwrap_or_default(),
                    one["start"]["line"].as_u64().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(found, [("writable-member-invariance", 3)], "{files:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two files that import each other: the function of the one that is not checked yet
/// may write, and asking of it checks nothing of its body early.
#[test]
fn check_does_not_walk_a_function_of_a_file_that_is_not_checked_yet() {
    let dir = project(&[
        (
            "a.ts",
            "import { h } from \"./b\";\nexport type W = { v: string | number };\nexport function use(s: { v: number }): void { h(s); }\n",
        ),
        (
            "b.ts",
            "import type { W } from \"./a\";
function take(x: { a: number | string }, w: W): void { console.log(x.a, w.v); }
export function h(p: W): void { const o = { a: 1 }; take(o, p); const t = [1, 2].reduce((acc, n) => { const q = [p].map((e) => e.v); return acc + n + q.length; }, 0); console.log(t); }
",
        ),
    ]);
    for (files, is_told) in [(["a.ts", "b.ts"], true), (["b.ts", "a.ts"], false)] {
        let output = run(&dir, &["check", "--json", files[0], files[1]]);
        let found: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
        let codes: Vec<&str> = found["diagnostics"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|one| one["code"].as_str())
            .collect();
        assert!(codes.contains(&"STC0029"), "{files:?}: {codes:?}");
        assert!(!codes.contains(&"STC0025"), "{files:?}: {codes:?}");
        assert_eq!(!codes.contains(&"TS2345"), is_told, "{files:?}: {codes:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_tells_a_program_again_what_its_first_check_guessed() {
    // Row `object-assign-record-source` (D-1686): what `r`'s text reads is told by
    // the type of a call, which the first check does not know there yet.
    let source = |written: &str| {
        format!(
            "const m: Record<string, number> = {{ y: 6, x1: 3 }};
const r = Object.assign({{ z: \"a\" as string | number }}, m);
function first(a: string, n: number) {{ if (n < 0) {{ return 5; }} r[a] = [{written}].map((e) => e)[0] ?? 1; return r[`x${{a}}`]; }}
const v: number = first(\"1\", 1); console.log(v);
"
        )
    };
    let dir = project(&[("a.ts", &source("r[`x${a}`]")), ("b.ts", &source("r[a]"))]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
    let output = run(&dir, &["check", "--pin", "b.ts"]);
    assert_eq!(
        text(&output.stdout),
        "b.ts(4,7): error TS2322: Type 'string | number' is not assignable to type 'number'.\n  Type 'string' is not assignable to type 'number'.\n"
    );
    assert_api_agrees(&dir, "a.ts");
    assert_api_agrees(&dir, "b.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_pin_prints_the_stc_errors_by_file_and_position_after_the_pins() {
    // As before DIA-001: an STC0027 that a pin error follows from (D-821)
    // still prints in place among the STC errors, by position.
    let dir = project(&[(
        "a.ts",
        "globalThis;\nSymbol(\"x\");\nconst s: string = 1;\n",
    )]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    let help = "  help: the runtime has no such global; the type checker declares it for its own use only\n";
    // (Where the build has no symbols, their feature's error is the one.)
    let symbol = if Features::BUILT.has(Feature::Symbols) {
        format!("a.ts(2,1): error STC0027: `Symbol` is not available in Submilli\n{help}")
    } else {
        "a.ts(2,1): error STC0019: Symbols and symbol index signatures are deferred in this language profile.\n  \
         help: this build of the compiler has the Cargo feature `symbols` off: the runtime does not run symbols yet (`docs/divergences.md` §3)\n  \
         help: use string keys; `iterator()` replaces `Symbol.iterator`\n"
            .to_string()
    };
    assert_eq!(
        text(&output.stdout),
        format!(
            "a.ts(2,1): error TS2349: This expression is not callable.\n  \
             Type 'SymbolConstructor' has no call signatures.\n\
             a.ts(3,7): error TS2322: Type 'number' is not assignable to type 'string'.\n\
             a.ts(1,1): error STC0027: `globalThis` is not available in Submilli\n{help}\
             {symbol}"
        )
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_prints_types_in_full_up_to_a_bound() {
    use std::fmt::Write as _;
    // D-827: types that double at each declaration, named by 40 errors.
    // Each message would print its type up to the pin's cutoff of
    // 1,000,000 characters (80 MB in all); past 1 MiB printed in full, the
    // checker prints at the pin's default length.
    let mut source = String::from("export const a0 = { p: 1, q: \"s\" };\n");
    for i in 1..=20 {
        let _ = writeln!(
            source,
            "export const a{i} = {{ x: a{}, y: a{} }};",
            i - 1,
            i - 1
        );
    }
    for k in 0..40 {
        let _ = writeln!(source, "export const n{k}: number = a20;");
    }
    let dir = project(&[("a.ts", source.as_str())]);
    let started = std::time::Instant::now();
    let output = run(&dir, &["check", "--json", "a.ts"]);
    let elapsed = started.elapsed();
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let sizes: Vec<usize> = json["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == "TS2322")
        .map(|d| d["message"].as_str().unwrap().len())
        .collect();
    assert_eq!(sizes.len(), 40);
    // The first names its type in full, to the pin's cutoff; the last at
    // the default length.
    assert!(sizes[0] > 100_000, "{sizes:?}");
    assert!(sizes[39] < 1_000, "{sizes:?}");
    assert!(
        output.stdout.len() < 8 << 20,
        "{} bytes",
        output.stdout.len()
    );
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_locates_diagnostics_by_the_bytes_of_a_file_that_is_not_utf8() {
    // Two bytes that are not UTF-8 on line 1: the pin counts each as one
    // byte and one column, and so do the spans, the positions and the
    // excerpt (one `?` each).
    let dir = project(&[]);
    let mut bytes = b"export const s: string = \"".to_vec();
    bytes.extend_from_slice(&[0xff, 0xfe]);
    bytes.extend_from_slice(b"\";\nexport const n: number = \"x\";\n");
    std::fs::write(dir.join("a.ts"), &bytes).unwrap();
    let start = bytes.windows(3).position(|w| w == b"n: ").unwrap() as u64;
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert!(
        text(&output.stdout).starts_with("a.ts(2,14): error TS2322:"),
        "{}",
        text(&output.stdout)
    );
    let output = run(&dir, &["check", "--json", "a.ts"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostic = &json["diagnostics"][0];
    assert_eq!(diagnostic["span"]["start"].as_u64(), Some(start));
    assert_eq!(diagnostic["start"]["line"].as_u64(), Some(2));
    assert_eq!(diagnostic["start"]["column"].as_u64(), Some(14));
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "error[TS2322]: Type 'string' is not assignable to type 'number'.\n --> a.ts:2:14\n  |\n1 | export const s: string = \"??\";\n2 | export const n: number = \"x\";\n  |              ^\n3 | \n  |\nhelp: give a value of the type `number`, or declare the place to take `string` too\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_reports_a_missing_file_as_the_pin_does() {
    let dir = project(&[]);
    let output = run(&dir, &["check", "--pin", "missing.ts"]);
    assert_eq!(
        text(&output.stdout),
        "error TS6053: File 'missing.ts' not found.\n  The file is in the program because:\n    Root file specified for compilation\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let output = run(&dir, &["check", "--json", "missing.ts"]);
    assert_eq!(
        text(&output.stdout),
        "{\"schema\":1,\"diagnostics\":[{\"code\":\"TS6053\",\"severity\":\"error\",\"span\":null,\"start\":null,\"end\":null,\"message\":\"File 'missing.ts' not found.\",\"chain\":[{\"depth\":1,\"message\":\"The file is in the program because:\"},{\"depth\":2,\"message\":\"Root file specified for compilation\"}],\"related\":[],\"help\":[],\"rule\":null}]}\n"
    );
    // A diagnostic of no file has no excerpt.
    let output = run(&dir, &["check", "missing.ts"]);
    assert_eq!(
        text(&output.stdout),
        "error[TS6053]: File 'missing.ts' not found.\n  The file is in the program because:\n    Root file specified for compilation\n --> <compiler>\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_command_line_it_cannot_read_exits_2_with_the_usage() {
    let dir = project(&[]);
    for args in [
        &[][..],
        &["build", "a.ts"],
        &["check"],
        &["check", "--pin", "--pretty", "a.ts"],
        &["check", "--json", "--pin", "a.ts"],
    ] {
        let output = run(&dir, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(text(&output.stdout), "", "{args:?}");
        assert!(
            text(&output.stderr)
                .ends_with("usage: submilli-tsc check <paths>... [--json | --pin]\n"),
            "{args:?}: {}",
            text(&output.stderr)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-008 (D-046): a `.tsx` file never enters a program. A `.tsx` root is
// an unsupported extension (TS6054, whose list has no `.tsx`), and, as
// with any program diagnostic, `check` then reports no semantic errors.
// The base reported TS7026 and TS17004 for the JSX and TS2322 for `b.ts`.
#[test]
fn check_rejects_a_tsx_root_file() {
    let dir = project(&[
        ("a.tsx", "const x = <div />;\n"),
        ("b.ts", "export const y: number = \"s\";\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "a.tsx", "b.ts"]);
    assert_eq!(
        text(&output.stdout),
        "error TS6054: File 'a.tsx' has an unsupported extension. The only supported extensions are '.ts', '.d.ts', '.cts', '.d.cts', '.mts', '.d.mts'.\n  The file is in the program because:\n    Root file specified for compilation\n"
    );
    assert_eq!(text(&output.stderr), "");
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "b.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-010 (R-13): a JavaScript file never enters a program. A root is the
// pin's TS6504 for an unset `allowJs`, and an import stays out as the pin
// leaves it without `allowJs`: `c.js` is resolved, and strict mode reports
// TS7016. The base printed the same.
#[test]
fn check_rejects_a_js_root_file() {
    for name in ["a.js", "a.jsx", "a.mjs", "a.cjs"] {
        let dir = project(&[
            (name, "export const a = 1;\n"),
            ("b.ts", "export const y: number = \"s\";\n"),
        ]);
        let output = run(&dir, &["check", "--pin", name, "b.ts"]);
        assert_eq!(
            text(&output.stdout),
            format!(
                "error TS6504: File '{name}' is a JavaScript file. Did you mean to enable the 'allowJs' option?\n  The file is in the program because:\n    Root file specified for compilation\n"
            )
        );
        assert_eq!(output.status.code(), Some(1));
        assert_api_agrees(&dir, "b.ts");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn check_does_not_load_an_imported_js_file() {
    // Since INT-003 (I-053) `./c` names the module `c`, the file `c.ts`,
    // only: `c.js` is not found (the pin's TS7016 for it is `pin` mode's,
    // `boundary::tests`).
    let dir = project(&[
        ("i.ts", "import { c } from \"./c\";\nexport const d = c;\n"),
        ("c.js", "export const c: number = \"x\";\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "i.ts"]);
    assert_eq!(
        text(&output.stdout),
        "i.ts(1,19): error TS2307: Cannot find module './c' or its corresponding type declarations.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-010 (R-13): TypeScript keeps its expando assignments, which share the
// binder path of the deleted JS ones; `require`, `module` and `this` get no
// JS meaning. The base printed the same.
#[test]
fn check_keeps_typescript_expandos() {
    let dir = project(&[(
        "e.ts",
        "function f() {}\nf.x = 1;\nconst g = () => 1;\ng.y = 2;\n\
         const n: number = f.x + g.y;\nconst bad: string = g.y;\n\
         const z = require(\"./c\");\nmodule.exports = 1;\nexport {};\n",
    )]);
    let output = run(&dir, &["check", "--pin", "e.ts"]);
    let stdout = text(&output.stdout);
    let codes: Vec<&str> = typescripts(&stdout)
        .lines()
        .filter_map(|line| line.split(": error ").nth(1))
        .filter_map(|rest| rest.split(':').next())
        .collect();
    assert_eq!(codes, ["TS2322", "TS2591", "TS2591"], "{stdout}");
    assert_api_agrees(&dir, "e.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-010 (R-13): a JSON file keeps the synthetic default rule it shared
// with JS files; since INT-003 (I-053) no Submilli program imports one, so
// the rule is `pin` mode's (`boundary::tests`), and `./d.json` names the
// module `d.json`, the file `d.json.ts`.
#[test]
fn check_imports_no_json_file() {
    let dir = project(&[
        (
            "i.ts",
            "import d from \"./d.json\";\nexport const x: number = d.a;\n",
        ),
        ("d.json", "{ \"__esModule\": true, \"a\": 1 }\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "i.ts"]);
    assert_eq!(
        text(&output.stdout),
        "i.ts(1,15): error TS2307: Cannot find module './d.json' or its corresponding type declarations.\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-009 (R-12, D-047): the parser keeps decorators and the checker does
// not read them: no decorator expression or target gives a diagnostic, and
// where a decorator stands matters only as the next test shows. The rest
// of the file is checked as before.
#[test]
fn check_does_not_check_decorators() {
    let dir = project(&[(
        "a.ts",
        "@missing @other() class A<T> {\n\
         \x20   @missing<string>(1) m(@missing p: number) {}\n\
         \x20   @missing x = 1;\n\
         \x20   @missing accessor y = 2;\n\
         \x20   @missing get g() { return 1; }\n\
         \x20   @missing set g(v) {}\n\
         \x20   @missing static {}\n\
         }\n\
         @((): number => \"s\") class B {}\n\
         @missing enum E {}\n\
         @missing function f(@missing p: number) {}\n\
         @missing const c = (@missing class {});\n\
         export @missing class D {}\n\
         @missing export class F {}\n\
         export const z: number = \"s\";\n",
    )]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        typescripts(&text(&output.stdout)),
        "a.ts(15,14): error TS2322: Type 'string' is not assignable to type 'number'.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-009 (D-047): a decorator stays an entry of the modifier list, so a
// check that a list is absent still sees it. The base reported TS1206.
#[test]
fn check_counts_a_decorator_where_no_modifier_may_stand() {
    let dir = project(&[("a.ts", "@dec export {};\n")]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        typescripts(&text(&output.stdout)),
        "a.ts(1,1): error TS1193: An export declaration cannot have modifiers.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-009: a decorator that decorates nothing is a missing declaration,
// which the checker has no more to do for: only the parser reports it.
#[test]
fn check_reports_a_dangling_decorator_once() {
    let dir = project(&[("a.ts", "@missing\n")]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(1,9): error TS1146: Declaration expected.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-008 (D-046): `c.tsx` is not added to the program, and its type error
// is not reported. Since INT-003 (I-053) `./c` names `c.ts` only (the pin's
// TS6142 for `c.tsx` is `pin` mode's, `boundary::tests`).
#[test]
fn check_does_not_load_an_imported_tsx_file() {
    let dir = project(&[
        ("i.ts", "import { c } from \"./c\";\nexport const d = c;\n"),
        ("c.tsx", "export const c: number = \"x\";\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "i.ts"]);
    assert_eq!(
        text(&output.stdout),
        "i.ts(1,19): error TS2307: Cannot find module './c' or its corresponding type declarations.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-011 (D-049): the compiler reads no configuration file. A `tsconfig.json`
// beside the root that would turn `strict` off, or that is not even JSON,
// changes nothing.
#[test]
fn check_reads_no_configuration_file() {
    for config in ["{\"compilerOptions\":{\"strict\":false}}\n", "not json\n"] {
        let dir = project(&[
            ("a.ts", "export function f(x) { return x; }\n"),
            ("tsconfig.json", config),
        ]);
        let output = run(&dir, &["check", "--pin", "a.ts"]);
        assert_eq!(
            text(&output.stdout),
            "a.ts(1,19): error TS7006: Parameter 'x' implicitly has an 'any' type.\n"
        );
        assert_eq!(output.status.code(), Some(1));
        assert_api_agrees(&dir, "a.ts");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// DEL-011 (D-025): the checker runs at the newest language level, so no
// syntax here needs a target; each line is an error below some target. The
// one error is the library's: the runtime has no `Promise` (INT-011), and
// the pin's text still suggests its `lib` option (I-028).
#[test]
fn check_runs_at_the_newest_language_level() {
    let dir = project(&[(
        "a.ts",
        "export const big = 2n ** 3n;\nexport const set = /[a]/v;\nexport const dup = /(?<y>a)|(?<y>b)/;\nexport const mod = /(?i:a)/;\nexport class A { static name = \"a\"; }\nexport const n = await Promise.resolve(1);\n",
    )]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        typescripts(&text(&output.stdout)),
        "a.ts(6,24): error TS2583: Cannot find name 'Promise'. Do you need to change your target library? Try changing the 'lib' compiler option to 'es2015' or later.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-011 (D-025): `useDefineForClassFields` follows the language level, so a
// property initializer cannot read a parameter property.
#[test]
fn check_defines_class_fields() {
    let dir = project(&[(
        "a.ts",
        "export class A {\n  x = this.y;\n  constructor(public y: number) {}\n}\n",
    )]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(2,12): error TS2729: Property 'y' is used before its initialization.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-011 (D-049): `module` is ESNext, so the CommonJS forms are the pin's
// errors for an ES module target, while a `.cts` file still has the CommonJS
// format.
#[test]
fn check_treats_modules_as_es_modules() {
    let dir = project(&[
        ("b.ts", "export const b = 1;\n"),
        ("a.ts", "import b = require(\"./b\");\nexport = b;\n"),
        ("c.cts", "import b = require(\"./b\");\nexport = b;\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "a.ts", "c.cts"]);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("a.ts(1,1): error TS1202:"), "{stdout}");
    assert!(stdout.contains("a.ts(2,1): error TS1203:"), "{stdout}");
    assert!(!stdout.contains("c.cts(2,1): error TS1203:"), "{stdout}");
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-011 (D-049): an unknown lib name is still TS2727, with the pin's
// suggestion. A known name names a file of the library directory, which
// the runtime's declarations do not have, and the pin loads nothing for it
// and reports nothing (INT-011; I-050 decides directives in `submilli`
// mode).
#[test]
fn check_keeps_lib_references() {
    let dir = project(&[(
        "a.ts",
        "/// <reference lib=\"es2015.core\" />\n/// <reference lib=\"es2015.cor\" />\nexport {};\n",
    )]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(2,21): error TS2727: Cannot find lib definition for 'es2015.cor'. Did you mean 'es2015.core'?\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011 (D-129): the library is the runtime's declarations, as the API
// checks with them (INT-002): the acceptance script of INT-002, which uses
// `console`, `Math`, `Map`, `Temporal`, `JSON`, `assert` and two
// standard-library imports, checks clean. The base reported TS2307 for both
// imports and TS2304 for `assert`.
#[test]
fn check_uses_the_runtimes_declarations() {
    let dir = project(&[(
        "s.ts",
        r#"import { readText } from "submilli:fs";
import * as http from "submilli:http";
const counts = new Map<string, number>();
counts.set("a", Math.max(1, Math.abs(-2)));
const now: Temporal.Instant = Temporal.Now.instant();
const date = Temporal.PlainDate.from("2026-11-08");
const text: string = JSON.stringify({ at: now.toString(), day: date.day });
const parsed: unknown = JSON.parse(text);
const body: string = readText("notes.txt");
const response = http.get("https://example.com");
console.log(counts.get("a"), parsed, body.length, response.status);
assert(counts.size === 1, "one count");
"#,
    )]);
    let output = run(&dir, &["check", "--pin", "s.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(text(&output.stderr), "");
    assert_eq!(output.status.code(), Some(0));
    assert_api_agrees(&dir, "s.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011: no TypeScript library is loaded: what only `lib.*.d.ts` declares
// (the DOM, `Promise`, a `lib.es5` member) is not found. The base found all
// three in `lib.esnext.full.d.ts`.
#[test]
fn check_loads_no_typescript_library() {
    let dir = project(&[(
        "a.ts",
        "export const w = window;\nexport const p = Promise.resolve(1);\nexport const s = \"a\".toLocaleUpperCase();\n",
    )]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    let stdout = text(&output.stdout);
    let codes: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.split(": error ").nth(1))
        .filter_map(|rest| rest.split(':').next())
        .collect();
    assert_eq!(codes, ["TS2304", "TS2583", "TS2339"], "{stdout}");
    assert!(!stdout.contains("bundled:"), "{stdout}");
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011 (row `absent-globals`, D-106): a name only the checker may use is
// STC0027 after the pin's diagnostics, with its help, in the text and the
// JSON, in every file of the program (here an imported one too), and it
// makes the check fail. The base reported nothing for `Function`.
#[test]
fn check_reports_names_only_the_checker_may_use() {
    let dir = project(&[
        (
            "a.ts",
            "import { g } from \"./b\";\nconst f: Function = g;\nconst n: number = \"s\";\nexport {};\n",
        ),
        ("b.ts", "export const g = () => globalThis;\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(3,7): error TS2322: Type 'string' is not assignable to type 'number'.\n\
         a.ts(2,10): error STC0027: `Function` is not available in Submilli\n\
         \x20 help: the runtime has no such global; the type checker declares it for its own use only\n\
         b.ts(1,24): error STC0027: `globalThis` is not available in Submilli\n\
         \x20 help: the runtime has no such global; the type checker declares it for its own use only\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let output = run(&dir, &["check", "--json", "b.ts"]);
    assert_eq!(
        text(&output.stdout),
        "{\"schema\":1,\"diagnostics\":[{\"code\":\"STC0027\",\"severity\":\"error\",\"span\":{\"file\":\"b.ts\",\"start\":23,\"end\":33},\"start\":{\"line\":1,\"column\":24},\"end\":{\"line\":1,\"column\":34},\"message\":\"`globalThis` is not available in Submilli\",\"chain\":[],\"related\":[],\"help\":[{\"kind\":\"note\",\"text\":\"the runtime has no such global; the type checker declares it for its own use only\"}],\"rule\":\"absent-globals\"}]}\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "b.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-013 (row `prelude-import-noop`): an export list naming a forgiven
// prelude import is STC0033, naming the file's module (its path below its
// root, D-139).
#[test]
fn check_reports_an_export_of_a_forgiven_prelude_import() {
    let dir = project(&[(
        "a.ts",
        "import { Temporal } from \"temporal\";\nexport { Temporal };\n",
    )]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    let stdout = text(&output.stdout);
    // The temporary directory's real path, below the root's `/`.
    let line = stdout.lines().next().unwrap_or("");
    assert!(
        line.starts_with("a.ts(2,10): error STC0033: module `")
            && !line.contains("module `/")
            && line.ends_with("/a` does not export `Temporal`"),
        "{stdout}"
    );
    assert_eq!(output.status.code(), Some(1));
    // Its repair is an edit (DIA-004): the export removed.
    let json = run(&dir, &["check", "--json", "a.ts"]);
    let json = text(&json.stdout);
    assert!(
        json.contains("\"kind\":\"rewrite\"") && json.contains("\"rule\":\"prelude-import-noop\""),
        "{json}"
    );
    // An import named as a prelude namespace or value is the import, as in
    // TypeScript (D-171): `Math.v4()` and `console.v7()` are the module's.
    std::fs::write(
        dir.join("b.ts"),
        "import * as Math from \"submilli:uuid\";\nimport * as console from \"submilli:uuid\";\nimport { v4 as isNaN } from \"submilli:uuid\";\nexport const id: string = Math.v4() + console.v7() + isNaN();\n",
    )
    .unwrap();
    let output = run(&dir, &["check", "--pin", "b.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
    std::fs::write(
        dir.join("c.ts"),
        "import * as Math from \"submilli:uuid\";\nexport const n: number = Math.abs(1);\n",
    )
    .unwrap();
    let output = run(&dir, &["check", "--pin", "c.ts"]);
    assert!(
        text(&output.stdout).starts_with(
            "c.ts(2,31): error TS2339: Property 'abs' does not exist on type 'typeof import(\"submilli:uuid\")'."
        ),
        "{}",
        text(&output.stdout)
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// DIA-005: a syntax error has its note, and an edit the parser takes; the
/// front end's parse gives the same.
#[test]
fn check_says_how_to_repair_a_syntax_error() {
    let source = "const xs = [1, 2];\nfor (const x of xs {\n  console.log(x);\n}\n";
    let dir = project(&[("a.ts", source)]);
    let stdout = text(&run(&dir, &["check", "a.ts"]).stdout);
    assert!(
        stdout.contains("error[TS1005]: ')' expected.")
            && stdout
                .contains("help: a `for…of` loop is written `for (const item of items) { … }`\n")
            && stdout.contains("help: write the missing `)`: `)`\n"),
        "{stdout}"
    );
    // The pin's own output is not ours to add to.
    let pin = text(&run(&dir, &["check", "--pin", "a.ts"]).stdout);
    assert!(!pin.contains("is written"), "{pin}");
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011: as the API, no STC0027 is reported when a file has a syntax
// error; the pin's diagnostics are then the syntactic ones only.
#[test]
fn check_reports_no_unavailable_name_after_a_syntax_error() {
    let dir = project(&[("a.ts", "const f: Function = () => 1;\nconst x = (;\n")]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(2,12): error TS1109: Expression expected.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011: `submilli` mode makes every file a module (D-092), as the API
// does: two files' top-level names do not clash, and a script's name is not
// global.
#[test]
fn check_makes_every_file_a_module() {
    let dir = project(&[
        ("a.ts", "const name = 1;\nconst shared = \"a\";\n"),
        ("b.ts", "const shared = 2;\nconst n: number = shared;\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "a.ts", "b.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
    assert_api_agrees(&dir, "a.ts");
    assert_api_agrees(&dir, "b.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011: in the JSON the STC0027 objects follow the pin's in one list,
// each separated from the one before (two STC0027 after a TS2322 here).
#[test]
fn check_lists_pin_and_stc_diagnostics_in_one_json_list() {
    let dir = project(&[(
        "a.ts",
        "const n: number = \"s\";\nconst f: Function = () => globalThis;\nexport {};\n",
    )]);
    let output = run(&dir, &["check", "--json", "a.ts"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON output");
    let codes: Vec<&str> = json["diagnostics"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|diagnostic| diagnostic["code"].as_str().expect("a code"))
        .collect();
    assert_eq!(codes, ["TS2322", "STC0027", "STC0027"]);
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "a.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011 (D-129): a program diagnostic makes the pin skip its semantic
// phase (Go `GetDiagnosticsOfAnyProgram`), and STC0027, a query of the
// checker, is not reported then either: a root it cannot read, or a root
// of an unsupported extension.
#[test]
fn check_reports_no_unavailable_name_after_a_program_diagnostic() {
    let dir = project(&[
        ("a.ts", "const f: Function = () => 1;\nexport {};\n"),
        ("c.tsx", "export {};\n"),
    ]);
    for (other, code) in [("missing.ts", "TS6053"), ("c.tsx", "TS6054")] {
        let output = run(&dir, &["check", "--pin", "a.ts", other]);
        let stdout = text(&output.stdout);
        assert!(stdout.starts_with(&format!("error {code}: ")), "{stdout}");
        assert!(!stdout.contains("STC0027"), "{stdout}");
        assert_eq!(output.status.code(), Some(1));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-011: a path under the library's scheme names the runtime's
// declarations, which the command line does not check as a root.
#[test]
fn check_refuses_a_path_of_the_library() {
    let dir = project(&[]);
    let output = run(
        &dir,
        &[
            "check",
            "--pin",
            "submilli:///declarations/submilli.globals.d.ts",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(
        text(&output.stderr).starts_with(
            "submilli-tsc: 'submilli:///declarations/submilli.globals.d.ts' names the runtime's declarations"
        ),
        "{}",
        text(&output.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
    // A relative name that begins with the scheme is a file of the current
    // directory, read from the file system (STC0027 shows it was checked).
    let dir = project(&[("submilli:x.ts", "export const g = globalThis;\n")]);
    let output = run(&dir, &["check", "--pin", "submilli:x.ts"]);
    assert!(
        text(&output.stdout).starts_with("submilli:x.ts(1,18): error STC0027: "),
        "{}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-003 (I-053): the command line resolves as the API does. A relative
// import names the `.ts` file of the module `resolve_relative` gives, by the
// exact case of its name, with a `.ts` or `.subm` extension or a trailing
// `/` dropped; a bare one names a package of the runtime's declarations. No
// `node_modules`, `package.json`, directory index, other extension or JSON
// file is read. The base resolved `foo`, `./d.json`, `./lib` and `./c.js`
// through the pin's Node resolution, and refused `./b.ts`, `./b.subm` and
// `./b/`.
#[test]
fn check_resolves_imports_by_module_path_and_package_name() {
    let dir = project(&[
        (
            "a.ts",
            "import { b } from \"./b.ts\";\nimport { b as b2 } from \"./b.subm\";\nimport { b as b3 } from \"./b/\";\nimport { d } from \"./sub/d\";\nimport { readText } from \"submilli:fs\";\nconst n: number = b + b2 + b3 + d;\nconsole.log(n, readText);\nexport {};\n",
        ),
        ("b.ts", "export const b: number = 1;\n"),
        (
            "sub/d.ts",
            "import { b } from \"../b\";\nexport const d: number = b;\n",
        ),
    ]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(text(&output.stdout), "", "{}", text(&output.stderr));
    assert_eq!(output.status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
    let dir = project(&[
        (
            "a.ts",
            "import { h } from \"foo\";\nimport { l } from \"./lib\";\nimport { c } from \"./c.js\";\nimport { e } from \"./E\";\nimport { u } from \"../../../../../../../../../../../../../../../../../../../../../../../../../u\";\nconsole.log(h, l, c, e, u);\nexport {};\n",
        ),
        (
            "node_modules/foo/index.d.ts",
            "export declare function h(): number;\n",
        ),
        (
            "node_modules/foo/package.json",
            "{\"name\":\"foo\",\"types\":\"index.d.ts\"}\n",
        ),
        ("lib/index.ts", "export const l = 1;\n"),
        ("c.ts", "export const c = 1;\n"),
        ("e.ts", "export const e = 1;\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    let stdout = text(&output.stdout);
    let missing: Vec<&str> = stdout
        .lines()
        .map(|line| {
            assert!(
                line.contains(": error TS2307: Cannot find module '"),
                "{line}"
            );
            line.split('\'').nth(1).unwrap_or("")
        })
        .collect();
    assert_eq!(missing.len(), 5, "{stdout}");
    assert_eq!(&missing[..4], ["foo", "./lib", "./c.js", "./E"], "{stdout}");
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-003 (D-139, review round 3): an import through a symbolic link the
// specifier writes names nothing: `l -> .` made `./l/a`, `./l/l/a`, ... modules
// without end (two links: about 2^33 paths); the base did the same through
// the pin's resolver.
#[cfg(unix)]
#[test]
fn check_follows_no_symbolic_link_an_import_writes() {
    let dir = project(&[
        (
            "a.ts",
            "import \"./l/a\";\nimport \"./m/a\";\nimport { b } from \"./k\";\nexport const x = b;\n",
        ),
        ("b.ts", "export const b = 1;\n"),
    ]);
    std::os::unix::fs::symlink(".", dir.join("l")).unwrap();
    std::os::unix::fs::symlink(".", dir.join("m")).unwrap();
    std::os::unix::fs::symlink("b.ts", dir.join("k.ts")).unwrap();
    let started = std::time::Instant::now();
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    let stdout = text(&output.stdout);
    let missing: Vec<&str> = stdout
        .lines()
        .filter(|line| line.contains("Cannot find module"))
        .map(|line| line.split('\'').nth(1).unwrap_or(""))
        .collect();
    assert_eq!(missing, ["./l/a", "./m/a", "./k"], "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-003 (D-139, review round 1): an import does not reach a declaration
// file, nor a path the program reads as another (`\` is `/` to it); a directory the specifier writes has the case
// of the file system's. The base resolved `./c.d`, `./c.d.ts` and `./Sub/z`
// (on a file system that ignores case).
#[test]
fn check_imports_no_declaration_file_and_writes_directories_in_their_case() {
    let dir = project(&[
        (
            "a.ts",
            "import { f } from \"./c.d\";\nimport { g } from \"./c.d.ts\";\nimport { h } from \"./x.d.css\";\nimport { z } from \"./Sub/z\";\nimport { v } from \"./a\\\\b\";\nconsole.log(f, g, h, z, v);\nexport {};\n",
        ),
        (
            "c.d.ts",
            "export function f(): number;\nexport const g: number;\n",
        ),
        ("x.d.css.ts", "export const h: number;\n"),
        ("sub/z.ts", "export const z = 1;\n"),
        ("a/b.ts", "export const v = 1;\n"),
    ]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    let stdout = text(&output.stdout);
    let missing: Vec<&str> = stdout
        .lines()
        .map(|line| {
            assert!(
                line.contains(": error TS2307: Cannot find module '"),
                "{line}"
            );
            line.split('\'').nth(1).unwrap_or("")
        })
        .collect();
    assert_eq!(
        missing,
        ["./c.d", "./c.d.ts", "./x.d.css", "./Sub/z", "./a\\b"],
        "{stdout}"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// INT-003 (D-139, review round 2): the target's file name is the
// specifier's even where it names the importer's directory (`../w` of
// `w/a.ts`), so a file of another case (`W.ts`) or a declaration file read
// under another case (`c.d.ts` as `../c.D`) is not reached.
#[test]
fn check_writes_a_file_that_names_the_importers_directory_in_its_case() {
    let dir = project(&[
        ("W.ts", "export const W: number = 1;\n"),
        (
            "w/a.ts",
            "import { W } from \"../w\";\nconsole.log(W);\nexport {};\n",
        ),
        (
            "c.d.ts",
            "declare global { var GG: number; }\nexport declare const g: number;\n",
        ),
        (
            "c.D/a.ts",
            "import { g } from \"../c.D\";\nconsole.log(g);\nexport {};\n",
        ),
    ]);
    for (root, specifier) in [("w/a.ts", "../w"), ("c.D/a.ts", "../c.D")] {
        let output = run(&dir, &["check", "--pin", root]);
        let stdout = text(&output.stdout);
        assert!(
            stdout.contains(&format!(
                "error TS2307: Cannot find module '{specifier}' or its corresponding type declarations."
            )),
            "{root}: {stdout}"
        );
        assert_eq!(output.status.code(), Some(1), "{root}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// D-173 (PRF-011): with STC0030 and row `type-only-import` reverted, a
// namespace import's member read as a value and the namespace itself are
// TypeScript's, and a type-only import used as a value is the pin's TS1361;
// STC0027 stays (O-112), sorted after the pin's diagnostics; the hooks of
// O-74 and O-110 hold (a default import is a namespace, a prelude namespace
// import does nothing).
#[test]
fn check_reads_namespace_and_type_only_imports_as_typescript() {
    let dir = project(&[
        (
            "a.ts",
            "import uuid from \"submilli:uuid\";\nimport { Temporal } from \"temporal\";\nimport type { v } from \"./b\";\nconst f: Function = uuid.v4;\nconst id: string = uuid.v4() + v();\ndeclare const t: Temporal.Instant;\nexport { f, id, t };\n",
        ),
        (
            "b.ts",
            "import * as uuid from \"submilli:uuid\";\nexport function v(): string {\n  return uuid.v7();\n}\nexport const w = uuid;\n",
        ),
    ]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(5,32): error TS1361: 'v' cannot be used as a value because it was imported using 'import type'.\n\
         a.ts(4,10): error STC0027: `Function` is not available in Submilli\n\
         \x20 help: the runtime has no such global; the type checker declares it for its own use only\n\
         a.ts(6,1): error STC0025: this compiler cannot lower an ambient declaration of a value to the runtime's typed AST yet\n\
         \x20 help: even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct\n\
         b.ts(5,18): error STC0025: this compiler cannot lower the namespace `uuid` read as a value to the runtime's typed AST yet\n\
         \x20 help: even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_api_agrees(&dir, "b.ts");
    let _ = std::fs::remove_dir_all(&dir);
}

// D-173 (PRF-011): with the refusal of D-139 and D-142 reverted, a
// declaration file the command line names, or a `/// <reference path>`
// names, is checked as the pin checks it: its declarations are in scope.
#[test]
fn check_checks_a_declaration_file_as_the_pin_does() {
    let dir = project(&[
        ("b.ts", "setTimeout(() => {}, 1);\nexport {};\n"),
        (
            "g.d.ts",
            "declare function setTimeout(f: () => void, ms: number): void;\n",
        ),
        (
            "r.ts",
            "/// <reference path=\"./g.d.ts\" />\nsetTimeout(() => {}, 1);\nexport {};\n",
        ),
        ("e.d.ts", "declare const e: number = \"s\";\n"),
    ]);
    for args in [vec!["b.ts", "g.d.ts"], vec!["r.ts"], vec!["g.d.ts", "r.ts"]] {
        let mut all = vec!["check"];
        all.extend(&args);
        let output = run(&dir, &all);
        assert_eq!(text(&output.stdout), "", "{args:?}");
        assert_eq!(text(&output.stderr), "", "{args:?}");
        assert_eq!(output.status.code(), Some(0), "{args:?}");
    }
    // The pin's own errors of a declaration file (TS1039, an initializer in
    // an ambient context).
    let output = run(&dir, &["check", "--pin", "e.d.ts"]);
    assert!(
        text(&output.stdout).contains("e.d.ts(1,27): error TS1039"),
        "{}",
        text(&output.stdout)
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DIA-006 (I-059): a relative import that names no file says why: a name
// in another case than on disk, a symbolic link on the way, a `..` past
// the root.
#[test]
fn check_says_why_a_relative_import_names_no_file() {
    let dir = project(&[
        ("util.ts", "export const x = 1;\n"),
        ("lib/u.ts", "export const y = 1;\n"),
        ("a.ts", "import { x } from \"./Util\";\nconsole.log(x);\n"),
        ("b.ts", "import { y } from \"./Lib/u\";\nconsole.log(y);\n"),
        (
            "d.ts",
            "import { y } from \"./lib/nope\";\nconsole.log(y);\n",
        ),
    ]);
    let output = run(&dir, &["check", "a.ts"]);
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("error[TS2307]: Cannot find module './Util'")
            && stdout.contains("help: did you mean `./util`?\n")
            && stdout.contains(
                "help: `./Util` names `Util.ts`, which is `util.ts` on disk: a module is named by the exact case of its file's names\n"
            ),
        "{stdout}"
    );
    // A directory in another case: no file name to suggest.
    let stdout = text(&run(&dir, &["check", "b.ts"]).stdout);
    assert!(
        stdout.contains("help: `./Lib/u` names `Lib`, which is `lib` on disk")
            && !stdout.contains("did you mean"),
        "{stdout}"
    );
    // A file that is missing, each segment as written: the code's note alone.
    let stdout = text(&run(&dir, &["check", "d.ts"]).stdout);
    assert!(
        stdout.contains("error[TS2307]: Cannot find module './lib/nope'")
            && stdout.matches("help").count() == 1
            && stdout.contains("help: import a module the program has"),
        "{stdout}"
    );
    // A symbolic link on the way.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("util.ts"), dir.join("link.ts")).unwrap();
        std::fs::write(
            dir.join("e.ts"),
            "import { x } from \"./link\";\nconsole.log(x);\n",
        )
        .unwrap();
        let stdout = text(&run(&dir, &["check", "e.ts"]).stdout);
        assert!(
            stdout.contains(
                "help: `link.ts` on the way of `./link` is a symbolic link: a module is named by its file's own path, through no link\n"
            ),
            "{stdout}"
        );
    }
    // A `..` past the root.
    let up = "../".repeat(64);
    std::fs::write(
        dir.join("f.ts"),
        format!("import {{ x }} from \"{up}x\";\nconsole.log(x);\n"),
    )
    .unwrap();
    let stdout = text(&run(&dir, &["check", "f.ts"]).stdout);
    assert!(
        stdout
            .contains("x` climbs above the root: a relative import may not use `..` to leave it\n"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// DIA-006: each relative miss of the command line reads its directories;
// their entries are charged to the hints' budget, so many misses beside
// many files end in bounded time (2,000 imports of a directory of 2,000
// files).
#[test]
fn check_says_why_at_the_edges_of_a_relative_miss() {
    let dir = project(&[
        ("util.TS", "export const x = 1;\n"),
        ("a.ts", "import { x } from \"./Util\";\nconsole.log(x);\n"),
        ("x.d.ts", "export declare const x: number;\n"),
        ("b.ts", "import { x } from \"./x.d\";\nconsole.log(x);\n"),
        (
            "g.d.ts",
            "declare module \"foo\" { const x: number; export const y: number; export {}; }\n",
        ),
        ("e.ts", "import { x } from \"foo\";\nconsole.log(x);\n"),
    ]);
    // A file of `.TS`, no module's: the case, but no specifier to write.
    let stdout = text(&run(&dir, &["check", "a.ts"]).stdout);
    assert!(
        stdout.contains("help: `./Util` names `Util.ts`, which is `util.TS` on disk")
            && !stdout.contains("did you mean"),
        "{stdout}"
    );
    // A declaration file's name names no module: the code's note alone.
    let stdout = text(&run(&dir, &["check", "b.ts"]).stdout);
    assert!(
        stdout.contains("error[TS2307]: Cannot find module './x.d'")
            && stdout.matches("help").count() == 1
            && stdout.contains("help: import a module the program has"),
        "{stdout}"
    );
    // A name an ambient module declares unexported: the note, no rewrite.
    let stdout = text(&run(&dir, &["check", "e.ts", "g.d.ts"]).stdout);
    assert!(
        stdout.contains("error[TS2459]")
            && stdout.contains("help: add `export` to `x` in `foo`")
            && stdout.contains("exports: y"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_bounds_the_reads_of_many_relative_misses() {
    let mut files: Vec<(String, String)> = (0..2000)
        .map(|i| (format!("f{i}.ts"), "export const x = 1;\n".to_string()))
        .collect();
    let mut imports = String::new();
    for i in 0..2000 {
        imports.push_str("import { x as x");
        imports.push_str(&i.to_string());
        imports.push_str(" } from \"./F");
        imports.push_str(&i.to_string());
        imports.push_str("\";\n");
    }
    files.push(("main.ts".to_string(), imports));
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let dir = project(&borrowed);
    let started = std::time::Instant::now();
    let output = run(&dir, &["check", "--json", "main.ts"]);
    let elapsed = started.elapsed();
    let stdout = text(&output.stdout);
    assert_eq!(stdout.matches("\"code\":\"TS2307\"").count(), 2000);
    // The first gets the case's help.
    assert!(
        stdout.contains("which is `f0.ts` on disk"),
        "{}",
        stdout.get(..2000).unwrap_or("")
    );
    // Each miss reads the 2,000 entries of the directory, charged to the
    // hints' budget: it runs out before the last miss.
    assert!(!stdout.contains("which is `f1999.ts` on disk"));
    let helped = stdout.matches("on disk: a module is named by").count();
    assert!(helped > 0 && helped < 2000, "{helped}");
    assert!(elapsed < std::time::Duration::from_secs(30), "{elapsed:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_shows_the_warning_of_a_directive_with_the_row_that_ends_it() {
    // I-759: a directive hides no error (row `suppression-directives`): the
    // error TypeScript's directive would hide, and the layer's warning at
    // the directive, which says why.
    let source = "// @ts-ignore\nexport const n: number = \"a\";\n";
    let dir = project(&[("a.ts", source)]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    assert_eq!(output.status.code(), Some(1));
    let shown = text(&output.stdout);
    assert!(shown.contains("a.ts(2,14): error TS2322: "), "{shown}");
    assert!(shown.contains("a.ts(1,1): warning STC0022: "), "{shown}");
    let output = run(&dir, &["check", "--json", "a.ts"]);
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON output");
    let warning = json["diagnostics"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|diagnostic| diagnostic["code"] == "STC0022")
        .expect("the warning");
    assert_eq!(warning["severity"], "warning");
    assert_eq!(warning["rule"], "suppression-directives", "{warning}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_runs_the_lowering_on_every_file() {
    // I-052: a construct the lowering refuses is an error of the command
    // line too, in the file that holds it, and a rule's of the layer; a
    // program of neither is clean.
    let files = [
        (
            "main.ts",
            "import { f } from \"./part/a\";\nexport const r = f({ size: 1 });\n",
        ),
        (
            "part/a.ts",
            "export function f(m: { size: number } | Set<number>): number {\n  return m.size;\n}\nexport const meta = import.meta;\n",
        ),
    ];
    let dir = project(&files);
    let refusal = "part/a.ts(4,21): error STC0025: this compiler cannot lower `import.meta` to the runtime's typed AST yet\n";
    // By the module that imports it, and named beside it.
    for arguments in [
        &["check", "--pin", "main.ts"][..],
        &["check", "--pin", "main.ts", "part/a.ts"][..],
        &["check", "--pin", "part/a.ts", "main.ts"][..],
    ] {
        let output = run(&dir, arguments);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        let shown = text(&output.stdout);
        assert!(shown.starts_with(refusal), "{arguments:?}\n{shown}");
        assert_eq!(shown.matches(": error ").count(), 1, "{shown}");
    }
    let clean = project(&[
        files[0],
        (
            "part/a.ts",
            "export function f(m: { size: number }): number { return m.size; }\n",
        ),
    ]);
    let output = run(&clean, &["check", "--pin", "main.ts"]);
    assert_eq!(
        (output.status.code(), text(&output.stdout)),
        (Some(0), String::new())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_of_a_declaration_file_runs_the_rules_and_lowers_nothing() {
    // A caller's declaration file is no module of a package the lowering
    // takes: its program has the rules' errors and no refusal.
    let dir = project(&[
        ("types.d.ts", "declare const held: any;\n"),
        (
            "a.ts",
            "export const meta = import.meta;\nlet late: number;\n",
        ),
    ]);
    let output = run(&dir, &["check", "--pin", "types.d.ts", "a.ts"]);
    let shown = text(&output.stdout);
    assert!(!shown.contains("STC0025"), "{shown}");
    assert!(shown.contains("STC0062"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_reports_a_limit_the_lowering_meets_as_an_error() {
    // A type past the tree's limit stops the compile after the check: its
    // error, at its place, with the errors of the check before it.
    let source = format!(
        "export const n: number = \"a\";\nexport const x: number{} = [];\n",
        "[]".repeat(600)
    );
    let dir = project(&[("a.ts", &source)]);
    let output = run(&dir, &["check", "--pin", "a.ts"]);
    let shown = text(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("a.ts(1,14): error TS2322: "), "{shown}");
    assert!(
        shown.contains(
            "a.ts(2,17): error STC0002: type nesting exceeds the compiler limit of 512 levels\n"
        ),
        "{shown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file alone is a package's module too, whose export of a package's
/// namespace the lowering refuses, where the API's script has it (D-1780).
#[test]
fn check_compiles_a_file_alone_as_a_packages_module() {
    let dir = project(&[("a.ts", "export * as url from \"submilli:url\";\n")]);
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stdout).contains("STC0025"));
    let _ = std::fs::remove_dir_all(&dir);
}
