//! Port of modulespecifiers/util.go.
//!
//! Path and package helpers of specifier generation.

use crate::prelude::*;

use std::rc::Rc;

use crate::gostd::regexp;
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedState};

use super::deps;
use super::specifiers::{get_all_module_paths, get_info, try_get_module_name_as_node_module};
use super::tspath;
use super::types::*;

// Go: modulespecifiers/util.go:30 comparePathsByRedirect
// PORT: Go sorts the project reference redirects first
// (`compareBooleans(b.isRedirect, a.isRedirect)`); DEL-012 deleted project
// references, so no path is a redirect.
pub(crate) fn compare_paths_by_redirect(
    a: &ModulePath,
    b: &ModulePath,
    use_case_sensitive_file_names: bool,
) -> i32 {
    let c = tspath::compare_number_of_directory_separators(&a.file_name, &b.file_name);
    if c != 0 {
        return c;
    }
    // Strada relies on Map insertion order to break remaining ties deterministically;
    // Go maps are unordered, so compare paths to keep the ordering stable.
    tspath::compare_paths(
        &a.file_name,
        &b.file_name,
        &tspath::ComparePathsOptions {
            use_case_sensitive_file_names,
            ..Default::default()
        },
    )
}

// Go: modulespecifiers/util.go:43 PathIsBareSpecifier
pub fn path_is_bare_specifier(path: &str) -> bool {
    !tspath::path_is_absolute(path) && !tspath::path_is_relative(path)
}

// Go: modulespecifiers/util.go:20 regexPatternCacheKey
#[derive(Clone, PartialEq, Eq, Hash)]
struct RegexPatternCacheKey {
    pattern: String,
    case_insensitive: bool,
}

// Go: modulespecifiers/util.go:27 regexPatternCache
/// The compiled patterns of `is_excluded_by_regex`. A checker owns one
/// (`CheckerShape::regex_pattern_cache`).
// PORT: Go guards a process-wide map with a sync.RWMutex; one checker runs on
// one thread, so this is a `RefCell`. A lent cache (`crate::cells`) reads as
// a miss and keeps nothing. The patterns hash under the program's keys
// (D-080).
pub struct RegexPatternCache {
    patterns: RefCell<KeyedHashMap<RegexPatternCacheKey, Option<Rc<regexp::Regexp>>>>,
}

impl RegexPatternCache {
    /// An empty cache under `keys`.
    #[must_use]
    pub fn new(keys: &KeyedState) -> Self {
        RegexPatternCache {
            patterns: RefCell::new(keys.hash_map()),
        }
    }
}

/// The number of patterns that `cache` holds, for tests.
#[cfg(any(test, feature = "test-support"))]
pub fn cached_pattern_count(cache: &RegexPatternCache) -> usize {
    cache.patterns.read(KeyedHashMap::len).unwrap_or_default()
}

// Go: modulespecifiers/util.go:47 IsExcludedByRegex
pub fn is_excluded_by_regex(
    cache: &RegexPatternCache,
    module_specifier: &str,
    excludes: &[String],
) -> bool {
    for pattern in excludes {
        let Some(re) = string_to_regex(cache, pattern) else {
            continue;
        };
        if re.match_string(module_specifier) {
            return true;
        }
    }
    false
}

// Go: modulespecifiers/util.go:60 stringToRegex
fn string_to_regex(cache: &RegexPatternCache, pattern: &str) -> Option<Rc<regexp::Regexp>> {
    let mut pattern = pattern;
    let mut case_insensitive = false;

    let pb = pattern.as_bytes();
    if pb.len() > 2 && pb.first() == Some(&b'/') {
        // PORT: Go's strings.LastIndex returns -1 when there is no match;
        // pattern[0] is '/', so there is always one.
        let last_slash = pattern.rfind('/').unwrap_or(0);
        if last_slash > 0 {
            // A `/` at 1..last_slash with no `\\` before it (the byte before
            // index 1 is the leading `/`).
            let head = pb.get(..last_slash).unwrap_or_default();
            let has_unescaped_middle_slash = head
                .iter()
                .zip(head.iter().skip(1))
                .any(|(&before, &byte)| byte == b'/' && before != b'\\');

            if !has_unescaped_middle_slash
                && let (Some(flags), Some(body)) = (
                    pattern.get(last_slash.saturating_add(1)..),
                    pattern.get(1..last_slash),
                )
            {
                pattern = body;

                for flag in flags.chars() {
                    if flag == 'i' {
                        case_insensitive = true;
                    }
                }
            }
        }
    }
    let key = RegexPatternCacheKey {
        pattern: pattern.to_string(),
        case_insensitive,
    };

    if let Some(re) = cache
        .patterns
        .read(|cache| cache.get(&key).cloned())
        .flatten()
    {
        return re;
    }

    let _ = cache.patterns.write(|cache| {
        if cache.len() > 1000 {
            cache.clear();
        }
    });

    let compile_pattern = if case_insensitive {
        format!("(?i:{pattern})")
    } else {
        pattern.to_string()
    };

    let compiled = regexp::compile_exported(&compile_pattern).ok().map(Rc::new);
    let _ = cache
        .patterns
        .write(|cache| cache.insert(key, compiled.clone()));
    compiled
}

