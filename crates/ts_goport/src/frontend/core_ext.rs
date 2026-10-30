//! Go `core` and `ast` pieces that only the frontend needs.

use crate::frontend::prelude::*;

/// Go interface `ast.HasFileName`.
pub trait HasFileName {
    fn file_name(&self) -> String;
    fn path(&self) -> Path;
}

impl HasFileName for HasFileNameImpl {
    fn file_name(&self) -> String {
        self.file_name.clone()
    }
    fn path(&self) -> Path {
        Path(self.path.clone())
    }
}

// Go: ast.SourceFile implements `ast.HasFileName`.
impl HasFileName for ParsedSourceFile {
    fn file_name(&self) -> String {
        ParsedSourceFile::file_name(self).to_string()
    }
    fn path(&self) -> Path {
        ParsedSourceFile::path(self).clone()
    }
}

// Go: core/core.go:525 GetScriptKindFromFileName
pub fn get_script_kind_from_file_name(file_name: &str) -> ScriptKind {
    if let Some(dot_pos) = file_name.rfind('.') {
        let ext = file_name[dot_pos..].to_lowercase();
        match ext.as_str() {
            EXTENSION_TS | EXTENSION_CTS | EXTENSION_MTS => return ScriptKind::TS,
            EXTENSION_JSON => return ScriptKind::JSON,
            _ => {}
        }
    }
    ScriptKind::UNKNOWN
}

// Go: core/core.go:544 GetDefaultExtensionForScriptKind (tsgo#4712)
#[must_use]
pub fn get_default_extension_for_script_kind(script_kind: ScriptKind) -> &'static str {
    match script_kind {
        ScriptKind::JSON => EXTENSION_JSON,
        _ => EXTENSION_TS,
    }
}

// EnsureScriptKindFromFileName is like GetScriptKindFromFileName, but defaults to
// ScriptKindTS when the file name has no recognized extension (e.g. files included
// with allowNonTsExtensions), so the result is always safe to hand to the parser.
// Go: core/core.go:562 EnsureScriptKindFromFileName
pub fn ensure_script_kind_from_file_name(file_name: &str) -> ScriptKind {
    let kind = get_script_kind_from_file_name(file_name);
    if kind != ScriptKind::UNKNOWN {
        return kind;
    }
    ScriptKind::TS
}
