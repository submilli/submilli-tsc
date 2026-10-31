//! Port of internal/testutil/emittestutil/emittestutil.go.

use super::parsetestutil::{check_diagnostics_message, parse_type_script};
use ts_goport::prelude::*;

// Go: testutil/emittestutil/emittestutil.go:15 CheckEmit
/// Checks that pretty-printing the given file matches the expected output.
pub(crate) fn check_emit(
    ast: &'static Ast,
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
    let file2 = parse_type_script(ast, &text);
    check_diagnostics_message(ast, file2, "error on reparse: ")
}