// Go: modulespecifiers/util.go:136 ensurePathIsNonModuleName (at 673a5f17d713;
// ts#64159 uses tspath.EnsurePathIsNonModuleName, tspath/path.go:987)
/// Ensures a path is either absolute (prefixed with `/` or `c:`) or dot-relative (prefixed
/// with `./` or `../`) so as not to be confused with an unprefixed module name.
pub(crate) fn ensure_path_is_non_module_name(path: &str) -> String {
    if path_is_bare_specifier(path) {
        return format!("./{path}");
    }
    path.to_string()
}

// Go: modulespecifiers/util.go:125 GetJSExtensionForDeclarationFileExtension
pub fn get_js_extension_for_declaration_file_extension(ext: &str) -> String {
    match ext {
        tspath::EXTENSION_DTS => tspath::EXTENSION_JS.to_string(),
        tspath::EXTENSION_DMTS => tspath::EXTENSION_MJS.to_string(),
        tspath::EXTENSION_DCTS => tspath::EXTENSION_CJS.to_string(),
        // .d.json.ts and the like (Go slices out of range on a shorter one).
        _ => ext
            .get(".d".len()..ext.len().saturating_sub(tspath::EXTENSION_TS.len()))
            .unwrap_or_default()
            .to_string(),
    }
}

// Go: modulespecifiers/util.go:141 TryGetRealFileNameForNonJSDeclarationFileName
/// Remaps files like `foo.d.json.ts` or `foo.module.d.css.ts` back to their
/// real non-JS names.
pub fn try_get_real_file_name_for_non_js_declaration_file_name(file_name: &str) -> String {
    let base_name = tspath::get_base_file_name(file_name);
    // Ends with .ts, contains ".d.", and is NOT a standard .d.ts file
    if !file_name.ends_with(tspath::EXTENSION_TS)
        || !base_name.contains(".d.")
        || base_name.ends_with(tspath::EXTENSION_DTS)
    {
        return String::new();
    }
    let no_extension = tspath::remove_extension(file_name, tspath::EXTENSION_TS);
    // PORT: Go slices from LastIndex, which is -1 (whole string) when there
    // is no dot. A ".d." is present, so there is always a dot.
    let last_dot_index = no_extension.rfind('.').unwrap_or(0);
    let ext = no_extension.get(last_dot_index..).unwrap_or_default();
    let before = no_extension
        .split_once(".d.")
        .map_or(no_extension, |(before, _)| before);
    format!("{before}{ext}")
}

// Go: modulespecifiers/util.go:156 getJSExtensionForFile
pub(crate) fn get_js_extension_for_file(
    file_name: &str,
    options: &CompilerOptions,
) -> &'static str {
    // Go panics on an unsupported extension ("Extension .. is unsupported",
    // through `extensionFromPath`). The callers in `process_ending` pass a
    // name whose extension `remove_file_extension` knows (it returns before
    // for another), and the one in `try_get_module_name_from_exports_or_imports`
    // the result of `get_output_declaration_file_name_worker`, which ends in
    // `.d.ts`, `.d.mts` or `.d.cts`; `try_get_js_extension_for_file` maps each
    // of them, so the empty extension it gives for another is not reached.
    deps::try_get_js_extension_for_file(file_name)
}

// Go: modulespecifiers/util.go:176 extensionFromPath
// PORT: only `getJSExtensionForFile`'s panic message read it; it went with
// that panic (SAF-006).

