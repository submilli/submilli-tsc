//! Port of Go `core/compileroptions.go`, `core/tristate.go`,
//! `core/languagevariant.go` and `core/scriptkind.go` (plus their stringers).
//!
//! The Go enum types (`ModuleKind`, `ModuleDetectionKind`, `NewLineKind`,
//! `LanguageVariant`, `ScriptKind`) are defined in `crate::flags` with the Go
//! values. Their Go methods are added here as inherent impls.
//!
//! `CompilerOptions` holds checking options only. There is no language level
//! and no module or resolution option (D-025): the checker runs at the
//! newest language level with `module` ESNext and `moduleResolution` Bundler.
//! The harness keeps the pin's directives in a table of its own (D-049).

use crate::flags::{LanguageVariant, ModuleDetectionKind, ModuleKind, NewLineKind, ScriptKind};
use crate::frontend::tspath;
use crate::prelude::*;

// ---------------------------------------------------------------------------
// core/tristate.go
// ---------------------------------------------------------------------------

/// Go `core.Tristate`. Values match Go (`TSUnknown` = 0, `TSFalse` = 1,
/// `TSTrue` = 2).
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum Tristate {
    #[default]
    Unknown = 0,
    False = 1,
    True = 2,
}

impl Tristate {
    // Go: core/tristate.go:15 IsTrue
    #[must_use]
    pub fn is_true(self) -> bool {
        self == Tristate::True
    }

    // Go: core/tristate.go:19 IsTrueOrUnknown
    #[must_use]
    pub fn is_true_or_unknown(self) -> bool {
        self == Tristate::True || self == Tristate::Unknown
    }

    // Go: core/tristate.go:23 IsFalse
    #[must_use]
    pub fn is_false(self) -> bool {
        self == Tristate::False
    }

    // Go: core/tristate.go:27 IsFalseOrUnknown
    #[must_use]
    pub fn is_false_or_unknown(self) -> bool {
        self == Tristate::False || self == Tristate::Unknown
    }

    // Go: core/tristate.go:35 DefaultIfUnknown
    #[must_use]
    pub fn default_if_unknown(self, value: Tristate) -> Tristate {
        if self == Tristate::Unknown {
            return value;
        }
        self
    }

    // Go: core/tristate_stringer_generated.go String
    #[must_use]
    pub fn string(self) -> String {
        match self {
            Tristate::Unknown => "TSUnknown",
            Tristate::False => "TSFalse",
            Tristate::True => "TSTrue",
        }
        .to_string()
    }
}

impl std::fmt::Display for Tristate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.string())
    }
}

// Go: core/tristate.go:65 BoolToTristate
#[must_use]
pub fn bool_to_tristate(b: bool) -> Tristate {
    if b {
        return Tristate::True;
    }
    Tristate::False
}

// ---------------------------------------------------------------------------
// core/compileroptions.go
// ---------------------------------------------------------------------------

