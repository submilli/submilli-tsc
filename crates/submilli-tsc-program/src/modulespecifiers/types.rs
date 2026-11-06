//! Port of modulespecifiers/types.go.
//!
//! The types of specifier generation, and the host trait it reads through.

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

use super::packagejson::InfoCacheEntry;
use super::symlinks::KnownSymlinks;
use super::tspath;
use std::rc::Rc;
use submilli_tsc_core::hashing::KeyedState;

// Go: modulespecifiers/types.go:13 SourceFileForSpecifierGeneration
pub trait SourceFileForSpecifierGeneration {
    fn path(&self, ast: &Ast) -> tspath::Path;
    fn file_name(&self, ast: &Ast) -> String;
    fn imports(&self, ast: &Ast) -> Vec<Node>;
    // PORT: Go passes the same value to host methods that take an
    // `ast.HasFileName`. Host methods here take the source file node.
    fn node(&self) -> Node;
}

/// Go `*ast.SourceFile` implements `SourceFileForSpecifierGeneration`.
impl SourceFileForSpecifierGeneration for Node {
    fn path(&self, ast: &Ast) -> tspath::Path {
        tspath::Path(source_file_info(ast, *self).path.clone())
    }

    fn file_name(&self, ast: &Ast) -> String {
        source_file_file_name(ast, *self).to_string()
    }

    fn imports(&self, ast: &Ast) -> Vec<Node> {
        source_file_imports(ast, *self).iter().collect()
    }

    fn node(&self) -> Node {
        *self
    }
}

// Go: modulespecifiers/types.go:20 CheckerShape
// PORT: the checker methods take `&mut self`. Go reads
// `moduleSymbol.Declarations` and other symbol fields directly; `symbols`
// gives that access. The checker crate implements it for `Checker`
// (`checker/state.rs`), as Go's checker satisfies the interface.
pub trait CheckerShape {
    fn get_symbol_at_location(&mut self, node: Node) -> SymbolId;
    fn get_aliased_symbol(&mut self, symbol: SymbolId) -> SymbolId;
    fn symbols(&self) -> &SymbolArena<'_>;
    fn regex_pattern_cache(&self) -> &super::util::RegexPatternCache;
}

// Go: modulespecifiers/types.go:25 ResultKind
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResultKind {
    #[default]
    None,
    NodeModules,
    Paths,
    // PORT: no constructor since DEL-012: Go's `ResultKindRedirect` is the
    // result of a project reference redirect. The variant mirrors Go's enum
    // until ARC-007 (D-041).
    Redirect,
    Relative,
    Ambient,
}

// Go: modulespecifiers/types.go:36 ModuleSpecifiersResult (ts#63931)
#[derive(Clone, Debug, Default)]
pub struct ModuleSpecifiersResult {
    pub specifiers: Vec<String>,
    pub kind: ResultKind,
    pub ambient_module_symbol: SymbolId, // used to construct an import attributes node, if one is needed
}

// Go: modulespecifiers/types.go:42 ModulePath
// PORT: Go's `IsRedirect` marks the output of a project reference, which
// DEL-012 deleted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModulePath {
    pub file_name: String,
    pub is_in_node_modules: bool,
}

// Go: modulespecifiers/types.go:48 ModuleSpecifierGenerationHost
// PORT: methods that take `ast.HasFileName` or `*ast.StringLiteralLike`
// take a `Node`. Package.json entries are shared through `Rc`, as Go
// shares the `*packagejson.InfoCacheEntry` pointer.
pub trait ModuleSpecifierGenerationHost {
    // GetModuleResolutionCache() any // !!! TODO: adapt new resolution cache model
    fn get_symlink_cache(&self) -> Option<Rc<KnownSymlinks>>;
    // GetFileIncludeReasons() any // !!! TODO: adapt new resolution cache model
    fn get_global_typings_cache_location(&self) -> String;
    fn use_case_sensitive_file_names(&self) -> bool;
    fn get_current_directory(&self) -> String;
    // Go: modulespecifiers/types.go:57 BaseDirectory (ts#64159, rule R1): the
    // program's base directory, that is the config file's directory, or the
    // current directory without a config. It is the base of "paths"
    // (specifiers.go:524) and the project directory without a config file
    // (:593).
    // PORT: the default is the current directory. A host whose program knows
    // its base directory returns it.
    fn base_directory(&self) -> String {
        self.get_current_directory()
    }

    // PORT: Go's `GetProjectReferenceFromSource` and
    // `GetSourceOfProjectReferenceIfOutputIncluded` went with project
    // references (DEL-012).
    fn get_redirect_targets(&self, path: &tspath::Path) -> Vec<String>;

    fn file_exists(&self, path: &str) -> bool;

    fn get_nearest_ancestor_directory_with_package_json(&self, dirname: &str) -> String;
    fn get_package_json_info(&self, pkg_json_path: &str) -> Option<Rc<InfoCacheEntry>>;
    fn get_default_resolution_mode_for_file(&self, ast: &Ast, file: Node) -> ResolutionMode;
    fn get_resolved_module_from_module_specifier(
        &self,
        ast: &Ast,
        file: Node,
        module_specifier: Node,
    ) -> Option<ResolvedModule>;

    /// Latches an internal error with `message` on the program: module
    /// specifier generation met a state that Go panics on. The caller goes
    /// on with a neutral value, and the program boundary reports the
    /// failure.
    // PORT: not in Go, which panics there.
    fn fail(&self, message: &'static str);
    /// The keys of the maps that module specifier generation makes of
    /// paths: the program's (D-080).
    // PORT: not in Go, whose maps have a random seed.
    fn keys(&self) -> KeyedState;
    fn get_mode_for_usage_location(
        &self,
        ast: &Ast,
        file: Node,
        module_specifier: Node,
    ) -> ResolutionMode;
}

// Go: modulespecifiers/types.go:72 ImportModuleSpecifierPreference
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImportModuleSpecifierPreference {
    #[default]
    None, // "" !!!
    Shortest,        // "shortest"
    ProjectRelative, // "project-relative"
    Relative,        // "relative"
    NonRelative,     // "non-relative"
}

// Go: modulespecifiers/types.go:82 ImportModuleSpecifierEndingPreference
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImportModuleSpecifierEndingPreference {
    #[default]
    None, // "" !!!
    Auto,    // "auto"
    Minimal, // "minimal"
    Index,   // "index"
    Js,      // "js"
}

// Go: modulespecifiers/types.go:92 UserPreferences
#[derive(Clone, Debug, Default)]
pub struct UserPreferences {
    pub import_module_specifier_preference: ImportModuleSpecifierPreference,
    pub import_module_specifier_ending: ImportModuleSpecifierEndingPreference,
    pub auto_import_specifier_exclude_regexes: Vec<String>,
}

// Go: modulespecifiers/types.go:98 ModuleSpecifierOptions
#[derive(Clone, Copy, Debug, Default)]
pub struct ModuleSpecifierOptions {
    pub override_import_mode: ResolutionMode,
}

// Go: modulespecifiers/types.go:102 RelativePreferenceKind
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelativePreferenceKind {
    Relative,
    NonRelative,
    Shortest,
    ExternalNonRelative,
}

// Go: modulespecifiers/types.go:111 ModuleSpecifierEnding
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleSpecifierEnding {
    Minimal,
    Index,
    JsExtension,
    TsExtension,
}

// Go: modulespecifiers/types.go:120 MatchingMode
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchingMode {
    Exact,
    Directory,
    Pattern,
}
