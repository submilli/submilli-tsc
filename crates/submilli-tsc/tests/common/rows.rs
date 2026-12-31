//! The errors that a program has by the rows of `submilli` mode alone.

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

/// A diagnostic as the tests read it: its code, the text it spans, its row.
pub type Seen<'a> = (&'a str, &'a str, &'a str);

/// The diagnostics of `source`, the pin's where `pin`, else the product's.
pub fn checked(source: &str, pin: bool) -> Vec<Diagnostic> {
    let [prelude, host, stdlib] = super::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    if pin {
        return submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    }
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error")
}

/// Asserts that `program` has the errors `errors` in `submilli` mode, and no
/// diagnostic in `pin` mode.
pub fn refused(program: &str, errors: &[Seen]) {
    assert!(checked(program, true).is_empty(), "pin: {program}");
    let found = checked(program, false);
    let codes: Vec<String> = found.iter().map(|error| error.code.to_string()).collect();
    let seen: Vec<Seen> = found
        .iter()
        .zip(&codes)
        .map(|(error, code)| {
            let start = usize::try_from(error.span.start).unwrap();
            let end = usize::try_from(error.span.end).unwrap();
            let row = error.rule.unwrap_or_default();
            (code.as_str(), &program[start..end], row)
        })
        .collect();
    assert_eq!(seen, errors, "{program}");
}

/// Asserts that `program` has no diagnostic in either mode.
pub fn accepted(program: &str) {
    refused(program, &[]);
}
