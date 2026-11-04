//! Test support that the compiler runner shares: the submodule path and the
//! diagnostic writers.

use std::path::PathBuf;

use submilli_tsc::frontend::diagnosticwriter::{
    FormattingOptions, Writer, format_diagnostic_with_color_and_context,
    write_format_diagnostics_to, write_str,
};
use submilli_tsc::frontend::prelude::*;

use crate::support::baseline;

// Go: repo/paths.go:50 TypeScriptSubmodulePath
pub fn type_script_submodule_path() -> PathBuf {
    baseline::go_repo().join("_submodules").join("TypeScript")
}

// Go: repo/paths.go:82 SkipIfNoTypeScriptSubmodule
// PORT: Go `t.Skipf`. Returns true when the test should return at once.
pub fn skip_if_no_type_script_submodule(test: &str) -> bool {
    if type_script_submodule_path().join("package.json").exists() {
        return false;
    }
    eprintln!("{test}: skipped: TypeScript submodule does not exist");
    true
}

/// Runs `f` with a `Writer` and returns what it wrote.
pub fn capture_writer(f: impl FnOnce(&Writer)) -> String {
    let buf: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let writer: Writer = buf.clone();
    f(&writer);
    drop(writer);
    let bytes = buf.borrow().clone();
    String::from_utf8(bytes).expect("writer output is UTF-8")
}

// Go: diagnosticwriter/diagnosticwriter.go:461 WriteFormatDiagnostics
// (with `FromASTDiagnostics`, which adds nothing in the port).
pub fn write_format_diagnostics(
    ast: &Ast,
    output: &mut String,
    diagnostics: &[Diagnostic],
    format_opts: &FormattingOptions,
) {
    output.push_str(&capture_writer(|w| {
        write_format_diagnostics_to(ast, w, diagnostics, format_opts);
    }));
}

// Go: diagnosticwriter/diagnosticwriter.go:122 FormatDiagnosticsWithColorAndContext
// PORT: the production port has only the singular writer; this is the Go
// loop over it.
pub fn format_diagnostics_with_color_and_context(
    ast: &Ast,
    output: &mut String,
    diags: &[Diagnostic],
    format_opts: &FormattingOptions,
) {
    if diags.is_empty() {
        return;
    }
    output.push_str(&capture_writer(|w| {
        for (i, diagnostic) in diags.iter().enumerate() {
            if i > 0 {
                write_str(w, &format_opts.new_line);
            }
            format_diagnostic_with_color_and_context(ast, w, diagnostic, format_opts);
        }
    }));
}
