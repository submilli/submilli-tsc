//! Include, exclude and wildcard matching over a virtual file system (Go
//! `vfs/vfsmatch`). It reads directories only through the `Fs` it is given.

use crate::frontend::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeSet;

// This file ports vfs/vfsmatch/vfsmatch.go and stringer_generated.go.
// It implements the glob matching algorithm specified in MATCHING_ALGORITHM.md.
// PORT: Go slices strings at byte offsets that can be inside a UTF-8
// sequence. Rust `str` cannot be sliced there, so the matcher compares byte
// slices and decodes runes like Go `utf8.DecodeRuneInString` (see
// `decode_rune`).

// Go: vfs/vfsmatch/vfsmatch.go:19 Usage
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Files,
    Directories,
    Exclude,
}

// Go: vfs/vfsmatch/stringer_generated.go:20 Usage.String
// PORT: a Rust enum has no out-of-range values, so the `Usage(%d)` branch
// is not needed.
impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Usage::Files => "Files",
            Usage::Directories => "Directories",
            Usage::Exclude => "Exclude",
        };
        f.write_str(name)
    }
}

// Go: vfs/vfsmatch/vfsmatch.go:28 UnlimitedDepth
// PORT: Go `math.MaxInt`. Go `int` is `i32` in this port.
/// Pass as the depth argument to indicate there is no depth limit.
pub const UNLIMITED_DEPTH: i32 = i32::MAX;

// Go: vfs/vfsmatch/vfsmatch.go:34 ReadDirectory
pub fn read_directory(
    host: &dyn Fs,
    current_dir: &str,
    path: &str,
    extensions: &[String],
    excludes: &[String],
    includes: &[String],
    depth: i32,
) -> Vec<String> {
    match_files(
        path,
        extensions,
        excludes,
        includes,
        host.use_case_sensitive_file_names(),
        current_dir,
        depth,
        host,
    )
}

// Go: vfs/vfsmatch/vfsmatch.go:41 IsImplicitGlob
/// Checks if a path component is implicitly a glob.
/// An "includes" path "foo" is implicitly a glob "foo/**/*" if its last component has no extension,
/// and does not contain any glob characters itself.
pub fn is_implicit_glob(last_path_component: &str) -> bool {
    !last_path_component.contains(['.', '*', '?'])
}

// Go: vfs/vfsmatch/vfsmatch.go:45 wildcardCharCodes
const WILDCARD_CHAR_CODES: [char; 2] = ['*', '?'];

// Go: vfs/vfsmatch/vfsmatch.go:47 getIncludeBasePath
fn get_include_base_path(absolute: &str) -> String {
    let Some(wildcard_offset) = absolute.find(WILDCARD_CHAR_CODES) else {
        // No "*" or "?" in the path
        if !has_extension(absolute) {
            return absolute.to_string();
        } else {
            return remove_trailing_directory_separator(&get_directory_path(absolute)).to_string();
        }
    };
    // ts#64159: Go `max(LastIndex(...), GetRootLength(absolute))`, so a
    // pattern in the root ("/*.ts", "c:/*.ts") has the root as its base path
    // (N: `max(..., 0)` gave "" and "c:"). A missing separator gives -1.
    // The wildcard and '/' are ASCII, so the cuts are on char boundaries.
    let before_wildcard = absolute.get(..wildcard_offset).unwrap_or_default();
    let end = before_wildcard
        .rfind('/')
        .map_or(0, |i| i)
        .max(get_root_length(absolute));
    absolute.get(..end).unwrap_or_default().to_string()
}

// Go: vfs/vfsmatch/vfsmatch.go:61 getBasePaths
/// Computes the unique non-wildcard base paths amongst the provided include patterns.
fn get_base_paths(
    path: &str,
    includes: &[String],
    use_case_sensitive_file_names: bool,
) -> Vec<String> {
    // Storage for our results in the form of literal paths (e.g. the paths as written by the user).
    let mut base_paths = vec![path.to_string()];

    if !includes.is_empty() {
        // Storage for literal base paths amongst the include patterns.
        let mut include_base_paths: Vec<String> = Vec::new();
        for include in includes {
            // We also need to check the relative paths by converting them to absolute and normalizing
            // in case they escape the base path (e.g "..\somedirectory")
            // ts#64159: a rooted include is normalized too.
            let absolute = if is_rooted_disk_path(include) {
                normalize_path(include)
            } else {
                normalize_path(&combine_paths(path, &[include.as_str()]))
            };
            // Append the literal and canonical candidate base paths.
            // ts#64159: Go `tspath.ToRootedDirectoryPath(getIncludeBasePath(absolute), path)`:
            // resolved against `path`, with no trailing separator except on a root.
            include_base_paths.push(resolve_path_without_trailing_directory_separator(
                path,
                &[&get_include_base_path(&absolute)],
            ));
        }

        // Sort the offsets array using either the literal or canonical path representations.
        // Go: vfs/vfsmatch/vfsmatch.go:82 slices.SortStableFunc(includeBasePaths,
        // caseSensitivity.ComparePaths) (ts#64159): the root compares without
        // case, the rest by the file system's case sensitivity (R3).
        crate::gostd::slices::sort_stable_func(&mut include_base_paths, |a, b| {
            crate::frontend::tspath::compare_rooted_text(a, b, use_case_sensitive_file_names)
        });

        // Iterate over each include base path and include unique base paths that are not a
        // subpath of an existing base path
        // Go tests rooted paths (`CaseSensitivity.ContainsPath`, vfsmatch.go:89):
        // `path` and the include base paths are rooted and normalized.
        for include_base_path in include_base_paths {
            if base_paths.iter().all(|basepath| {
                !contains_rooted_path(basepath, &include_base_path, use_case_sensitive_file_names)
            }) {
                base_paths.push(include_base_path);
            }
        }
    }

    base_paths
}

// Go: vfs/vfsmatch/vfsmatch.go:101 globPattern
/// A compiled glob pattern for matching file paths without regex.
#[derive(Clone, Debug, Default)]
struct GlobPattern {
    /// path segments to match (e.g., ["src", "**", "*.ts"])
    components: Vec<Component>,
    /// exclude patterns have different matching rules
    is_exclude: bool,
    case_sensitive: bool,
    /// for "files" patterns, exclude .min.js by default
    exclude_min_js: bool,
    /// PERF (cfgwalk1): bit `i` is set when component `i` is `**` (see
    /// `prefix_states`).
    double_asterisks: u64,
}

// Go: vfs/vfsmatch/vfsmatch.go:110 component
/// A single path segment in a glob pattern.
/// Examples: "src" (literal), "*" (wildcard), "*.ts" (wildcard), "**" (recursive)
#[derive(Clone, Debug)]
struct Component {
    kind: ComponentKind,
    /// for Literal: the exact string to match
    literal: String,
    /// PERF (cfgwalk1): the Go bytes of `literal` (see
    /// `scanner_util::UNIT_MARKER`), made once at compile time.
    literal_bytes: Vec<u8>,
    /// for Wildcard: parsed wildcard pattern
    segments: Vec<Segment>,
    /// Include patterns with wildcards skip common package folders (node_modules, etc.)
    skip_package_folders: bool,
}