/// Go `core.CompilerOptions`. Field names are the Go names in snake case.
// Go: core/compileroptions.go:19 CompilerOptions
// PORT: Go `noCopy` is dropped. Go `[]string` fields are
// `Option<Vec<String>>`: a nil slice is `None` and an empty non-nil slice is
// `Some(vec![])`, and some readers test `!= nil`. Go
// `*collections.OrderedMap` is `Option<IndexMap>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompilerOptions {
    pub allow_arbitrary_extensions: Tristate,
    pub allow_importing_ts_extensions: Tristate,
    pub allow_non_ts_extensions: Tristate,
    pub allow_umd_global_access: Tristate,
    pub allow_unreachable_code: Tristate,
    pub allow_unused_labels: Tristate,
    pub custom_conditions: Option<Vec<String>>,
    pub deduplicate_packages: Tristate,
    pub erasable_syntax_only: Tristate,
    pub exact_optional_property_types: Tristate,
    pub force_consistent_casing_in_file_names: Tristate,
    pub isolated_modules: Tristate,
    pub module_suffixes: Option<Vec<String>>,
    pub module_detection: ModuleDetectionKind,
    pub no_check: Tristate,
    pub no_error_truncation: Tristate,
    pub no_fallthrough_cases_in_switch: Tristate,
    pub no_implicit_any: Tristate,
    pub no_implicit_this: Tristate,
    pub no_implicit_returns: Tristate,
    pub no_property_access_from_index_signature: Tristate,
    pub no_unchecked_indexed_access: Tristate,
    pub no_unused_locals: Tristate,
    pub no_unused_parameters: Tristate,
    pub no_resolve: Tristate,
    pub no_implicit_override: Tristate,
    pub no_unchecked_side_effect_imports: Tristate,
    /// Go `*OrderedMap[string, []string]`; a nil substitution slice is `None`.
    pub paths: Option<IndexMap<String, Option<Vec<String>>>>,
    pub preserve_const_enums: Tristate,
    pub preserve_symlinks: Tristate,
    pub resolve_json_module: Tristate,
    pub resolve_package_json_exports: Tristate,
    pub resolve_package_json_imports: Tristate,
    pub root_dirs: Option<Vec<String>>,
    pub skip_lib_check: Tristate,
    pub skip_default_lib_check: Tristate,
    pub strict: Tristate,
    pub strict_bind_call_apply: Tristate,
    pub strict_builtin_iterator_return: Tristate,
    pub strict_function_types: Tristate,
    pub strict_null_checks: Tristate,
    pub strict_property_initialization: Tristate,
    pub trace_resolution: Tristate,
    pub type_roots: Option<Vec<String>>,
    pub types: Option<Vec<String>>,
    pub use_define_for_class_fields: Tristate,
    pub use_unknown_in_catch_variables: Tristate,
    pub verbatim_module_syntax: Tristate,
    /// Not a TypeScript option: the language the program is checked in.
    pub profile: Profile,
}

/// The language a program is checked in (`AGENTS.md`, "Two modes"): the
/// pin's TypeScript, or Submilli's, where the checker's profile hooks
/// (`hook_<row>` of the checker's `profile` module, each a row of
/// `docs/divergences.md`) apply. No configuration or test-case option sets
/// it; the product's front end does, so `pin` mode is the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Pin,
    Submilli(SubmilliScope),
}

/// What the profile hooks of `submilli` mode, and the facade's rules after
/// the check, know of the compile's global scope, which its packages'
/// declarations give.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubmilliScope {
    /// The names of every package the compile resolves: the prelude's, the
    /// host packages', the dependencies' and the type-only transitive
    /// packages', so an import naming none of them names nothing (row
    /// `prelude-import-noop`).
    pub packages: std::collections::BTreeSet<String>,
    /// The namespaces the prelude and the host packages put in scope, with
    /// `JSON`, which an import of their own names from a specifier that
    /// names nothing does not bind (row `prelude-import-noop`).
    pub prelude_namespaces: std::collections::BTreeSet<String>,
    /// The classes the global scope renders as interfaces beside a value of
    /// their name (D-703: `RegExp`, `TextEncoder`, the `Temporal` types, a
    /// package's class beside a value of its name), by their file's
    /// program path and their path of names in it (the namespaces around
    /// them and their own): their instance types are classes' (row
    /// `nominal-classes`, O-30, D-924), and their accessors, which the
    /// interface writes as properties, are a prototype's (row
    /// `setter-over-getter`, O-159).
    pub class_interfaces: std::collections::BTreeMap<(String, Vec<String>), ClassInterface>,
}

/// What the interface rendered for a class
/// ([`SubmilliScope::class_interfaces`]) does not say of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassInterface {
    /// The instance's accessors, by name.
    pub accessors: std::collections::BTreeMap<String, ClassAccessor>,
}

/// The halves an accessor of a class declares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClassAccessor {
    pub getter: bool,
    pub setter: bool,
    /// Whether every half is abstract, which defines nothing.
    pub is_abstract: bool,
    /// Whether JavaScript has no such accessor, but a data property of each
    /// instance's own (`RegExp`'s `lastIndex`), which nothing that a
    /// prototype has hides.
    pub is_own_data: bool,
}

impl CompilerOptions {
    /// The scope of the profile hooks: `None` in `pin` mode.
    #[must_use]
    pub fn submilli_scope(&self) -> Option<&SubmilliScope> {
        match &self.profile {
            Profile::Pin => None,
            Profile::Submilli(scope) => Some(scope),
        }
    }
}

