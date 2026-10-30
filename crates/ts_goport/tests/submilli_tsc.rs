//! `submilli-tsc check` (DEL-004, D-040) on the probe of
//! `docs/diagnostics.md` and on small projects. The expected text is the
//! pinned checker's `--strict --noEmit --pretty false` output on the same
//! files (the `tsgo` bin of the fork point printed the same bytes); the
//! JSON is the same diagnostics in the fields `check` documents.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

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

#[test]
fn check_prints_the_probe_diagnostics_as_the_pin_does() {
    let dir = project(&[("probe.ts", PROBE)]);
    let output = run(&dir, &["check", "probe.ts"]);
    assert_eq!(text(&output.stdout), PROBE_TEXT);
    assert_eq!(text(&output.stderr), "");
    assert_eq!(output.status.code(), Some(1));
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
        json.starts_with("{\"diagnostics\":[{\"code\":\"TS2322\""),
        "{json}"
    );
    assert!(json.ends_with("]}\n"), "{json}");
    // The first probe diagnostic: TS2551 at line 3, column 7, bytes 112 to
    // 117, with the related location of `push` in the bundled lib.
    assert!(
        json.contains(
            "{\"code\":\"TS2551\",\"severity\":\"error\",\"span\":{\"file\":\"probe.ts\",\"start\":112,\"end\":117},\"line\":3,\"column\":7,\"message\":\"Property 'pussh' does not exist on type 'User[]'. Did you mean 'push'?\",\"chain\":[],\"related\":[{\"span\":{\"file\":\"bundled:///libs/lib.es5.d.ts\""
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
        json.contains("\"code\":\"TS2322\",\"severity\":\"error\",\"span\":{\"file\":\"chain.ts\",\"start\":39,\"end\":40},\"line\":1,\"column\":40,\"message\":\"Type 'string' is not assignable to type 'number'.\",\"chain\":[],\"related\":[{\"span\":{\"file\":\"chain.ts\""),
        "{json}"
    );
    assert_eq!(json.matches("\"code\":").count(), 8, "{json}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A relation error whose message chain has two levels: the text indents
/// each level, and the JSON flattens it depth first.
#[test]
fn check_flattens_a_message_chain_in_json() {
    let dir = project(&[(
        "c.ts",
        "declare let a: { x: { y: number } };\nlet b: { x: { y: string } } = a;\n",
    )]);
    let output = run(&dir, &["check", "c.ts"]);
    assert_eq!(
        text(&output.stdout),
        "c.ts(2,5): error TS2322: Type '{ x: { y: number; }; }' is not assignable to type '{ x: { y: string; }; }'.\n  The types of 'x.y' are incompatible between these types.\n    Type 'number' is not assignable to type 'string'.\n"
    );
    let output = run(&dir, &["check", "--json", "c.ts"]);
    assert_eq!(
        text(&output.stdout),
        "{\"diagnostics\":[{\"code\":\"TS2322\",\"severity\":\"error\",\"span\":{\"file\":\"c.ts\",\"start\":41,\"end\":42},\"line\":2,\"column\":5,\"message\":\"Type '{ x: { y: number; }; }' is not assignable to type '{ x: { y: string; }; }'.\",\"chain\":[\"The types of 'x.y' are incompatible between these types.\",\"Type 'number' is not assignable to type 'string'.\"],\"related\":[]}]}\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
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
    let output = run(&dir, &["check", "b.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
    let output = run(&dir, &["check", "--json", "b.ts"]);
    assert_eq!(text(&output.stdout), "{\"diagnostics\":[]}\n");
    assert_eq!(output.status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_reports_a_missing_file_as_the_pin_does() {
    let dir = project(&[]);
    let output = run(&dir, &["check", "missing.ts"]);
    assert_eq!(
        text(&output.stdout),
        "error TS6053: File 'missing.ts' not found.\n  The file is in the program because:\n    Root file specified for compilation\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let output = run(&dir, &["check", "--json", "missing.ts"]);
    assert_eq!(
        text(&output.stdout),
        "{\"diagnostics\":[{\"code\":\"TS6053\",\"severity\":\"error\",\"span\":null,\"line\":null,\"column\":null,\"message\":\"File 'missing.ts' not found.\",\"chain\":[\"The file is in the program because:\",\"Root file specified for compilation\"],\"related\":[]}]}\n"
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
        &["check", "--pretty", "a.ts"],
    ] {
        let output = run(&dir, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(text(&output.stdout), "", "{args:?}");
        assert!(
            text(&output.stderr).ends_with("usage: submilli-tsc check <paths>... [--json]\n"),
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
    let output = run(&dir, &["check", "a.tsx", "b.ts"]);
    assert_eq!(
        text(&output.stdout),
        "error TS6054: File 'a.tsx' has an unsupported extension. The only supported extensions are '.ts', '.d.ts', '.cts', '.d.cts', '.mts', '.d.mts'.\n  The file is in the program because:\n    Root file specified for compilation\n"
    );
    assert_eq!(text(&output.stderr), "");
    assert_eq!(output.status.code(), Some(1));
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
        let output = run(&dir, &["check", name, "b.ts"]);
        assert_eq!(
            text(&output.stdout),
            format!(
                "error TS6504: File '{name}' is a JavaScript file. Did you mean to enable the 'allowJs' option?\n  The file is in the program because:\n    Root file specified for compilation\n"
            )
        );
        assert_eq!(output.status.code(), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn check_does_not_load_an_imported_js_file() {
    let dir = project(&[
        ("i.ts", "import { c } from \"./c\";\nexport const d = c;\n"),
        ("c.js", "export const c: number = \"x\";\n"),
    ]);
    let output = run(&dir, &["check", "i.ts"]);
    let stdout = text(&output.stdout);
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert!(
        stdout.starts_with(
            "i.ts(1,19): error TS7016: Could not find a declaration file for module './c'. '"
        ),
        "{stdout}"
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
    let output = run(&dir, &["check", "e.ts"]);
    let stdout = text(&output.stdout);
    let codes: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.split(": error ").nth(1))
        .filter_map(|rest| rest.split(':').next())
        .collect();
    assert_eq!(codes, ["TS2322", "TS2591", "TS2591"], "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-010 (R-13): a JSON file keeps the synthetic default rule it shared
// with JS files (Go `canHaveSyntheticDefault`): an `__esModule` key takes the
// default away, where a TypeScript file with `export =` keeps it. The base
// printed the same.
#[test]
fn check_keeps_the_json_synthetic_default_rule() {
    let dir = project(&[
        (
            "i.ts",
            "import d from \"./d.json\";\nexport const x: number = d.a;\n",
        ),
        ("d.json", "{ \"__esModule\": true, \"a\": 1 }\n"),
    ]);
    let output = run(&dir, &["check", "i.ts"]);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("i.ts(1,8): error TS1192:"), "{stdout}");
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
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(15,14): error TS2322: Type 'string' is not assignable to type 'number'.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-009 (D-047): a decorator stays an entry of the modifier list, so a
// check that a list is absent still sees it. The base reported TS1206.
#[test]
fn check_counts_a_decorator_where_no_modifier_may_stand() {
    let dir = project(&[("a.ts", "@dec export {};\n")]);
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(1,1): error TS1193: An export declaration cannot have modifiers.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-009: a decorator that decorates nothing is a missing declaration,
// which the checker has no more to do for: only the parser reports it.
#[test]
fn check_reports_a_dangling_decorator_once() {
    let dir = project(&[("a.ts", "@missing\n")]);
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(1,9): error TS1146: Declaration expected.\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-008 (D-046): module resolution still finds `c.tsx`, which the
// pin reports with TS6142 when `jsx` is unset, and does not add to the
// program: its type error is not reported. The base printed the same.
#[test]
fn check_does_not_load_an_imported_tsx_file() {
    let dir = project(&[
        ("i.ts", "import { c } from \"./c\";\nexport const d = c;\n"),
        ("c.tsx", "export const c: number = \"x\";\n"),
    ]);
    let output = run(&dir, &["check", "i.ts"]);
    let stdout = text(&output.stdout);
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert!(
        stdout.starts_with("i.ts(1,19): error TS6142: Module './c' was resolved to '"),
        "{stdout}"
    );
    assert!(
        stdout.ends_with("/c.tsx', but '--jsx' is not set.\n"),
        "{stdout}"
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
        let output = run(&dir, &["check", "a.ts"]);
        assert_eq!(
            text(&output.stdout),
            "a.ts(1,19): error TS7006: Parameter 'x' implicitly has an 'any' type.\n"
        );
        assert_eq!(output.status.code(), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// DEL-011 (D-025): the checker runs at the newest language level, so no
// syntax here needs a target; each line is an error below some target.
#[test]
fn check_runs_at_the_newest_language_level() {
    let dir = project(&[(
        "a.ts",
        "export const big = 2n ** 3n;\nexport const set = /[a]/v;\nexport const dup = /(?<y>a)|(?<y>b)/;\nexport const mod = /(?i:a)/;\nexport class A { static name = \"a\"; }\nexport const n = await Promise.resolve(1);\n",
    )]);
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(text(&output.stdout), "");
    assert_eq!(output.status.code(), Some(0));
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
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(2,12): error TS2729: Property 'y' is used before its initialization.\n"
    );
    assert_eq!(output.status.code(), Some(1));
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
    let output = run(&dir, &["check", "a.ts", "c.cts"]);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("a.ts(1,1): error TS1202:"), "{stdout}");
    assert!(stdout.contains("a.ts(2,1): error TS1203:"), "{stdout}");
    assert!(!stdout.contains("c.cts(2,1): error TS1203:"), "{stdout}");
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// DEL-011 (D-049): a lib reference still finds its file by name, and an
// unknown name is still TS2727, with the pin's suggestion.
#[test]
fn check_keeps_lib_references() {
    let dir = project(&[(
        "a.ts",
        "/// <reference lib=\"es2015.core\" />\n/// <reference lib=\"es2015.cor\" />\nexport {};\n",
    )]);
    let output = run(&dir, &["check", "a.ts"]);
    assert_eq!(
        text(&output.stdout),
        "a.ts(2,21): error TS2727: Cannot find lib definition for 'es2015.cor'. Did you mean 'es2015.core'?\n"
    );
    assert_eq!(output.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}