// Go: modulespecifiers/util.go:184 tryGetAnyFileFromPath
pub(crate) fn try_get_any_file_from_path(
    host: &dyn ModuleSpecifierGenerationHost,
    path: &str,
) -> bool {
    // !!! TODO: shouldn't this use readdir instead of fileexists for perf?
    // We check all js, `node` and `json` extensions in addition to TS, since node module resolution would also choose those over the directory
    // PORT: Go builds the groups with tsoptions.GetSupportedExtensions
    // (AllowJs plus the extra extensions ".node" and ".json"). tsgo#4712:
    // neither is a built-in extension, so each is added as its own group
    // after tspath.AllSupportedExtensions.
    let extra_groups: &[&[&str]] = &[&[".node"], &[".json"]];
    let ext_groups = tspath::ALL_SUPPORTED_EXTENSIONS.iter().chain(extra_groups);
    for exts in ext_groups {
        for e in exts.iter() {
            let full_path = format!("{path}{e}");
            if host.file_exists(&tspath::get_normalized_absolute_path(
                &full_path,
                &host.get_current_directory(),
            )) {
                return true;
            }
        }
    }
    false
}

// Go: modulespecifiers/util.go:203 getPathsRelativeToRootDirs
pub(crate) fn get_paths_relative_to_root_dirs(
    path: &str,
    root_dirs: &[String],
    use_case_sensitive_file_names: bool,
) -> Vec<String> {
    let mut results = Vec::new();
    for root_dir in root_dirs {
        let relative_path =
            get_relative_path_if_in_same_volume(path, root_dir, use_case_sensitive_file_names);
        if !is_path_relative_to_parent(&relative_path) {
            results.push(relative_path);
        }
    }
    results
}

// Go: modulespecifiers/util.go:214 isPathRelativeToParent
// ts#64159 (tspath/relative_path.go:44 RelativePath.IsParentRelative): ".." or
// "../..." only, not a name that starts with ".." ("..foo.ts").
pub(crate) fn is_path_relative_to_parent(path: &str) -> bool {
    path == ".." || path.starts_with("../")
}

// Go: modulespecifiers/util.go:218 getRelativePathIfInSameVolume
pub(crate) fn get_relative_path_if_in_same_volume(
    path: &str,
    directory_path: &str,
    use_case_sensitive_file_names: bool,
) -> String {
    let relative_path = tspath::get_relative_path_to_directory_or_url(
        directory_path,
        path,
        false,
        &tspath::ComparePathsOptions {
            use_case_sensitive_file_names,
            current_directory: directory_path.to_string(),
        },
    );
    if tspath::is_rooted_disk_path(&relative_path) {
        return String::new();
    }
    relative_path
}

// Go: modulespecifiers/util.go:241 packageJsonPathsAreEqual
pub(crate) fn package_json_paths_are_equal(
    a: &str,
    b: &str,
    options: &tspath::ComparePathsOptions,
) -> bool {
    if a == b {
        return true;
    }
    if a.is_empty() || b.is_empty() {
        return false;
    }
    tspath::compare_paths(a, b, options) == 0
}

// Go: modulespecifiers/util.go:251 prefersTsExtension
pub(crate) fn prefers_ts_extension(allowed_endings: &[ModuleSpecifierEnding]) -> bool {
    let js_priority = index_of(allowed_endings, ModuleSpecifierEnding::JsExtension);
    let ts_priority = index_of(allowed_endings, ModuleSpecifierEnding::TsExtension);
    if ts_priority > -1 {
        return ts_priority < js_priority;
    }
    false
}

/// Go `slices.Index`: the first index of `value`, or -1.
pub(crate) fn index_of(endings: &[ModuleSpecifierEnding], value: ModuleSpecifierEnding) -> isize {
    endings
        .iter()
        .position(|e| *e == value)
        .map_or(-1, |i| isize::try_from(i).unwrap_or(isize::MAX))
}

// Go: modulespecifiers/util.go:260 replaceFirstStar
// PORT: Go joins the bytes (see `scanner_util::value_form`).
pub(crate) fn replace_first_star(s: &str, replacement: &str) -> String {
    value_form_owned(s.replacen('*', replacement, 1))
}

// Go: modulespecifiers/util.go:264 NodeModulePathParts
// PORT: the port keeps the index form of Go N. `package_root_index` is -1
// when the file has no package root (Go N' `IsDirectNodeModulesFile`,
// util.go:333).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeModulePathParts {
    pub top_level_node_modules_index: isize,
    pub top_level_package_name_index: isize,
    pub package_root_index: isize,
    pub file_name_index: isize,
}

// Go: modulespecifiers/util.go:274 nodeModulesPathParseState
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NodeModulesPathParseState {
    BeforeNodeModules,
    NodeModules,
    Scope,
    PackageContent,
}

