//! Each rejected program of the layer rows of PRF-052 in both modes: `pin`
//! mode, TypeScript's check, reports nothing of it, and `submilli` mode the
//! row's one error. The rows' own tests hold the messages and repairs
//! (`array_method_rules`, `spread_rules`, `absent_member_rules`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use submilli_front_end::{PackageDeclaration, ScriptRequest};

/// The codes `submilli` mode gives `source`, and those `pin` mode does.
fn codes(source: &str) -> (Vec<String>, Vec<String>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let of = |diagnostics: &[submilli_tsc::diagnostic::Diagnostic]| {
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            // (The feature `tuple-rest` is off by default.)
            .filter(|code| code != "STC0052")
            .collect()
    };
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    (of(&ours), of(&pin))
}

#[test]
fn a_program_a_layer_row_rejects_is_typescripts_in_pin_mode() {
    let none: [&str; 0] = [];
    for (code, source) in [
        // `concat-array-element` (O-251).
        (
            "STC0155",
            "const rows: number[][] = [[0]];\nconsole.log(rows.concat([1, 2]).length);\n",
        ),
        // `tuple-element-order` (O-252).
        (
            "STC0156",
            "const p: [number, string] = [1, \"a\"];\np.reverse();\n",
        ),
        (
            "STC0156",
            "const p: [number, string] = [1, \"a\"];\np.fill(\"z\");\n",
        ),
        // `spread-over-optionals` (O-294).
        (
            "STC0091",
            "function f(a: number, b?: string, c?: boolean): string { return typeof c; }\nconst xs: string[] = [\"a\", \"b\"];\nf(1, ...xs);\n",
        ),
        // `tuple-rest-mutators` (O-295).
        (
            "STC0092",
            "const p: [number, ...string[]] = [1];\np.pop();\n",
        ),
        // `held-literal-default` (O-296).
        (
            "STC0093",
            "const e = [];\ne.push({ a: 1 });\nconst { b = 2 } = e[0];\nconsole.log(b);\n",
        ),
        // `folded-literal-member` (O-297).
        (
            "STC0093",
            "function read(o: { a: number } | {} | undefined): number | undefined { return (o ?? {}).a; }\nread({});\n",
        ),
    ] {
        let (ours, pin) = codes(source);
        assert_eq!(pin, none, "{source}");
        assert_eq!(ours, [code], "{source}");
    }
    // `never-type-argument` (O-255): neither mode has an error.
    let (ours, pin) = codes(
        "const none: Record<string, never> = {};\nconst xs: Array<never> = [];\nconsole.log(none, xs);\n",
    );
    assert_eq!((ours, pin), (Vec::new(), Vec::new()));
}
