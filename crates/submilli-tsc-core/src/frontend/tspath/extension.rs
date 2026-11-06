//! Port of tspath/extension.go.
//!
//! File extension tests and rewrites.

use crate::frontend::prelude::*;

// Go: tspath/extension.go:9 ExtensionTs and the other extension constants
pub const EXTENSION_TS: &str = ".ts";
pub const EXTENSION_TSX: &str = ".tsx";
pub const EXTENSION_DTS: &str = ".d.ts";
pub const EXTENSION_JS: &str = ".js";
pub const EXTENSION_JSX: &str = ".jsx";
pub const EXTENSION_JSON: &str = ".json";
pub const EXTENSION_TS_BUILD_INFO: &str = ".tsbuildinfo";
pub const EXTENSION_MJS: &str = ".mjs";
pub const EXTENSION_MTS: &str = ".mts";
pub const EXTENSION_DMTS: &str = ".d.mts";
pub const EXTENSION_CJS: &str = ".cjs";
pub const EXTENSION_CTS: &str = ".cts";
pub const EXTENSION_DCTS: &str = ".d.cts";

// Go: tspath/extension.go:25 SupportedDeclarationExtensions and the other extension lists
// PORT: Go `slices.Concat` values are written out as constant lists with the
// same order.
pub const SUPPORTED_DECLARATION_EXTENSIONS: &[&str] =
    &[EXTENSION_DTS, EXTENSION_DCTS, EXTENSION_DMTS];
pub const SUPPORTED_TS_IMPLEMENTATION_EXTENSIONS: &[&str] =
    &[EXTENSION_TS, EXTENSION_TSX, EXTENSION_MTS, EXTENSION_CTS];
const SUPPORTED_TS_EXTENSIONS_FOR_EXTRACT_EXTENSION: &[&str] = &[
    EXTENSION_DTS,
    EXTENSION_DCTS,
    EXTENSION_DMTS,
    EXTENSION_TS,
    EXTENSION_TSX,
    EXTENSION_MTS,
    EXTENSION_CTS,
];
pub const ALL_SUPPORTED_EXTENSIONS: &[&[&str]] = &[
    &[
        EXTENSION_TS,
        EXTENSION_TSX,
        EXTENSION_DTS,
        EXTENSION_JS,
        EXTENSION_JSX,
    ],
    &[EXTENSION_CTS, EXTENSION_DCTS, EXTENSION_CJS],
    &[EXTENSION_MTS, EXTENSION_DMTS, EXTENSION_MJS],
];
pub const SUPPORTED_TS_EXTENSIONS_FLAT: &[&str] = &[
    EXTENSION_TS,
    EXTENSION_TSX,
    EXTENSION_DTS,
    EXTENSION_CTS,
    EXTENSION_DCTS,
    EXTENSION_MTS,
    EXTENSION_DMTS,
];
pub const SUPPORTED_JS_EXTENSIONS: &[&[&str]] = &[
    &[EXTENSION_JS, EXTENSION_JSX],
    &[EXTENSION_MJS],
    &[EXTENSION_CJS],
];
pub const SUPPORTED_JS_EXTENSIONS_FLAT: &[&str] =
    &[EXTENSION_JS, EXTENSION_JSX, EXTENSION_MJS, EXTENSION_CJS];
pub const SUPPORTED_TS_EXTENSIONS_WITH_JSON_FLAT: &[&str] = &[
    EXTENSION_TS,
    EXTENSION_TSX,
    EXTENSION_DTS,
    EXTENSION_CTS,
    EXTENSION_DCTS,
    EXTENSION_MTS,
    EXTENSION_DMTS,
    EXTENSION_JSON,
];
pub const EXTENSIONS_NOT_SUPPORTING_EXTENSIONLESS_RESOLUTION: &[&str] = &[
    EXTENSION_MTS,
    EXTENSION_DMTS,
    EXTENSION_MJS,
    EXTENSION_CTS,
    EXTENSION_DCTS,
    EXTENSION_CJS,
];

// Go: tspath/extension.go:39 ExtensionIsTs
pub fn extension_is_ts(ext: &str) -> bool {
    ext == EXTENSION_TS
        || ext == EXTENSION_TSX
        || ext == EXTENSION_DTS
        || ext == EXTENSION_MTS
        || ext == EXTENSION_DMTS
        || ext == EXTENSION_CTS
        || ext == EXTENSION_DCTS
        || ext.len() >= 7 && ext.starts_with(".d.") && ext.ends_with(".ts")
}