// Go: vfs/vfsmatch/vfsmatch.go:118 componentKind
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComponentKind {
    /// exact match (e.g., "src")
    Literal,
    /// contains * or ? (e.g., "*.ts")
    Wildcard,
    /// ** matches zero or more directories
    DoubleAsterisk,
}

// Go: vfs/vfsmatch/vfsmatch.go:128 segment
/// A piece of a wildcard component.
/// Example: "*.ts" becomes [Star, Literal(".ts")]
#[derive(Clone, Debug)]
struct Segment {
    kind: SegmentKind,
    /// only for Literal
    literal: String,
    /// PERF (cfgwalk1): the Go bytes of `literal`, made once.
    literal_bytes: Vec<u8>,
}

// Go: vfs/vfsmatch/vfsmatch.go:133 segmentKind
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SegmentKind {
    /// exact text
    Literal,
    /// * matches any chars except /
    Star,
    /// ? matches single char except /
    Question,
}

// Go: vfs/vfsmatch/vfsmatch.go:143 compileGlobPattern
/// Compiles a glob spec (e.g., "src/**/*.ts") into a pattern.
/// Returns `None` if the pattern would match nothing.
fn compile_glob_pattern(
    spec: &str,
    base_path: &str,
    usage: Usage,
    case_sensitive: bool,
) -> Option<GlobPattern> {
    let mut parts = get_normalized_path_components(spec, base_path);
    // The components start with the root (`get_normalized_path_components`).
    let root = parts.first()?.clone();
    // ts#64544: dynamic file names compare with case.
    let case_sensitive = case_sensitive || is_encoded_dynamic_file_name(&root);

    // "src/**" without a filename matches nothing (for include patterns)
    if usage != Usage::Exclude && parts.last().map(String::as_str).unwrap_or("") == "**" {
        return None;
    }

    // Normalize root: "/home/" -> "/home"
    let root = remove_trailing_directory_separator(&root).to_string();
    // ts#64544: a dynamic root ("^/~ts-uri~/<scheme>/<authority>") is one
    // component per segment.
    if is_encoded_dynamic_file_name(&root) {
        let mut root_parts: Vec<String> = root.split('/').map(str::to_string).collect();
        root_parts.extend(parts.into_iter().skip(1));
        parts = root_parts;
    } else if let Some(first) = parts.first_mut() {
        *first = root;
    }

    // Directories implicitly match all files: "src" -> "src/**/*"
    if is_implicit_glob(parts.last().map(String::as_str).unwrap_or("")) {
        parts.push("**".to_string());
        parts.push("*".to_string());
    }

    let mut p = GlobPattern {
        is_exclude: usage == Usage::Exclude,
        case_sensitive,
        exclude_min_js: usage == Usage::Files,
        // Avoid slice growth during compilation.
        components: Vec::with_capacity(parts.len()),
        double_asterisks: 0,
    };

    for part in &parts {
        p.components
            .push(parse_component(part, usage != Usage::Exclude));
    }
    for (i, comp) in p.components.iter().enumerate().take(64) {
        if comp.kind == ComponentKind::DoubleAsterisk {
            p.double_asterisks |= 1 << i;
        }
    }
    Some(p)
}

// Go: vfs/vfsmatch/vfsmatch.go:181 parseComponent
/// Converts a path segment string into a component.
fn parse_component(s: &str, is_include: bool) -> Component {
    if s == "**" {
        return Component {
            kind: ComponentKind::DoubleAsterisk,
            literal: String::new(),
            literal_bytes: Vec::new(),
            segments: Vec::new(),
            skip_package_folders: false,
        };
    }
    if !s.contains(['*', '?']) {
        return Component {
            kind: ComponentKind::Literal,
            literal: s.to_string(),
            literal_bytes: text_bytes(s).into_owned(),
            segments: Vec::new(),
            skip_package_folders: false,
        };
    }
    Component {
        kind: ComponentKind::Wildcard,
        literal: String::new(),
        literal_bytes: Vec::new(),
        segments: parse_segments(s),
        skip_package_folders: is_include,
    }
}

// Go: vfs/vfsmatch/vfsmatch.go:196 parseSegments
/// Breaks "*.ts" into [Star, Literal(".ts")]
fn parse_segments(s: &str) -> Vec<Segment> {
    // Preallocate based on wildcard count: each wildcard contributes 1 segment,
    // and each wildcard can split literals into at most one extra literal segment.
    let b = s.as_bytes();
    let wildcards = b.iter().filter(|&&c| c == b'*' || c == b'?').count();
    let mut result: Vec<Segment> =
        Vec::with_capacity(wildcards.saturating_mul(2).saturating_add(1));
    let mut rest = s;
    // A wildcard is ASCII, so each cut is on a char boundary.
    while let Some(i) = rest.find(['*', '?']) {
        let (literal, wildcard_and_after) = rest.split_at_checked(i).unwrap_or((rest, ""));
        let mut after = wildcard_and_after.chars();
        let wildcard = after.next();
        rest = after.as_str();
        {
            if !literal.is_empty() {
                result.push(Segment {
                    kind: SegmentKind::Literal,
                    literal: literal.to_string(),
                    literal_bytes: text_bytes(literal).into_owned(),
                });
            }
            if wildcard == Some('*') {
                result.push(Segment {
                    kind: SegmentKind::Star,
                    literal: String::new(),
                    literal_bytes: Vec::new(),
                });
            } else {
                result.push(Segment {
                    kind: SegmentKind::Question,
                    literal: String::new(),
                    literal_bytes: Vec::new(),
                });
            }
        }
    }
    if !rest.is_empty() {
        result.push(Segment {
            kind: SegmentKind::Literal,
            literal: rest.to_string(),
            literal_bytes: text_bytes(rest).into_owned(),
        });
    }
    result
}

impl GlobPattern {
    // Go: vfs/vfsmatch/vfsmatch.go:228 (*globPattern).matches
    /// Returns true if path matches this pattern.
    fn matches(&self, path: &str) -> bool {
        self.match_path_parts(path, "", 0, 0, false)
    }

    // Go: vfs/vfsmatch/vfsmatch.go:234 (*globPattern).matchesParts
    /// Returns true if prefix+suffix matches this pattern.
    /// This avoids allocating a combined string for common call sites where prefix ends with '/'.
    fn matches_parts(&self, prefix: &str, suffix: &str) -> bool {
        self.match_path_parts(prefix, suffix, 0, 0, false)
    }