// Go: modulespecifiers/util.go:283 GetNodeModulePathParts
pub fn get_node_module_path_parts(full_path: &str) -> Option<NodeModulePathParts> {
    // If fullPath can't be valid module file within node_modules, returns undefined.
    // Example of expected pattern: /base/path/node_modules/[@scope/otherpackage/@otherscope/node_modules/]package/[subdirectory/]file.js
    // Returns indices:                       ^            ^                                                      ^             ^
    use NodeModulesPathParseState::*;

    let mut top_level_node_modules_index: isize = 0;
    let mut top_level_package_name_index: isize = 0;
    // ts#64159 (util.go:287): -1 until a package root is found, so a path
    // that ends in a scope (`node_modules/@a.d.ts`) has no package root.
    let mut package_root_index: isize = -1;

    let mut part_start: isize = 0;
    let mut part_end: isize = 0;
    let mut state = BeforeNodeModules;

    let bytes = full_path.as_bytes();
    // `part_start` is 0 or the offset of a `/` (`index_after`), in the text.
    let rest_at = |start: isize| {
        usize::try_from(start)
            .ok()
            .and_then(|start| full_path.get(start..))
            .unwrap_or_default()
    };
    while part_end >= 0 {
        part_start = part_end;
        let after_start = usize::try_from(part_start.saturating_add(1)).unwrap_or(usize::MAX);
        part_end = deps::index_after(full_path, "/", after_start);
        match state {
            BeforeNodeModules => {
                if rest_at(part_start).starts_with("/node_modules/") {
                    top_level_node_modules_index = part_start;
                    top_level_package_name_index = part_end;
                    state = NodeModules;
                }
            }
            NodeModules | Scope => {
                // Go N' util.go:300-303: a path that ends in `/node_modules/`
                // has no package name.
                if state == NodeModules && after_start >= bytes.len() {
                    return None;
                }
                if state == NodeModules && bytes.get(after_start) == Some(&b'@') {
                    state = Scope;
                } else {
                    package_root_index = part_end;
                    state = PackageContent;
                }
            }
            PackageContent => {
                if rest_at(part_start).starts_with("/node_modules/") {
                    state = NodeModules;
                } else {
                    state = PackageContent;
                }
            }
        }
    }

    let file_name_index = part_start;

    if state > NodeModules {
        return Some(NodeModulePathParts {
            top_level_node_modules_index,
            top_level_package_name_index,
            package_root_index,
            file_name_index,
        });
    }
    None
}

// Go: modulespecifiers/util.go:353 GetNodeModulesPackageName
pub fn get_node_modules_package_name(
    ast: &Ast,
    compiler_options: &CompilerOptions,
    importing_source_file: Node, // !!! | FutureSourceFile
    node_modules_file_name: &str,
    host: &dyn ModuleSpecifierGenerationHost,
    preferences: &UserPreferences,
    options: ModuleSpecifierOptions,
) -> String {
    let info = get_info(&importing_source_file.file_name(ast), host);
    let module_paths = get_all_module_paths(
        &info,
        node_modules_file_name,
        host,
        compiler_options,
        preferences,
        options,
    );
    for module_path in &module_paths {
        let result = try_get_module_name_as_node_module(
            ast,
            module_path,
            &info,
            &importing_source_file,
            host,
            compiler_options,
            preferences,
            true, /*packageNameOnly*/
            options.override_import_mode,
        );
        if !result.is_empty() {
            return result;
        }
    }
    String::new()
}

// Go: modulespecifiers/util.go:380 GetPackageNameFromDirectory
pub fn get_package_name_from_directory(file_or_directory_path: &str) -> String {
    let Some(idx) = file_or_directory_path.rfind("/node_modules/") else {
        return String::new();
    };

    let basename = file_or_directory_path
        .get(idx.saturating_add("/node_modules/".len())..)
        .unwrap_or_default();
    // PORT: Go indexes basename[0] and panics on an empty basename (a path
    // that ends in "/node_modules/"); an empty basename gives "" here.
    if basename.starts_with('.') {
        return String::new();
    }

    let Some((scope_or_name, after_slash)) = basename.split_once('/') else {
        return basename.to_string();
    };

    if !basename.starts_with('@') || after_slash.is_empty() {
        return scope_or_name.to_string();
    }

    let Some((name, _)) = after_slash.split_once('/') else {
        return basename.to_string();
    };

    format!("{scope_or_name}/{name}")
}

