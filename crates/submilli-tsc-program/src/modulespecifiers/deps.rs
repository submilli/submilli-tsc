//! The parts of Go `internal/module`, `internal/core` (pattern.go),
//! `internal/stringutil` and `internal/outputpaths` that modulespecifiers
//! uses.
//!
//! PORT: the Go `module` and `outputpaths` packages are ported under
//! `src/frontend/`, which `lib.rs` does not compile, and they need the full
//! resolver. These are copies of the small functions this package calls.

use crate::prelude::*;
use submilli_tsc_core::hashing::{KeyedHashSet, KeyedIndexMap};

use super::packagejson::TYPE_SCRIPT_VERSION;
use super::semver;
use super::tspath;

// Go: module/util.go:17 IsApplicableVersionedTypesKey
pub fn is_applicable_versioned_types_key(key: &str) -> bool {
    let Some(rest) = key.strip_prefix("types@") else {
        return false;
    };
    let (range, ok) = semver::try_parse_version_range(rest);
    if !ok {
        return false;
    }
    range.test(&semver::must_parse_version(TYPE_SCRIPT_VERSION))
}

// Go: module/util.go:76 UnmangleScopedPackageName
pub fn unmangle_scoped_package_name(package_name: &str) -> String {
    if let Some((before, after)) = package_name.split_once("__") {
        return format!("@{before}/{after}");
    }
    package_name.to_string()
}

// Go: module/util.go:88 GetPackageNameFromTypesPackageName
pub fn get_package_name_from_types_package_name(mangled_name: &str) -> String {
    if let Some(without_at_type_prefix) = mangled_name.strip_prefix("@types/") {
        return unmangle_scoped_package_name(without_at_type_prefix);
    }
    mangled_name.to_string()
}

// Go: module/util.go:65 MangleScopedPackageName
pub fn mangle_scoped_package_name(package_name: &str) -> String {
    if let Some(scoped) = package_name.strip_prefix('@') {
        let Some((scope, name)) = scoped.split_once('/') else {
            return package_name.to_string();
        };
        return format!("{scope}__{name}");
    }
    package_name.to_string()
}

// Go: module/util.go:189 TryGetJSExtensionForFile
// TryGetJSExtensionForFile maps TS/JS/DTS extensions to the output JS-side extension.
// Returns an empty string if the extension is unsupported.
pub fn try_get_js_extension_for_file(file_name: &str) -> &'static str {
    let ext = tspath::try_get_extension_from_path(file_name);
    match ext {
        tspath::EXTENSION_TS | tspath::EXTENSION_DTS => tspath::EXTENSION_JS,
        // `.js`: the `jsx` option (`preserve` gave `.jsx`) is deleted (R-11).
        tspath::EXTENSION_TSX => tspath::EXTENSION_JS,
        tspath::EXTENSION_JS | tspath::EXTENSION_JSX | tspath::EXTENSION_JSON => ext,
        tspath::EXTENSION_DMTS | tspath::EXTENSION_MTS | tspath::EXTENSION_MJS => {
            tspath::EXTENSION_MJS
        }
        tspath::EXTENSION_DCTS | tspath::EXTENSION_CTS | tspath::EXTENSION_CJS => {
            tspath::EXTENSION_CJS
        }
        _ => "",
    }
}

// Go: module/resolver.go:2148 GetConditions
pub fn get_conditions(
    options: &CompilerOptions,
    mut resolution_mode: ResolutionMode,
) -> Vec<String> {
    if resolution_mode == ModuleKind::NONE {
        resolution_mode = ModuleKind::ES_NEXT;
    }
    let custom_conditions = options.custom_conditions.as_deref().unwrap_or_default();
    let mut conditions: Vec<String> = Vec::with_capacity(custom_conditions.len().saturating_add(3));
    if resolution_mode == ModuleKind::ES_NEXT {
        conditions.push("import".to_string());
    } else {
        conditions.push("require".to_string());
    }

    conditions.push("types".to_string());
    conditions.extend(custom_conditions.iter().cloned());
    conditions
}

// Go: core/pattern.go:5 Pattern
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pattern {
    pub text: String,
    pub star_index: isize, // -1 for exact match
}

impl Pattern {
    /// The text before the star and after it, or `None` for no star
    /// (`star_index` -1) or an index that is not a char boundary of the text.
    fn around_star(&self) -> Option<(&str, &str)> {
        let star = usize::try_from(self.star_index).ok()?;
        let (prefix, rest) = self.text.split_at_checked(star)?;
        Some((prefix, rest.get(1..)?))
    }