    // Go: vfs/vfsmatch/vfsmatch.go:239 (*globPattern).matchesPrefixParts
    /// Returns true if files under prefix+suffix could match.
    fn matches_prefix_parts(&self, prefix: &str, suffix: &str) -> bool {
        self.match_path_parts(prefix, suffix, 0, 0, true)
    }

    // Go: vfs/vfsmatch/vfsmatch.go:245 (*globPattern).matchPathParts
    /// Like matchPath, but operates on a virtual path formed by prefix+suffix.
    /// Offsets are in the combined string.
    // PORT: Go recurses at each `**` to try the next component on the same
    // part, then goes on with the `**` on the next part. The port keeps the
    // second branch on a stack (`pending`) and goes on with the first, so
    // the branches run in Go's order with no recursion on the pattern's
    // length. The result is an OR over the branches with no side effects.
    fn match_path_parts(
        &self,
        prefix: &str,
        suffix: &str,
        path_offset: usize,
        comp_idx: usize,
        prefix_only: bool,
    ) -> bool {
        let mut pending = vec![(path_offset, comp_idx)];
        while let Some((path_offset, comp_idx)) = pending.pop() {
            if self.match_path_branch(
                prefix,
                suffix,
                path_offset,
                comp_idx,
                prefix_only,
                &mut pending,
            ) {
                return true;
            }
        }
        false
    }

    /// One branch of `match_path_parts` from `path_offset` and `comp_idx`;
    /// the branches it leaves for later go on `pending`.
    fn match_path_branch(
        &self,
        prefix: &str,
        suffix: &str,
        mut path_offset: usize,
        mut comp_idx: usize,
        prefix_only: bool,
        pending: &mut Vec<(usize, usize)>,
    ) -> bool {
        loop {
            let Some((path_part, next_offset)) = next_path_part_parts(prefix, suffix, path_offset)
            else {
                if prefix_only {
                    return true;
                }
                return self.pattern_satisfied(comp_idx);
            };

            let Some(comp) = self.components.get(comp_idx) else {
                return self.is_exclude && !prefix_only;
            };
            match comp.kind {
                ComponentKind::DoubleAsterisk => {
                    // Go: `matchPathParts(.., compIdx+1, ..)` first, then the
                    // `**` on the next part unless an include meets a hidden
                    // or package folder part.
                    if self.is_exclude
                        || !(is_hidden_path(path_part) || is_package_folder(path_part))
                    {
                        pending.push((next_offset, comp_idx));
                    }
                    comp_idx = comp_idx.saturating_add(1);
                    continue;
                }
                ComponentKind::Literal => {
                    // PORT: Go panics ("unreachable: literal components
                    // never have skipPackageFolders"); `compile_glob_pattern`
                    // gives a literal component no `skip_package_folders`.
                    // PORT: Go compares bytes. The names are port forms, so
                    // this compares their Go bytes (see
                    // `scanner_util::UNIT_MARKER`).
                    if !self.strings_equal(&comp.literal_bytes, &text_bytes(path_part)) {
                        return false;
                    }
                }
                ComponentKind::Wildcard => {
                    if comp.skip_package_folders && is_package_folder(path_part) {
                        return false;
                    }
                    if !self.match_wildcard(&comp.segments, &text_bytes(path_part)) {
                        return false;
                    }
                }
            }

            path_offset = next_offset;
            comp_idx = comp_idx.saturating_add(1);
        }
    }

    // Go: vfs/vfsmatch/vfsmatch.go:292 (*globPattern).patternSatisfied
    /// Checks if remaining pattern components can match empty input.
    fn pattern_satisfied(&self, comp_idx: usize) -> bool {
        // A pattern is satisfied when remaining components can match empty input.
        // For both include and exclude patterns, only trailing "**" components may match nothing.
        self.components
            .get(comp_idx..)
            .unwrap_or_default()
            .iter()
            .all(|c| c.kind == ComponentKind::DoubleAsterisk)
    }

    // PERF (cfgwalk1): `match_path_parts` as a set of states, so that the
    // parts of a directory are matched once for all its entries (see
    // `GlobVisitor::visit`). Go matches every part of the absolute path again
    // for each entry. A state is a component index, bit `i` of a `u64`; bit
    // `len` is the state after the last component. `match_path_parts` is an
    // OR over its branches with no side effects, so the states give the same
    // result:
    // - `**` at `i` tries `i + 1` on the same part (the closure), and keeps
    //   `i` on the next part unless an include meets a hidden or package
    //   folder part;
    // - a literal or wildcard at `i` goes to `i + 1` when it matches the part;
    // - a part left at state `len` ends that branch with
    //   `is_exclude && !prefix_only` (`overrun`);
    // - at the end of the path a state `i` gives `prefix_only ||
    //   pattern_satisfied(i)`.
    // Patterns of 64 or more components use `match_path_parts`.

    /// The start state, or `None` when the pattern is too long for the states.
    fn start_states(&self) -> Option<u64> {
        (self.components.len() < 64).then_some(1)
    }

    /// The states and the `**` states that they reach on the same part.
    fn state_closure(&self, mut live: u64) -> u64 {
        loop {
            let reached = ((live & self.double_asterisks) << 1) & !live;
            if reached == 0 {
                return live;
            }
            live |= reached;
        }
    }

    /// Steps the states `live` over one path part (`part_bytes` is its Go
    /// bytes). Returns the next states and whether a branch had the part left
    /// after the last component (`overrun`).
    fn step_states(&self, live: u64, part: &str, part_bytes: &[u8]) -> (u64, bool) {
        if live == 0 {
            return (0, false);
        }
        let live = self.state_closure(live);
        // The states are used only for patterns of fewer than 64 components
        // (`start_states`), so each state bit is in range.
        let end = state_bit(self.components.len());
        let mut next = 0u64;
        for (i, comp) in self.components.iter().enumerate() {
            if live & state_bit(i) == 0 {
                continue;
            }
            match comp.kind {
                ComponentKind::DoubleAsterisk => {
                    if self.is_exclude || !(is_hidden_path(part) || is_package_folder(part)) {
                        next |= state_bit(i);
                    }
                }
                ComponentKind::Literal => {
                    if self.strings_equal(&comp.literal_bytes, part_bytes) {
                        next |= state_bit(i.saturating_add(1));
                    }
                }
                ComponentKind::Wildcard => {
                    if !(comp.skip_package_folders && is_package_folder(part))
                        && self.match_wildcard(&comp.segments, part_bytes)
                    {
                        next |= state_bit(i.saturating_add(1));
                    }
                }
            }
        }
        (next, live & end != 0)
    }

