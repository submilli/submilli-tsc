//! Path patterns with one star, and matching among them.

use crate::frontend::prelude::*;
use std::borrow::Cow;
use submilli_tsc_core::hashing::{KeyedHashSet, KeyedState};

// Go: core/pattern.go:5 Pattern
// PORT: Go `core.Pattern` has no crate module in the frontend plan. Only the
// module resolver uses it on the frontend, so it lives here. `binder/symbols.rs` keeps
// its own private copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pattern {
    pub text: String,
    pub star_index: i32, // -1 for exact match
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

    // Go: core/pattern.go:31 MatchedText
    // PORT: Go slices the candidate bytes (see `matches`).
    /// `None` for a candidate that does not match, where Go panics.
    pub fn matched_text<'c>(&self, candidate: &'c str) -> Option<Cow<'c, str>> {
        if !self.matches(candidate) {
            return None;
        }
        if self.star_index == -1 {
            return Some(Cow::Borrowed(""));
        }
        let (prefix, suffix) = self.around_star()?;
        Some(byte_slice(
            candidate,
            byte_len(prefix),
            byte_len(candidate).saturating_sub(byte_len(suffix)),
        ))
    }

    /// Go `StarIndex`: the Go byte offset of the star, or -1.
    fn byte_star_index(&self) -> i32 {
        match self.around_star() {
            Some((prefix, _)) => i32::try_from(byte_len(prefix)).unwrap_or(i32::MAX),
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
            star_index: i32::try_from(before.len()).unwrap_or(i32::MAX),
        },
        Some(_) => Pattern::default(),
    }
}

// Go: core/pattern.go:41 FindBestPatternMatch
// PORT: only the `core.Identity` form is used, so this takes the patterns directly.
pub fn find_best_pattern_match(values: &[Pattern], candidate: &str) -> Pattern {
    let mut best_pattern = Pattern::default();
    let mut longest_match_prefix_length: i32 = -1;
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
// PORT: the exact names hash under the program's keys (D-080).
#[derive(Clone, Debug)]
pub struct ParsedPatterns {
    matchable_string_set: KeyedHashSet<String>,
    patterns: Vec<Pattern>,
}

impl DefaultResolver {
    // Go: module/resolver.go:1991 getParsedPatternsForPaths
    pub fn get_parsed_patterns_for_paths(
        &self,
        compiler_options: &Rc<CompilerOptions>,
    ) -> Rc<ParsedPatterns> {
        self.caches.parsed_patterns_for_paths.get(compiler_options)
    }
}

// Go: module/resolver.go:2218 TryParsePatterns
// PORT: a nil `*OrderedMap` is `None`. The map is `CompilerOptions::paths`
// or a package.json's `typesVersions` paths, whose hashers differ; the set
// of exact names hashes under `keys`.
pub fn try_parse_patterns<S>(
    path_mappings: Option<&IndexMap<String, Option<Vec<String>>, S>>,
    keys: &KeyedState,
) -> ParsedPatterns {
    // PORT: no empty map for the nil one (its hasher would draw OS entropy).
    let paths = path_mappings.into_iter().flat_map(IndexMap::keys);

    let mut num_patterns: usize = 0;
    let mut num_matchables: usize = 0;
    for path in paths.clone() {
        let pattern = try_parse_pattern(path);
        if pattern.is_valid() {
            if pattern.star_index == -1 {
                num_matchables = num_matchables.saturating_add(1);
            } else {
                num_patterns = num_patterns.saturating_add(1);
            }
        }
    }

    let mut patterns: Vec<Pattern> = Vec::new();
    let mut matchable_string_set: KeyedHashSet<String> = keys.hash_set();
    if num_patterns != 0 {
        patterns.reserve(num_patterns);
    }
    if num_matchables != 0 {
        matchable_string_set.reserve(num_matchables);
    }

    for path in paths {
        let pattern = try_parse_pattern(path);
        if pattern.is_valid() {
            if pattern.star_index == -1 {
                matchable_string_set.insert(path.clone());
            } else {
                patterns.push(pattern);
            }
        }
    }
    ParsedPatterns {
        matchable_string_set,
        patterns,
    }
}

// Go: module/resolver.go:2257 MatchPatternOrExact
pub fn match_pattern_or_exact(patterns: &ParsedPatterns, candidate: &str) -> Pattern {
    if patterns.matchable_string_set.contains(candidate) {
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
