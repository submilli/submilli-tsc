// Ported from upstream's `crates/interpreter/src/typechecker/rules/mod.rs` at the contract
// pin (8f37a4b9), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is.

mod public_entry_tests {
    use crate::harness::{infer_script, run_package};
    use crate::typechecker::rules::{
        check_package, check_package_submilli, check_script, check_script_submilli,
    };

    #[test]
    fn submilli_script_check_omits_typescript_rules() {
        let (typed_ast, inference) =
            infer_script("function main(): void { return; const value = 1; }");
        // (On ours, the unreachable `const` is TypeScript's TS7027, an
        // error under `allowUnreachableCode: false`, row `unreachable-code`,
        // INT-008: our check reports it, and keeps the tree.)
        assert_eq!(
            inference
                .iter()
                .filter(|diagnostic| diagnostic.severity == crate::Severity::Error)
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>(),
            ["Unreachable code detected."]
        );
        let full = check_script(&typed_ast, &[]).unwrap();
        assert!(
            full.iter()
                .any(|diagnostic| diagnostic.message.contains("Unreachable code detected."))
        );
        assert!(check_script_submilli(&typed_ast, &[]).unwrap().is_empty());
        let (without_main, _) = infer_script("function helper(): void {}");
        assert!(
            check_script_submilli(&without_main, &[])
                .unwrap()
                .iter()
                .any(|diagnostic| diagnostic.message.contains("main"))
        );
    }

    #[test]
    fn package_entry_needs_only_tree_and_declarations() {
        let (typed_ast, package, inference) = run_package(
            "@test/public-rules",
            &[
                ("lib", "export function entry(): void {}"),
                ("other", "export function helper(): void {}"),
            ],
            &[],
        );
        assert!(
            !inference
                .iter()
                .any(|diagnostic| diagnostic.severity == crate::Severity::Error),
            "{inference:?}"
        );
        assert_eq!(
            check_package(&typed_ast, &package, &[]).unwrap(),
            check_package_submilli(&typed_ast, &package, &[]).unwrap()
        );
        assert_eq!(
            typed_ast.package_root_module,
            Some(crate::ModulePath::from("lib"))
        );
        let mut without_root = typed_ast.clone();
        without_root.package_root_module = None;
        assert!(check_package(&without_root, &package, &[]).is_err());
    }

    #[test]
    fn package_entry_checks_private_module_signature_types() {
        let (typed_ast, package, _) = run_package(
            "@test/private-type",
            &[
                ("lib", "export function entry(): void {}"),
                (
                    "other",
                    "interface Hidden { value: string } export function expose(value: Hidden): void {}",
                ),
            ],
            &[],
        );
        let diagnostics = check_package_submilli(&typed_ast, &package, &[]).unwrap();
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("private type `Hidden`")),
            "{diagnostics:?}"
        );
    }
}
