// Ported from upstream's `crates/interpreter/src/typechecker/rules/callable_arity.rs` at the contract
// pin (19268bf9), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is.

mod tests {
    use crate::harness::{infer_script, run_package};
    use crate::typechecker::rules::{check_package_submilli, check_script_submilli};

    fn parameters(arity: usize) -> String {
        (0..arity)
            .map(|i| format!("a{i}: number"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn limits(diagnostics: &[crate::Diagnostic]) -> usize {
        diagnostics
            .iter()
            .filter(|d| d.message.contains("parameter slots"))
            .count()
    }

    /// Another front end types the program and runs only the Submilli rules;
    /// they report the limit without Submilli's inference.
    #[test]
    fn submilli_rules_report_the_limit() {
        let source = format!(
            "interface I {{ f({}): number; }} function main(): void {{}}",
            parameters(256)
        );
        let (typed_ast, inference) = infer_script(&source);
        assert_eq!(limits(&inference), 0, "{inference:?}");
        assert_eq!(limits(&check_script_submilli(&typed_ast, &[]).unwrap()), 1);

        let source = format!("export type F = ({}) => void;", parameters(256));
        let (typed_ast, package, _) = run_package("arity", &[("lib", &source)], &[]);
        assert_eq!(
            limits(&check_package_submilli(&typed_ast, &package, &[]).unwrap()),
            1
        );
    }
}
