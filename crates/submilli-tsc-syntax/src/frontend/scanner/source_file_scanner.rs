//! Go `scanner` entry points over a source file
//! (`scanner/scanner.go:2519-2527` `GetScannerForSourceFile`).
//!
//! The compiler's `scanner_util` wrappers (`ScanTokenAtPosition`,
//! `GetRangeOfTokenAtPosition`, `GetErrorRangeForNode`) also use this
//! function.

use crate::frontend::prelude::*;
use crate::frontend::scanner::{Scanner, new_scanner};

// Go: scanner/scanner.go:2505 GetScannerForSourceFile
// PORT: the scanner borrows the text of the source file, so the caller holds
// it (`let text = source_file_text(source_file);`) while it scans.
pub fn get_scanner_for_source_file<'a>(
    names: &'a crate::core::Names,
    text: &'a str,
    pos: i32,
) -> Scanner<'a> {
    let mut s = new_scanner(names);
    s.set_text(text);
    s.scanner_state.pos = pos;
    s.scan();
    s
}

// Go: scanner/scanner.go:2724 GetECMAPositionOfLineAndByteOffset
// PORT: no caller; SAF-006 deleted it.
