// Ported from upstream's `crates/interpreter/src/typechecker/rules/exhaustive_switch.rs` at the contract
// pin (19268bf9), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is.

mod tests {
    use crate::harness::run_lines;

    fn non_exhaustive(source: &str) -> Vec<(String, usize)> {
        run_lines(source)
            .into_iter()
            .filter(|(message, _)| message.starts_with("non-exhaustive"))
            .collect()
    }

    #[test]
    fn each_form_reports_what_its_cases_miss() {
        let source = r#"type Shape = { kind: "a" } | { kind: "b" };
function make(): Shape { return { kind: "b" }; }
function plain(x: "a" | "b" | "c"): number {
    switch (x) { case "a": return 1; }
    return 0;
}
function tagged(shape: Shape): number {
    switch (shape.kind) { case "a": return 1; }
    return 0;
}
function anonymous(): number {
    switch (make().kind) { case "a": return 1; }
    return 0;
}
function main(): void {}
"#;
        assert_eq!(
            non_exhaustive(source),
            [
                (
                    "non-exhaustive `switch`: missing case(s) \"b\", \"c\"".to_string(),
                    4
                ),
                (
                    "non-exhaustive `switch`: missing case(s) \"b\" for discriminant `.kind`"
                        .to_string(),
                    8
                ),
                (
                    "non-exhaustive `switch`: missing case(s) \"b\"".to_string(),
                    12
                ),
            ]
        );
    }

    #[test]
    fn a_switch_on_a_typeof_value_or_a_wide_type_need_not_list_every_value() {
        let source = r#"function tag(x: string | number): number {
    switch (typeof x) { case "string": return 1; case "number": return 2; }
    return 0;
}
function wide(x: "a" | string): number {
    switch (x) { case "a": return 1; }
    return 0;
}
function main(): void {}
"#;
        assert_eq!(non_exhaustive(source), []);
    }

    #[test]
    fn a_switch_is_reported_once_wherever_it_is() {
        let switch = r#"switch (k) { case "a": break; }"#;
        let source = format!(
            r#"type K = "a" | "b";
let k: K = "a";
class C {{
    field: number = (() => {{ {switch} return 1; }})();
    method(): void {{ {switch} }}
}}
function loops(): void {{
    for (let i = 0; i < 2; i++) {{ {switch} }}
    while (k === "a") {{ {switch} k = "b"; }}
}}
function guarded(): void {{
    try {{ {switch} }} finally {{ {switch} }}
}}
function hoisting(): void {{
    switch (k) {{
        case "a":
            function inner(): void {{}}
            inner();
            break;
    }}
}}
function main(): void {{
    [1].map((n) => {{ {switch} return n; }});
}}
    {switch}
"#
        );
        // (On ours, TypeScript's narrowing decides what each `switch`
        // leaves unmatched: inside `while (k === "a")` `k` is `"a"`, which
        // the `switch` matches, so line 9 is not reported. After the top
        // level's `let k: K = "a"`, `k` would be `"a"` too, but `loops`
        // assigns it, so since PRF-005 the top level's read has the
        // declared type, row `narrowing-across-calls` (O-127), and line
        // 25 is reported, as the engine's front end reports it.)
        crate::harness::expect_difference(crate::harness::TYPESCRIPT_NARROWS);
        let mut lines: Vec<usize> = non_exhaustive(&source)
            .into_iter()
            .map(|(_, line)| line)
            .collect();
        lines.sort_unstable();
        // Line 12 holds two: the `try` block's and the `finally` block's.
        assert_eq!(lines, [4, 5, 8, 12, 12, 15, 23, 25]);
    }
}