impl CompilerOptions {
    // Go: core/compileroptions.go:243 GetEmitModuleDetectionKind
    #[must_use]
    pub fn get_emit_module_detection_kind(&self) -> ModuleDetectionKind {
        if self.module_detection != ModuleDetectionKind::NONE {
            return self.module_detection;
        }
        ModuleDetectionKind::AUTO
    }

    // Go: core/compileroptions.go:254 GetResolvePackageJsonExports
    #[must_use]
    pub fn get_resolve_package_json_exports(&self) -> bool {
        self.resolve_package_json_exports.is_true_or_unknown()
    }

    // Go: core/compileroptions.go:258 GetResolvePackageJsonImports
    #[must_use]
    pub fn get_resolve_package_json_imports(&self) -> bool {
        self.resolve_package_json_imports.is_true_or_unknown()
    }

    // Go: core/compileroptions.go:266 AllowImportingTsExtensionsFrom
    #[must_use]
    pub fn allow_importing_ts_extensions_from(&self, file_name: &str) -> bool {
        self.allow_importing_ts_extensions.is_true() || tspath_is_declaration_file_name(file_name)
    }

    // Go: core/compileroptions.go:270 GetResolveJsonModule
    #[must_use]
    pub fn get_resolve_json_module(&self) -> bool {
        self.resolve_json_module != Tristate::False
    }

    // Go: core/compileroptions.go:282 ShouldPreserveConstEnums
    #[must_use]
    pub fn should_preserve_const_enums(&self) -> bool {
        self.preserve_const_enums == Tristate::True || self.get_isolated_modules()
    }

    // Go: core/compileroptions.go:298 GetStrictOptionValue
    #[must_use]
    pub fn get_strict_option_value(&self, value: Tristate) -> bool {
        if value != Tristate::Unknown {
            return value == Tristate::True;
        }
        self.strict != Tristate::False
    }

    // Go: core/compileroptions.go:305 GetEffectiveTypeRoots
    /// Returns `(result, fromConfig)`.
    #[must_use]
    pub fn get_effective_type_roots(&self, current_directory: &str) -> (Vec<String>, bool) {
        if let Some(type_roots) = &self.type_roots {
            return (type_roots.clone(), true);
        }
        // TS has no default type roots without a directory; a host gives one
        // unless a third-party API caller left it out.
        if current_directory.is_empty() {
            return (Vec::new(), false);
        }
        let base_dir = current_directory.to_string();
        let mut type_roots: Vec<String> = Vec::with_capacity(base_dir.matches('/').count());
        tspath_for_each_ancestor_directory(&base_dir, &mut |dir: &str| {
            type_roots.push(tspath::combine_paths(dir, &["node_modules", "@types"]));
            false
        });
        (type_roots, false)
    }

    // Go: core/compileroptions.go:330 UsesWildcardTypes
    // UsesWildcardTypes returns true if this option's types array includes "*"
    #[must_use]
    pub fn uses_wildcard_types(&self) -> bool {
        self.types.iter().flatten().any(|t| t == "*")
    }

    // Go: core/compileroptions.go:334 GetIsolatedModules
    #[must_use]
    pub fn get_isolated_modules(&self) -> bool {
        self.isolated_modules == Tristate::True || self.verbatim_module_syntax == Tristate::True
    }

    // Go: core/compileroptions.go:342 GetEmitStandardClassFields and :346
    // GetUseDefineForClassFields: both are "not turned off" at the newest
    // language level.
    #[must_use]
    pub fn get_use_define_for_class_fields(&self) -> bool {
        self.use_define_for_class_fields != Tristate::False
    }
}

impl ModuleKind {
    // Go: core/compileroptions.go:430 ResolutionModeESM
    // PORT: Go `ResolutionMode` is an alias of `ModuleKind`, so
    // `core.ResolutionModeESM` is also reachable as `ResolutionMode::ESM`.
    // `ResolutionModeNone` and `ResolutionModeCommonJS` are
    // `ResolutionMode::NONE` and `ResolutionMode::COMMON_JS`.
    pub const ESM: Self = Self::ES_NEXT;
}

/// Go `core.ResolutionMode` (`ModuleKindNone | ModuleKindCommonJS | ModuleKindESNext`).
// Go: core/compileroptions.go:425 ResolutionMode
pub type ResolutionMode = ModuleKind;