    /// The states after `parts`, the parts of a path that ends in '/' and
    /// their Go bytes (`prefix_parts`).
    fn prefix_states(&self, parts: &[(&str, Cow<'_, [u8]>)]) -> Option<PrefixStates> {
        let mut live = self.start_states()?;
        let mut overrun = false;
        for (part, part_bytes) in parts {
            if live == 0 {
                break;
            }
            let (next, over) = self.step_states(live, part, part_bytes);
            live = next;
            overrun |= over;
        }
        Some(PrefixStates { live, overrun })
    }

    /// `match_path_parts(prefix, suffix, 0, 0, prefix_only)` from the states
    /// of `prefix` (`prefix_states`). `suffix_bytes` is the Go bytes of
    /// `suffix`.
    fn match_suffix(
        &self,
        states: PrefixStates,
        suffix: &str,
        suffix_bytes: &[u8],
        prefix_only: bool,
    ) -> bool {
        let overrun_matches = self.is_exclude && !prefix_only;
        if states.overrun && overrun_matches {
            return true;
        }
        // `next_path_part_parts` gives the whole suffix as one part.
        let mut live = states.live;
        if !suffix.is_empty() {
            let (next, over) = self.step_states(live, suffix, suffix_bytes);
            if over && overrun_matches {
                return true;
            }
            live = next;
        }
        if prefix_only {
            return live != 0;
        }
        (0..=self.components.len()).any(|i| live & state_bit(i) != 0 && self.pattern_satisfied(i))
    }
}

/// The bit of state `i` (see `GlobPattern::start_states`); 0 for a state
/// past the 64 a `u64` holds, which `start_states` keeps the states from.
fn state_bit(i: usize) -> u64 {
    u32::try_from(i)
        .ok()
        .and_then(|i| 1u64.checked_shl(i))
        .unwrap_or(0)
}

// PERF (cfgwalk1): the parts of `prefix`, a path that ends in '/', as
// `next_path_part_parts(prefix, suffix, ..)` gives them before the suffix,
// with their Go bytes.
fn prefix_parts(prefix: &str) -> Vec<(&str, Cow<'_, [u8]>)> {
    let mut parts = Vec::new();
    let mut offset = 0;
    while let Some((part, next_offset)) = next_path_part_single(prefix, offset) {
        parts.push((part, text_bytes(part)));
        offset = next_offset;
    }
    parts
}

// PERF (cfgwalk1): the states of one pattern after the parts of a directory
// path (see `GlobPattern::prefix_states`).
#[derive(Clone, Copy, Debug)]
struct PrefixStates {
    live: u64,
    /// A branch had a part left after the last component.
    overrun: bool,
}

// Go: vfs/vfsmatch/vfsmatch.go:304 nextPathPartSingle
/// Extracts the next path component from path starting at offset.
/// PORT: Go returns `(part, nextOffset, ok)`; `None` is `ok == false`.
fn next_path_part_single(s: &str, offset: usize) -> Option<(&str, usize)> {
    if offset >= s.len() {
        return None;
    }
    if offset == 0 && s.starts_with('/') {
        return Some(("", 1));
    }
    // `offset` is past a part or a '/', so on a char boundary.
    let rest = s.get(offset..)?.trim_start_matches('/');
    if rest.is_empty() {
        return None;
    }
    let start = s.len().saturating_sub(rest.len());
    if let Some((part, _)) = rest.split_once('/') {
        return Some((part, start.saturating_add(part.len())));
    }
    Some((rest, s.len()))
}

// Go: vfs/vfsmatch/vfsmatch.go:324 nextPathPartParts
/// PORT: Go returns `(part, nextOffset, ok)`; `None` is `ok == false`.
fn next_path_part_parts<'a>(
    prefix: &'a str,
    suffix: &'a str,
    mut offset: usize,
) -> Option<(&'a str, usize)> {
    // Fast paths: keep the hot single-string scan tight.
    if suffix.is_empty() {
        return next_path_part_single(prefix, offset);
    }
    if prefix.is_empty() {
        return next_path_part_single(suffix, offset);
    }

    // For matchFilesNoRegex call sites, prefix is a directory path ending in '/',
    // and suffix is a single entry name (no '/'). That makes this significantly
    // simpler than a general-purpose "virtual concatenation" scanner.

    let total_len = prefix.len().saturating_add(suffix.len());
    if offset >= total_len {
        return None;
    }

    // Handle leading slash (root of absolute path)
    if offset == 0 && prefix.starts_with('/') {
        return Some(("", 1));
    }

    // Scan within prefix.
    if offset < prefix.len() {
        let after_slashes = prefix
            .get(offset..)
            .unwrap_or_default()
            .trim_start_matches('/');
        offset = prefix.len().saturating_sub(after_slashes.len());
        if !after_slashes.is_empty() {
            // idx is guaranteed >= 0 for the call sites we care about because prefix ends in '/'.
            // PORT: Go slices with idx -1 and panics when there is no '/'.
            // The call sites pass a prefix that ends in '/'; were there none,
            // the path would have no more parts here.
            let (part, _) = after_slashes.split_once('/')?;
            return Some((part, offset.saturating_add(part.len())));
        }
        // Fall through into suffix region.
    }

    // Scan suffix: it's a single component.
    let s_off = offset.saturating_sub(prefix.len());
    let part = suffix.get(s_off..).filter(|part| !part.is_empty())?;
    Some((part, total_len))
}

impl GlobPattern {
    // Go: vfs/vfsmatch/vfsmatch.go:370 (*globPattern).matchWildcard
    /// Matches a path component against wildcard segments.
    // PORT: `s` is the Go bytes of the component, and each literal segment
    // is compared by its Go bytes (see `scanner_util::UNIT_MARKER`).
    fn match_wildcard(&self, segs: &[Segment], s: &[u8]) -> bool {
        // Include patterns: wildcards at start cannot match hidden files
        if !self.is_exclude
            && is_hidden_path_bytes(s)
            && segs
                .first()
                .is_some_and(|seg| matches!(seg.kind, SegmentKind::Star | SegmentKind::Question))
        {
            return false;
        }

        // Fast path: single * followed by literal suffix (e.g., "*.ts")
        if let [star, literal] = segs
            && star.kind == SegmentKind::Star
            && literal.kind == SegmentKind::Literal
        {
            let suffix = &literal.literal_bytes;
            let tail = s
                .len()
                .checked_sub(suffix.len())
                .and_then(|start| s.get(start..));
            if !tail.is_some_and(|tail| self.strings_equal(suffix, tail)) {
                return false;
            }
            return self.should_include_min_js(s, segs);
        }

        self.match_segments(segs, s) && self.should_include_min_js(s, segs)
    }

