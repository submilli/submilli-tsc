//! Port of modulespecifiers/preferences.go.
//!
//! Import specifier preferences, and the endings they allow.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::prelude::*;

use super::tspath;
use super::types::*;

// Go: modulespecifiers/preferences.go:14 shouldAllowImportingTsExtension
pub(crate) fn should_allow_importing_ts_extension(
    compiler_options: &CompilerOptions,
    from_file_name: &str,
) -> bool {
    compiler_options.allow_importing_ts_extensions.is_true()
        || !from_file_name.is_empty() && tspath::is_declaration_file_name(from_file_name)
}

// Go: modulespecifiers/preferences.go:18 usesExtensionsOnImports
fn uses_extensions_on_imports(ast: &Ast, file: &dyn SourceFileForSpecifierGeneration) -> bool {
    for r in file.imports(ast) {
        let text = r.text(ast);
        if tspath::path_is_relative(text)
            && !tspath::file_extension_is_one_of(
                text,
                tspath::EXTENSIONS_NOT_SUPPORTING_EXTENSIONLESS_RESOLUTION,
            )
        {
            return tspath::has_ts_file_extension(text) || tspath::has_js_file_extension(text);
        }
    }
    false
}

// Go: modulespecifiers/preferences.go:28 inferPreference
fn infer_preference(
    ast: &Ast,
    source_file: Option<&dyn SourceFileForSpecifierGeneration>,
) -> ModuleSpecifierEnding {
    let mut uses_js_extensions = false;
    let mut specifiers: Vec<Node> = Vec::new();
    if let Some(sf) = source_file.filter(|sf| !sf.imports(ast).is_empty()) {
        specifiers = sf.imports(ast);
    }

    for specifier in specifiers {
        let path = specifier.text(ast);
        if tspath::path_is_relative(path) {
            // !!! TODO: proper resolutionMode support
            if tspath::file_extension_is_one_of(
                path,
                tspath::EXTENSIONS_NOT_SUPPORTING_EXTENSIONLESS_RESOLUTION,
            ) {
                // These extensions are not optional, so do not indicate a preference.
                continue;
            }
            if tspath::has_ts_file_extension(path) {
                return ModuleSpecifierEnding::TsExtension;
            }
            if tspath::has_js_file_extension(path) {
                uses_js_extensions = true;
            }
        }
    }

    if uses_js_extensions {
        return ModuleSpecifierEnding::JsExtension;
    }
    ModuleSpecifierEnding::Minimal
}

// Go: modulespecifiers/preferences.go:69 getModuleSpecifierEndingPreference
fn get_module_specifier_ending_preference(
    ast: &Ast,
    pref: ImportModuleSpecifierEndingPreference,
    compiler_options: &CompilerOptions,
    source_file: Option<&dyn SourceFileForSpecifierGeneration>,
) -> ModuleSpecifierEnding {
    if pref == ImportModuleSpecifierEndingPreference::Js {
        // Extensions are explicitly requested or required. Now choose between .js and .ts.
        if !should_allow_importing_ts_extension(compiler_options, "") {
            return ModuleSpecifierEnding::JsExtension;
        }
        // `allowImportingTsExtensions` is a strong signal, so use .ts unless the file
        // already uses .js extensions and no .ts extensions.
        if infer_preference(ast, source_file) != ModuleSpecifierEnding::JsExtension {
            return ModuleSpecifierEnding::TsExtension;
        }
        return ModuleSpecifierEnding::JsExtension;
    }

    if pref == ImportModuleSpecifierEndingPreference::Minimal {
        return ModuleSpecifierEnding::Minimal;
    }

    if pref == ImportModuleSpecifierEndingPreference::Index {
        return ModuleSpecifierEnding::Index;
    }

    // No preference was specified.
    // Look at imports and/or requires to guess whether .js, .ts, or extensionless imports are preferred.
    // N.B. that `Index` detection is not supported since it would require file system probing to do
    // accurately, and more importantly, literally nobody wants `Index` and its existence is a mystery.
    if !should_allow_importing_ts_extension(compiler_options, "") {
        // If .ts imports are not valid, we only need to see one .js import to go with that.
        if source_file.is_some_and(|n| uses_extensions_on_imports(ast, n)) {
            return ModuleSpecifierEnding::JsExtension;
        }
        return ModuleSpecifierEnding::Minimal;
    }

    infer_preference(ast, source_file)
}