// Go: core/compileroptions.go:428 ResolutionModeNone
pub const RESOLUTION_MODE_NONE: ResolutionMode = ModuleKind::NONE;
// Go: core/compileroptions.go:429 ResolutionModeCommonJS
pub const RESOLUTION_MODE_COMMON_JS: ResolutionMode = ModuleKind::COMMON_JS;
// Go: core/compileroptions.go:430 ResolutionModeESM
pub const RESOLUTION_MODE_ESM: ResolutionMode = ModuleKind::ES_NEXT;

impl NewLineKind {
    // Go: core/compileroptions.go:501 GetNewLineCharacter
    #[must_use]
    pub fn get_new_line_character(self) -> &'static str {
        match self {
            NewLineKind::CRLF => "\r\n",
            _ => "\n",
        }
    }
}

// ---------------------------------------------------------------------------
// core/languagevariant.go, core/scriptkind.go
// ---------------------------------------------------------------------------
// The types and constants live in `crate::flags` (`LanguageVariant`,
// `ScriptKind`). Only the generated stringers are ported here.

impl LanguageVariant {
    // Go: core/languagevariant_stringer_generated.go String
    #[must_use]
    pub fn string(self) -> String {
        match self {
            LanguageVariant::STANDARD => "LanguageVariantStandard".to_string(),
            LanguageVariant::JSX => "LanguageVariantJSX".to_string(),
            _ => format!("LanguageVariant({})", self.0),
        }
    }
}

impl std::fmt::Display for LanguageVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.string())
    }
}

impl ScriptKind {
    // Go: core/scriptkind_stringer_generated.go:26 String
    // tsgo#4712: values 5 (formerly ScriptKindExternal) and 7 (formerly
    // ScriptKindDeferred) are reserved and print as "ScriptKind(5)" and
    // "ScriptKind(7)".
    #[must_use]
    pub fn string(self) -> String {
        let name = match self {
            ScriptKind::UNKNOWN => "ScriptKindUnknown",
            ScriptKind::TS => "ScriptKindTS",
            ScriptKind::JSON => "ScriptKindJSON",
            _ => return format!("ScriptKind({})", self.0),
        };
        name.to_string()
    }
}

impl std::fmt::Display for ScriptKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.string())
    }
}

// ---------------------------------------------------------------------------
// tspath helpers used above. Private so they do not clash with a tspath port
// elsewhere in the crate. `GetDirectoryPath` and `GetBaseFileName` are the
// `frontend::tspath` ports.
// ---------------------------------------------------------------------------

// Go: tspath/extension.go:121 GetDeclarationFileExtension
fn tspath_get_declaration_file_extension(file_name: &str) -> String {
    let base = tspath::get_base_file_name(file_name);
    // Go: tspath.SupportedDeclarationExtensions
    for ext in [".d.ts", ".d.cts", ".d.mts"] {
        if base.ends_with(ext) {
            return ext.to_string();
        }
    }
    if base.ends_with(".ts") {
        if let Some(index) = base.find(".d.") {
            return base[index..].to_string();
        }
    }
    String::new()
}

// Go: tspath/extension.go:113 IsDeclarationFileName
fn tspath_is_declaration_file_name(file_name: &str) -> bool {
    !tspath_get_declaration_file_extension(file_name).is_empty()
}

// Go: tspath/path.go:1116 ForEachAncestorDirectory
// PORT: the callback returns only `stop`; the only caller here has no result.
fn tspath_for_each_ancestor_directory(
    directory: &str,
    callback: &mut dyn FnMut(&str) -> bool,
) -> bool {
    let mut directory = directory.to_string();
    loop {
        if callback(&directory) {
            return true;
        }

        let parent_path = tspath::get_directory_path(&directory);
        if parent_path == directory {
            return false;
        }

        directory = parent_path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TS has no default type roots without a directory; Go panicked here.
    #[test]
    fn no_directory_gives_no_default_type_roots() {
        let options = CompilerOptions::default();
        assert_eq!(options.get_effective_type_roots(""), (Vec::new(), false));
        let (roots, from_config) = options.get_effective_type_roots("/a");
        assert_eq!(roots, ["/a/node_modules/@types", "/node_modules/@types"]);
        assert!(!from_config);
    }
}
