//! Member lookups and shape queries on instantiated class and interface
//! references: the case of microsoft/TypeScript#64475 (lazy member tables,
//! open upstream; head 2aefafb51b54), whose `.errors.txt` the PR made on
//! unmodified main. The port's lazy member tables went with DEL-005; the
//! eager path, Go's at the pin, must still give these diagnostics.
//!
//! PORT: no Go counterpart at the pin (the case is the PR's).

use std::fs;

use crate::support::project_check::ProjectCheck;

const CASE: &str = include_str!(
    "../../fixtures/instantiated_reference_members/instantiatedReferenceLazyMembers.ts"
);

const ERRORS: &str = include_str!(
    "../../fixtures/instantiated_reference_members/instantiatedReferenceLazyMembers.errors.txt"
);

/// The case's options (`// @strict`, `@target esnext`, `@noEmit`).
const TSCONFIG: &str = r#"{ "compilerOptions": { "strict": true, "target": "esnext", "noEmit": true }, "files": ["instantiatedReferenceLazyMembers.ts"] }
"#;

/// The case as the compiler runner compiles it: the `// @` option lines and
/// the blank line after them are not in the unit, so the baseline lines
/// count from the first comment line.
fn unit() -> String {
    CASE.lines()
        .skip_while(|line| line.starts_with("// @") || line.trim().is_empty())
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The diagnostic lines at the top of a `.errors.txt` baseline.
fn baseline_header(baseline: &str) -> String {
    let mut header = String::new();
    for line in baseline.lines().map(|line| line.trim_end_matches('\r')) {
        if line.is_empty() {
            break;
        }
        header.push_str(line);
        header.push('\n');
    }
    header
}

/// The check of the case in a new scratch dir (`ProjectCheck::on_disk`, with
/// the bundled libs) gives the PR baseline's 10 diagnostics (13 lines), with
/// one checker and with four. A passing test deletes its dir.
#[test]
fn instantiated_reference_diagnostics_are_the_baseline() {
    let expected = baseline_header(ERRORS);
    assert_eq!(expected.lines().count(), 13, "baseline header");
    let dir = std::env::temp_dir().join(format!(
        "instantiated_reference_members_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("instantiatedReferenceLazyMembers.ts"), unit()).unwrap();
    fs::write(dir.join("tsconfig.json"), TSCONFIG).unwrap();
    for extra in [&["--singleThreaded"][..], &[]] {
        let mut args = vec!["-p", "tsconfig.json", "--pretty", "false"];
        args.extend_from_slice(extra);
        let result = ProjectCheck::on_disk(&dir, &args).run();
        assert_eq!(result.output, expected, "{extra:?}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
