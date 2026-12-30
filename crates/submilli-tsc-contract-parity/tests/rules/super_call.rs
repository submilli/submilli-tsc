// Ported from upstream's `crates/interpreter/src/typechecker/rules/super_call.rs` at the contract
// pin (8f37a4b9), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is.

mod tests {
    use crate::harness::{run_package, run_raw};

    const SKIPPED_IN_SOME_PATHS: &str = "
        class Base {
          v: number;
          constructor(x: number) { this.v = x; }
        }
        class Derived extends Base {
          constructor(c: boolean) { if (c) { super(1); } }
        }
    ";

    fn reports_skipped_super(messages: &[String]) -> bool {
        messages
            .iter()
            .any(|m| m.contains("can finish without calling `super(...)`"))
    }

    #[test]
    fn a_script_constructor_that_can_skip_super_is_rejected() {
        let source = format!("{SKIPPED_IN_SOME_PATHS}\nfunction main(): void {{}}\n");
        let messages: Vec<String> = run_raw(&source).into_iter().map(|d| d.message).collect();
        assert!(reports_skipped_super(&messages), "{messages:?}");
    }

    #[test]
    fn a_package_constructor_that_can_skip_super_is_rejected() {
        let source = format!(
            "{SKIPPED_IN_SOME_PATHS}\n/** Builds one. */\nexport function make(): number {{ return new Derived(true).v; }}\n"
        );
        let (_, _, diags) = run_package("@test/classes", &[("lib", &source)], &[]);
        let messages: Vec<String> = diags.into_iter().map(|d| d.message).collect();
        assert!(reports_skipped_super(&messages), "{messages:?}");
    }

    fn messages_for_body(body: &str) -> Vec<String> {
        let source = format!(
            "class Base {{ v: number = 1; }}
             interface Kind {{ k: \"a\" | \"b\" }}
             function flip(o: Kind): void {{ o.k = \"b\"; }}
             class Derived extends Base {{ constructor(c: boolean, k: number) {{ {body} }} }}
             function main(): void {{ new Derived(true, 0); }}"
        );
        run_raw(&source).into_iter().map(|d| d.message).collect()
    }

    #[test]
    fn a_for_loops_head_counts_as_calling_super_where_it_must_run() {
        for body in [
            "for (super(); c; ) { }",
            "for (super(); c; k++) { if (c) return; }",
            "let i = 0; for (; i < 1; super()) { i++; }",
            "for (let i = 0, end = 1; i < end; super()) { i++; if (c) continue; }",
            "let i = 0; for (; i < 1; super()) { i++; for (;;) { break; } }",
            "let i = 0; for (; i <= 0; super()) { i++; switch (k) { case 1: break; } }",
            "let i = 0; for (; 1 > i; super()) { i++; if (c) throw new Error(\"x\"); }",
        ] {
            assert_eq!(messages_for_body(body), Vec::<String>::new(), "{body}");
        }
    }

    #[test]
    fn a_for_loops_update_that_may_not_run_is_no_super_call() {
        for body in [
            // The call makes the `switch` miss its only case.
            "let i = 0; const o: Kind = { k: \"a\" };
             for (; i < 1; super()) { i++; if (o.k === \"a\") {
                 flip(o); switch (o.k) { case \"a\": continue; } break; } }",
            "for (; c; super()) { }",
            "for (; false; super()) { }",
            "let i = 1; for (; i < 1; super()) { i++; }",
            "let i = k; for (; i < 1; super()) { i++; }",
            "let i = 0; i++; for (; i < 1; super()) { i++; }",
            "let i = 0; if (c) { i = 4; } for (; i < 1; super()) { i++; }",
            "let i = 5; { let i = 0; } for (; i < 1; super()) { i++; }",
            "let i = 0; for (; i < 1; super()) { if (c) break; i++; }",
            "let i = 0; for (; i < 1; super()) { i++; try { if (c) { break; } } finally { } }",
            "let i = 0; for (; i < 1; super()) { i++; try { k++; } finally { if (c) { break; } } }",
            "for (let i = 0; i < 1; i++) { super(); }",
        ] {
            let messages = messages_for_body(body);
            assert!(reports_skipped_super(&messages), "{body}: {messages:?}");
        }
    }
}