    // Go: vfs/vfsmatch/vfsmatch.go:391 (*globPattern).matchSegments
    /// Matches segments against string s using an iterative algorithm.
    /// This avoids exponential backtracking by tracking only the last star position.
    /// The algorithm is O(n*m) where n is the string length and m is pattern length.
    fn match_segments(&self, segs: &[Segment], s: &[u8]) -> bool {
        let (mut seg_idx, mut s_idx) = (0usize, 0usize);
        // PORT: Go uses -1 for "no star"; that is `None`.
        let (mut star_seg_idx, mut star_s_idx): (Option<usize>, usize) = (None, 0);

        // `s_idx` and `star_s_idx` stay within `s`: each step adds the
        // length of a literal found there or of a rune decoded from the rest.
        while let Some(rest) = s.get(s_idx..).filter(|rest| !rest.is_empty()) {
            if let Some(seg) = segs.get(seg_idx) {
                let next_seg = seg_idx.saturating_add(1);
                match seg.kind {
                    SegmentKind::Literal => {
                        let lit = &seg.literal_bytes;
                        if rest
                            .get(..lit.len())
                            .is_some_and(|head| self.strings_equal(lit, head))
                        {
                            s_idx = s_idx.saturating_add(lit.len());
                            seg_idx = next_seg;
                            continue;
                        }
                    }
                    SegmentKind::Question => {
                        if !rest.starts_with(b"/") {
                            let (_, size) = decode_rune(rest);
                            s_idx = s_idx.saturating_add(size);
                            seg_idx = next_seg;
                            continue;
                        }
                    }
                    SegmentKind::Star => {
                        // Record star position for backtracking, then try matching zero chars.
                        star_seg_idx = Some(seg_idx);
                        star_s_idx = s_idx;
                        seg_idx = next_seg;
                        continue;
                    }
                }
            }

            // Current segment didn't match. Backtrack to last star if possible.
            if let Some(star) = star_seg_idx
                && let Some(star_rest) = s.get(star_s_idx..)
                && star_rest.first().is_some_and(|&c| c != b'/')
            {
                // Star consumes one more character (rune), retry from segment after star.
                let (_, size) = decode_rune(star_rest);
                star_s_idx = star_s_idx.saturating_add(size);
                s_idx = star_s_idx;
                seg_idx = star.saturating_add(1);
                continue;
            }

            return false;
        }

        // Consume any trailing stars.
        segs.get(seg_idx..)
            .unwrap_or_default()
            .iter()
            .all(|seg| seg.kind == SegmentKind::Star)
    }

    // Go: vfs/vfsmatch/vfsmatch.go:442 (*globPattern).shouldIncludeMinJs
    fn should_include_min_js(&self, filename: &[u8], segs: &[Segment]) -> bool {
        if !self.exclude_min_js {
            return true;
        }

        // Preserve legacy behavior:
        // - When matching is case-sensitive, only the exact ".min.js" suffix is excluded by default.
        // - When matching is case-insensitive, any casing variant is excluded by default.
        if !self.has_min_js_suffix(filename) {
            return true;
        }
        // Allow when the user's pattern explicitly references the .min. suffix.
        if self.pattern_mentions_min_suffix(segs) {
            return true;
        }
        false
    }

    // Go: vfs/vfsmatch/vfsmatch.go:460 (*globPattern).hasMinJsSuffix
    fn has_min_js_suffix(&self, filename: &[u8]) -> bool {
        const MIN_JS: &[u8] = b".min.js";
        if self.case_sensitive {
            return filename.ends_with(MIN_JS);
        }
        // Avoid allocating via strings.ToLower; compare suffix case-insensitively.
        filename
            .len()
            .checked_sub(MIN_JS.len())
            .and_then(|start| filename.get(start..))
            .is_some_and(|tail| equal_fold(tail, MIN_JS))
    }

    // Go: vfs/vfsmatch/vfsmatch.go:472 (*globPattern).patternMentionsMinSuffix
    fn pattern_mentions_min_suffix(&self, segs: &[Segment]) -> bool {
        for seg in segs {
            if seg.kind != SegmentKind::Literal {
                continue;
            }
            // PORT: Go `strings.ToLower` uses the simple (one rune) lowercase
            // mapping. The first rune of Rust `to_lowercase` is that mapping
            // (U+0130 is the only multi-rune case, and it starts with 'i').
            let lit: String = if !self.case_sensitive {
                seg.literal
                    .chars()
                    .map(|c| c.to_lowercase().next().unwrap_or(c))
                    .collect()
            } else {
                seg.literal.clone()
            };
            if lit.contains(".min.js") || lit.contains(".min.") {
                return true;
            }
        }
        false
    }

    // Go: vfs/vfsmatch/vfsmatch.go:489 (*globPattern).stringsEqual
    /// Compares strings with appropriate case sensitivity.
    fn strings_equal(&self, a: &[u8], b: &[u8]) -> bool {
        if self.case_sensitive {
            // PERF (cfgwalk1): path parts are short. A byte loop in place is
            // faster than the `memcmp` call of `a == b`.
            return a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y);
        }
        equal_fold(a, b)
    }
}

// Go: vfs/vfsmatch/vfsmatch.go:497 isHiddenPath
/// Checks if a path component is hidden (starts with dot).
fn is_hidden_path(name: &str) -> bool {
    is_hidden_path_bytes(name.as_bytes())
}

// PORT: byte form of `isHiddenPath` for `matchWildcard`, which works on bytes.
fn is_hidden_path_bytes(name: &[u8]) -> bool {
    name.first() == Some(&b'.')
}

// Go: vfs/vfsmatch/vfsmatch.go:502 isPackageFolder
/// Checks if name is a common package folder (node_modules, etc.)
fn is_package_folder(name: &str) -> bool {
    let b = name.as_bytes();
    // PORT: Go switches on the byte length; "node_modules" (12),
    // "jspm_packages" (13) and "bower_components" (16) have distinct lengths.
    match b.len() {
        12 => equal_fold(b, b"node_modules"),
        13 => equal_fold(b, b"jspm_packages"),
        16 => equal_fold(b, b"bower_components"),
        _ => false,
    }
}

// Go: vfs/vfsmatch/vfsmatch.go:504 ensureTrailingSlash (at 673a5f17d713; removed by ts#64159)
fn ensure_trailing_slash(s: &str) -> String {
    if !s.is_empty() && !s.ends_with('/') {
        return format!("{s}/");
    }
    s.to_string()
}

// PORT: Go `utf8.DecodeRuneInString`. An invalid or truncated sequence
// gives U+FFFD with width 1. The input is never empty at the call sites.
fn decode_rune(s: &[u8]) -> (char, usize) {
    // PERF (cfgwalk1): an ASCII byte is its own rune, as in Go's fast path.
    if let Some(&b) = s.first()
        && b < 0x80
    {
        return (b as char, 1);
    }
    let head = s.get(..s.len().min(4)).unwrap_or(s);
    let valid = match std::str::from_utf8(head) {
        Ok(v) => v,
        // `valid_up_to` marks the valid UTF-8 prefix.
        Err(e) => head
            .get(..e.valid_up_to())
            .and_then(|valid| std::str::from_utf8(valid).ok())
            .unwrap_or(""),
    };
    match valid.chars().next() {
        Some(c) => (c, c.len_utf8()),
        None => (char::REPLACEMENT_CHARACTER, 1),
    }
}