// Go: modulespecifiers/util.go:410 ProcessEntrypointEnding
// PORT: not ported. It takes a `module.ResolvedEntrypoint`, which only the
// language service auto-import code produces.

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::*;

    // Go: modulespecifiers/specifiers_test.go:436 TestIsPathRelativeToParent (ts#64159)
    #[test]
    fn is_path_relative_to_parent_needs_a_parent_segment() {
        for (path, expected) in [
            ("..", true),
            ("../sibling.ts", true),
            ("..foo.ts", false),
            ("child/..foo.ts", false),
        ] {
            assert_eq!(is_path_relative_to_parent(path), expected, "{path}");
        }
    }

    // Go: modulespecifiers/specifiers_test.go:16 TestGetNodeModulePathParts (ts#64159),
    // the nil, package root and `isDirectNodeModulesFile` cases, and the ls
    // skeptic's specifier-direct-pkg probe paths. A path that ends in a scope
    // kept package root 0, and willRenameFiles then panicked in
    // tryDirectoryWithPackageJson.
    #[test]
    fn get_node_module_path_parts_package_root() {
        assert_eq!(get_node_module_path_parts("/workspace/src/index.ts"), None);
        for (path, root) in [
            (
                "/workspace/node_modules/pkg/lib/index.d.ts",
                "/workspace/node_modules/pkg",
            ),
            (
                "/node_modules/@scope/pkg/index.d.ts",
                "/node_modules/@scope/pkg",
            ),
            ("c:/node_modules/pkg/index.d.ts", "c:/node_modules/pkg"),
            (
                "/workspace/node_modules/pkg/node_modules/@scope/dep/index.d.ts",
                "/workspace/node_modules/pkg/node_modules/@scope/dep",
            ),
        ] {
            let parts = get_node_module_path_parts(path).unwrap();
            assert_eq!(
                &path[..usize::try_from(parts.package_root_index).unwrap()],
                root,
                "{path}"
            );
        }
        for path in [
            "/workspace/node_modules/pkg",
            "/workspace/node_modules/@scope",
            "/p/node_modules/plain.d.ts",
            "/p/node_modules/@foo.d.ts",
            "/p/node_modules/@scope/direct.d.ts",
            "c:/node_modules/@foo.d.ts",
        ] {
            let parts = get_node_module_path_parts(path).unwrap();
            assert_eq!(parts.package_root_index, -1, "{path}");
        }
    }

    // Go: modulespecifiers/util.go:300-303 (ts#64159): a path that ends in
    // `/node_modules/` has no package name, so Go N' returns nil. The port
    // read the byte after the end and panicked.
    #[test]
    fn get_node_module_path_parts_node_modules_end() {
        for path in [
            "/workspace/node_modules/",
            "/node_modules/",
            "/workspace/node_modules/pkg/node_modules/",
            "/workspace/node_modules/@scope/pkg/node_modules/",
        ] {
            assert_eq!(get_node_module_path_parts(path), None, "{path}");
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod regex_cache_tests {
    use super::*;
    use crate::modulespecifiers as ms;

    // A pattern compiles once, by its text and its case flag; a pattern that
    // does not compile is kept as `None`, and excludes nothing.
    #[test]
    fn a_pattern_is_kept_by_its_text_and_case() {
        let cache = RegexPatternCache::new(&submilli_tsc_core::hashing::KeyedState::for_tests());
        let excludes = |pattern: &str| vec![pattern.to_string()];
        assert!(is_excluded_by_regex(&cache, "a/lib", &excludes("lib$")));
        assert!(!is_excluded_by_regex(&cache, "a/src", &excludes("lib$")));
        assert_eq!(cached_pattern_count(&cache), 1);
        let first = string_to_regex(&cache, "lib$").expect("compiles");
        let second = string_to_regex(&cache, "lib$").expect("compiles");
        assert!(Rc::ptr_eq(&first, &second), "one compile");

        assert!(is_excluded_by_regex(&cache, "A/LIB", &excludes("/lib$/i")));
        assert!(!is_excluded_by_regex(&cache, "A/LIB", &excludes("/lib$/")));
        assert_eq!(cached_pattern_count(&cache), 2);

        assert!(!is_excluded_by_regex(&cache, "(", &excludes("(")));
        assert_eq!(cached_pattern_count(&cache), 3);
        assert!(string_to_regex(&cache, "(").is_none());
    }

    // Go clears the map when it has more than 1,000 patterns, before the new
    // one goes in.
    #[test]
    fn the_cache_starts_again_past_its_limit() {
        let cache = RegexPatternCache::new(&submilli_tsc_core::hashing::KeyedState::for_tests());
        for i in 0..=1000 {
            string_to_regex(&cache, &format!("p{i}"));
        }
        assert_eq!(cached_pattern_count(&cache), 1001);
        string_to_regex(&cache, "p0");
        assert_eq!(
            cached_pattern_count(&cache),
            1001,
            "a kept pattern clears nothing"
        );
        string_to_regex(&cache, "new");
        assert_eq!(cached_pattern_count(&cache), 1);
    }
}