// Go: tspath/extension.go:43 extensionsToRemove
const EXTENSIONS_TO_REMOVE: &[&str] = &[
    EXTENSION_DTS,
    EXTENSION_DMTS,
    EXTENSION_DCTS,
    EXTENSION_MJS,
    EXTENSION_MTS,
    EXTENSION_CJS,
    EXTENSION_CTS,
    EXTENSION_TS,
    EXTENSION_JS,
    EXTENSION_TSX,
    EXTENSION_JSX,
    EXTENSION_JSON,
];

// Go: tspath/extension.go:45 RemoveFileExtension
pub fn remove_file_extension(path: &str) -> &str {
    // Remove any known extension even if it has more than one dot
    for ext in EXTENSIONS_TO_REMOVE {
        if let Some(stripped) = path.strip_suffix(ext) {
            return stripped;
        }
    }

    path
}

// Go: tspath/extension.go:56 RemoveAnyFileExtension (tsgo#4712)
/// Removes a known extension, or else any extension after the last ".".
pub fn remove_any_file_extension(path: &str) -> &str {
    let without_extension = remove_file_extension(path);
    if without_extension != path {
        return without_extension;
    }
    let extension = get_any_extension_from_path(path, &[], false);
    if !extension.is_empty() {
        return remove_extension(path, &extension);
    }
    path
}

// Go: tspath/extension.go:66 TryGetExtensionFromPath
pub fn try_get_extension_from_path(p: &str) -> &'static str {
    for ext in EXTENSIONS_TO_REMOVE {
        if file_extension_is(p, ext) {
            return ext;
        }
    }
    ""
}

// Go: tspath/extension.go:75 RemoveExtension
// PORT: Go cuts `len(extension)` bytes off the end and panics when that is
// past the start. Every caller passes an extension it found at the end of
// `path`, so the cut is on a char boundary; were it not, `path` is kept.
pub fn remove_extension<'a>(path: &'a str, extension: &str) -> &'a str {
    cut_suffix_length(path, extension.len())
}

/// `path` without its last `length` bytes, or `path` itself when that cut is
/// before its start or inside a char (see `remove_extension`).
fn cut_suffix_length(path: &str, length: usize) -> &str {
    path.len()
        .checked_sub(length)
        .and_then(|end| path.get(..end))
        .unwrap_or(path)
}

// Go: tspath/extension.go:79 FileExtensionIsOneOf
pub fn file_extension_is_one_of(path: &str, extensions: &[&str]) -> bool {
    for ext in extensions {
        if file_extension_is(path, ext) {
            return true;
        }
    }
    false
}

// Go: tspath/extension.go:88 TryExtractTSExtension
pub fn try_extract_ts_extension(file_name: &str) -> &'static str {
    for ext in SUPPORTED_TS_EXTENSIONS_FOR_EXTRACT_EXTENSION {
        if file_extension_is(file_name, ext) {
            return ext;
        }
    }
    ""
}

// Go: tspath/extension.go:97 HasTSFileExtension
pub fn has_ts_file_extension(path: &str) -> bool {
    file_extension_is_one_of(path, SUPPORTED_TS_EXTENSIONS_FLAT)
}

// Go: tspath/extension.go:101 HasImplementationTSFileExtension
pub fn has_implementation_ts_file_extension(path: &str) -> bool {
    file_extension_is_one_of(path, SUPPORTED_TS_IMPLEMENTATION_EXTENSIONS)
        && !is_declaration_file_name(path)
}

// Go: tspath/extension.go:105 HasJSFileExtension
pub fn has_js_file_extension(path: &str) -> bool {
    file_extension_is_one_of(path, SUPPORTED_JS_EXTENSIONS_FLAT)
}

// Go: tspath/extension.go:109 HasJSONFileExtension
pub fn has_json_file_extension(path: &str) -> bool {
    file_extension_is(path, EXTENSION_JSON)
}

// Go: tspath/extension.go:113 IsDeclarationFileName
pub fn is_declaration_file_name(file_name: &str) -> bool {
    !get_declaration_file_extension_from_normalized(&normalize_slashes_cow(file_name)).is_empty()
}

// Go: tspath/extension.go:117 ExtensionIsOneOf
pub fn extension_is_one_of(ext: &str, extensions: &[&str]) -> bool {
    extensions.contains(&ext)
}

