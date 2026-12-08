// Ported from upstream's `crates/interpreter/src/typechecker/rules/main_entry.rs` at the contract
// pin (19268bf9), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is.

mod tests {
    use crate::harness::{compile_messages, run_package, run_raw};

    #[test]
    fn missing_main_diagnoses() {
        let diags = run_raw("let x: number = 1;");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].message, "missing `main` function");
    }

    #[test]
    fn empty_program_missing_main_diagnoses() {
        let diags = run_raw("");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].message, "missing `main` function");
    }

    #[test]
    fn valid_main_compiles() {
        let diags = run_raw("function main(): void { }");
        assert!(diags.is_empty(), "{diags:?}");
    }

    #[test]
    fn main_with_number_return_compiles() {
        let diags = run_raw("function main(): number { return 0; }");
        assert!(diags.is_empty(), "{diags:?}");
    }

    #[test]
    fn main_with_param_diagnoses() {
        let diags = run_raw("function main(a: number): void { }");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].message, "`main` must have no parameters");
    }

    #[test]
    fn a_main_that_did_not_parse_is_not_also_missing() {
        // (On ours, the front end's diagnostics are TypeScript's: a `main`
        // without a result annotation is TypeScript's, which infers it,
        // and the unclosed parameter list is TS1005.)
        assert_eq!(
            compile_messages("function main() {\n  return \"x\";\n}\n"),
            Vec::<String>::new()
        );
        assert_eq!(compile_messages("function main(\n"), ["')' expected."]);
    }

    #[test]
    fn a_nested_main_that_did_not_parse_leaves_main_missing() {
        let messages = compile_messages("function f(): void {\n  function main() {}\n}\n");
        assert!(
            messages.iter().any(|m| m == "missing `main` function"),
            "{messages:?}"
        );
    }

    #[test]
    fn duplicate_main_diagnoses() {
        // (On ours, the front end's diagnostics are TypeScript's: TS2393
        // at each declaration.)
        let diags = run_raw("function main(): void { } function main(): void { }");
        assert_eq!(diags.len(), 2);
        assert!(
            diags
                .iter()
                .all(|diag| diag.message == "Duplicate function implementation."),
            "{diags:?}"
        );
    }

    #[test]
    fn each_main_a_package_declares_is_reported_in_its_module() {
        let (_, _, diags) = run_package(
            "@test/mains",
            &[
                (
                    "lib",
                    "import { helper } from \"./a\";\nexport function main(): number { return helper(); }\n",
                ),
                (
                    "a",
                    "export function helper(): number { return 1; }\nfunction main(): void {}\n",
                ),
            ],
            &[],
        );
        let mains: Vec<_> = diags
            .iter()
            .filter(|diag| diag.message == "packages cannot declare main")
            .map(|diag| diag.span.file)
            .collect();
        assert_eq!(mains.len(), 2, "{diags:?}");
        assert_ne!(mains[0], mains[1], "{diags:?}");
    }
}
