// Ported from upstream's `crates/interpreter/src/typechecker/rules/super_call.rs` at the contract
// pin (e319ffe7), its tests of a source through a front end, run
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
}