// PORT: Go `unicode.ToUpper` uses the simple mapping. A multi-rune full
// uppercase has no simple mapping, so the rune stays the same.
fn simple_to_upper(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(single), None) => single,
        _ => c,
    }
}

// PORT: simple case fold key, the same approach as tspath's private helper.
// Two runes are in the same Go `unicode.SimpleFold` orbit when their keys
// are equal. U+0131 (dotless i) has only a Turkic fold entry, so its orbit
// is itself, like Go. Rust and Go can use different Unicode versions; this
// matters only for runes added between those versions.
fn simple_fold_key(c: char) -> char {
    if c == '\u{0131}' {
        return c;
    }
    let u = simple_to_upper(c);
    let mut l = u.to_lowercase();
    match (l.next(), l.next()) {
        (Some(single), None) => single,
        _ => u,
    }
}

// PORT: Go `strings.EqualFold` on byte strings. Runes are decoded like Go
// (see `decode_rune`). Each rune pair must be equal, ASCII case equal, or
// in the same simple fold orbit (see `simple_fold_key`).
pub fn equal_fold(a: &[u8], b: &[u8]) -> bool {
    let (mut a, mut b) = (a, b);
    while !a.is_empty() && !b.is_empty() {
        let (sr, sn) = decode_rune(a);
        let (tr, tn) = decode_rune(b);
        // A rune is 1 to 4 bytes of what is left.
        a = a.get(sn..).unwrap_or_default();
        b = b.get(tn..).unwrap_or_default();
        if sr == tr {
            continue;
        }
        let (sr, tr) = if tr < sr { (tr, sr) } else { (sr, tr) };
        if tr.is_ascii() {
            // ASCII only, sr/tr must be upper/lower case
            // PORT: Go `'A' <= sr && sr <= 'Z' && tr == sr+'a'-'A'`.
            if sr.is_ascii_uppercase() && tr == sr.to_ascii_lowercase() {
                continue;
            }
            return false;
        }
        if simple_fold_key(sr) == simple_fold_key(tr) {
            continue;
        }
        return false;
    }
    a.is_empty() && b.is_empty()
}

// Go: vfs/vfsmatch/vfsmatch.go:515 globMatcher
/// Combines include and exclude patterns for file matching.
struct GlobMatcher {
    includes: Vec<GlobPattern>,
    excludes: Vec<GlobPattern>,
    /// true if include specs were provided (even if none compiled)
    had_includes: bool,
}

// Go: vfs/vfsmatch/vfsmatch.go:521 newGlobMatcher
fn new_glob_matcher(
    include_specs: &[String],
    exclude_specs: &[String],
    base_path: &str,
    case_sensitive: bool,
    usage: Usage,
) -> GlobMatcher {
    let mut m = GlobMatcher {
        had_includes: !include_specs.is_empty(),
        includes: Vec::with_capacity(include_specs.len()),
        excludes: Vec::with_capacity(exclude_specs.len()),
    };

    for spec in include_specs {
        if let Some(p) = compile_glob_pattern(spec, base_path, usage, case_sensitive) {
            m.includes.push(p);
        }
    }
    for spec in exclude_specs {
        if let Some(p) = compile_glob_pattern(spec, base_path, Usage::Exclude, case_sensitive) {
            m.excludes.push(p);
        }
    }
    m
}

impl GlobMatcher {
    // Go: vfs/vfsmatch/vfsmatch.go:543 (*globMatcher).matchesFileParts
    /// Checks if prefix+suffix matches against the glob patterns.
    /// Returns the index of the matching include pattern, or `None` if not matched.
    /// PORT: Go returns `(0, false)` for no match; that is `None`.
    fn matches_file_parts(&self, prefix: &str, suffix: &str) -> Option<usize> {
        for exclude in &self.excludes {
            if exclude.matches_parts(prefix, suffix) {
                return None;
            }
        }
        if self.includes.is_empty() {
            if self.had_includes {
                return None;
            }
            return Some(0);
        }
        for (i, include) in self.includes.iter().enumerate() {
            if include.matches_parts(prefix, suffix) {
                return Some(i);
            }
        }
        None
    }

    /// PERF (cfgwalk1): the states of each pattern after the parts of
    /// `prefix`, a directory path that ends in '/' (see
    /// `GlobPattern::prefix_states`). `None` for a pattern that
    /// `match_path_parts` matches.
    fn prefix_states(&self, prefix: &str) -> MatcherPrefixStates {
        let parts = prefix_parts(prefix);
        let states = |patterns: &[GlobPattern]| -> Vec<Option<PrefixStates>> {
            patterns.iter().map(|p| p.prefix_states(&parts)).collect()
        };
        MatcherPrefixStates {
            excludes: states(&self.excludes),
            includes: states(&self.includes),
        }
    }

    /// `matches_file_parts(prefix, suffix)` from `states`, the states of
    /// `prefix` (`prefix_states`).
    fn matches_file_in(
        &self,
        states: &MatcherPrefixStates,
        prefix: &str,
        suffix: &str,
    ) -> Option<usize> {
        let suffix_bytes = text_bytes(suffix);
        let matches = |p: &GlobPattern, st: Option<PrefixStates>| match st {
            Some(st) => p.match_suffix(st, suffix, &suffix_bytes, false),
            None => p.matches_parts(prefix, suffix),
        };
        for (exclude, st) in self.excludes.iter().zip(&states.excludes) {
            if matches(exclude, *st) {
                return None;
            }
        }
        if self.includes.is_empty() {
            if self.had_includes {
                return None;
            }
            return Some(0);
        }
        for (i, (include, st)) in self.includes.iter().zip(&states.includes).enumerate() {
            if matches(include, *st) {
                return Some(i);
            }
        }
        None
    }

    /// `matches_directory_parts(prefix, suffix)` from `states`, the states of
    /// `prefix` (`prefix_states`).
    fn matches_directory_in(
        &self,
        states: &MatcherPrefixStates,
        prefix: &str,
        suffix: &str,
    ) -> bool {
        let suffix_bytes = text_bytes(suffix);
        for (exclude, st) in self.excludes.iter().zip(&states.excludes) {
            let excluded = match st {
                Some(st) => exclude.match_suffix(*st, suffix, &suffix_bytes, false),
                None => exclude.matches_parts(prefix, suffix),
            };
            if excluded {
                return false;
            }
        }
        if self.includes.is_empty() {
            return !self.had_includes;
        }
        for (include, st) in self.includes.iter().zip(&states.includes) {
            let included = match st {
                Some(st) => include.match_suffix(*st, suffix, &suffix_bytes, true),
                None => include.matches_prefix_parts(prefix, suffix),
            };
            if included {
                return true;
            }
        }
        false
    }