// Go: tspath/extension.go:121 GetDeclarationFileExtension
pub fn get_declaration_file_extension(file_name: &str) -> String {
    get_declaration_file_extension_from_normalized(&normalize_slashes_cow(file_name)).to_string()
}

// Go: tspath/extension.go:125 getDeclarationFileExtensionFromNormalized
// PERF (modpath1): a slice of `file_name` or a constant, as Go returns, and
// the ".d." search finds each '.' with memchr (namekeys1 did the same for
// the checker's copy, `checker/symbols/tables.rs`): `str::find` built a `StrSearcher` on
// every call, and the base name was copied.
fn get_declaration_file_extension_from_normalized(file_name: &str) -> &str {
    let base = get_base_file_name_from_normalized(file_name);
    for ext in SUPPORTED_DECLARATION_EXTENSIONS {
        if base.ends_with(ext) {
            return ext;
        }
    }
    if base.ends_with(EXTENSION_TS) {
        let bytes = base.as_bytes();
        // Go: strings.Index(base, ".d.")
        if let Some(index) = memchr::memchr_iter(b'.', bytes).find(|&i| {
            bytes
                .get(i.saturating_add(1)..)
                .is_some_and(|after| after.starts_with(b"d."))
        }) {
            // `index` is a '.', so it starts a char.
            return base.get(index..).unwrap_or_default();
        }
    }
    ""
}

// Go: tspath/extension.go:141 GetDeclarationEmitExtensionForPath
pub fn get_declaration_emit_extension_for_path(path: &str) -> String {
    if file_extension_is_one_of(path, &[EXTENSION_MJS, EXTENSION_MTS]) {
        EXTENSION_DMTS.to_string()
    } else if file_extension_is_one_of(path, &[EXTENSION_CJS, EXTENSION_CTS]) {
        EXTENSION_DCTS.to_string()
    } else if file_extension_is_one_of(
        path,
        &[EXTENSION_TS, EXTENSION_TSX, EXTENSION_JS, EXTENSION_JSX],
    ) {
        EXTENSION_DTS.to_string()
    } else {
        let ext = get_any_extension_from_path(path, &[], false);
        if !ext.is_empty() {
            return format!(".d{ext}.ts");
        }
        EXTENSION_DTS.to_string()
    }
}

// Go: tspath/extension.go:163 ChangeAnyExtension
// ChangeAnyExtension changes the extension of a path to the provided extension if it has one of the provided extensions.
//
// ChangeAnyExtension("/path/to/file.ext", ".js", ".ext") === "/path/to/file.js"
// ChangeAnyExtension("/path/to/file.ext", ".js", ".ts") === "/path/to/file.ext"
// ChangeAnyExtension("/path/to/file.ext", ".js", [".ext", ".ts"]) === "/path/to/file.js"
pub fn change_any_extension(
    path: &str,
    ext: &str,
    extensions: &[&str],
    ignore_case: bool,
) -> String {
    let pathext = get_any_extension_from_path(path, extensions, ignore_case);
    if !pathext.is_empty() {
        // `pathext` ends `path`, which it was taken from.
        let result = cut_suffix_length(path, pathext.len());
        if ext.is_empty() {
            return result.to_string();
        }
        if ext.starts_with('.') {
            return format!("{result}{ext}");
        }
        return format!("{result}.{ext}");
    }
    path.to_string()
}

// Go: tspath/extension.go:178 ChangeExtension
pub fn change_extension(path: &str, new_extension: &str) -> String {
    change_any_extension(
        path,
        new_extension,
        EXTENSIONS_TO_REMOVE,
        false, /*ignoreCase*/
    )
}

// Go: tspath/extension.go:187 ChangeFullExtension
// Like `changeAnyExtension`, but declaration file extensions are recognized
// and replaced starting from the `.d`.
//
//	changeAnyExtension("file.d.ts", ".js") === "file.d.js"
//	changeFullExtension("file.d.ts", ".js") === "file.js"
pub fn change_full_extension(path: &str, new_extension: &str) -> String {
    let declaration_extension = get_declaration_file_extension(path);
    if !declaration_extension.is_empty() {
        let ext = if !new_extension.starts_with('.') {
            format!(".{new_extension}")
        } else {
            new_extension.to_string()
        };
        // `declaration_extension` ends `path`, which it was taken from.
        return format!(
            "{}{ext}",
            cut_suffix_length(path, declaration_extension.len())
        );
    }
    change_extension(path, new_extension)
}
