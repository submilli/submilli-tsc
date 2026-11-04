//! Path patterns with one star, and matching among them.

use crate::frontend::prelude::*;
use std::borrow::Cow;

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
    // Go: core/pattern.go:18 IsValid
    pub fn is_valid(&self) -> bool {
        self.star_index == -1 || (self.star_index as usize) < self.text.len()
    }

    // Go: core/pattern.go:22 Matches
    // PORT: Go compares bytes. `text` and `candidate` are port forms, so
    // this compares their Go bytes (see `scanner_util::UNIT_MARKER`).
    // `star_index` is the port offset of the star.
    pub fn matches(&self, candidate: &str) -> bool {
        if self.star_index == -1 {
            return self.text == candidate;
        }
        let star = self.star_index as usize;
        byte_len(candidate) + 1 >= byte_len(&self.text)
            && has_byte_prefix(candidate, &self.text[..star])
            && has_byte_suffix(candidate, &self.text[star + 1..])
    }

    // Go: core/pattern.go:31 MatchedText
    // PORT: Go slices the candidate bytes (see `matches`).
    pub fn matched_text<'c>(&self, candidate: &'c str) -> Cow<'c, str> {
        if !self.matches(candidate) {
            panic!("candidate does not match pattern");
        }
        if self.star_index == -1 {
            return Cow::Borrowed("");
        }
        let star = self.star_index as usize;
        let prefix = byte_len(&self.text[..star]);
        let suffix = byte_len(&self.text[star + 1..]);
        byte_slice(candidate, prefix, byte_len(candidate) - suffix)
    }

    /// Go `StarIndex`: the Go byte offset of the star, or -1.
    fn byte_star_index(&self) -> i32 {
        if self.star_index == -1 {
            return -1;
        }
        byte_len(&self.text[..self.star_index as usize]) as i32
    }
}

// Go: core/pattern.go:10 TryParsePattern
pub fn try_parse_pattern(pattern: &str) -> Pattern {
    let star_index = pattern.find('*');
    match star_index {
        None => Pattern {
            text: pattern.to_string(),
            star_index: -1,
        },
        Some(i) if !pattern[i + 1..].contains('*') => Pattern {
            text: pattern.to_string(),
            star_index: i as i32,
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
#[derive(Clone, Debug, Default)]
pub struct ParsedPatterns {
    matchable_string_set: FxHashSet<String>,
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
// PORT: a nil `*OrderedMap` is `None`.
pub fn try_parse_patterns(
    path_mappings: Option<&IndexMap<String, Option<Vec<String>>>>,
) -> ParsedPatterns {
    let empty = IndexMap::new();
    let path_mappings = path_mappings.unwrap_or(&empty);
    let paths = path_mappings.keys();

    let mut num_patterns = 0;
    let mut num_matchables = 0;
    for path in paths.clone() {
        let pattern = try_parse_pattern(path);
        if pattern.is_valid() {
            if pattern.star_index == -1 {
                num_matchables += 1;
            } else {
                num_patterns += 1;
            }
        }
    }

    let mut patterns: Vec<Pattern> = Vec::new();
    let mut matchable_string_set: FxHashSet<String> = FxHashSet::default();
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