    // Go: vfs/vfsmatch/vfsmatch.go:564 (*globMatcher).matchesDirectoryParts
    /// Checks if files under the directory prefix+suffix could match any pattern.
    fn matches_directory_parts(&self, prefix: &str, suffix: &str) -> bool {
        for exclude in &self.excludes {
            if exclude.matches_parts(prefix, suffix) {
                return false;
            }
        }
        if self.includes.is_empty() {
            return !self.had_includes;
        }
        for include in &self.includes {
            if include.matches_prefix_parts(prefix, suffix) {
                return true;
            }
        }
        false
    }
}

// PERF (cfgwalk1): the prefix states of the patterns of a `GlobMatcher`.
struct MatcherPrefixStates {
    excludes: Vec<Option<PrefixStates>>,
    includes: Vec<Option<PrefixStates>>,
}

// Go: vfs/vfsmatch/vfsmatch.go:582 globVisitor
/// Traverses directories matching files against glob patterns.
/// PORT: Go `vfs.FS` is a borrowed `&dyn Fs` for the length of the walk.
struct GlobVisitor<'a> {
    host: &'a dyn Fs,
    file_matcher: GlobMatcher,
    directory_matcher: GlobMatcher,
    extensions: Vec<&'a str>,
    use_case_sensitive_file_names: bool,
    // An ordered set: the walk has no program's keys (as `Entries::symlinks`,
    // D-080), and it asks membership only.
    visited: BTreeSet<String>,
    results: Vec<Vec<String>>,
}

impl GlobVisitor<'_> {
    // Go: vfs/vfsmatch/vfsmatch.go:596 (*globVisitor).visit
    /// Walks a directory tree, collecting files that match the glob patterns.
    /// resolved_real_path, when non-empty, is the already-resolved real path for this
    /// directory (computed incrementally from the parent). When empty, Realpath is
    /// called to resolve symlinks.
    // PORT: Go recurses into each matching directory; the port keeps the
    // directories to visit on a stack, each directory's children pushed in
    // reverse, so they are visited in Go's order (a child's whole tree
    // before the next child) with no recursion on the tree's depth.
    fn visit(&mut self, path: &str, absolute_path: &str, depth: i32, resolved_real_path: String) {
        let mut pending = vec![PendingDirectory {
            path: path.to_string(),
            absolute_path: absolute_path.to_string(),
            depth,
            resolved_real_path,
        }];
        while let Some(directory) = pending.pop() {
            let mut children = Vec::new();
            self.visit_directory(directory, &mut children);
            pending.extend(children.into_iter().rev());
        }
    }

    /// One directory of `visit`: its files, then its matching directories,
    /// which go on `children` in order.
    fn visit_directory(
        &mut self,
        directory: PendingDirectory,
        children: &mut Vec<PendingDirectory>,
    ) {
        let PendingDirectory {
            path,
            absolute_path,
            mut depth,
            resolved_real_path,
        } = directory;
        let (path, absolute_path) = (path.as_str(), absolute_path.as_str());
        // Detect symlink cycles
        let real_path = if !resolved_real_path.is_empty() {
            resolved_real_path
        } else {
            self.host.realpath(absolute_path)
        };
        let canonical_path =
            get_canonical_file_name(&real_path, self.use_case_sensitive_file_names);
        if self.visited.contains(&canonical_path) {
            return;
        }
        self.visited.insert(canonical_path);

        let entries = self.host.get_accessible_entries(absolute_path);

        let path_prefix = ensure_trailing_slash(path);
        let abs_prefix = ensure_trailing_slash(absolute_path);

        // PERF (cfgwalk1): match the parts of `abs_prefix` once for all
        // entries (see `GlobPattern::prefix_states`). `abs_prefix` ends in
        // '/' unless it is empty, and the states need the '/'.
        let use_states = abs_prefix.ends_with('/');

        let file_states = (use_states && !entries.files.is_empty())
            .then(|| self.file_matcher.prefix_states(&abs_prefix));
        for file in &entries.files {
            if !self.extensions.is_empty() && !file_extension_is_one_of(file, &self.extensions) {
                continue;
            }
            let matched = match &file_states {
                Some(states) => self.file_matcher.matches_file_in(states, &abs_prefix, file),
                None => self.file_matcher.matches_file_parts(&abs_prefix, file),
            };
            if let Some(idx) = matched {
                // PERF: `format!` without the formatter.
                let mut name = String::with_capacity(path_prefix.len().saturating_add(file.len()));
                name.push_str(&path_prefix);
                name.push_str(file);
                // `idx` is the index of a pattern, which has a result list.
                if let Some(results) = self.results.get_mut(idx) {
                    results.push(name);
                }
            }
        }

        if depth != UNLIMITED_DEPTH {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return;
            }
        }

        let directory_states = (use_states && !entries.directories.is_empty())
            .then(|| self.directory_matcher.prefix_states(&abs_prefix));
        for dir in &entries.directories {
            let matched = match &directory_states {
                Some(states) => {
                    self.directory_matcher
                        .matches_directory_in(states, &abs_prefix, dir)
                }
                None => self
                    .directory_matcher
                    .matches_directory_parts(&abs_prefix, dir),
            };
            if !matched {
                continue;
            }
            let abs_dir = format!("{abs_prefix}{dir}");
            let mut child_real_path = String::new();
            if let Some(symlinks) = &entries.symlinks {
                if !symlinks.contains(dir) {
                    // Non-symlink directory: compute realpath incrementally.
                    child_real_path = combine_paths(&real_path, &[dir.as_str()]);
                }
                // else: symlink directory; leave child_real_path empty to force Realpath call.
            }
            // If Symlinks is nil, the FS doesn't track symlinks;
            // leave child_real_path empty to call Realpath (preserving old behavior).
            children.push(PendingDirectory {
                path: format!("{path_prefix}{dir}"),
                absolute_path: abs_dir,
                depth,
                resolved_real_path: child_real_path,
            });
        }
    }
}

/// A directory that `GlobVisitor::visit` has still to visit (the arguments
/// of Go's recursive `visit`).
struct PendingDirectory {
    path: String,
    absolute_path: String,
    depth: i32,
    resolved_real_path: String,
}

// Go: vfs/vfsmatch/vfsmatch.go:647 matchFiles (at 673a5f17d713;
// ts#64159 renames it matchFileNames, vfs/vfsmatch/vfsmatch.go:649)
#[allow(clippy::too_many_arguments)]
fn match_files(
    path: &str,
    extensions: &[String],
    excludes: &[String],
    includes: &[String],
    use_case_sensitive_file_names: bool,
    current_directory: &str,
    depth: i32,
    host: &dyn Fs,
) -> Vec<String> {
    let path = normalize_path(path);
    let current_directory = normalize_path(current_directory);
    let absolute_path = combine_paths(&current_directory, &[path.as_str()]);

    let file_matcher = new_glob_matcher(
        includes,
        excludes,
        &absolute_path,
        use_case_sensitive_file_names,
        Usage::Files,
    );
    let directory_matcher = new_glob_matcher(
        includes,
        excludes,
        &absolute_path,
        use_case_sensitive_file_names,
        Usage::Directories,
    );

    let results_len = file_matcher.includes.len().max(1);
    let mut v = GlobVisitor {
        host,
        file_matcher,
        directory_matcher,
        extensions: extensions.iter().map(String::as_str).collect(),
        use_case_sensitive_file_names,
        visited: BTreeSet::new(),
        results: vec![Vec::new(); results_len],
    };

    for base_path in get_base_paths(&path, includes, use_case_sensitive_file_names) {
        let abs = combine_paths(&current_directory, &[base_path.as_str()]);
        v.visit(&base_path, &abs, depth, String::new());
    }

    // Fast path: a single include bucket (or no includes) doesn't need flattening.
    if v.results.len() == 1 {
        return v.results.pop().unwrap_or_default();
    }
    v.results.into_iter().flatten().collect()
}