    // Go: core/pattern.go:18 IsValid
    pub fn is_valid(&self) -> bool {
        self.star_index == -1
            || usize::try_from(self.star_index).is_ok_and(|star| star < self.text.len())
    }

    // Go: core/pattern.go:22 Matches
    // PORT: Go compares bytes. `text` and `candidate` are port forms, so
    // this compares their Go bytes (see `scanner_util::UNIT_MARKER`).
    // `star_index` is the port offset of the star. A pattern that is not
    // valid (Go slices out of range there) matches nothing.
    pub fn matches(&self, candidate: &str) -> bool {
        if self.star_index == -1 {
            return self.text == candidate;
        }
        let Some((prefix, suffix)) = self.around_star() else {
            return false;
        };
        byte_len(candidate).saturating_add(1) >= byte_len(&self.text)
            && has_byte_prefix(candidate, prefix)
            && has_byte_suffix(candidate, suffix)
    }

    /// Go `StarIndex`: the Go byte offset of the star, or -1.
    fn byte_star_index(&self) -> isize {
        match self.around_star() {
            Some((prefix, _)) => isize::try_from(byte_len(prefix)).unwrap_or(isize::MAX),
            None => -1,
        }
    }
}

// Go: core/pattern.go:10 TryParsePattern
pub fn try_parse_pattern(pattern: &str) -> Pattern {
    match pattern.split_once('*') {
        None => Pattern {
            text: pattern.to_string(),
            star_index: -1,
        },
        Some((before, after)) if !after.contains('*') => Pattern {
            text: pattern.to_string(),
            star_index: isize::try_from(before.len()).unwrap_or(isize::MAX),
        },
        Some(_) => Pattern::default(),
    }
}

// Go: core/pattern.go:41 FindBestPatternMatch
pub fn find_best_pattern_match(values: &[Pattern], candidate: &str) -> Pattern {
    let mut best_pattern = Pattern::default();
    let mut longest_match_prefix_length: isize = -1;
    for pattern in values {
        let star_index = pattern.byte_star_index();
        if (star_index == -1 || star_index > longest_match_prefix_length)
            && pattern.matches(candidate)
        {
            best_pattern = pattern.clone();
            longest_match_prefix_length = star_index;
        }
    }
    best_pattern
}

// Go: module/resolver.go:2209 ParsedPatterns
// PORT: the exact names hash under the keys of the table they come from,
// the program's (D-080); `None` for a nil table.
#[derive(Clone, Debug, Default)]
pub struct ParsedPatterns {
    matchable_string_set: Option<KeyedHashSet<String>>,
    patterns: Vec<Pattern>,
}

// Go: module/resolver.go:2218 TryParsePatterns
pub fn try_parse_patterns(
    path_mappings: Option<&KeyedIndexMap<String, Option<Vec<String>>>>,
) -> ParsedPatterns {
    let mut result = ParsedPatterns::default();
    let Some(path_mappings) = path_mappings else {
        return result;
    };
    let matchable_string_set = result
        .matchable_string_set
        .insert(path_mappings.hasher().hash_set());
    for path in path_mappings.keys() {
        let pattern = try_parse_pattern(path);
        if pattern.is_valid() {
            if pattern.star_index == -1 {
                matchable_string_set.insert(path.clone());
            } else {
                result.patterns.push(pattern);
            }
        }
    }
    result
}

// Go: module/resolver.go:2257 MatchPatternOrExact
pub fn match_pattern_or_exact(patterns: &ParsedPatterns, candidate: &str) -> Pattern {
    if patterns
        .matchable_string_set
        .as_ref()
        .is_some_and(|set| set.contains(candidate))
    {
        return Pattern {
            text: candidate.to_string(),
            star_index: -1,
        };
    }
    if patterns.patterns.is_empty() {
        return Pattern::default();
    }
    find_best_pattern_match(&patterns.patterns, candidate)
}

// Go: core/core.go:714 IndexAfter
pub fn index_after(s: &str, pattern: &str, start_index: usize) -> isize {
    match s.get(start_index..).and_then(|rest| rest.find(pattern)) {
        None => -1,
        Some(matched) => isize::try_from(matched.saturating_add(start_index)).unwrap_or(isize::MAX),
    }
}

