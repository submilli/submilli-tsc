//! Go: `internal/diagnostics/diagnostics_test.go`.
//!
//! PORT: Go `(*Message).Localize` and `diagnostics.Localize` are
//! `diagnostics::text::{message_text, message_or_key_text}`. The messages
//! are English only (DEL-007, D-045): the cases of Go's tests that pass
//! another locale, and Go's TestLocaleFiles and
//! TestLocaleFilesIgnoreStaleDiagnostics, went with the catalogs. The cases
//! "undefined locale uses english" and "fallback to english for unknown
//! locale" are "english default" here.

use submilli_tsc::diag;
use submilli_tsc::diagnostics::text::{message_or_key_text, message_text};

use super::Failures;

// Go: diagnostics_test.go:11 TestLocalize
#[test]
fn test_localize() {
    let tests: Vec<(
        &str,
        &'static submilli_tsc::diagnostics::Message,
        Vec<&str>,
        &str,
    )> = vec![
        (
            "english default",
            diag::Identifier_expected,
            vec![],
            "Identifier expected.",
        ),
        (
            "with single argument",
            diag::X_0_expected,
            vec![")"],
            "')' expected.",
        ),
        (
            "with multiple arguments",
            diag::The_parser_expected_to_find_a_1_to_match_the_0_token_here,
            vec!["{", "}"],
            "The parser expected to find a '}' to match the '{' token here.",
        ),
    ];
    let mut failures = Failures::new("TestLocalize");
    for (name, message, args, expected) in tests {
        let args: Vec<String> = args.into_iter().map(String::from).collect();
        failures.check_eq(
            name,
            message_text(message, &args).unwrap(),
            expected.to_string(),
        );
    }
    failures.finish();
}

// Go: diagnostics_test.go:113 TestLocalize_ByKey
#[test]
fn test_localize_by_key() {
    let tests: Vec<(&str, &str, Vec<&str>, &str)> = vec![
        (
            "by key without args",
            "Identifier_expected_1003",
            vec![],
            "Identifier expected.",
        ),
        (
            "by key with args",
            "_0_expected_1005",
            vec![")"],
            "')' expected.",
        ),
    ];
    let mut failures = Failures::new("TestLocalize_ByKey");
    for (name, key, args, expected) in tests {
        let args: Vec<String> = args.into_iter().map(String::from).collect();
        failures.check_eq(
            name,
            message_or_key_text(None, key, &args).unwrap(),
            expected.to_string(),
        );
    }
    failures.finish();
}