// Go: vfs/vfsmatch/vfsmatch.go:676 SpecMatcher
/// Wraps multiple glob patterns for matching paths.
// PORT: only the ported glob tests use it (`vfsmatch_tests.rs`).
#[cfg(test)]
#[derive(Clone, Debug)]
pub struct SpecMatcher {
    patterns: Vec<GlobPattern>,
}

#[cfg(test)]
impl SpecMatcher {
    // Go: vfs/vfsmatch/vfsmatch.go:681 (*SpecMatcher).MatchString
    /// Returns true if any pattern matches the path.
    pub fn match_string(&self, path: &str) -> bool {
        self.patterns.iter().any(|p| p.matches(path))
    }

    // Go: vfs/vfsmatch/vfsmatch.go:695 (*SpecMatcher).MatchIndex
    /// Returns the index of the first matching pattern, or -1.
    pub fn match_index(&self, path: &str) -> i32 {
        self.patterns
            .iter()
            .position(|p| p.matches(path))
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1)
    }
}

// Go: vfs/vfsmatch/vfsmatch.go:710 NewSpecMatcher
/// Creates a matcher for one or more glob specs.
/// It returns a matcher that can test if paths match any of the patterns.
/// PORT: Go returns a nil pointer for no patterns; that is `None`.
#[cfg(test)]
pub fn new_spec_matcher(
    specs: &[String],
    base_path: &str,
    usage: Usage,
    use_case_sensitive_file_names: bool,
) -> Option<SpecMatcher> {
    if specs.is_empty() {
        return None;
    }
    let mut patterns = Vec::with_capacity(specs.len());
    for spec in specs {
        if let Some(p) = compile_glob_pattern(spec, base_path, usage, use_case_sensitive_file_names)
        {
            patterns.push(p);
        }
    }
    if patterns.is_empty() {
        return None;
    }
    Some(SpecMatcher { patterns })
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
mod tests {
    use super::*;

    // followups76 (R228 reviewer item 9): Go getBasePaths keeps an include
    // base path that no base path contains, by Go's rooted test
    // (`CaseSensitivity.ContainsPath`, vfsmatch.go:89). On a case-insensitive
    // file system Go folds case with ToLower, which keeps 'ſ' (EqualFold
    // would match it to 's'): "/p/s" does not contain "/p/ſ/a"; it contains
    // "/p/S/a". Go answers from a probe at 3e9236361fa9 (`TestF76VfsmatchProbe`).
    #[test]
    fn base_paths_test_rooted_paths_like_go() {
        for (include, want) in [
            ("/p/\u{17f}/a/*.ts", &["/p/s", "/p/\u{17f}/a"][..]),
            ("/p/S/a/*.ts", &["/p/s"][..]),
        ] {
            assert_eq!(
                get_base_paths("/p/s", &[include.to_string()], false),
                want,
                "{include}"
            );
        }
    }

    // cfgwalk1: the prefix states (`GlobMatcher::matches_file_in` and
    // `matches_directory_in`) give the results of `match_path_parts` for
    // random patterns and paths.
    #[test]
    fn prefix_states_match_path_parts() {
        const SPECS: &[&str] = &[
            "**/*",
            "src",
            "src/**/*.ts",
            "**/node_modules",
            "*.ts",
            "a/*/b",
            "**/.git",
            "a?c/**",
            "node_modules",
            "**",
            "src/**",
            "**/*.min.js",
            "./x/../y/*",
            "/abs/path/*",
            "A/B",
            ".hidden/*",
            "**/a*b*c",
            "x/**/y/**/z",
            "\u{65e5}\u{672c}/*",
            "a/**/**/b/*",
            "*/*",
            "**/*.MIN.*",
            "../up/**/*",
            "/r",
            "/",
        ];
        const NAMES: &[&str] = &[
            "src",
            "a",
            "b",
            "node_modules",
            ".git",
            "A",
            "x",
            "y",
            "z",
            "abc",
            "aXbYc",
            "\u{65e5}\u{672c}",
            "bower_components",
            "lib.min.js",
            "foo.ts",
            "FOO.TS",
            ".hidden",
            "up",
            "path",
            "abs",
            "r",
        ];
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = |n: usize| -> usize {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % u64::try_from(n).unwrap()).unwrap()
        };
        let mut checked = 0;
        for round in 0..400 {
            let case_sensitive = round % 2 == 0;
            let pick = |k: usize, next: &mut dyn FnMut(usize) -> usize| -> Vec<String> {
                (0..k)
                    .map(|_| SPECS[next(SPECS.len())].to_string())
                    .collect()
            };
            let ni = next(3);
            let includes = pick(ni, &mut next);
            let ne = next(4);
            let excludes = pick(ne, &mut next);
            let base = if round % 5 == 0 { "/" } else { "/r" };
            let files = new_glob_matcher(&includes, &excludes, base, case_sensitive, Usage::Files);
            let dirs = new_glob_matcher(
                &includes,
                &excludes,
                base,
                case_sensitive,
                Usage::Directories,
            );
            for _ in 0..60 {
                let mut prefix = String::from(if next(6) == 0 { "/" } else { "/r/" });
                for _ in 0..next(6) {
                    prefix.push_str(NAMES[next(NAMES.len())]);
                    prefix.push('/');
                }
                let file_states = files.prefix_states(&prefix);
                let dir_states = dirs.prefix_states(&prefix);
                for name in NAMES.iter().copied().chain(["", "q.ts", "Q.d.ts"]) {
                    assert_eq!(
                        files.matches_file_in(&file_states, &prefix, name),
                        files.matches_file_parts(&prefix, name),
                        "file {prefix}{name} includes {includes:?} excludes {excludes:?} \
                         case {case_sensitive}"
                    );
                    assert_eq!(
                        dirs.matches_directory_in(&dir_states, &prefix, name),
                        dirs.matches_directory_parts(&prefix, name),
                        "dir {prefix}{name} includes {includes:?} excludes {excludes:?} \
                         case {case_sensitive}"
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 400 * 60 * (NAMES.len() + 3));
    }
}
