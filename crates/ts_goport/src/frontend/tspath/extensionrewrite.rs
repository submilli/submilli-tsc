//! Port of Go `tspath/extensionrewrite.go` (ts#64581) without the content
//! mapper output extensions, which DEL-001 deleted with the content mappers:
//! the rewrite list is always empty, so only the TS extension rule is left.

use super::extension::{has_ts_file_extension, is_declaration_file_name};
use super::path::path_is_relative;

// Go: tspath/extensionrewrite.go:47 ModuleSpecifier.ShouldRewriteExtension
/// Whether a relative, non-declaration `specifier` gets a new extension:
/// because it has a TS extension.
#[must_use]
pub fn should_rewrite_module_specifier_extension(specifier: &str) -> bool {
    if !path_is_relative(specifier) || is_declaration_file_name(specifier) {
        return false;
    }
    has_ts_file_extension(specifier)
}