// Go: modulespecifiers/preferences.go:114 getPreferredEnding
fn get_preferred_ending(
    ast: &Ast,
    prefs: &UserPreferences,
    compiler_options: &CompilerOptions,
    importing_source_file: &dyn SourceFileForSpecifierGeneration,
    old_import_specifier: &str,
) -> ModuleSpecifierEnding {
    if !old_import_specifier.is_empty() {
        if tspath::has_js_file_extension(old_import_specifier) {
            return ModuleSpecifierEnding::JsExtension;
        }
        if old_import_specifier.ends_with("/index") {
            return ModuleSpecifierEnding::Index;
        }
    }
    get_module_specifier_ending_preference(
        ast,
        prefs.import_module_specifier_ending,
        compiler_options,
        Some(importing_source_file),
    )
}

// Go: modulespecifiers/preferences.go:141 ModuleSpecifierPreferences
// PORT: Go stores a closure over the arguments of getModuleSpecifierPreferences.
// The Rust closure borrows them for `'a`.
pub struct ModuleSpecifierPreferences<'a> {
    pub relative_preference: RelativePreferenceKind,
    pub get_allowed_endings_in_preferred_order: Box<dyn Fn() -> Vec<ModuleSpecifierEnding> + 'a>,
    pub exclude_regexes: Vec<String>,
}

// Go: modulespecifiers/preferences.go:147 GetAllowedEndingsInPreferredOrder
pub fn get_allowed_endings_in_preferred_order(
    ast: &Ast,
    prefs: &UserPreferences,
    compiler_options: &CompilerOptions,
    importing_source_file: &dyn SourceFileForSpecifierGeneration,
    old_import_specifier: &str,
) -> Vec<ModuleSpecifierEnding> {
    use ModuleSpecifierEnding::*;
    let preferred_ending = get_preferred_ending(
        ast,
        prefs,
        compiler_options,
        importing_source_file,
        old_import_specifier,
    );
    let allow_importing_ts_extension = should_allow_importing_ts_extension(
        compiler_options,
        &importing_source_file.file_name(ast),
    );
    match preferred_ending {
        JsExtension => {
            if allow_importing_ts_extension {
                return vec![JsExtension, TsExtension, Minimal, Index];
            }
            vec![JsExtension, Minimal, Index]
        }
        TsExtension => vec![TsExtension, Minimal, JsExtension, Index],
        Index => {
            if allow_importing_ts_extension {
                return vec![Index, Minimal, TsExtension, JsExtension];
            }
            vec![Index, Minimal, JsExtension]
        }
        Minimal => {
            if allow_importing_ts_extension {
                return vec![Minimal, Index, TsExtension, JsExtension];
            }
            vec![Minimal, Index, JsExtension]
        }
    }
}

// Go: modulespecifiers/preferences.go:213 getModuleSpecifierPreferences
pub(crate) fn get_module_specifier_preferences<'a>(
    ast: &'a Ast,
    prefs: &'a UserPreferences,
    compiler_options: &'a CompilerOptions,
    importing_source_file: &'a dyn SourceFileForSpecifierGeneration,
    old_import_specifier: &'a str,
) -> ModuleSpecifierPreferences<'a> {
    let excludes = prefs.auto_import_specifier_exclude_regexes.clone();
    let mut relative_preference = RelativePreferenceKind::Shortest;
    if !old_import_specifier.is_empty() {
        if tspath::is_external_module_name_relative(old_import_specifier) {
            relative_preference = RelativePreferenceKind::Relative;
        } else {
            relative_preference = RelativePreferenceKind::NonRelative;
        }
    } else {
        match prefs.import_module_specifier_preference {
            ImportModuleSpecifierPreference::Relative => {
                relative_preference = RelativePreferenceKind::Relative
            }
            ImportModuleSpecifierPreference::NonRelative => {
                relative_preference = RelativePreferenceKind::NonRelative
            }
            ImportModuleSpecifierPreference::ProjectRelative => {
                relative_preference = RelativePreferenceKind::ExternalNonRelative
            }
            // all others are shortest
            _ => {}
        }
    }

    let get_allowed_endings_in_preferred_order = move || {
        get_allowed_endings_in_preferred_order(
            ast,
            prefs,
            compiler_options,
            importing_source_file,
            old_import_specifier,
        )
    };

    ModuleSpecifierPreferences {
        exclude_regexes: excludes,
        relative_preference,
        get_allowed_endings_in_preferred_order: Box::new(get_allowed_endings_in_preferred_order),
    }
}
