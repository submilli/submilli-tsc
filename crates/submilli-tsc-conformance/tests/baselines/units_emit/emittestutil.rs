//! Port of internal/testutil/emittestutil/emittestutil.go.

use super::parsetestutil::{check_diagnostics_message, parse_type_script};
use submilli_tsc::prelude::*;

// Go: testutil/emittestutil/emittestutil.go:15 CheckEmit
/// Checks that pretty-printing the given file matches the expected output.
pub(crate) fn check_emit(
    ast: &Ast,
    emit_context: Option<Rc<EmitContext>>,
    file: Node,
    expected: &str,
) -> Result<(), String> {
    let mut printer = new_printer(
        ast,
        PrinterOptions {
            new_line: NewLineKind::LF,
            ..Default::default()
        },
        PrintHandlers::default(),
        emit_context,
    );
    let text = printer.emit_source_file_exported(file);
    let actual = text.strip_suffix('\n').unwrap_or(&text);
    if expected != actual {
        return Err(format!(
            "assertion failed: expected != actual\n  expected: {expected:?}\n  actual:   {actual:?}"
        ));
    }
    // PORT: Go reparses as JSX when `file.LanguageVariant` is JSX; JSX is
    // deleted (R-11), so every file is the standard variant.
    // The reparse is a new file, so it has its own `Ast`.
    let reparsed = Ast::for_tests();
    let file2 = parse_type_script(&reparsed, &text);
    check_diagnostics_message(&reparsed, file2, "error on reparse: ")
}
