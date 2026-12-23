// Ported from upstream's `crates/interpreter/src/typechecker/rules/doc_consistency.rs` at the contract
// pin (e319ffe7), its tests of a source through a front end, run
// through `harness` (INT-008): the paths of upstream's `test_util` read
// `crate::harness`; any other change is noted where it is. Left out: the tests of
// `validate_callable` over doc comments and parameters they build.

mod tests {
    #[test]
    fn wrapped_arrow_docs_are_checked() {
        let diagnostics = crate::harness::run(
            r#"
            /** Cast. */
            const cast = ((n: number): number => n) as (n: number) => number;
            /** Non-null. */
            const nonnull = (((n: number): number => n) as (n: number) => number)!;
            /** Annotation. */
            const annotated: (n: number) => number = (n: number): number => n;
        "#,
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.message.contains("`n` is undocumented"))
                .count(),
            3,
            "{diagnostics:?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.message.contains("missing `@returns`"))
                .count(),
            3,
            "{diagnostics:?}"
        );
    }

    #[test]
    fn class_and_arrow_docs_are_checked() {
        let diagnostics = crate::harness::run(
            r#"
            class Counter {
                /** Construct. */
                constructor(n: number) {}
                /** Run. */
                run(n: number): number { return n; }
                /** Static. */
                static run(n: number): number { return n; }
            }
            /** Arrow. */
            const arrow = (n: number): number => n;
        "#,
        );
        let undocumented = diagnostics
            .iter()
            .filter(|d| d.message.contains("`n` is undocumented"))
            .count();
        assert_eq!(undocumented, 4, "{diagnostics:?}");
        let returns = diagnostics
            .iter()
            .filter(|d| d.message.contains("missing `@returns`"))
            .count();
        assert_eq!(returns, 3, "{diagnostics:?}");
    }
}
