//! Go: `internal/core/pattern_test.go`.
//!
//! PORT: Go `core.Pattern` is `frontend::module::Pattern`. Go's
//! `bfs_test.go` went with `core.BreadthFirstSearchParallel`, which only the
//! language service's project search called (R-02, D-079).

use submilli_tsc::frontend::module::try_parse_pattern;

// Go: pattern_test.go:5 TestPatternOverlappingMatch
#[test]
fn test_pattern_overlapping_match() {
    let p = try_parse_pattern("ab*ab");
    assert!(!p.matches("ab"), "expected 'ab' not to match 'ab*ab'");
    assert!(p.matches("abXab"), "expected 'abXab' to match 'ab*ab'");
    assert_eq!(p.matched_text("abXab").unwrap(), "X");
    assert!(p.matches("abab"), "expected 'abab' to match 'ab*ab'");
    assert_eq!(p.matched_text("abab").unwrap(), "");
}