// Go: core/core.go:862 CompareBooleans
// CompareBooleans treats true as greater than false.
pub fn compare_booleans(a: bool, b: bool) -> i32 {
    if a && !b {
        1
    } else if !a && b {
        -1
    } else {
        0
    }
}

// Go: stringutil/compare.go:74 HasPrefix
// PORT: compares the Go bytes of the port forms (see
// `scanner_util::UNIT_MARKER`).
pub fn has_prefix(s: &str, prefix: &str, case_sensitive: bool) -> bool {
    let (s, prefix) = (text_bytes(s), text_bytes(prefix));
    if case_sensitive {
        return s.starts_with(&prefix);
    }
    s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(&prefix))
}

// Go: stringutil/compare.go:84 HasSuffix
// PORT: see `has_prefix`.
pub fn has_suffix(s: &str, suffix: &str, case_sensitive: bool) -> bool {
    let (s, suffix) = (text_bytes(s), text_bytes(suffix));
    if case_sensitive {
        return s.ends_with(&suffix);
    }
    s.len()
        .checked_sub(suffix.len())
        .and_then(|start| s.get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(&suffix))
}
// PORT: Go uses strings.EqualFold (Unicode simple folding). This compares
// ASCII case only, which matches for the ASCII paths in practice.

// Go: stringutil/compare.go:94 HasPrefixAndSuffixWithoutOverlap
pub fn has_prefix_and_suffix_without_overlap(
    s: &str,
    prefix: &str,
    suffix: &str,
    case_sensitive: bool,
) -> bool {
    if byte_len(prefix).saturating_add(byte_len(suffix)) > byte_len(s) {
        return false;
    }
    has_prefix(s, prefix, case_sensitive) && has_suffix(s, suffix, case_sensitive)
}

// Go: outputpaths/outputpaths.go:122 GetOutputJSFileNameWorker
pub fn get_output_js_file_name_worker(input_file_name: &str) -> String {
    tspath::change_extension(input_file_name, get_output_extension(input_file_name))
}

// Go: outputpaths/outputpaths.go:127 GetOutputDeclarationFileNameWorker
pub fn get_output_declaration_file_name_worker(input_file_name: &str) -> String {
    // #4712: Go `ChangeToDeclarationExtension`, not `ChangeExtension`.
    change_to_declaration_extension(input_file_name)
}

// Go: outputpaths/outputpaths.go:186 ChangeToDeclarationExtension (#4712, ts#64581)
/// `path` with its declaration extension (Go
/// `GetDeclarationEmitExtensionForPath`).
// PORT: Go first gives a path whose extension a content mapper rewrites, or
// that has a content mapper extension, a declaration extension of its own;
// DEL-001 deleted the content mappers.
pub fn change_to_declaration_extension(path: &str) -> String {
    change_to_declaration_extension_unexported(path)
}

// Go: outputpaths/outputpaths.go:196 changeToDeclarationExtension (ts#64581)
// PORT: Go's private `changeToDeclarationExtension` has the snake name of
// the exported one, so it gets the `_unexported` suffix.
fn change_to_declaration_extension_unexported(path: &str) -> String {
    let mut path_without_extension = tspath::remove_file_extension(path);
    if path_without_extension == path {
        let extension = tspath::get_any_extension_from_path(path, &[], false);
        if !extension.is_empty() {
            path_without_extension = tspath::remove_extension(path, &extension);
        }
    }
    format!(
        "{}{}",
        path_without_extension,
        tspath::get_declaration_emit_extension_for_path(path)
    )
}

// Go: outputpaths/outputpaths.go:145 GetOutputExtension
// PORT: no `jsx` parameter. The `jsx` option is deleted (R-11), and only
// `jsx: preserve` gave `.jsx`.
pub fn get_output_extension(file_name: &str) -> &'static str {
    if tspath::file_extension_is(file_name, tspath::EXTENSION_JSON) {
        tspath::EXTENSION_JSON
    } else if tspath::file_extension_is_one_of(
        file_name,
        &[tspath::EXTENSION_MTS, tspath::EXTENSION_MJS],
    ) {
        tspath::EXTENSION_MJS
    } else if tspath::file_extension_is_one_of(
        file_name,
        &[tspath::EXTENSION_CTS, tspath::EXTENSION_CJS],
    ) {
        tspath::EXTENSION_CJS
    } else {
        tspath::EXTENSION_JS
    }
}
