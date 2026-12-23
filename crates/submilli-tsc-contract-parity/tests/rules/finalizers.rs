// Ported from upstream's `crates/interpreter/src/typechecker/rules/finalizers.rs` at the contract
// pin (e319ffe7), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is.

mod tests {
    use crate::{ModulePath, PackageSourceModule, compile_package};
    fn errors(source: &str) -> String {
        let diagnostics = compile_package(
            "@test/resource",
            ModulePath::from("lib"),
            &[PackageSourceModule {
                path: ModulePath::from("lib"),
                source,
            }],
            &[],
        )
        .unwrap_err();
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
    #[test]
    fn missing_or_invalid_entry_point_is_rejected() {
        assert!(errors(r#"import * as session from "submilli:session"; export function open(): void { session.registerFinalizer("k", 1); }"#).contains("requires this package"));
        assert!(
            errors(r#"export function finalizer(value: string): void {}"#).contains("signature")
        );
    }
    #[test]
    fn argument_type_and_indirect_registration_are_rejected() {
        // (On ours, the registered value is of TypeScript's type of the
        // literal, `1`, which the rule's message names.)
        crate::harness::expect_difference(crate::harness::LITERAL_TYPE);
        assert!(errors(r#"import * as session from "submilli:session"; export function open(): void { session.registerFinalizer("k", 1); } export function finalizer(key: string, value: string): void {}"#).contains("does not match"));
        let diagnostic = errors(
            r#"import { registerFinalizer } from "submilli:session"; export function open(): void { const register = registerFinalizer; register("k", 1); } export function finalizer(key: string, value: number): void {}"#,
        );
        assert!(diagnostic.contains("called directly"), "{diagnostic}");
    }
}
